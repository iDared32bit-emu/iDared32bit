/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Wrapper functions exposing OpenGL ES to the guest.
//!
//! This code is intentionally somewhat lax with calculating array sizes when
//! obtainining a pointer with [Mem::ptr_at]. For large chunks of data, e.g. the
//! `pixels` parameter of `glTexImage2D`, it's worth being precise, but for
//! `glFoofv(pname, param)` where `param` is a pointer to one to four `GLfloat`s
//! depending on the value of `pname`, using the upper bound (4 in this case)
//! every time is never going to cause a problem in practice.

use touchHLE_gl_bindings::gles11::{
    ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER, ELEMENT_ARRAY_BUFFER_BINDING, WRITE_ONLY_OES,
};

use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::opengles::eagl::EAGLContextHostObject;
use crate::gles::{gles11_raw as gles11, gles20_raw as gles20, GLES}; // constants only
use crate::mem::{ConstPtr, ConstVoidPtr, GuestISize, GuestUSize, Mem, MutPtr, MutVoidPtr, Ptr};
use crate::objc::nil;
use crate::Environment;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::slice::from_raw_parts;

// These types are the same size in guest code (32-bit) and host code (64-bit).
use crate::gles::gles11_raw::types::{
    GLbitfield, GLboolean, GLclampf, GLclampx, GLenum, GLfixed, GLfloat, GLint, GLsizei, GLubyte,
    GLuint, GLvoid,
};
// These types have different sizes, so some care is needed.
use crate::gles::gles11_raw::types::{GLintptr as HostGLintptr, GLsizeiptr as HostGLsizeiptr};
type GuestGLsizeiptr = GuestISize;
type GuestGLintptr = GuestISize;

/// List of compressed formats supported by our emulation.
/// Currently, it's all the PVRTC and all paletted ones.
const SUPPORTED_COMPRESSED_TEXTURE_FORMATS: &[GLenum] = &[
    // PVRTC
    gles11::COMPRESSED_RGBA_PVRTC_2BPPV1_IMG,
    gles11::COMPRESSED_RGBA_PVRTC_4BPPV1_IMG,
    gles11::COMPRESSED_RGB_PVRTC_2BPPV1_IMG,
    gles11::COMPRESSED_RGB_PVRTC_4BPPV1_IMG,
    // Paletted texture
    gles11::PALETTE4_R5_G6_B5_OES,
    gles11::PALETTE4_RGB5_A1_OES,
    gles11::PALETTE4_RGB8_OES,
    gles11::PALETTE4_RGBA4_OES,
    gles11::PALETTE4_RGBA8_OES,
    gles11::PALETTE8_R5_G6_B5_OES,
    gles11::PALETTE8_RGB5_A1_OES,
    gles11::PALETTE8_RGB8_OES,
    gles11::PALETTE8_RGBA4_OES,
    gles11::PALETTE8_RGBA8_OES,
];

/// Sync the current context and performs a function `f` within it.
///
/// In case of missing EAGL context for a current thread,
/// returns a default value.
#[track_caller]
fn with_ctx_and_mem<T, U: Default>(env: &mut Environment, f: T) -> U
where
    T: FnOnce(&mut dyn GLES, &mut Mem) -> U,
{
    if env
        .framework_state
        .opengles
        .current_ctx_for_thread(env.current_thread)
        .is_none()
    {
        // It didn't fall back to OpenGL ES 1, so it can never draw: report
        // that, rather than show nothing forever.
        if super::GLES2_REFUSED.load(std::sync::atomic::Ordering::Relaxed) {
            panic!("App made OpenGL ES calls after OpenGL ES 2.0 was refused");
        }
        log!(
            "Warning: No EAGLContext for thread {}! Ignoring OpenGL ES call, returning default value.",
            env.current_thread
        );
        return U::default();
    }

    let log_errors = env.options.log_gl_errors;
    let mut gles = super::sync_context(
        &mut env.framework_state.opengles,
        &mut env.objc,
        env.window
            .as_mut()
            .expect("OpenGL ES is not supported in headless mode"),
        env.current_thread,
    );

    //panic_on_gl_errors(&mut *gles);
    if log_errors {
        log_gl_errors(gles.as_mut(), "before");
    }
    let res = f(gles.as_mut(), &mut env.mem);
    //panic_on_gl_errors(&mut *gles);
    if log_errors {
        log_gl_errors(gles.as_mut(), "after");
    }
    res
}

/// Version of with_ctx_and_mem which panics on a missing context.
///
/// Needed because for return types such as `*mut GLvoid` we cannnot
/// return a default value in case EAGL context is missing for
/// a current thread.
#[track_caller]
fn with_ctx_and_mem_no_skip<T, U>(env: &mut Environment, f: T) -> U
where
    T: FnOnce(&mut dyn GLES, &mut Mem) -> U,
{
    let log_errors = env.options.log_gl_errors;
    let mut gles = super::sync_context(
        &mut env.framework_state.opengles,
        &mut env.objc,
        env.window
            .as_mut()
            .expect("OpenGL ES is not supported in headless mode"),
        env.current_thread,
    );

    //panic_on_gl_errors(&mut **gles);
    if log_errors {
        log_gl_errors(gles.as_mut(), "before");
    }
    let res = f(gles.as_mut(), &mut env.mem);
    //panic_on_gl_errors(&mut **gles);
    if log_errors {
        log_gl_errors(gles.as_mut(), "after");
    }
    res
}

/// For `--log-gl-errors`: logs each error once per call site. The errors
/// are taken, so the app's own `glGetError` no longer sees them.
#[track_caller]
fn log_gl_errors(gles: &mut dyn GLES, when: &str) {
    use std::collections::HashSet;
    use std::sync::Mutex;
    static SEEN: Mutex<Option<HashSet<(u32, GLenum, bool)>>> = Mutex::new(None);
    let line = std::panic::Location::caller().line();
    loop {
        let err = unsafe { gles.GetError() };
        if err == 0 {
            break;
        }
        let mut seen = SEEN.lock().unwrap();
        if seen
            .get_or_insert_with(HashSet::new)
            .insert((line, err, when == "after"))
        {
            log!(
                "GL error {:#x} {} the call at gles_guest.rs:{}",
                err,
                when,
                line,
            );
        }
    }
}

/// Useful for debugging
#[allow(dead_code)]
fn panic_on_gl_errors(gles: &mut dyn GLES) {
    let mut did_error = false;
    loop {
        let err = unsafe { gles.GetError() };
        if err == 0 {
            break;
        }
        did_error = true;
        echo!("glGetError() => {:#x}", err);
    }
    if did_error {
        panic!();
    }
}

/// Whether the current context is an OpenGL ES 2.0 one, which has no
/// fixed-function state (`--allow-opengl-es-2`).
fn is_es2(env: &mut Environment) -> bool {
    let thread = env.current_thread;
    let ctx = *env.framework_state.opengles.current_ctx_for_thread(thread);
    ctx.is_some_and(|ctx| env.objc.borrow::<EAGLContextHostObject>(ctx).api == 2)
}

// Generic state manipulation
fn glGetError(env: &mut Environment) -> GLenum {
    let ignore_gl_errors = env.options.ignore_gl_errors;
    with_ctx_and_mem(env, |gles, _mem| {
        let err = unsafe { gles.GetError() };
        if err != 0 {
            if ignore_gl_errors {
                log_once!(
                    "Warning: Guest error reporting is ignored for glGetError(), returning 0."
                );
                return 0;
            }
            log!("Warning: glGetError() returned {:#x}", err);
        }
        err
    })
}
fn glEnable(env: &mut Environment, cap: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Enable(cap) };
    });
}
fn glIsEnabled(env: &mut Environment, cap: GLenum) -> GLboolean {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.IsEnabled(cap) })
}
fn glDisable(env: &mut Environment, cap: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Disable(cap) };
    });
}
fn glClientActiveTexture(env: &mut Environment, texture: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ClientActiveTexture(texture)
    })
}
fn glEnableClientState(env: &mut Environment, array: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.EnableClientState(array) };
    });
}
fn glDisableClientState(env: &mut Environment, array: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.DisableClientState(array) };
    });
}
fn glGetBooleanv(env: &mut Environment, pname: GLenum, params: MutPtr<GLboolean>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 16 /* upper bound */);
        unsafe { gles.GetBooleanv(pname, params) };
    });
}
fn glGetFloatv(env: &mut Environment, pname: GLenum, params: MutPtr<GLfloat>) {
    assert_ne!(gles11::NUM_COMPRESSED_TEXTURE_FORMATS, pname);
    assert_ne!(gles11::COMPRESSED_TEXTURE_FORMATS, pname);
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 16 /* upper bound */);
        unsafe { gles.GetFloatv(pname, params) };
    });
}
fn glGetIntegerv(env: &mut Environment, pname: GLenum, params: MutPtr<GLint>) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        match pname {
            gles11::NUM_COMPRESSED_TEXTURE_FORMATS => {
                mem.write(params, SUPPORTED_COMPRESSED_TEXTURE_FORMATS.len() as _);
            }
            gles11::COMPRESSED_TEXTURE_FORMATS => {
                for (idx, &format) in SUPPORTED_COMPRESSED_TEXTURE_FORMATS.iter().enumerate() {
                    mem.write(params + idx as GuestUSize, format as _);
                }
            }
            // MAX_COLOR_ATTACHMENTS_EXT or MAX_COLOR_ATTACHMENTS_OES
            0x8cdf => {
                // According to [OES_framebuffer_object](https://registry.khronos.org/OpenGL/extensions/OES/OES_framebuffer_object.txt),
                // MAX_COLOR_ATTACHMENTS_OES is not supported in the extension,
                // but we return 1 to match the real device.
                mem.write(params, 1 as _);
            }
            // MAX_SAMPLES or MAX_SAMPLES_ANGLE
            0x8d57 => {
                // TODO: handle GetBooleanv and GetFloatv as well
                // 1 is an initial value
                // TODO: This is an OpenGL ES 2.0 extension, not supported yet
                mem.write(params, 1 as _);
            }
            gles11::FRAMEBUFFER_BINDING_OES | gles11::RENDERBUFFER_BINDING_OES => {
                let mut host = 0;
                unsafe { gles.GetIntegerv(pname, &mut host) };
                let names = names.borrow();
                let map = if pname == gles11::FRAMEBUFFER_BINDING_OES {
                    &names.framebuffers
                } else {
                    &names.renderbuffers
                };
                mem.write(params, FboNames::to_guest(map, host as _) as _);
            }
            _ => {
                let params = mem.ptr_at_mut(params, 16 /* upper bound */);
                unsafe { gles.GetIntegerv(pname, params) };
            }
        }
    });
}
fn glGetPointerv(env: &mut Environment, pname: GLenum, params: MutPtr<ConstVoidPtr>) {
    use crate::gles::gles1_on_gl2::{ArrayInfo, ARRAYS};
    let buffer_binding = if pname == gles11::POINT_SIZE_ARRAY_POINTER_OES {
        gles11::POINT_SIZE_ARRAY_BUFFER_BINDING_OES
    } else if pname == gles11::MATRIX_INDEX_ARRAY_POINTER_OES {
        gles11::MATRIX_INDEX_ARRAY_BUFFER_BINDING_OES
    } else if pname == gles11::WEIGHT_ARRAY_POINTER_OES {
        gles11::WEIGHT_ARRAY_BUFFER_BINDING_OES
    } else {
        let &ArrayInfo { buffer_binding, .. } =
            ARRAYS.iter().find(|info| info.pointer == pname).unwrap();
        buffer_binding
    };
    with_ctx_and_mem(env, |gles, mem| {
        // params always points to just one pointer for this function
        let mut host_pointer_or_offset = std::ptr::null();
        let guest_pointer_or_offset = unsafe {
            gles.GetPointerv(pname, &mut host_pointer_or_offset);
            translate_pointer_or_offset_to_guest(gles, mem, host_pointer_or_offset, buffer_binding)
        };
        mem.write(params, guest_pointer_or_offset);
    });
}
fn glGetTexEnviv(env: &mut Environment, target: GLenum, pname: GLenum, params: MutPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 16 /* upper bound */);
        unsafe { gles.GetTexEnviv(target, pname, params) };
    });
}
fn glGetTexParameteriv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 1 /* upper bound */);
        unsafe { gles.GetTexParameteriv(target, pname, params) };
    });
}
fn glGetTexParameterfv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: MutPtr<GLfloat>,
) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 1 /* upper bound */);
        unsafe { gles.GetTexParameterfv(target, pname, params) };
    });
}
fn glGetTexEnvfv(env: &mut Environment, target: GLenum, pname: GLenum, params: MutPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 16 /* upper bound */);
        unsafe { gles.GetTexEnvfv(target, pname, params) };
    });
}

fn glHint(env: &mut Environment, target: GLenum, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Hint(target, mode) })
}
fn glFinish(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Finish() })
}
fn glFlush(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Flush() })
}
fn glGetString(env: &mut Environment, name: GLenum) -> ConstPtr<GLubyte> {
    let es2 = is_es2(env);
    let key = (name, es2);
    let res = if let Some(&str) = env.framework_state.opengles.strings_cache.get(&key) {
        str
    } else {
        let new_str = with_ctx_and_mem(env, |_gles, mem| {
            // Those values are extracted from the iPod touch 2nd gen, iOS 4.2.1
            let s: &[u8] = match name {
                // An SGX GPU's, as of iOS 4 (from memory). Games check the
                // version to pick their OpenGL ES 2.0 renderer. Extensions
                // are the ES 1.1 ones that ES 2.0 still has.
                gles11::RENDERER if es2 => b"PowerVR SGX 535",
                gles11::VERSION if es2 => b"OpenGL ES 2.0 IMGSGX535-63.24",
                gles20::SHADING_LANGUAGE_VERSION if es2 => {
                    b"OpenGL ES GLSL ES 1.00"
                }
                gles11::EXTENSIONS if es2 => {
                    b"GL_APPLE_framebuffer_multisample GL_APPLE_texture_max_level GL_EXT_discard_framebuffer GL_EXT_texture_filter_anisotropic GL_EXT_texture_lod_bias GL_IMG_read_format GL_IMG_texture_compression_pvrtc GL_IMG_texture_format_BGRA8888 GL_OES_depth24 GL_OES_mapbuffer GL_OES_rgb8_rgba8 GL_OES_vertex_array_object "
                }
                gles11::VENDOR => {
                    b"Imagination Technologies"
                }
                gles11::RENDERER => {
                    b"PowerVR MBXLite with VGPLite"
                }
                gles11::VERSION => {
                    b"OpenGL ES-CM 1.1 (76)"
                }
                gles11::EXTENSIONS => {
                    b"GL_APPLE_framebuffer_multisample GL_APPLE_texture_max_level GL_EXT_discard_framebuffer GL_EXT_texture_filter_anisotropic GL_EXT_texture_lod_bias GL_IMG_read_format GL_IMG_texture_compression_pvrtc GL_IMG_texture_format_BGRA8888 GL_OES_blend_subtract GL_OES_compressed_paletted_texture GL_OES_depth24 GL_OES_draw_texture GL_OES_framebuffer_object GL_OES_mapbuffer GL_OES_matrix_palette GL_OES_point_size_array GL_OES_point_sprite GL_OES_read_format GL_OES_rgb8_rgba8 GL_OES_texture_mirrored_repeat GL_OES_vertex_array_object "
                }
                _ => unreachable!(),
            };
            mem.alloc_and_write_cstr(s).cast_const()
        });
        env.framework_state
            .opengles
            .strings_cache
            .insert(key, new_str);
        new_str
    };
    log_dbg!("glGetString({}) => {:?}", name, res);
    res
}

// Other state manipulation
fn glAlphaFunc(env: &mut Environment, func: GLenum, ref_: GLclampf) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.AlphaFunc(func, ref_) })
}
fn glAlphaFuncx(env: &mut Environment, func: GLenum, ref_: GLclampx) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.AlphaFuncx(func, ref_) })
}
fn glBlendFunc(env: &mut Environment, sfactor: GLenum, dfactor: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.BlendFunc(sfactor, dfactor)
    })
}
fn glBlendEquationOES(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.BlendEquationOES(mode) })
}
fn glColorMask(
    env: &mut Environment,
    red: GLboolean,
    green: GLboolean,
    blue: GLboolean,
    alpha: GLboolean,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ColorMask(red, green, blue, alpha)
    })
}
fn glClipPlanef(env: &mut Environment, plane: GLenum, equation: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let equation = mem.ptr_at(equation, 4 /* upper bound */);
        unsafe { gles.ClipPlanef(plane, equation) }
    })
}
fn glClipPlanex(env: &mut Environment, plane: GLenum, equation: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let equation = mem.ptr_at(equation, 4 /* upper bound */);
        unsafe { gles.ClipPlanex(plane, equation) }
    })
}
fn glCullFace(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.CullFace(mode) })
}
fn glDepthFunc(env: &mut Environment, func: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DepthFunc(func) })
}
fn glDepthMask(env: &mut Environment, flag: GLboolean) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DepthMask(flag) })
}
fn glDepthRangef(env: &mut Environment, near: GLclampf, far: GLclampf) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DepthRangef(near, far) })
}
fn glDepthRangex(env: &mut Environment, near: GLclampx, far: GLclampx) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DepthRangex(near, far) })
}
fn glFrontFace(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.FrontFace(mode) })
}
fn glPolygonOffset(env: &mut Environment, factor: GLfloat, units: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.PolygonOffset(factor, units)
    })
}
fn glPolygonOffsetx(env: &mut Environment, factor: GLfixed, units: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.PolygonOffsetx(factor, units)
    })
}
fn glSampleCoverage(env: &mut Environment, value: GLclampf, invert: GLboolean) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.SampleCoverage(value, invert)
    })
}
fn glSampleCoveragex(env: &mut Environment, value: GLclampx, invert: GLboolean) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.SampleCoveragex(value, invert)
    })
}
fn glShadeModel(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.ShadeModel(mode) })
}
fn glScissor(env: &mut Environment, x: GLint, y: GLint, width: GLsizei, height: GLsizei) {
    // apply scale hack: assume framebuffer's size is larger than the app thinks
    // and scale scissor appropriately
    let factor = env.options.scale_hack.get() as GLsizei;
    let (x, y) = (x * factor, y * factor);
    let (width, height) = (width * factor, height * factor);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Scissor(x, y, width, height)
    })
}
fn glViewport(env: &mut Environment, x: GLint, y: GLint, width: GLsizei, height: GLsizei) {
    // apply scale hack: assume framebuffer's size is larger than the app thinks
    // and scale viewport appropriately
    let factor = env.options.scale_hack.get() as GLsizei;
    let (x, y) = (x * factor, y * factor);
    let (width, height) = (width * factor, height * factor);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Viewport(x, y, width, height)
    })
}
fn glLineWidth(env: &mut Environment, val: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.LineWidth(val) })
}
fn glLineWidthx(env: &mut Environment, val: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.LineWidthx(val) })
}
fn glStencilFunc(env: &mut Environment, func: GLenum, ref_: GLint, mask: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.StencilFunc(func, ref_, mask)
    });
}
fn glStencilOp(env: &mut Environment, sfail: GLenum, dpfail: GLenum, dppass: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.StencilOp(sfail, dpfail, dppass)
    });
}
fn glStencilMask(env: &mut Environment, mask: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.StencilMask(mask) });
}
fn glLogicOp(env: &mut Environment, opcode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.LogicOp(opcode) });
}
// Points
fn glPointSize(env: &mut Environment, size: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.PointSize(size) })
}
fn glPointSizex(env: &mut Environment, size: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.PointSizex(size) })
}
fn glPointParameterf(env: &mut Environment, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.PointParameterf(pname, param)
    })
}
fn glPointParameterx(env: &mut Environment, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.PointParameterx(pname, param)
    })
}
fn glPointParameterfv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.PointParameterfv(pname, params) }
    })
}
fn glPointParameterxv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.PointParameterxv(pname, params) }
    })
}

// Lighting and materials
fn glFogf(env: &mut Environment, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Fogf(pname, param) })
}
fn glFogx(env: &mut Environment, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Fogx(pname, param) })
}
fn glFogfv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Fogfv(pname, params) }
    })
}
fn glFogxv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Fogxv(pname, params) }
    })
}
fn glLightf(env: &mut Environment, light: GLenum, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Lightf(light, pname, param)
    })
}
fn glLightx(env: &mut Environment, light: GLenum, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Lightx(light, pname, param)
    })
}
fn glLightfv(env: &mut Environment, light: GLenum, pname: GLenum, params: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Lightfv(light, pname, params) }
    })
}
fn glLightxv(env: &mut Environment, light: GLenum, pname: GLenum, params: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Lightxv(light, pname, params) }
    })
}
fn glLightModelf(env: &mut Environment, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.LightModelf(pname, param) })
}
fn glLightModelx(env: &mut Environment, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.LightModelx(pname, param) })
}
fn glLightModelfv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.LightModelfv(pname, params) }
    })
}
fn glLightModelxv(env: &mut Environment, pname: GLenum, params: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.LightModelxv(pname, params) }
    })
}
fn glMaterialf(env: &mut Environment, face: GLenum, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Materialf(face, pname, param)
    })
}
fn glMaterialx(env: &mut Environment, face: GLenum, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Materialx(face, pname, param)
    })
}
fn glMaterialfv(env: &mut Environment, face: GLenum, pname: GLenum, params: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Materialfv(face, pname, params) }
    })
}
fn glMaterialxv(env: &mut Environment, face: GLenum, pname: GLenum, params: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.Materialxv(face, pname, params) }
    })
}

// Buffers
fn glIsBuffer(env: &mut Environment, buffer: GLuint) -> GLboolean {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.IsBuffer(buffer) })
}
fn glGenBuffers(env: &mut Environment, n: GLsizei, buffers: MutPtr<GLuint>) {
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let buffers = mem.ptr_at_mut(buffers, n_usize);
        unsafe { gles.GenBuffers(n, buffers) }
    })
}
fn glDeleteBuffers(env: &mut Environment, n: GLsizei, buffers: ConstPtr<GLuint>) {
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let buffers = mem.ptr_at(buffers, n_usize);
        unsafe { gles.DeleteBuffers(n, buffers) }
    })
}
fn glBindBuffer(env: &mut Environment, target: GLenum, buffer: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.BindBuffer(target, buffer) })
}
fn glBufferData(
    env: &mut Environment,
    target: GLenum,
    size: GuestGLsizeiptr,
    data: ConstPtr<GLvoid>,
    usage: GLenum,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let data = if data.is_null() {
            std::ptr::null()
        } else {
            mem.ptr_at(data.cast::<u8>(), size.try_into().unwrap())
                .cast()
        };
        gles.BufferData(target, size as HostGLsizeiptr, data, usage)
    })
}

fn glBufferSubData(
    env: &mut Environment,
    target: GLenum,
    offset: GuestGLintptr,
    size: GuestGLsizeiptr,
    data: ConstPtr<GLvoid>,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let data = if data.is_null() {
            std::ptr::null()
        } else {
            mem.ptr_at(data.cast::<u8>(), size.try_into().unwrap())
                .cast()
        };
        gles.BufferSubData(target, offset as HostGLintptr, size as HostGLsizeiptr, data)
    })
}

// Non-pointers
fn glColor4f(env: &mut Environment, red: GLfloat, green: GLfloat, blue: GLfloat, alpha: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Color4f(red, green, blue, alpha)
    })
}
fn glColor4x(env: &mut Environment, red: GLfixed, green: GLfixed, blue: GLfixed, alpha: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Color4x(red, green, blue, alpha)
    })
}
fn glColor4ub(env: &mut Environment, red: GLubyte, green: GLubyte, blue: GLubyte, alpha: GLubyte) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Color4ub(red, green, blue, alpha)
    })
}
fn glNormal3f(env: &mut Environment, nx: GLfloat, ny: GLfloat, nz: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Normal3f(nx, ny, nz) })
}
fn glNormal3x(env: &mut Environment, nx: GLfixed, ny: GLfixed, nz: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Normal3x(nx, ny, nz) })
}

// Pointers

/// Helper for implementing OpenGL pointer setting functions.
///
/// One of the ugliest things in OpenGL is that, depending on dynamic state
/// (`ARRAY_BUFFER_BINDING` or `ELEMENT_ARRAY_BUFFER_BINDING`), the pointer
/// parameter of certain functions is either a pointer or an offset!
///
/// See also: [translate_pointer_or_offset_to_guest]
unsafe fn translate_pointer_or_offset_to_host(
    gles: &mut dyn GLES,
    mem: &Mem,
    pointer_or_offset: ConstVoidPtr,
    which_binding: GLenum,
) -> *const GLvoid {
    let mut buffer_binding = 0;
    gles.GetIntegerv(which_binding, &mut buffer_binding);
    if buffer_binding != 0 {
        let offset = pointer_or_offset.to_bits();
        offset as usize as *const _
    } else if pointer_or_offset.is_null() {
        std::ptr::null()
    } else {
        let pointer = pointer_or_offset;
        // We need to use an unchecked version of ptr_at to avoid crashing here
        // if dynamic state was disabled.
        // Also, bounds checking is hopeless here
        mem.unchecked_ptr_at(pointer.cast::<u8>(), 0)
            .cast::<GLvoid>()
    }
}

/// Helper for implementing OpenGL pointer retrieval.
///
/// Reverse of [translate_pointer_or_offset_to_host]. Depending on the value
/// of `VERTEX_ARRAY_BUFFER_BINDING`/`NORMAL_ARRAY_BUFFER_BINDING`/etc
/// (not to be confused with `ARRAY_BUFFER_BINDING`, only used when *setting*),
/// the pointer retrieved with `glGetPointerv` may actually be an offset.
///
/// See also: [translate_pointer_or_offset_to_host]
unsafe fn translate_pointer_or_offset_to_guest(
    gles: &mut dyn GLES,
    mem: &Mem,
    pointer_or_offset: *const GLvoid,
    which_binding: GLenum,
) -> ConstVoidPtr {
    let mut buffer_binding = 0;
    gles.GetIntegerv(which_binding, &mut buffer_binding);
    if buffer_binding != 0 {
        let offset = pointer_or_offset as usize;
        Ptr::from_bits(u32::try_from(offset).unwrap())
    } else if pointer_or_offset.is_null() {
        Ptr::null()
    } else {
        let pointer = pointer_or_offset;
        mem.host_ptr_to_guest_ptr(pointer)
    }
}

fn glColorPointer(
    env: &mut Environment,
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.ColorPointer(size, type_, stride, pointer)
    })
}
fn glNormalPointer(env: &mut Environment, type_: GLenum, stride: GLsizei, pointer: ConstVoidPtr) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.NormalPointer(type_, stride, pointer)
    })
}
fn glTexCoordPointer(
    env: &mut Environment,
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.TexCoordPointer(size, type_, stride, pointer)
    })
}
fn glVertexPointer(
    env: &mut Environment,
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.VertexPointer(size, type_, stride, pointer)
    })
}

// OES_matrix_palette
fn glCurrentPaletteMatrixOES(env: &mut Environment, index: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.CurrentPaletteMatrixOES(index)
    })
}
fn glLoadPaletteFromModelViewMatrixOES(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.LoadPaletteFromModelViewMatrixOES()
    })
}
fn glMatrixIndexPointerOES(
    env: &mut Environment,
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.MatrixIndexPointerOES(size, type_, stride, pointer)
    })
}
fn glWeightPointerOES(
    env: &mut Environment,
    size: GLint,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.WeightPointerOES(size, type_, stride, pointer)
    })
}

fn glPointSizePointerOES(
    env: &mut Environment,
    type_: GLenum,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.PointSizePointerOES(type_, stride, pointer)
    })
}

// Drawing
fn glDrawArrays(env: &mut Environment, mode: GLenum, first: GLint, count: GLsizei) {
    let es2 = is_es2(env);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        let fog_state_backup = (!es2).then(|| clamp_fog_state_values(gles)).flatten();
        gles.DrawArrays(mode, first, count);
        restore_fog_state_values(gles, fog_state_backup);
    })
}
fn glDrawElements(
    env: &mut Environment,
    mode: GLenum,
    count: GLsizei,
    type_: GLenum,
    indices: ConstVoidPtr,
) {
    let es2 = is_es2(env);
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let fog_state_backup = (!es2).then(|| clamp_fog_state_values(gles)).flatten();
        let indices = translate_pointer_or_offset_to_host(
            gles,
            mem,
            indices,
            gles11::ELEMENT_ARRAY_BUFFER_BINDING,
        );
        gles.DrawElements(mode, count, type_, indices);
        restore_fog_state_values(gles, fog_state_backup);
    })
}

// Clearing
fn glClear(env: &mut Environment, mask: GLbitfield) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Clear(mask) });
}
fn glClearColor(
    env: &mut Environment,
    red: GLclampf,
    green: GLclampf,
    blue: GLclampf,
    alpha: GLclampf,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ClearColor(red, green, blue, alpha)
    });
}
fn glClearColorx(
    env: &mut Environment,
    red: GLclampx,
    green: GLclampx,
    blue: GLclampx,
    alpha: GLclampx,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ClearColorx(red, green, blue, alpha)
    });
}
fn glClearDepthf(env: &mut Environment, depth: GLclampf) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.ClearDepthf(depth) });
}
fn glClearDepthx(env: &mut Environment, depth: GLclampx) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.ClearDepthx(depth) });
}
fn glClearStencil(env: &mut Environment, s: GLint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.ClearStencil(s) });
}

// Matrix stack operations
fn glMatrixMode(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.MatrixMode(mode) };
    });
}
fn glLoadIdentity(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.LoadIdentity() };
    });
}
fn glLoadMatrixf(env: &mut Environment, m: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let m = mem.ptr_at(m, 16);
        unsafe { gles.LoadMatrixf(m) };
    });
}
fn glLoadMatrixx(env: &mut Environment, m: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let m = mem.ptr_at(m, 16);
        unsafe { gles.LoadMatrixx(m) };
    });
}
fn glMultMatrixf(env: &mut Environment, m: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| {
        let m = mem.ptr_at(m, 16);
        unsafe { gles.MultMatrixf(m) };
    });
}
fn glMultMatrixx(env: &mut Environment, m: ConstPtr<GLfixed>) {
    with_ctx_and_mem(env, |gles, mem| {
        let m = mem.ptr_at(m, 16);
        unsafe { gles.MultMatrixx(m) };
    });
}
fn glPushMatrix(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.PushMatrix() };
    });
}
fn glPopMatrix(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.PopMatrix() };
    });
}
fn glOrthof(
    env: &mut Environment,
    left: GLfloat,
    right: GLfloat,
    bottom: GLfloat,
    top: GLfloat,
    near: GLfloat,
    far: GLfloat,
) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Orthof(left, right, bottom, top, near, far) };
    });
}
fn glOrthox(
    env: &mut Environment,
    left: GLfixed,
    right: GLfixed,
    bottom: GLfixed,
    top: GLfixed,
    near: GLfixed,
    far: GLfixed,
) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Orthox(left, right, bottom, top, near, far) };
    });
}
fn glFrustumf(
    env: &mut Environment,
    left: GLfloat,
    right: GLfloat,
    bottom: GLfloat,
    top: GLfloat,
    near: GLfloat,
    far: GLfloat,
) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Frustumf(left, right, bottom, top, near, far) };
    });
}
fn glFrustumx(
    env: &mut Environment,
    left: GLfixed,
    right: GLfixed,
    bottom: GLfixed,
    top: GLfixed,
    near: GLfixed,
    far: GLfixed,
) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Frustumx(left, right, bottom, top, near, far) };
    });
}
fn glRotatef(env: &mut Environment, angle: GLfloat, x: GLfloat, y: GLfloat, z: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Rotatef(angle, x, y, z) };
    });
}
fn glRotatex(env: &mut Environment, angle: GLfixed, x: GLfixed, y: GLfixed, z: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Rotatex(angle, x, y, z) };
    });
}
fn glScalef(env: &mut Environment, x: GLfloat, y: GLfloat, z: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Scalef(x, y, z) };
    });
}
fn glScalex(env: &mut Environment, x: GLfixed, y: GLfixed, z: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Scalex(x, y, z) };
    });
}
fn glTranslatef(env: &mut Environment, x: GLfloat, y: GLfloat, z: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Translatef(x, y, z) };
    });
}
fn glTranslatex(env: &mut Environment, x: GLfixed, y: GLfixed, z: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| {
        unsafe { gles.Translatex(x, y, z) };
    });
}

// Textures
fn glPixelStorei(env: &mut Environment, pname: GLenum, param: GLint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.PixelStorei(pname, param) })
}
fn glReadPixels(
    env: &mut Environment,
    x: GLint,
    y: GLint,
    width: GLsizei,
    height: GLsizei,
    format: GLenum,
    type_: GLenum,
    pixels: MutVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| {
        let pixels = {
            let pixel_count: GuestUSize = width.checked_mul(height).unwrap().try_into().unwrap();
            let size = image_size_estimate(pixel_count, format, type_);
            mem.ptr_at_mut(pixels.cast::<u8>(), size).cast::<GLvoid>()
        };
        unsafe { gles.ReadPixels(x, y, width, height, format, type_, pixels) }
    })
}
fn glGenTextures(env: &mut Environment, n: GLsizei, textures: MutPtr<GLuint>) {
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let textures = mem.ptr_at_mut(textures, n_usize);
        unsafe { gles.GenTextures(n, textures) }
    })
}
fn glDeleteTextures(env: &mut Environment, n: GLsizei, textures: ConstPtr<GLuint>) {
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let textures = mem.ptr_at(textures, n_usize);
        unsafe { gles.DeleteTextures(n, textures) }
    })
}
fn glActiveTexture(env: &mut Environment, texture: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.ActiveTexture(texture) })
}
fn glIsTexture(env: &mut Environment, texture: GLuint) -> GLboolean {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.IsTexture(texture) })
}
fn glBindTexture(env: &mut Environment, target: GLenum, texture: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.BindTexture(target, texture)
    })
}
fn glTexParameteri(env: &mut Environment, target: GLenum, pname: GLenum, param: GLint) {
    // So long as we haven't implemented glDrawTexOES yet, we can just ignore
    // this parameter, because it doesn't do anything for normal texture use.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexParameteri(target, pname, param)
    })
}
fn glTexParameterf(env: &mut Environment, target: GLenum, pname: GLenum, param: GLfloat) {
    // See above.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexParameterf(target, pname, param)
    })
}
fn glTexParameterx(env: &mut Environment, target: GLenum, pname: GLenum, param: GLfixed) {
    // See above.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexParameterx(target, pname, param)
    })
}
fn glTexParameteriv(env: &mut Environment, target: GLenum, pname: GLenum, params: ConstPtr<GLint>) {
    // See above.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let params = mem.ptr_at(params, 1 /* upper bound */);
        gles.TexParameteriv(target, pname, params)
    })
}
fn glTexParameterfv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: ConstPtr<GLfloat>,
) {
    // See above.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let params = mem.ptr_at(params, 1 /* upper bound */);
        gles.TexParameterfv(target, pname, params)
    })
}
fn glTexParameterxv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: ConstPtr<GLfixed>,
) {
    // See above.
    if pname == gles11::TEXTURE_CROP_RECT_OES {
        return;
    }
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let params = mem.ptr_at(params, 1 /* upper bound */);
        gles.TexParameterxv(target, pname, params)
    })
}
fn image_size_estimate(pixel_count: GuestUSize, format: GLenum, type_: GLenum) -> GuestUSize {
    let bytes_per_pixel: GuestUSize = match type_ {
        gles11::UNSIGNED_BYTE => match format {
            gles11::ALPHA | gles11::LUMINANCE => 1,
            gles11::LUMINANCE_ALPHA => 2,
            gles11::RGB => 3,
            gles11::RGBA => 4,
            gles11::BGRA_EXT => 4,
            _ => panic!("Unexpected format {format:#x}"),
        },
        gles11::UNSIGNED_SHORT_5_6_5
        | gles11::UNSIGNED_SHORT_4_4_4_4
        | gles11::UNSIGNED_SHORT_5_5_5_1 => 2,
        _ => panic!("Unexpected type {type_:#x}"),
    };
    // This is approximate, it doesn't account for alignment.
    pixel_count.checked_mul(bytes_per_pixel).unwrap()
}
fn glTexImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    internalformat: GLint,
    width: GLsizei,
    height: GLsizei,
    border: GLint,
    format: GLenum,
    type_: GLenum,
    pixels: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pixels = if pixels.is_null() {
            std::ptr::null()
        } else {
            let pixel_count: GuestUSize = width.checked_mul(height).unwrap().try_into().unwrap();
            let size = image_size_estimate(pixel_count, format, type_);
            mem.ptr_at(pixels.cast::<u8>(), size).cast::<GLvoid>()
        };
        gles.TexImage2D(
            target,
            level,
            internalformat,
            width,
            height,
            border,
            format,
            type_,
            pixels,
        )
    })
}
fn glTexSubImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    xoffset: GLint,
    yoffset: GLint,
    width: GLsizei,
    height: GLsizei,
    format: GLenum,
    type_: GLenum,
    pixels: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pixel_count: GuestUSize = width.checked_mul(height).unwrap().try_into().unwrap();
        let size = image_size_estimate(pixel_count, format, type_);
        let pixels = if pixels.is_null() {
            std::ptr::null()
        } else {
            mem.ptr_at(pixels.cast::<u8>(), size).cast::<GLvoid>()
        };
        gles.TexSubImage2D(
            target, level, xoffset, yoffset, width, height, format, type_, pixels,
        )
    })
}
fn glCompressedTexImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    internalformat: GLenum,
    width: GLsizei,
    height: GLsizei,
    border: GLint,
    image_size: GLsizei,
    data: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let data = mem
            .ptr_at(data.cast::<u8>(), image_size.try_into().unwrap())
            .cast();
        gles.CompressedTexImage2D(
            target,
            level,
            internalformat,
            width,
            height,
            border,
            image_size,
            data,
        )
    })
}
fn glCompressedTexSubImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    xoffset: GLint,
    yoffset: GLint,
    width: GLsizei,
    height: GLsizei,
    format: GLenum,
    image_size: GLsizei,
    data: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let data = mem
            .ptr_at(data.cast::<u8>(), image_size.try_into().unwrap())
            .cast();
        gles.CompressedTexSubImage2D(
            target, level, xoffset, yoffset, width, height, format, image_size, data,
        )
    })
}
fn glCopyTexImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    internalformat: GLenum,
    x: GLint,
    y: GLint,
    width: GLsizei,
    height: GLsizei,
    border: GLint,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.CopyTexImage2D(target, level, internalformat, x, y, width, height, border)
    })
}
fn glCopyTexSubImage2D(
    env: &mut Environment,
    target: GLenum,
    level: GLint,
    xoffset: GLint,
    yoffset: GLint,
    x: GLint,
    y: GLint,
    width: GLsizei,
    height: GLsizei,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.CopyTexSubImage2D(target, level, xoffset, yoffset, x, y, width, height)
    })
}
fn glTexEnvf(env: &mut Environment, target: GLenum, pname: GLenum, param: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexEnvf(target, pname, param)
    })
}
fn glTexEnvx(env: &mut Environment, target: GLenum, pname: GLenum, param: GLfixed) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexEnvx(target, pname, param)
    })
}
fn glTexEnvi(env: &mut Environment, target: GLenum, pname: GLenum, param: GLint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.TexEnvi(target, pname, param)
    })
}
fn glTexEnvfv(env: &mut Environment, target: GLenum, pname: GLenum, params: ConstPtr<GLfloat>) {
    assert!(
        target == gles11::TEXTURE_ENV || target == gles11::TEXTURE_FILTER_CONTROL_EXT,
        "target {target:#x}, pname {pname:#x}"
    );
    // TODO: GL_POINT_SPRITE_OES
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.TexEnvfv(target, pname, params) }
    })
}
fn glTexEnvxv(env: &mut Environment, target: GLenum, pname: GLenum, params: ConstPtr<GLfixed>) {
    // TODO: GL_POINT_SPRITE_OES
    assert!(target == gles11::TEXTURE_ENV);
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.TexEnvxv(target, pname, params) }
    })
}
fn glTexEnviv(env: &mut Environment, target: GLenum, pname: GLenum, params: ConstPtr<GLint>) {
    // TODO: GL_POINT_SPRITE_OES
    assert!(target == gles11::TEXTURE_ENV);
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at(params, 4 /* upper bound */);
        unsafe { gles.TexEnviv(target, pname, params) }
    })
}

fn glMultiTexCoord4f(
    env: &mut Environment,
    target: GLenum,
    s: GLfloat,
    t: GLfloat,
    r: GLfloat,
    q: GLfloat,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.MultiTexCoord4f(target, s, t, r, q)
    })
}
fn glMultiTexCoord4x(
    env: &mut Environment,
    target: GLenum,
    s: GLfixed,
    t: GLfixed,
    r: GLfixed,
    q: GLfixed,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.MultiTexCoord4x(target, s, t, r, q)
    })
}

// OES_framebuffer_object

/// The app's framebuffer and renderbuffer names, mapped to the host's.
/// On iOS, SDL makes its view's framebuffer and renderbuffers in every
/// context first, so the host's names don't start at 1 as on a device,
/// and an app binding a name it assumes (e.g. framebuffer 1) would get
/// SDL's. Each map goes from the app's name to the host's.
#[derive(Default)]
pub struct FboNames {
    framebuffers: HashMap<GLuint, GLuint>,
    renderbuffers: HashMap<GLuint, GLuint>,
}
impl FboNames {
    /// The lowest names not in use, as a device would give.
    fn gen(map: &mut HashMap<GLuint, GLuint>, hosts: &[GLuint]) -> Vec<GLuint> {
        let mut guest = 1;
        hosts
            .iter()
            .map(|&host| {
                while map.contains_key(&guest) {
                    guest += 1;
                }
                map.insert(guest, host);
                guest
            })
            .collect()
    }
    fn to_guest(map: &HashMap<GLuint, GLuint>, host: GLuint) -> GLuint {
        map.iter()
            .find(|&(_, &h)| h == host)
            .map_or(0, |(&guest, _)| guest)
    }
}

fn fbo_names(env: &mut Environment) -> Rc<RefCell<FboNames>> {
    let current_ctx = env
        .framework_state
        .opengles
        .current_ctx_for_thread(env.current_thread);
    match *current_ctx {
        Some(ctx) => env
            .objc
            .borrow::<EAGLContextHostObject>(ctx)
            .fbo_names
            .clone(),
        None => Default::default(),
    }
}

fn glGenFramebuffersOES(env: &mut Environment, n: GLsizei, framebuffers: MutPtr<GLuint>) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let mut hosts = vec![0; n_usize as usize];
        unsafe { gles.GenFramebuffersOES(n, hosts.as_mut_ptr()) };
        let guests = FboNames::gen(&mut names.borrow_mut().framebuffers, &hosts);
        for (i, guest) in guests.into_iter().enumerate() {
            mem.write(framebuffers + i as GuestUSize, guest);
        }
    })
}
fn glGenRenderbuffersOES(env: &mut Environment, n: GLsizei, renderbuffers: MutPtr<GLuint>) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let mut hosts = vec![0; n_usize as usize];
        unsafe { gles.GenRenderbuffersOES(n, hosts.as_mut_ptr()) };
        let guests = FboNames::gen(&mut names.borrow_mut().renderbuffers, &hosts);
        for (i, guest) in guests.into_iter().enumerate() {
            mem.write(renderbuffers + i as GuestUSize, guest);
        }
    })
}
fn glIsFramebufferOES(env: &mut Environment, framebuffer: GLuint) -> GLboolean {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        match names.borrow().framebuffers.get(&framebuffer) {
            Some(&host) => gles.IsFramebufferOES(host),
            None => gles11::FALSE,
        }
    })
}
fn glIsRenderbufferOES(env: &mut Environment, renderbuffer: GLuint) -> GLboolean {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        match names.borrow().renderbuffers.get(&renderbuffer) {
            Some(&host) => gles.IsRenderbufferOES(host),
            None => gles11::FALSE,
        }
    })
}
fn glBindFramebufferOES(env: &mut Environment, target: GLenum, framebuffer: GLuint) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        let map = &mut names.borrow_mut().framebuffers;
        // As in OpenGL, binding a name that wasn't made makes it.
        let host = match map.get(&framebuffer) {
            _ if framebuffer == 0 => 0,
            Some(&host) => host,
            None => {
                let mut host = 0;
                gles.GenFramebuffersOES(1, &mut host);
                map.insert(framebuffer, host);
                host
            }
        };
        gles.BindFramebufferOES(target, host)
    })
}
fn glBindRenderbufferOES(env: &mut Environment, target: GLenum, renderbuffer: GLuint) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        let map = &mut names.borrow_mut().renderbuffers;
        // As in OpenGL, binding a name that wasn't made makes it.
        let host = match map.get(&renderbuffer) {
            _ if renderbuffer == 0 => 0,
            Some(&host) => host,
            None => {
                let mut host = 0;
                gles.GenRenderbuffersOES(1, &mut host);
                map.insert(renderbuffer, host);
                host
            }
        };
        gles.BindRenderbufferOES(target, host)
    })
}
fn glRenderbufferStorageOES(
    env: &mut Environment,
    target: GLenum,
    internalformat: GLenum,
    width: GLsizei,
    height: GLsizei,
) {
    // apply scale hack: give the app a larger framebuffer than it asked for
    let factor = env.options.scale_hack.get() as GLsizei;
    let (width, height) = (width * factor, height * factor);
    let bound = with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.RenderbufferStorageOES(target, internalformat, width, height);
        let mut bound = 0;
        gles.GetIntegerv(gles11::RENDERBUFFER_BINDING_OES, &mut bound);
        bound as GLuint
    });
    if bound != 0 {
        let stencils = &mut current_ctx_host_object(env).stencil_renderbuffers;
        if internalformat == STENCIL_INDEX8_OES {
            stencils.insert(bound);
        } else {
            stencils.remove(&bound);
        }
    }
}
/// `GL_OES_stencil8`'s format. iOS only has stencil packed with depth
/// (`GL_OES_packed_depth_stencil`), so a separate stencil renderbuffer
/// next to a depth one leaves the framebuffer incomplete.
const STENCIL_INDEX8_OES: GLenum = 0x8D48;
const DEPTH24_STENCIL8_OES: GLenum = 0x88F0;
fn glFramebufferRenderbufferOES(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    renderbuffertarget: GLenum,
    renderbuffer: GLuint,
) {
    let renderbuffer = match fbo_names(env).borrow().renderbuffers.get(&renderbuffer) {
        _ if renderbuffer == 0 => 0,
        Some(&host) => host,
        // Not a renderbuffer: an error, but not one of SDL's.
        None => GLuint::MAX,
    };
    let (depth, stencil) = with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.FramebufferRenderbufferOES(target, attachment, renderbuffertarget, renderbuffer);
        let attached = |gles: &mut dyn GLES, attachment| {
            let (mut type_, mut name) = (0, 0);
            let type_pname = gles11::FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE_OES;
            let name_pname = gles11::FRAMEBUFFER_ATTACHMENT_OBJECT_NAME_OES;
            gles.GetFramebufferAttachmentParameterivOES(target, attachment, type_pname, &mut type_);
            gles.GetFramebufferAttachmentParameterivOES(target, attachment, name_pname, &mut name);
            if type_ as GLenum == gles11::RENDERBUFFER_OES {
                name as GLuint
            } else {
                0
            }
        };
        (
            attached(gles, gles11::DEPTH_ATTACHMENT_OES),
            attached(gles, gles11::STENCIL_ATTACHMENT_OES),
        )
    });
    if depth == 0
        || depth == stencil
        || !current_ctx_host_object(env)
            .stencil_renderbuffers
            .contains(&stencil)
    {
        return;
    }
    // Make the depth renderbuffer packed depth and stencil, and use it for
    // both. The stencil renderbuffer is left unused.
    log_dbg!(
        "Packing stencil renderbuffer {} into depth {}",
        stencil,
        depth
    );
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        let rb = gles11::RENDERBUFFER_OES;
        let (mut old, mut width, mut height) = (0, 0, 0);
        gles.GetIntegerv(gles11::RENDERBUFFER_BINDING_OES, &mut old);
        gles.BindRenderbufferOES(rb, depth);
        gles.GetRenderbufferParameterivOES(rb, gles11::RENDERBUFFER_WIDTH_OES, &mut width);
        gles.GetRenderbufferParameterivOES(rb, gles11::RENDERBUFFER_HEIGHT_OES, &mut height);
        gles.RenderbufferStorageOES(rb, DEPTH24_STENCIL8_OES, width, height);
        gles.BindRenderbufferOES(rb, old as GLuint);
        gles.FramebufferRenderbufferOES(target, gles11::STENCIL_ATTACHMENT_OES, rb, depth);
    })
}
fn glFramebufferTexture2DOES(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    textarget: GLenum,
    texture: GLuint,
    level: i32,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.FramebufferTexture2DOES(target, attachment, textarget, texture, level)
    })
}
fn glGetFramebufferAttachmentParameterivOES(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 1);
        unsafe { gles.GetFramebufferAttachmentParameterivOES(target, attachment, pname, params) };
        if pname == gles11::FRAMEBUFFER_ATTACHMENT_OBJECT_NAME_OES {
            let mut type_ = 0;
            let type_pname = gles11::FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE_OES;
            unsafe {
                gles.GetFramebufferAttachmentParameterivOES(
                    target, attachment, type_pname, &mut type_,
                );
            }
            if type_ as GLenum == gles11::RENDERBUFFER_OES {
                let map = &names.borrow().renderbuffers;
                unsafe { *params = FboNames::to_guest(map, *params as _) as _ };
            }
        }
    })
}
fn glGetRenderbufferParameterivOES(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    let factor = env.options.scale_hack.get() as GLint;
    with_ctx_and_mem(env, |gles, mem| {
        let params = mem.ptr_at_mut(params, 1);
        unsafe { gles.GetRenderbufferParameterivOES(target, pname, params) };
        // apply scale hack: scale down the reported size of the framebuffer,
        // assuming the framebuffer's true size is larger than it should be
        if pname == gles11::RENDERBUFFER_WIDTH_OES || pname == gles11::RENDERBUFFER_HEIGHT_OES {
            unsafe { params.write_unaligned(params.read_unaligned() / factor) }
        }
    })
}
fn glCheckFramebufferStatusOES(env: &mut Environment, target: GLenum) -> GLenum {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.CheckFramebufferStatusOES(target)
    })
}
fn glDeleteFramebuffersOES(env: &mut Environment, n: GLsizei, framebuffers: ConstPtr<GLuint>) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let map = &mut names.borrow_mut().framebuffers;
        // Names that weren't made are ignored, as in OpenGL.
        let hosts: Vec<GLuint> = (0..n_usize)
            .filter_map(|i| map.remove(&mem.read(framebuffers + i)))
            .collect();
        unsafe { gles.DeleteFramebuffersOES(hosts.len() as _, hosts.as_ptr()) }
    })
}
fn glDeleteRenderbuffersOES(env: &mut Environment, n: GLsizei, renderbuffers: ConstPtr<GLuint>) {
    let names = fbo_names(env);
    with_ctx_and_mem(env, |gles, mem| {
        let n_usize: GuestUSize = n.try_into().unwrap();
        let map = &mut names.borrow_mut().renderbuffers;
        // Names that weren't made are ignored, as in OpenGL.
        let hosts: Vec<GLuint> = (0..n_usize)
            .filter_map(|i| map.remove(&mem.read(renderbuffers + i)))
            .collect();
        unsafe { gles.DeleteRenderbuffersOES(hosts.len() as _, hosts.as_ptr()) }
    })
}
fn glDiscardFramebufferEXT(
    _env: &mut Environment,
    target: GLenum,
    num_attachments: GLsizei,
    _attachments: ConstPtr<GLenum>,
) {
    // Only a hint that the contents are no longer needed, which an
    // implementation is allowed to ignore.
    log_dbg!(
        "glDiscardFramebufferEXT({:#x}, {})",
        target,
        num_attachments
    );
}
fn glRenderbufferStorageMultisampleAPPLE(
    env: &mut Environment,
    target: GLenum,
    samples: GLsizei,
    internalformat: GLenum,
    width: GLsizei,
    height: GLsizei,
) {
    // apply scale hack, as glRenderbufferStorageOES does
    let factor = env.options.scale_hack.get() as GLsizei;
    let (width, height) = (width * factor, height * factor);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.RenderbufferStorageMultisampleAPPLE(target, samples, internalformat, width, height)
    })
}
fn glResolveMultisampleFramebufferAPPLE(env: &mut Environment) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ResolveMultisampleFramebufferAPPLE()
    })
}
fn glGenerateMipmapOES(env: &mut Environment, target: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.GenerateMipmapOES(target) })
}

fn glGetBufferParameteriv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    let params = env.mem.ptr_at_mut(params, 1);
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.GetBufferParameteriv(target, pname, params)
    })
}
fn glMapBufferOES(env: &mut Environment, target: GLenum, access: GLenum) -> MutPtr<GLvoid> {
    //  "glMapBuffer maps to the client's address space the entire data store
    //  of the buffer object currently bound to target. The data can then be
    //  directly read and/or written relative to the returned pointer,
    //  depending on the specified access policy."
    // https://docs.gl/gl2/glMapBuffer
    //
    // We have to make an address space in the guest and "forward" those
    // reads/writes to the address space in the host, which is mapped to the
    // target buffer.
    // Since the mapped buffer can't be used until it's unmapped, we defer the
    // "forwarding" of read/writes until the moment the buffer is unmapped.
    assert!(matches!(target, ARRAY_BUFFER | ELEMENT_ARRAY_BUFFER));
    assert!(access == WRITE_ONLY_OES);
    let buffer_object_name = _get_currently_bound_buffer_object_name(env, target);
    let host_buffer = with_ctx_and_mem_no_skip(env, |gles, _mem| unsafe {
        gles.MapBufferOES(target, access)
    });
    if host_buffer.is_null() {
        nil.cast()
    } else {
        let buffer_size = _get_buffer_size(env, target) as u32;
        let guest_buffer: MutVoidPtr = env.mem.alloc(buffer_size).cast();
        // Copy host buffer to guest buffer
        unsafe {
            env.mem
                .bytes_at_mut(guest_buffer.cast(), buffer_size)
                .copy_from_slice(from_raw_parts(host_buffer as *mut u8, buffer_size as usize));
        }

        let current_ctx = env
            .framework_state
            .opengles
            .current_ctx_for_thread(env.current_thread);
        let current_ctx_host_object = env
            .objc
            .borrow_mut::<EAGLContextHostObject>(current_ctx.unwrap());
        assert!(current_ctx_host_object
            .mapped_buffers
            .insert(buffer_object_name, (guest_buffer, host_buffer))
            .is_none());

        guest_buffer
    }
}
fn glUnmapBufferOES(env: &mut Environment, target: GLenum) -> GLboolean {
    //  "A mapped data store must be unmapped with glUnmapBuffer before its
    //  buffer object is used. Otherwise an error will be generated by any GL
    //  command that attempts to dereference the buffer object's data store.
    //  When a data store is unmapped, the pointer to its data store becomes
    //  invalid."
    // https://docs.gl/gl2/glMapBuffer
    //
    // Since the mapped buffer can't be used until it's unmapped, we defer the
    // "forwarding" of read/writes until the moment the buffer is unmapped.
    // The guest buffer is deallocated here
    let buffer_object_name = _get_currently_bound_buffer_object_name(env, target);

    let current_ctx = env
        .framework_state
        .opengles
        .current_ctx_for_thread(env.current_thread);
    let current_ctx_host_object = env
        .objc
        .borrow_mut::<EAGLContextHostObject>(current_ctx.unwrap());

    if let Some((guest_buffer, host_buffer)) = current_ctx_host_object
        .mapped_buffers
        .remove(&buffer_object_name)
    {
        let buffer_size = _get_buffer_size(env, target) as u32;
        // Copy guest buffer to host buffer
        unsafe {
            host_buffer.copy_from(
                env.mem.bytes_at(guest_buffer.cast(), buffer_size).as_ptr() as *mut GLvoid,
                buffer_size as usize,
            );
        }
        env.mem.free(guest_buffer);
    }
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.UnmapBufferOES(target) })
}

/// If fog is enabled, check if the values for start and end distances
/// are equal. Apple platforms (even modern Mac OS) seem to handle that
/// gracefully, however, both Windows and Android have issues in those cases.
/// This workaround is required so Doom 2 RPG renders correctly.
/// It prevents divisions by zero in levels where fog is used and both
/// values are set to 10000.
unsafe fn clamp_fog_state_values(gles: &mut dyn GLES) -> Option<(f32, f32)> {
    let mut fogEnabled: GLboolean = 0;
    gles.GetBooleanv(gles11::FOG, &mut fogEnabled);
    if fogEnabled != 0 {
        let mut fogStart: GLfloat = 0.0;
        let mut fogEnd: GLfloat = 0.0;
        gles.GetFloatv(gles11::FOG_START, &mut fogStart);
        gles.GetFloatv(gles11::FOG_END, &mut fogEnd);
        if fogStart == fogEnd {
            let newFogStart = fogEnd - 0.001;
            gles.Fogf(gles11::FOG_START, newFogStart);
            return Some((fogStart, fogEnd));
        }
    }
    None
}
unsafe fn restore_fog_state_values(gles: &mut dyn GLES, from_backup: Option<(f32, f32)>) {
    if let Some((fogStart, fogEnd)) = from_backup {
        gles.Fogf(gles11::FOG_START, fogStart);
        gles.Fogf(gles11::FOG_END, fogEnd);
    }
}

// OpenGL ES 2.0 (only what games seen so far use)
fn glCreateShader(env: &mut Environment, type_: GLenum) -> GLuint {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.CreateShader(type_) })
}
fn glShaderSource(
    env: &mut Environment,
    shader: GLuint,
    count: GLsizei,
    strings: ConstPtr<ConstPtr<u8>>,
    lengths: ConstPtr<GLint>,
) {
    let mut source = Vec::new();
    for i in 0..count.max(0) as GuestUSize {
        let string = env.mem.read(strings + i);
        let length = if lengths.is_null() {
            -1
        } else {
            env.mem.read(lengths + i)
        };
        if length < 0 {
            source.extend_from_slice(env.mem.cstr_at(string));
        } else {
            source.extend_from_slice(env.mem.bytes_at(string, length as GuestUSize));
        }
    }
    let source = String::from_utf8_lossy(&source).into_owned();
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.ShaderSource(shader, &source)
    })
}
fn glCompileShader(env: &mut Environment, shader: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.CompileShader(shader);
        let mut ok = 0;
        gles.GetShaderiv(shader, gles20::COMPILE_STATUS, &mut ok);
        if ok == 0 {
            log!(
                "Shader {} failed to compile: {}",
                shader,
                gles.GetShaderInfoLog(shader)
            );
        }
    })
}
fn glDeleteShader(env: &mut Environment, shader: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DeleteShader(shader) })
}
fn glCreateProgram(env: &mut Environment) -> GLuint {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.CreateProgram() })
}
fn glAttachShader(env: &mut Environment, program: GLuint, shader: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.AttachShader(program, shader)
    })
}
fn glDetachShader(env: &mut Environment, program: GLuint, shader: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.DetachShader(program, shader)
    })
}
fn glLinkProgram(env: &mut Environment, program: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.LinkProgram(program);
        let mut ok = 0;
        gles.GetProgramiv(program, gles20::LINK_STATUS, &mut ok);
        if ok == 0 {
            log!(
                "Program {} failed to link: {}",
                program,
                gles.GetProgramInfoLog(program)
            );
        }
    })
}
fn glUseProgram(env: &mut Environment, program: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.UseProgram(program) })
}
fn glDeleteProgram(env: &mut Environment, program: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.DeleteProgram(program) })
}
fn glGetAttribLocation(env: &mut Environment, program: GLuint, name: ConstPtr<u8>) -> GLint {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let name = mem.ptr_at(name, mem.cstr_at(name).len() as GuestUSize + 1);
        gles.GetAttribLocation(program, name as *const _)
    })
}
fn glGetUniformLocation(env: &mut Environment, program: GLuint, name: ConstPtr<u8>) -> GLint {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let name = mem.ptr_at(name, mem.cstr_at(name).len() as GuestUSize + 1);
        gles.GetUniformLocation(program, name as *const _)
    })
}
fn glUniform1i(env: &mut Environment, location: GLint, v0: GLint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.Uniform1i(location, v0) })
}
fn glUniform4f(
    env: &mut Environment,
    location: GLint,
    v0: GLfloat,
    v1: GLfloat,
    v2: GLfloat,
    v3: GLfloat,
) {
    let v = [v0, v1, v2, v3];
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Uniform4fv(location, 1, v.as_ptr())
    })
}
fn glUniform1fv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, count.max(0) as GuestUSize);
        gles.Uniform1fv(location, count, value)
    })
}
fn glUniform2fv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 2) as GuestUSize);
        gles.Uniform2fv(location, count, value)
    })
}
fn glUniform3fv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 3) as GuestUSize);
        gles.Uniform3fv(location, count, value)
    })
}
fn glUniform4fv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLfloat>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 4) as GuestUSize);
        gles.Uniform4fv(location, count, value)
    })
}
fn glUniform1f(env: &mut Environment, location: GLint, v0: GLfloat) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.Uniform1fv(location, 1, &v0)
    })
}
fn glUniform1iv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, count.max(0) as GuestUSize);
        gles.Uniform1iv(location, count, value)
    })
}
fn glUniform2iv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 2) as GuestUSize);
        gles.Uniform2iv(location, count, value)
    })
}
fn glUniform3iv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 3) as GuestUSize);
        gles.Uniform3iv(location, count, value)
    })
}
fn glUniform4iv(env: &mut Environment, location: GLint, count: GLsizei, value: ConstPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 4) as GuestUSize);
        gles.Uniform4iv(location, count, value)
    })
}
fn glBindAttribLocation(env: &mut Environment, program: GLuint, index: GLuint, name: ConstPtr<u8>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let name = mem.ptr_at(name, mem.cstr_at(name).len() as GuestUSize + 1);
        gles.BindAttribLocation(program, index, name as *const _)
    })
}
fn glBlendFuncSeparate(
    env: &mut Environment,
    src_rgb: GLenum,
    dst_rgb: GLenum,
    src_alpha: GLenum,
    dst_alpha: GLenum,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.BlendFuncSeparate(src_rgb, dst_rgb, src_alpha, dst_alpha)
    })
}
fn glBlendEquation(env: &mut Environment, mode: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.BlendEquationSeparate(mode, mode)
    })
}
fn glBlendEquationSeparate(env: &mut Environment, mode_rgb: GLenum, mode_alpha: GLenum) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.BlendEquationSeparate(mode_rgb, mode_alpha)
    })
}
fn glStencilFuncSeparate(
    env: &mut Environment,
    face: GLenum,
    func: GLenum,
    ref_: GLint,
    mask: GLuint,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.StencilFuncSeparate(face, func, ref_, mask)
    })
}
fn glStencilOpSeparate(
    env: &mut Environment,
    face: GLenum,
    sfail: GLenum,
    dpfail: GLenum,
    dppass: GLenum,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.StencilOpSeparate(face, sfail, dpfail, dppass)
    })
}
fn glBlendColor(env: &mut Environment, r: GLclampf, g: GLclampf, b: GLclampf, a: GLclampf) {
    with_ctx_and_mem(env, |gles, _mem| unsafe { gles.BlendColor(r, g, b, a) })
}
fn glGetShaderiv(env: &mut Environment, shader: GLuint, pname: GLenum, params: MutPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        gles.GetShaderiv(shader, pname, mem.ptr_at_mut(params, 1))
    })
}
fn glGetProgramiv(env: &mut Environment, program: GLuint, pname: GLenum, params: MutPtr<GLint>) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        gles.GetProgramiv(program, pname, mem.ptr_at_mut(params, 1))
    })
}
/// Copies an info log as `glGet*InfoLog` does: cut to fit, null-terminated.
fn write_info_log(
    env: &mut Environment,
    log: &str,
    size: GLsizei,
    len: MutPtr<GLsizei>,
    out: MutPtr<u8>,
) {
    let n = log.len().min((size.max(1) - 1) as usize);
    if size > 0 {
        env.mem.bytes_at_mut(out, n as GuestUSize + 1)[..n].copy_from_slice(&log.as_bytes()[..n]);
        env.mem.write(out + n as GuestUSize, 0);
    }
    if !len.is_null() {
        env.mem.write(len, if size > 0 { n as GLsizei } else { 0 });
    }
}
fn glGetShaderInfoLog(
    env: &mut Environment,
    shader: GLuint,
    size: GLsizei,
    len: MutPtr<GLsizei>,
    out: MutPtr<u8>,
) {
    let log = with_ctx_and_mem(env, |gles, _mem| unsafe { gles.GetShaderInfoLog(shader) });
    write_info_log(env, &log, size, len, out);
}
fn glGetProgramInfoLog(
    env: &mut Environment,
    program: GLuint,
    size: GLsizei,
    len: MutPtr<GLsizei>,
    out: MutPtr<u8>,
) {
    let log = with_ctx_and_mem(env, |gles, _mem| unsafe { gles.GetProgramInfoLog(program) });
    write_info_log(env, &log, size, len, out);
}
fn glGetShaderSource(
    env: &mut Environment,
    shader: GLuint,
    size: GLsizei,
    len: MutPtr<GLsizei>,
    out: MutPtr<u8>,
) {
    let source = with_ctx_and_mem(env, |gles, _mem| unsafe { gles.GetShaderSource(shader) });
    write_info_log(env, &source, size, len, out);
}
/// `glGetActiveAttrib` and `glGetActiveUniform`, from what `get` gives.
#[allow(clippy::too_many_arguments)]
fn get_active(
    env: &mut Environment,
    get: fn(&mut dyn GLES, GLuint, GLuint) -> (GLint, GLenum, String),
    program: GLuint,
    index: GLuint,
    buf_size: GLsizei,
    len: MutPtr<GLsizei>,
    size: MutPtr<GLint>,
    type_: MutPtr<GLenum>,
    name: MutPtr<u8>,
) {
    let (s, t, n) = with_ctx_and_mem(env, |gles, _mem| get(gles, program, index));
    if t == 0 {
        return; // An error, e.g. GL_INVALID_VALUE: outputs are left alone.
    }
    env.mem.write(size, s);
    env.mem.write(type_, t);
    write_info_log(env, &n, buf_size, len, name);
}
#[allow(clippy::too_many_arguments)]
fn glGetActiveAttrib(
    env: &mut Environment,
    program: GLuint,
    index: GLuint,
    buf_size: GLsizei,
    len: MutPtr<GLsizei>,
    size: MutPtr<GLint>,
    type_: MutPtr<GLenum>,
    name: MutPtr<u8>,
) {
    let get = |gles: &mut dyn GLES, p, i| unsafe { gles.GetActiveAttrib(p, i) };
    get_active(env, get, program, index, buf_size, len, size, type_, name)
}
#[allow(clippy::too_many_arguments)]
fn glGetActiveUniform(
    env: &mut Environment,
    program: GLuint,
    index: GLuint,
    buf_size: GLsizei,
    len: MutPtr<GLsizei>,
    size: MutPtr<GLint>,
    type_: MutPtr<GLenum>,
    name: MutPtr<u8>,
) {
    let get = |gles: &mut dyn GLES, p, i| unsafe { gles.GetActiveUniform(p, i) };
    get_active(env, get, program, index, buf_size, len, size, type_, name)
}
fn glUniformMatrix3fv(
    env: &mut Environment,
    location: GLint,
    count: GLsizei,
    transpose: GLboolean,
    value: ConstPtr<GLfloat>,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 9) as GuestUSize);
        gles.UniformMatrix3fv(location, count, transpose, value)
    })
}
fn glUniformMatrix4fv(
    env: &mut Environment,
    location: GLint,
    count: GLsizei,
    transpose: GLboolean,
    value: ConstPtr<GLfloat>,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let value = mem.ptr_at(value, (count.max(0) * 16) as GuestUSize);
        gles.UniformMatrix4fv(location, count, transpose, value)
    })
}
fn glEnableVertexAttribArray(env: &mut Environment, index: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.EnableVertexAttribArray(index)
    })
}
fn glDisableVertexAttribArray(env: &mut Environment, index: GLuint) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.DisableVertexAttribArray(index)
    })
}
fn glVertexAttrib4f(
    env: &mut Environment,
    index: GLuint,
    x: GLfloat,
    y: GLfloat,
    z: GLfloat,
    w: GLfloat,
) {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        gles.VertexAttrib4f(index, x, y, z, w)
    })
}
fn glVertexAttribPointer(
    env: &mut Environment,
    index: GLuint,
    size: GLint,
    type_: GLenum,
    normalized: GLboolean,
    stride: GLsizei,
    pointer: ConstVoidPtr,
) {
    with_ctx_and_mem(env, |gles, mem| unsafe {
        let pointer =
            translate_pointer_or_offset_to_host(gles, mem, pointer, gles11::ARRAY_BUFFER_BINDING);
        gles.VertexAttribPointer(index, size, type_, normalized, stride, pointer)
    })
}

// GL_OES_vertex_array_object
// Not every host has vertex array objects, and gles1_on_gl2 keeps some
// array state itself, so they are done here: binding one saves the client
// array state into the one bound before and loads the new one's.

/// An array, then its size, type, stride, pointer and buffer binding.
type VaoArrayEnums = (GLenum, Option<GLenum>, GLenum, GLenum, GLenum, GLenum);
/// The arrays a vertex array object holds, with their `glGet` enums.
const VAO_ARRAYS: &[VaoArrayEnums] = &[
    (
        gles11::VERTEX_ARRAY,
        Some(gles11::VERTEX_ARRAY_SIZE),
        gles11::VERTEX_ARRAY_TYPE,
        gles11::VERTEX_ARRAY_STRIDE,
        gles11::VERTEX_ARRAY_POINTER,
        gles11::VERTEX_ARRAY_BUFFER_BINDING,
    ),
    (
        gles11::NORMAL_ARRAY,
        None,
        gles11::NORMAL_ARRAY_TYPE,
        gles11::NORMAL_ARRAY_STRIDE,
        gles11::NORMAL_ARRAY_POINTER,
        gles11::NORMAL_ARRAY_BUFFER_BINDING,
    ),
    (
        gles11::COLOR_ARRAY,
        Some(gles11::COLOR_ARRAY_SIZE),
        gles11::COLOR_ARRAY_TYPE,
        gles11::COLOR_ARRAY_STRIDE,
        gles11::COLOR_ARRAY_POINTER,
        gles11::COLOR_ARRAY_BUFFER_BINDING,
    ),
    // Once per texture unit.
    (
        gles11::TEXTURE_COORD_ARRAY,
        Some(gles11::TEXTURE_COORD_ARRAY_SIZE),
        gles11::TEXTURE_COORD_ARRAY_TYPE,
        gles11::TEXTURE_COORD_ARRAY_STRIDE,
        gles11::TEXTURE_COORD_ARRAY_POINTER,
        gles11::TEXTURE_COORD_ARRAY_BUFFER_BINDING,
    ),
];

#[derive(Clone)]
struct VertexArrayState {
    enabled: bool,
    size: GLint,
    type_: GLenum,
    /// Only for ES 2.0's generic vertex attributes.
    normalized: bool,
    stride: GLsizei,
    /// Host pointer, or offset into `buffer`.
    pointer: *const GLvoid,
    buffer: GLuint,
}
impl Default for VertexArrayState {
    fn default() -> Self {
        VertexArrayState {
            enabled: false,
            size: 4,
            type_: gles11::FLOAT,
            normalized: false,
            stride: 0,
            pointer: std::ptr::null(),
            buffer: 0,
        }
    }
}

/// A vertex array object: the arrays in `VAO_ARRAYS` order (texture
/// coordinates for each unit last), or in ES 2.0 the generic vertex
/// attributes, then the element array buffer.
#[derive(Clone, Default)]
struct VertexArrayObject {
    arrays: Vec<VertexArrayState>,
    element_buffer: GLuint,
}

/// One context's vertex array objects.
#[derive(Default)]
pub struct VertexArrays {
    /// `None` for names generated but not yet bound.
    objects: std::collections::HashMap<GLuint, Option<VertexArrayObject>>,
    next_name: GLuint,
    bound: GLuint,
}

fn current_ctx_host_object(env: &mut Environment) -> &mut EAGLContextHostObject {
    let current_ctx = env
        .framework_state
        .opengles
        .current_ctx_for_thread(env.current_thread)
        .unwrap();
    env.objc.borrow_mut::<EAGLContextHostObject>(current_ctx)
}

fn current_vertex_arrays(env: &mut Environment) -> &mut VertexArrays {
    &mut current_ctx_host_object(env).vertex_arrays
}

fn texture_units(gles: &mut dyn GLES) -> GLuint {
    let mut units = 0;
    unsafe { gles.GetIntegerv(gles11::MAX_TEXTURE_UNITS, &mut units) };
    units.try_into().unwrap()
}

unsafe fn save_vertex_array_object(gles: &mut dyn GLES, es2: bool) -> VertexArrayObject {
    if es2 {
        return save_es2_vertex_array_object(gles);
    }
    let mut client_active_texture = 0;
    gles.GetIntegerv(gles11::CLIENT_ACTIVE_TEXTURE, &mut client_active_texture);
    let mut arrays = Vec::new();
    let texture_units = texture_units(gles);
    let (others, tex_coords) = VAO_ARRAYS.split_at(3);
    let tex_coords = (0..texture_units).map(|unit| (Some(unit), &tex_coords[0]));
    for (unit, &(array, size, type_, stride, pointer, buffer)) in
        others.iter().map(|a| (None, a)).chain(tex_coords)
    {
        if let Some(unit) = unit {
            gles.ClientActiveTexture(gles11::TEXTURE0 + unit);
        }
        let get = |gles: &mut dyn GLES, pname| {
            let mut value = 0;
            gles.GetIntegerv(pname, &mut value);
            value
        };
        let mut state = VertexArrayState {
            enabled: gles.IsEnabled(array) != 0,
            size: size.map_or(3, |size| get(gles, size)),
            type_: get(gles, type_) as GLenum,
            normalized: false,
            stride: get(gles, stride),
            pointer: std::ptr::null(),
            buffer: get(gles, buffer) as GLuint,
        };
        gles.GetPointerv(pointer, &mut state.pointer);
        arrays.push(state);
    }
    gles.ClientActiveTexture(client_active_texture as GLenum);
    let mut element_buffer = 0;
    gles.GetIntegerv(gles11::ELEMENT_ARRAY_BUFFER_BINDING, &mut element_buffer);
    VertexArrayObject {
        arrays,
        element_buffer: element_buffer as GLuint,
    }
}

unsafe fn load_vertex_array_object(gles: &mut dyn GLES, vao: &VertexArrayObject, es2: bool) {
    if es2 {
        return load_es2_vertex_array_object(gles, vao);
    }
    let mut client_active_texture = 0;
    gles.GetIntegerv(gles11::CLIENT_ACTIVE_TEXTURE, &mut client_active_texture);
    let mut array_buffer = 0;
    gles.GetIntegerv(gles11::ARRAY_BUFFER_BINDING, &mut array_buffer);
    let texture_units = texture_units(gles);
    let default = VertexArrayState::default();
    for i in 0..(3 + texture_units as usize) {
        let state = vao.arrays.get(i).unwrap_or(&default);
        let array = VAO_ARRAYS[i.min(3)].0;
        gles.BindBuffer(gles11::ARRAY_BUFFER, state.buffer);
        let &VertexArrayState {
            size,
            type_,
            stride,
            pointer,
            ..
        } = state;
        match array {
            gles11::VERTEX_ARRAY => gles.VertexPointer(size, type_, stride, pointer),
            gles11::NORMAL_ARRAY => gles.NormalPointer(type_, stride, pointer),
            gles11::COLOR_ARRAY => gles.ColorPointer(size, type_, stride, pointer),
            _ => {
                gles.ClientActiveTexture(gles11::TEXTURE0 + (i - 3) as GLenum);
                gles.TexCoordPointer(size, type_, stride, pointer)
            }
        }
        if state.enabled {
            gles.EnableClientState(array);
        } else {
            gles.DisableClientState(array);
        }
    }
    gles.ClientActiveTexture(client_active_texture as GLenum);
    gles.BindBuffer(gles11::ARRAY_BUFFER, array_buffer as GLuint);
    gles.BindBuffer(gles11::ELEMENT_ARRAY_BUFFER, vao.element_buffer);
}

fn vertex_attribs(gles: &mut dyn GLES) -> GLuint {
    let mut count = 0;
    unsafe { gles.GetIntegerv(gles20::MAX_VERTEX_ATTRIBS, &mut count) };
    count.try_into().unwrap()
}

unsafe fn save_es2_vertex_array_object(gles: &mut dyn GLES) -> VertexArrayObject {
    let mut arrays = Vec::new();
    for i in 0..vertex_attribs(gles) {
        let get = |gles: &mut dyn GLES, pname| {
            let mut value = 0;
            gles.GetVertexAttribiv(i, pname, &mut value);
            value
        };
        let mut pointer = std::ptr::null_mut();
        let pname = gles20::VERTEX_ATTRIB_ARRAY_POINTER;
        gles.GetVertexAttribPointerv(i, pname, &mut pointer);
        arrays.push(VertexArrayState {
            enabled: get(gles, gles20::VERTEX_ATTRIB_ARRAY_ENABLED) != 0,
            size: get(gles, gles20::VERTEX_ATTRIB_ARRAY_SIZE),
            type_: get(gles, gles20::VERTEX_ATTRIB_ARRAY_TYPE) as GLenum,
            normalized: get(gles, gles20::VERTEX_ATTRIB_ARRAY_NORMALIZED) != 0,
            stride: get(gles, gles20::VERTEX_ATTRIB_ARRAY_STRIDE),
            pointer: pointer.cast_const(),
            buffer: get(gles, gles20::VERTEX_ATTRIB_ARRAY_BUFFER_BINDING) as GLuint,
        });
    }
    let mut element_buffer = 0;
    gles.GetIntegerv(gles20::ELEMENT_ARRAY_BUFFER_BINDING, &mut element_buffer);
    VertexArrayObject {
        arrays,
        element_buffer: element_buffer as GLuint,
    }
}

unsafe fn load_es2_vertex_array_object(gles: &mut dyn GLES, vao: &VertexArrayObject) {
    let mut array_buffer = 0;
    gles.GetIntegerv(gles20::ARRAY_BUFFER_BINDING, &mut array_buffer);
    let default = VertexArrayState::default();
    for i in 0..vertex_attribs(gles) {
        let state = vao.arrays.get(i as usize).unwrap_or(&default);
        gles.BindBuffer(gles20::ARRAY_BUFFER, state.buffer);
        let &VertexArrayState {
            size,
            type_,
            normalized,
            stride,
            pointer,
            ..
        } = state;
        gles.VertexAttribPointer(i, size, type_, normalized.into(), stride, pointer);
        if state.enabled {
            gles.EnableVertexAttribArray(i);
        } else {
            gles.DisableVertexAttribArray(i);
        }
    }
    gles.BindBuffer(gles20::ARRAY_BUFFER, array_buffer as GLuint);
    gles.BindBuffer(gles20::ELEMENT_ARRAY_BUFFER, vao.element_buffer);
}

fn glGenVertexArraysOES(env: &mut Environment, n: GLsizei, arrays: MutPtr<GLuint>) {
    let n: GuestUSize = n.try_into().unwrap();
    for i in 0..n {
        let vertex_arrays = current_vertex_arrays(env);
        vertex_arrays.next_name += 1;
        let name = vertex_arrays.next_name;
        vertex_arrays.objects.insert(name, None);
        env.mem.write(arrays + i, name);
    }
}

fn glBindVertexArrayOES(env: &mut Environment, array: GLuint) {
    let vertex_arrays = current_vertex_arrays(env);
    let old = vertex_arrays.bound;
    if old == array {
        return;
    }
    if array != 0 && !vertex_arrays.objects.contains_key(&array) {
        log!("Warning: glBindVertexArrayOES({}): not generated", array);
        return; // GL_INVALID_OPERATION on iOS
    }
    let new = vertex_arrays
        .objects
        .get(&array)
        .cloned()
        .flatten()
        .unwrap_or_default();
    let es2 = is_es2(env);
    let saved = with_ctx_and_mem(env, |gles, _mem| unsafe {
        let saved = save_vertex_array_object(gles, es2);
        load_vertex_array_object(gles, &new, es2);
        Some(saved)
    });
    let Some(saved) = saved else {
        return; // no context
    };
    let vertex_arrays = current_vertex_arrays(env);
    // A deleted object's state isn't kept.
    if old == 0 || vertex_arrays.objects.contains_key(&old) {
        vertex_arrays.objects.insert(old, Some(saved));
    }
    vertex_arrays.objects.insert(array, Some(new));
    vertex_arrays.bound = array;
}

fn glDeleteVertexArraysOES(env: &mut Environment, n: GLsizei, arrays: ConstPtr<GLuint>) {
    let n: GuestUSize = n.try_into().unwrap();
    for i in 0..n {
        let array = env.mem.read(arrays + i);
        if array == 0 {
            continue;
        }
        if current_vertex_arrays(env).bound == array {
            glBindVertexArrayOES(env, 0);
        }
        current_vertex_arrays(env).objects.remove(&array);
    }
}

fn glIsVertexArrayOES(env: &mut Environment, array: GLuint) -> GLboolean {
    let vertex_arrays = current_vertex_arrays(env);
    // Only once bound, as for other GL objects.
    matches!(vertex_arrays.objects.get(&array), Some(Some(_))).into()
}

pub const FUNCTIONS: FunctionExports = &[
    // Generic state manipulation
    export_c_func!(glGetError()),
    export_c_func!(glEnable(_)),
    export_c_func!(glIsEnabled(_)),
    export_c_func!(glDisable(_)),
    export_c_func!(glClientActiveTexture(_)),
    export_c_func!(glEnableClientState(_)),
    export_c_func!(glDisableClientState(_)),
    export_c_func!(glGetBooleanv(_, _)),
    export_c_func!(glGetFloatv(_, _)),
    export_c_func!(glGetIntegerv(_, _)),
    export_c_func!(glGetPointerv(_, _)),
    export_c_func!(glGetTexEnviv(_, _, _)),
    export_c_func!(glGetTexParameteriv(_, _, _)),
    export_c_func!(glGetTexParameterfv(_, _, _)),
    export_c_func!(glGetTexEnvfv(_, _, _)),
    export_c_func!(glHint(_, _)),
    export_c_func!(glFinish()),
    export_c_func!(glFlush()),
    export_c_func!(glGetString(_)),
    // Other state manipulation
    export_c_func!(glAlphaFunc(_, _)),
    export_c_func!(glAlphaFuncx(_, _)),
    export_c_func!(glBlendFunc(_, _)),
    export_c_func!(glBlendEquationOES(_)),
    export_c_func!(glColorMask(_, _, _, _)),
    export_c_func!(glClipPlanef(_, _)),
    export_c_func!(glClipPlanex(_, _)),
    export_c_func!(glCullFace(_)),
    export_c_func!(glDepthFunc(_)),
    export_c_func!(glDepthMask(_)),
    export_c_func!(glDepthRangef(_, _)),
    export_c_func!(glDepthRangex(_, _)),
    export_c_func!(glFrontFace(_)),
    export_c_func!(glPolygonOffset(_, _)),
    export_c_func!(glPolygonOffsetx(_, _)),
    export_c_func!(glSampleCoverage(_, _)),
    export_c_func!(glSampleCoveragex(_, _)),
    export_c_func!(glShadeModel(_)),
    export_c_func!(glScissor(_, _, _, _)),
    export_c_func!(glViewport(_, _, _, _)),
    export_c_func!(glLineWidth(_)),
    export_c_func!(glLineWidthx(_)),
    export_c_func!(glStencilFunc(_, _, _)),
    export_c_func!(glStencilOp(_, _, _)),
    export_c_func!(glStencilMask(_)),
    export_c_func!(glLogicOp(_)),
    // Points
    export_c_func!(glPointSize(_)),
    export_c_func!(glPointSizex(_)),
    export_c_func!(glPointParameterf(_, _)),
    export_c_func!(glPointParameterx(_, _)),
    export_c_func!(glPointParameterfv(_, _)),
    export_c_func!(glPointParameterxv(_, _)),
    // Lighting and materials
    export_c_func!(glFogf(_, _)),
    export_c_func!(glFogx(_, _)),
    export_c_func!(glFogfv(_, _)),
    export_c_func!(glFogxv(_, _)),
    export_c_func!(glLightf(_, _, _)),
    export_c_func!(glLightx(_, _, _)),
    export_c_func!(glLightfv(_, _, _)),
    export_c_func!(glLightxv(_, _, _)),
    export_c_func!(glLightModelf(_, _)),
    export_c_func!(glLightModelfv(_, _)),
    export_c_func!(glLightModelx(_, _)),
    export_c_func!(glLightModelxv(_, _)),
    export_c_func!(glMaterialf(_, _, _)),
    export_c_func!(glMaterialx(_, _, _)),
    export_c_func!(glMaterialfv(_, _, _)),
    export_c_func!(glMaterialxv(_, _, _)),
    // Buffers
    export_c_func!(glIsBuffer(_)),
    export_c_func!(glGenBuffers(_, _)),
    export_c_func!(glGenVertexArraysOES(_, _)),
    export_c_func!(glBindVertexArrayOES(_)),
    export_c_func!(glDeleteVertexArraysOES(_, _)),
    export_c_func!(glIsVertexArrayOES(_)),
    export_c_func!(glDeleteBuffers(_, _)),
    export_c_func!(glBindBuffer(_, _)),
    export_c_func!(glBufferData(_, _, _, _)),
    export_c_func!(glBufferSubData(_, _, _, _)),
    // Non-pointers
    export_c_func!(glColor4f(_, _, _, _)),
    export_c_func!(glColor4x(_, _, _, _)),
    export_c_func!(glColor4ub(_, _, _, _)),
    export_c_func!(glNormal3f(_, _, _)),
    export_c_func!(glNormal3x(_, _, _)),
    // Pointers
    export_c_func!(glColorPointer(_, _, _, _)),
    export_c_func!(glNormalPointer(_, _, _)),
    export_c_func!(glTexCoordPointer(_, _, _, _)),
    export_c_func!(glVertexPointer(_, _, _, _)),
    export_c_func!(glPointSizePointerOES(_, _, _)),
    export_c_func!(glCurrentPaletteMatrixOES(_)),
    export_c_func!(glLoadPaletteFromModelViewMatrixOES()),
    export_c_func!(glMatrixIndexPointerOES(_, _, _, _)),
    export_c_func!(glWeightPointerOES(_, _, _, _)),
    // Drawing
    export_c_func!(glDrawArrays(_, _, _)),
    export_c_func!(glDrawElements(_, _, _, _)),
    // OpenGL ES 2.0
    export_c_func!(glCreateShader(_)),
    export_c_func!(glShaderSource(_, _, _, _)),
    export_c_func!(glCompileShader(_)),
    export_c_func!(glDeleteShader(_)),
    export_c_func!(glCreateProgram()),
    export_c_func!(glAttachShader(_, _)),
    export_c_func!(glDetachShader(_, _)),
    export_c_func!(glLinkProgram(_)),
    export_c_func!(glUseProgram(_)),
    export_c_func!(glDeleteProgram(_)),
    export_c_func!(glGetAttribLocation(_, _)),
    export_c_func!(glGetUniformLocation(_, _)),
    export_c_func!(glUniform1i(_, _)),
    export_c_func!(glUniform4f(_, _, _, _, _)),
    export_c_func!(glUniform1f(_, _)),
    export_c_func!(glUniform1fv(_, _, _)),
    export_c_func!(glUniform1iv(_, _, _)),
    export_c_func!(glUniform2iv(_, _, _)),
    export_c_func!(glUniform3iv(_, _, _)),
    export_c_func!(glUniform4iv(_, _, _)),
    export_c_func!(glUniform2fv(_, _, _)),
    export_c_func!(glUniform3fv(_, _, _)),
    export_c_func!(glUniform4fv(_, _, _)),
    export_c_func!(glBindAttribLocation(_, _, _)),
    export_c_func!(glBlendColor(_, _, _, _)),
    export_c_func!(glBlendFuncSeparate(_, _, _, _)),
    export_c_func!(glBlendEquation(_)),
    export_c_func!(glBlendEquationSeparate(_, _)),
    export_c_func!(glStencilFuncSeparate(_, _, _, _)),
    export_c_func!(glStencilOpSeparate(_, _, _, _)),
    export_c_func!(glGetShaderiv(_, _, _)),
    export_c_func!(glGetProgramiv(_, _, _)),
    export_c_func!(glGetShaderInfoLog(_, _, _, _)),
    export_c_func!(glGetProgramInfoLog(_, _, _, _)),
    export_c_func!(glGetShaderSource(_, _, _, _)),
    export_c_func!(glGetActiveAttrib(_, _, _, _, _, _, _)),
    export_c_func!(glGetActiveUniform(_, _, _, _, _, _, _)),
    export_c_func!(glUniformMatrix3fv(_, _, _, _)),
    export_c_func!(glUniformMatrix4fv(_, _, _, _)),
    export_c_func!(glEnableVertexAttribArray(_)),
    export_c_func!(glDisableVertexAttribArray(_)),
    export_c_func!(glVertexAttrib4f(_, _, _, _, _)),
    export_c_func!(glVertexAttribPointer(_, _, _, _, _, _)),
    // Clearing
    export_c_func!(glClear(_)),
    export_c_func!(glClearColor(_, _, _, _)),
    export_c_func!(glClearColorx(_, _, _, _)),
    export_c_func!(glClearDepthf(_)),
    export_c_func!(glClearDepthx(_)),
    export_c_func!(glClearStencil(_)),
    // Matrix stack operations
    export_c_func!(glMatrixMode(_)),
    export_c_func!(glLoadIdentity()),
    export_c_func!(glLoadMatrixf(_)),
    export_c_func!(glLoadMatrixx(_)),
    export_c_func!(glMultMatrixf(_)),
    export_c_func!(glMultMatrixx(_)),
    export_c_func!(glPushMatrix()),
    export_c_func!(glPopMatrix()),
    export_c_func!(glOrthof(_, _, _, _, _, _)),
    export_c_func!(glOrthox(_, _, _, _, _, _)),
    export_c_func!(glFrustumf(_, _, _, _, _, _)),
    export_c_func!(glFrustumx(_, _, _, _, _, _)),
    export_c_func!(glRotatef(_, _, _, _)),
    export_c_func!(glRotatex(_, _, _, _)),
    export_c_func!(glScalef(_, _, _)),
    export_c_func!(glScalex(_, _, _)),
    export_c_func!(glTranslatef(_, _, _)),
    export_c_func!(glTranslatex(_, _, _)),
    // Textures
    export_c_func!(glPixelStorei(_, _)),
    export_c_func!(glReadPixels(_, _, _, _, _, _, _)),
    export_c_func!(glGenTextures(_, _)),
    export_c_func!(glDeleteTextures(_, _)),
    export_c_func!(glActiveTexture(_)),
    export_c_func!(glIsTexture(_)),
    export_c_func!(glBindTexture(_, _)),
    export_c_func!(glTexParameteri(_, _, _)),
    export_c_func!(glTexParameterf(_, _, _)),
    export_c_func!(glTexParameterx(_, _, _)),
    export_c_func!(glTexParameteriv(_, _, _)),
    export_c_func!(glTexParameterfv(_, _, _)),
    export_c_func!(glTexParameterxv(_, _, _)),
    export_c_func!(glTexImage2D(_, _, _, _, _, _, _, _, _)),
    export_c_func!(glTexSubImage2D(_, _, _, _, _, _, _, _, _)),
    export_c_func!(glCompressedTexImage2D(_, _, _, _, _, _, _, _)),
    export_c_func!(glCompressedTexSubImage2D(_, _, _, _, _, _, _, _, _)),
    export_c_func!(glCopyTexImage2D(_, _, _, _, _, _, _, _)),
    export_c_func!(glCopyTexSubImage2D(_, _, _, _, _, _, _, _)),
    export_c_func!(glTexEnvf(_, _, _)),
    export_c_func!(glTexEnvx(_, _, _)),
    export_c_func!(glTexEnvi(_, _, _)),
    export_c_func!(glTexEnvfv(_, _, _)),
    export_c_func!(glTexEnvxv(_, _, _)),
    export_c_func!(glTexEnviv(_, _, _)),
    export_c_func!(glMultiTexCoord4f(_, _, _, _, _)),
    export_c_func!(glMultiTexCoord4x(_, _, _, _, _)),
    // OES_framebuffer_object
    export_c_func!(glGenFramebuffersOES(_, _)),
    export_c_func!(glGenRenderbuffersOES(_, _)),
    export_c_func!(glIsFramebufferOES(_)),
    export_c_func!(glIsRenderbufferOES(_)),
    export_c_func!(glBindFramebufferOES(_, _)),
    export_c_func!(glBindRenderbufferOES(_, _)),
    export_c_func!(glRenderbufferStorageOES(_, _, _, _)),
    export_c_func!(glFramebufferRenderbufferOES(_, _, _, _)),
    export_c_func!(glFramebufferTexture2DOES(_, _, _, _, _)),
    export_c_func!(glGetFramebufferAttachmentParameterivOES(_, _, _, _)),
    export_c_func!(glGetRenderbufferParameterivOES(_, _, _)),
    export_c_func!(glCheckFramebufferStatusOES(_)),
    export_c_func!(glDeleteFramebuffersOES(_, _)),
    export_c_func!(glDeleteRenderbuffersOES(_, _)),
    export_c_func!(glDiscardFramebufferEXT(_, _, _)),
    export_c_func!(glGenerateMipmapOES(_)),
    export_c_func!(glRenderbufferStorageMultisampleAPPLE(_, _, _, _, _)),
    export_c_func!(glResolveMultisampleFramebufferAPPLE()),
    export_c_func!(glGetBufferParameteriv(_, _, _)),
    export_c_func!(glMapBufferOES(_, _)),
    export_c_func!(glUnmapBufferOES(_)),
    // The same, by OpenGL ES 2.0's names
    export_c_func!(glGenFramebuffers(_, _)),
    export_c_func!(glGenRenderbuffers(_, _)),
    export_c_func!(glIsFramebuffer(_)),
    export_c_func!(glIsRenderbuffer(_)),
    export_c_func!(glBindFramebuffer(_, _)),
    export_c_func!(glBindRenderbuffer(_, _)),
    export_c_func!(glRenderbufferStorage(_, _, _, _)),
    export_c_func!(glFramebufferRenderbuffer(_, _, _, _)),
    export_c_func!(glFramebufferTexture2D(_, _, _, _, _)),
    export_c_func!(glGetFramebufferAttachmentParameteriv(_, _, _, _)),
    export_c_func!(glGetRenderbufferParameteriv(_, _, _)),
    export_c_func!(glCheckFramebufferStatus(_)),
    export_c_func!(glDeleteFramebuffers(_, _)),
    export_c_func!(glDeleteRenderbuffers(_, _)),
    export_c_func!(glGenerateMipmap(_)),
];

// OpenGL ES 2.0's names for OES_framebuffer_object's functions. iPhone OS
// accepts them in OpenGL ES 1.1 contexts too, and some games use them.
fn glGenFramebuffers(env: &mut Environment, n: GLsizei, framebuffers: MutPtr<GLuint>) {
    glGenFramebuffersOES(env, n, framebuffers)
}
fn glGenRenderbuffers(env: &mut Environment, n: GLsizei, renderbuffers: MutPtr<GLuint>) {
    glGenRenderbuffersOES(env, n, renderbuffers)
}
fn glIsFramebuffer(env: &mut Environment, framebuffer: GLuint) -> GLboolean {
    glIsFramebufferOES(env, framebuffer)
}
fn glIsRenderbuffer(env: &mut Environment, renderbuffer: GLuint) -> GLboolean {
    glIsRenderbufferOES(env, renderbuffer)
}
fn glBindFramebuffer(env: &mut Environment, target: GLenum, framebuffer: GLuint) {
    glBindFramebufferOES(env, target, framebuffer)
}
fn glBindRenderbuffer(env: &mut Environment, target: GLenum, renderbuffer: GLuint) {
    glBindRenderbufferOES(env, target, renderbuffer)
}
fn glRenderbufferStorage(
    env: &mut Environment,
    target: GLenum,
    internalformat: GLenum,
    width: GLsizei,
    height: GLsizei,
) {
    glRenderbufferStorageOES(env, target, internalformat, width, height)
}
fn glFramebufferRenderbuffer(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    renderbuffertarget: GLenum,
    renderbuffer: GLuint,
) {
    glFramebufferRenderbufferOES(env, target, attachment, renderbuffertarget, renderbuffer)
}
fn glFramebufferTexture2D(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    textarget: GLenum,
    texture: GLuint,
    level: i32,
) {
    glFramebufferTexture2DOES(env, target, attachment, textarget, texture, level)
}
fn glGetFramebufferAttachmentParameteriv(
    env: &mut Environment,
    target: GLenum,
    attachment: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    glGetFramebufferAttachmentParameterivOES(env, target, attachment, pname, params)
}
fn glGetRenderbufferParameteriv(
    env: &mut Environment,
    target: GLenum,
    pname: GLenum,
    params: MutPtr<GLint>,
) {
    glGetRenderbufferParameterivOES(env, target, pname, params)
}
fn glCheckFramebufferStatus(env: &mut Environment, target: GLenum) -> GLenum {
    glCheckFramebufferStatusOES(env, target)
}
fn glDeleteFramebuffers(env: &mut Environment, n: GLsizei, framebuffers: ConstPtr<GLuint>) {
    glDeleteFramebuffersOES(env, n, framebuffers)
}
fn glDeleteRenderbuffers(env: &mut Environment, n: GLsizei, renderbuffers: ConstPtr<GLuint>) {
    glDeleteRenderbuffersOES(env, n, renderbuffers)
}
fn glGenerateMipmap(env: &mut Environment, target: GLenum) {
    glGenerateMipmapOES(env, target)
}

fn _get_currently_bound_buffer_object_name(env: &mut Environment, target: GLenum) -> GLuint {
    with_ctx_and_mem(env, |gles, _mem| unsafe {
        let pname = match target {
            ARRAY_BUFFER => gles11::ARRAY_BUFFER_BINDING,
            ELEMENT_ARRAY_BUFFER => ELEMENT_ARRAY_BUFFER_BINDING,
            _ => panic!(),
        };
        let mut currently_bound_buffer_name: GLint = 0;
        gles.GetIntegerv(pname, &mut currently_bound_buffer_name);
        currently_bound_buffer_name as GLuint
    })
}

fn _get_buffer_size(env: &mut Environment, target: GLenum) -> GLint {
    with_ctx_and_mem(env, |gles, _mem| {
        let mut buffer_size: GLint = 0;
        unsafe { gles.GetBufferParameteriv(target, gles11::BUFFER_SIZE, &mut buffer_size) }
        buffer_size
    })
}
