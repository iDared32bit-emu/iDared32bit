/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! GL_APPLE_framebuffer_multisample on drivers without it, through
//! OpenGL ES 3.0's multisampled renderbuffers and framebuffer blits.

use super::gles11;
use super::gles11::types::*;
use super::gles20;
use super::gles30;
use std::ffi::CStr;

/// Whether the current context's driver has the extension itself.
pub unsafe fn driver_has_extension() -> bool {
    let extensions = gles20::GetString(gles20::EXTENSIONS);
    !extensions.is_null()
        && CStr::from_ptr(extensions as _)
            .to_bytes()
            .split(|&c| c == b' ')
            .any(|e| e == b"GL_APPLE_framebuffer_multisample")
}

fn check_fallback() {
    assert!(
        gles30::BlitFramebuffer::is_loaded(),
        "No multisampled framebuffers in this OpenGL ES driver",
    );
}

pub unsafe fn renderbuffer_storage(
    target: GLenum,
    samples: GLsizei,
    internalformat: GLenum,
    width: GLsizei,
    height: GLsizei,
) {
    if gles11::RenderbufferStorageMultisampleAPPLE::is_loaded() {
        return gles11::RenderbufferStorageMultisampleAPPLE(
            target,
            samples,
            internalformat,
            width,
            height,
        );
    }
    check_fallback();
    gles30::RenderbufferStorageMultisample(target, samples, internalformat, width, height)
}

/// The whole draw framebuffer, from the read one (the same targets as
/// ES 3.0's), with the scissor test applied.
pub unsafe fn resolve() {
    if gles11::ResolveMultisampleFramebufferAPPLE::is_loaded() {
        return gles11::ResolveMultisampleFramebufferAPPLE();
    }
    check_fallback();
    let size = |pname| {
        let (mut kind, mut name, mut value) = (0, 0, 0);
        let (target, attachment) = (gles30::DRAW_FRAMEBUFFER, gles30::COLOR_ATTACHMENT0);
        let kind_pname = gles30::FRAMEBUFFER_ATTACHMENT_OBJECT_TYPE;
        let name_pname = gles30::FRAMEBUFFER_ATTACHMENT_OBJECT_NAME;
        gles30::GetFramebufferAttachmentParameteriv(target, attachment, kind_pname, &mut kind);
        gles30::GetFramebufferAttachmentParameteriv(target, attachment, name_pname, &mut name);
        if kind as GLenum != gles30::RENDERBUFFER {
            return 0;
        }
        let mut old = 0;
        gles30::GetIntegerv(gles30::RENDERBUFFER_BINDING, &mut old);
        gles30::BindRenderbuffer(gles30::RENDERBUFFER, name as GLuint);
        gles30::GetRenderbufferParameteriv(gles30::RENDERBUFFER, pname, &mut value);
        gles30::BindRenderbuffer(gles30::RENDERBUFFER, old as GLuint);
        value
    };
    let width = size(gles30::RENDERBUFFER_WIDTH);
    let height = size(gles30::RENDERBUFFER_HEIGHT);
    gles30::BlitFramebuffer(
        0,
        0,
        width,
        height,
        0,
        0,
        width,
        height,
        gles30::COLOR_BUFFER_BIT,
        gles30::NEAREST,
    )
}
