/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! The implementation of layer compositing.
//!
//! This is completely original; I don't think Apple document how this works and
//! I haven't attempted to reverse-engineer the details. As such, it probably
//! diverges wildly from what the real iPhone OS does.
#![allow(clippy::zero_ptr)] // alas, as you know, opengl

use super::ca_animation::{
    get_transition, kCATransitionFromBottom, kCATransitionFromRight, kCATransitionFromTop,
    kCATransitionMoveIn, kCATransitionOglFlip, kCATransitionPush, kCATransitionReveal,
};
use super::ca_eagl_layer::find_fullscreen_eagl_layer;
use super::ca_layer::{CALayerHostObject, ContentsGravity};
use crate::frameworks::core_animation::animation;
use crate::frameworks::core_graphics::cg_color::CGColorHostObject;
use crate::frameworks::core_graphics::{cg_bitmap_context, cg_image, CGFloat, CGRect, CGSize};
use crate::gles::gles11_raw as gles11; // constants only
use crate::gles::gles11_raw::types::*;
use crate::gles::present::{present_frame, FpsCounter, TextureCoordinates};
use crate::gles::util::to_pot_texture_dim;
use crate::gles::GLES; // constants only
use crate::image::Image;
use crate::matrix::Matrix;
use crate::mem::SafeWrite;
use crate::objc::{id, msg, msg_class, nil, release, retain, ObjC};
use crate::Environment;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct State {
    /// The texture, its framebuffer, and the texture's size.
    texture_framebuffer: Option<(GLuint, GLuint, (u32, u32))>,
    recomposite_next: Option<Instant>,
    fps_counter: Option<FpsCounter>,
    misc_gl_objects: Option<MiscGlObjects>,
    /// Fade transitions that have been added to layers.
    transitions: Vec<Transition>,
    /// Screen width and height, and the part of the framebuffer texture it
    /// covers, for drawing transition snapshots.
    snapshot_uv: (f32, f32, f32, f32),
    /// Framebuffer pixels per point, across and down, and the framebuffer's
    /// height, for clipping.
    clip_scale: (f32, f32, f32),
}

/// A clip rectangle in framebuffer pixels: x, y (from the bottom), width and
/// height, as for `glScissor`.
type Clip = [i32; 4];

/// Clips drawing to `clip`, or not at all.
unsafe fn set_clip(gles: &mut dyn GLES, clip: Option<Clip>) {
    if let Some([x, y, w, h]) = clip {
        gles.Enable(gles11::SCISSOR_TEST);
        gles.Scissor(x, y, w, h);
    } else {
        gles.Disable(gles11::SCISSOR_TEST);
    }
}

/// The clip for a layer that masks to its bounds: its bounds on screen (as a
/// rectangle around them, if it's rotated), within the clip it's drawn in.
fn bounds_clip(
    (sx, sy, fb_height): (f32, f32, f32),
    bounds: CGRect,
    cumulative_transform: &Matrix<4>,
    clip: Option<Clip>,
) -> Clip {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let x = bounds.origin.x + u * bounds.size.width;
        let y = bounds.origin.y + v * bounds.size.height;
        let [px, py, _, _] = cumulative_transform.transform([x, y, 0.0, 1.0]);
        (x0, y0, x1, y1) = (x0.min(px), y0.min(py), x1.max(px), y1.max(py));
    }
    // OpenGL counts rows from the bottom.
    let (left, right) = ((x0 * sx).round() as i32, (x1 * sx).round() as i32);
    let (bottom, top) = (
        (fb_height - y1 * sy).round() as i32,
        (fb_height - y0 * sy).round() as i32,
    );
    let (mut left, mut bottom, mut right, mut top) = (left, bottom, right, top);
    if let Some([cx, cy, cw, ch]) = clip {
        left = left.max(cx);
        bottom = bottom.max(cy);
        right = right.min(cx + cw);
        top = top.min(cy + ch);
    }
    [left, bottom, (right - left).max(0), (top - bottom).max(0)]
}

struct Transition {
    layer: id,
    animation: id,
    /// What was on screen just before the transition began, the size of
    /// the framebuffer texture.
    snapshot: Option<GLuint>,
    snapshot_taken: bool,
}

/// For `addAnimation:forKey:`: the next frame starts by keeping a picture of
/// the screen, which the transition fades out.
pub(super) fn add_transition(env: &mut Environment, layer: id, animation: id) {
    retain(env, layer);
    retain(env, animation);
    env.framework_state
        .core_animation
        .composition
        .transitions
        .push(Transition {
            layer,
            animation,
            snapshot: None,
            snapshot_taken: false,
        });
}

struct MiscGlObjects {
    /// Texture containing a single rounded corner.
    rounded_corner_texture: GLuint,
    /// [BASIC_SQUARE_POINTS], used as both vertex and texture co-ords for
    /// drawing simple textured quads.
    basic_square_buffer: GLuint,
    /// [FLIPPED_SQUARE_POINTS], used as texture co-ords for some textured
    /// quads.
    #[allow(dead_code)]
    flipped_square_buffer: GLuint,
    /// 9-patch rounded corner texture co-ords (always the same).
    rounded_vertex_buffer: GLuint,
    /// 9-patch rounded corner vertex co-ords (varies with ratio of corner
    /// radius to overall rectangle size).
    rounded_tex_coord_buffer: GLuint,
    /// Index buffer for 9-patch (first 6 elements can be used for square).
    index_buffer: GLuint,
}

unsafe fn load_matrix(gles: &mut dyn GLES, matrix: Matrix<4>) {
    gles.LoadMatrixf(matrix.columns().as_ptr() as *const _);
}

/// For use by `NSRunLoop`: call this 60 times per second. Composites the app's
/// visible layers (i.e. UI) and presents it to the screen. Does nothing if
/// composition isn't in use or it's too soon (the latter check is skipped if
/// `force` is set to [true]).
///
/// Returns the time a recomposite is due, if any.
pub fn recomposite_if_necessary(env: &mut Environment, force: bool) -> Option<Instant> {
    let mut animation_state = animation::State::default();
    let windows = env.framework_state.uikit.ui_view.ui_window.windows.clone();
    if !windows.iter().any(|&window| !msg![env; window isHidden]) {
        log_dbg!("No visible windows, skipping composition");
        return None;
    }

    if find_fullscreen_eagl_layer(env) != nil {
        // No composition done, EAGLContext will present directly. Animations
        // still start and finish, so their delegates hear of it.
        log_dbg!("Using CAEAGLLayer fast path, skipping composition");
        for window in windows {
            let layer: id = msg![env; window layer];
            advance_animations(env, &mut animation_state, layer);
        }
        animation_state.update_started_and_finished_animations(env);
        return None;
    }

    if env.options.print_fps {
        env.framework_state
            .core_animation
            .composition
            .fps_counter
            .get_or_insert_with(FpsCounter::start)
            .count_frame(format_args!("Core Animation compositor"));
    }

    let now = Instant::now();
    let interval = 1.0 / 60.0; // 60Hz
    let new_recomposite_next = if let Some(recomposite_next) = env
        .framework_state
        .core_animation
        .composition
        .recomposite_next
    {
        if !force && recomposite_next > now {
            log_dbg!("Not recompositing yet, wait {:?}", recomposite_next - now);
            return Some(recomposite_next);
        }

        // See NSTimer implementation for a discussion of what this does.
        let overdue_by = now.duration_since(recomposite_next);
        log_dbg!("Recompositing, overdue by {:?}", overdue_by);
        // TODO: Use `.div_duration_f64()` once that is stabilized.
        let advance_by = (overdue_by.as_secs_f64() / interval).max(1.0).ceil();
        assert!(advance_by == (advance_by as u32) as f64);
        let advance_by = advance_by as u32;
        if advance_by > 1 {
            log_dbg!("Warning: compositor is lagging. It is overdue by {}s and has missed {} interval(s)!", overdue_by.as_secs_f64(), advance_by - 1);
        }
        let advance_by = Duration::from_secs_f64(interval)
            .checked_mul(advance_by)
            .unwrap();
        Some(recomposite_next.checked_add(advance_by).unwrap())
    } else {
        Some(now.checked_add(Duration::from_secs_f64(interval)).unwrap())
    };
    env.framework_state
        .core_animation
        .composition
        .recomposite_next = new_recomposite_next;

    let window_layers: Vec<id> = windows
        .into_iter()
        .map(|window| {
            let layer: id = msg![env; window layer];
            // Ensure layers are laid out and their bitmaps up to date.
            layout_layers(env, layer);
            display_layers(env, layer);
            layer
        })
        .collect();

    let screen_bounds: CGRect = {
        let screen: id = msg_class![env; UIScreen mainScreen];
        msg![env; screen bounds]
    };
    let scale_hack: u32 = env.options.scale_hack.get();
    // The app picker is drawn at the screen's real resolution, so its text is
    // sharp. For apps this is 1.
    let ui_scale = env.window().ui_scale();
    let fb_width = (screen_bounds.size.width * ui_scale).round() as u32 * scale_hack;
    let fb_height = (screen_bounds.size.height * ui_scale).round() as u32 * scale_hack;
    let (pot_width, pot_height) = to_pot_texture_dim(fb_width, fb_height);
    let current_rotation = env.window().current_rotation();
    let present_frame_args = (
        env.window().gl_viewport(),
        env.window().rotation_matrix(),
        env.window().virtual_cursor_visible_at(),
        env.window().home_button_overlay(),
    );

    // TODO: draw status bar if it's not hidden

    // Initial state for layer tree traversal (see composite_layer_recursive)
    let cumulative_transform = Matrix::<4>::identity();
    let opacity = 1.0;

    let window = env.window.as_mut().unwrap();
    // The framebuffer backing the internal (compositor) context's own on-screen
    // view. On iOS each GL context/view has its own FBO and they are never
    // shared, so the composited frame must be drawn into this framebuffer for
    // SDL swapBuffers (which presents the current context's view renderbuffer)
    // to show it. Queried after making the internal context current (which
    // attaches its view to the window); 0 on desktop GL.
    let default_fb = window.internal_ctx_default_framebuffer();
    let mut gles = window.make_internal_gl_ctx_current();

    // Set up GL objects needed for render-to-texture. We could draw directly
    // to the screen instead, but this way we can reuse the code for scaling and
    // rotating the screen and drawing the virtual cursor.
    let cached = env
        .framework_state
        .core_animation
        .composition
        .texture_framebuffer;
    // The framebuffer still holds the last frame, unless it's new.
    let have_last_frame = cached.is_some_and(|(_, _, size)| size == (pot_width, pot_height));
    let texture = if let Some((texture, framebuffer, _)) =
        cached.filter(|&(_, _, size)| size == (pot_width, pot_height))
    {
        unsafe {
            gles.BindFramebufferOES(gles11::FRAMEBUFFER_OES, framebuffer);
        };
        texture
    } else {
        // The size changed, e.g. the window was rotated.
        if let Some((texture, framebuffer, _)) = cached {
            unsafe {
                gles.DeleteFramebuffersOES(1, &framebuffer);
                gles.DeleteTextures(1, &texture);
            }
        }
        let mut texture = 0;
        let mut framebuffer = 0;
        unsafe {
            gles.GenTextures(1, &mut texture);
            gles.BindTexture(gles11::TEXTURE_2D, texture);
            gles.TexImage2D(
                gles11::TEXTURE_2D,
                0,
                gles11::RGBA as _,
                pot_width as _,
                pot_height as _,
                0,
                gles11::RGBA,
                gles11::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            gles.TexParameteri(
                gles11::TEXTURE_2D,
                gles11::TEXTURE_MIN_FILTER,
                gles11::LINEAR as _,
            );
            gles.TexParameteri(
                gles11::TEXTURE_2D,
                gles11::TEXTURE_MAG_FILTER,
                gles11::LINEAR as _,
            );

            // iOS and PowerVR only support NPOT texture with CLAMP_TO_EDGE
            // It doesn't matter for texture data from an image, we don't
            // want to deal with striping from NPOT to POT conversion.
            gles.TexParameteri(
                gles11::TEXTURE_2D,
                gles11::TEXTURE_WRAP_S,
                gles11::CLAMP_TO_EDGE as _,
            );

            gles.TexParameteri(
                gles11::TEXTURE_2D,
                gles11::TEXTURE_WRAP_T,
                gles11::CLAMP_TO_EDGE as _,
            );

            gles.GenFramebuffersOES(1, &mut framebuffer);
            gles.BindFramebufferOES(gles11::FRAMEBUFFER_OES, framebuffer);
            gles.FramebufferTexture2DOES(
                gles11::FRAMEBUFFER_OES,
                gles11::COLOR_ATTACHMENT0_OES,
                gles11::TEXTURE_2D,
                texture,
                0,
            );
            assert_eq!(gles.GetError(), 0);
            assert_eq!(
                gles.CheckFramebufferStatusOES(gles11::FRAMEBUFFER_OES),
                gles11::FRAMEBUFFER_COMPLETE_OES
            );
        }
        env.framework_state
            .core_animation
            .composition
            .texture_framebuffer = Some((texture, framebuffer, (pot_width, pot_height)));
        texture
    };

    // Forget transitions that are over, and keep a picture of the last frame
    // for new ones: that's what they fade from.
    let transitions =
        std::mem::take(&mut env.framework_state.core_animation.composition.transitions);
    let mut transitions_over = Vec::new();
    for mut transition in transitions {
        let layer = env.objc.borrow::<CALayerHostObject>(transition.layer);
        let attached = layer
            .animations
            .values()
            .any(|&a| a == transition.animation)
            || layer.anonymous_animations.contains(&transition.animation);
        if !attached {
            if let Some(snapshot) = transition.snapshot {
                unsafe { gles.DeleteTextures(1, &snapshot) };
            }
            transitions_over.push(transition);
            continue;
        }
        if !transition.snapshot_taken {
            transition.snapshot_taken = true;
            if have_last_frame {
                let mut snapshot = 0;
                unsafe {
                    gles.GenTextures(1, &mut snapshot);
                    gles.BindTexture(gles11::TEXTURE_2D, snapshot);
                    gles.CopyTexImage2D(
                        gles11::TEXTURE_2D,
                        0,
                        gles11::RGBA,
                        0,
                        0,
                        pot_width as _,
                        pot_height as _,
                        0,
                    );
                    for (pname, param) in [
                        (gles11::TEXTURE_MIN_FILTER, gles11::LINEAR),
                        (gles11::TEXTURE_MAG_FILTER, gles11::LINEAR),
                        (gles11::TEXTURE_WRAP_S, gles11::CLAMP_TO_EDGE),
                        (gles11::TEXTURE_WRAP_T, gles11::CLAMP_TO_EDGE),
                    ] {
                        gles.TexParameteri(gles11::TEXTURE_2D, pname, param as _);
                    }
                }
                transition.snapshot = Some(snapshot);
            }
        }
        env.framework_state
            .core_animation
            .composition
            .transitions
            .push(transition);
    }
    env.framework_state.core_animation.composition.clip_scale = (
        fb_width as f32 / screen_bounds.size.width,
        fb_height as f32 / screen_bounds.size.height,
        fb_height as f32,
    );
    env.framework_state.core_animation.composition.snapshot_uv = (
        screen_bounds.size.width,
        screen_bounds.size.height,
        fb_width as f32 / pot_width as f32,
        fb_height as f32 / pot_height as f32,
    );

    // Set up various other GL objects that will be reused on every frame.
    let misc_gl_objects = env
        .framework_state
        .core_animation
        .composition
        .misc_gl_objects
        .get_or_insert_with(|| {
            let dimension = 512usize; // way larger than any reasonable corner
            let mut image = Image::from_pixel_vec(
                vec![255u8; dimension * dimension * 4],
                (dimension as _, dimension as _),
            );
            image.round_corners(dimension as _, /* four_corners: */ false);

            let mut rounded_corner_texture = 0;
            unsafe {
                gles.GenTextures(1, &mut rounded_corner_texture);
                gles.BindTexture(gles11::TEXTURE_2D, rounded_corner_texture);
                // GENERATE_MIPMAP must be set before the texture upload.
                gles.TexParameteri(
                    gles11::TEXTURE_2D,
                    gles11::GENERATE_MIPMAP,
                    gles11::TRUE as _,
                );
                upload_rgba8_pixels(gles.as_mut(), image.pixels(), (dimension as _, dimension as _));
                gles.TexParameteri(
                    gles11::TEXTURE_2D,
                    gles11::TEXTURE_MIN_FILTER,
                    gles11::LINEAR_MIPMAP_LINEAR as _,
                );
                gles.TexParameteri(
                    gles11::TEXTURE_2D,
                    gles11::TEXTURE_WRAP_S,
                    gles11::CLAMP_TO_EDGE as _,
                );
                gles.TexParameteri(
                    gles11::TEXTURE_2D,
                    gles11::TEXTURE_WRAP_T,
                    gles11::CLAMP_TO_EDGE as _,
                );
            }

            let [basic_square_buffer, flipped_square_buffer, rounded_vertex_buffer, rounded_tex_coord_buffer, index_buffer] = unsafe {
                let mut array_buffers = [0; 5];
                gles.GenBuffers(5, array_buffers.as_mut_ptr());
                array_buffers
            };
            unsafe {
                gles.BindBuffer(gles11::ARRAY_BUFFER, basic_square_buffer);
                upload_slice(gles.as_mut(), gles11::ARRAY_BUFFER, &BASIC_SQUARE_POINTS, gles11::STATIC_DRAW);
                gles.BindBuffer(gles11::ARRAY_BUFFER, flipped_square_buffer);
                upload_slice(gles.as_mut(), gles11::ARRAY_BUFFER, &FLIPPED_SQUARE_POINTS, gles11::STATIC_DRAW);
                gles.BindBuffer(gles11::ARRAY_BUFFER, rounded_vertex_buffer);
                upload_slice(gles.as_mut(), gles11::ARRAY_BUFFER, &[0f32; FLOATS_PER_9PATCH], gles11::DYNAMIC_DRAW);
                gles.BindBuffer(gles11::ARRAY_BUFFER, rounded_tex_coord_buffer);
                upload_slice(
                    gles.as_mut(),
                    gles11::ARRAY_BUFFER,
                    &make_9patch_coords([0.0, 1.0, 1.0, 0.0], [0.0, 1.0, 1.0, 0.0]),
                    gles11::STATIC_DRAW,
                );
                // Prevent accidental subsequent use.
                gles.BindBuffer(gles11::ARRAY_BUFFER, 0);

                gles.BindBuffer(gles11::ELEMENT_ARRAY_BUFFER, index_buffer);
                upload_slice(gles.as_mut(), gles11::ELEMENT_ARRAY_BUFFER, &make_9patch_indices(), gles11::STATIC_DRAW);
                // Prevent accidental subsequent use.
                gles.BindBuffer(gles11::ELEMENT_ARRAY_BUFFER, 0);
            }

            MiscGlObjects {
                rounded_corner_texture,
                basic_square_buffer,
                flipped_square_buffer,
                rounded_vertex_buffer,
                rounded_tex_coord_buffer,
                index_buffer,
            }
        });

    // Clear the framebuffer and set up state to prepare for rendering
    unsafe {
        gles.Viewport(0, 0, fb_width as _, fb_height as _);
        gles.ClearColor(0.0, 0.0, 0.0, 1.0);
        gles.Clear(gles11::COLOR_BUFFER_BIT);
        gles.Color4f(1.0, 1.0, 1.0, 1.0);

        gles.MatrixMode(gles11::PROJECTION);
        // Scale down screen-space to normalized device co-ordinates, shift the
        // origin to be at the top-left rather than the center, and flip the
        // Y axis (OpenGL's points up, Core Animation's points down).
        // Using the projection matrix for this is more convenient than adding
        // an extra multiply to composite_layer_recursive.
        load_matrix(
            gles.as_mut(),
            Matrix::from(&Matrix::scale_2d(
                2.0 / screen_bounds.size.width,
                -2.0 / screen_bounds.size.height,
            ))
            .multiply(&Matrix::translate_3d(-1.0, 1.0, 0.0)),
        );
        gles.MatrixMode(gles11::MODELVIEW);
        gles.LoadIdentity();

        // One index buffer to rule them all
        gles.BindBuffer(gles11::ELEMENT_ARRAY_BUFFER, misc_gl_objects.index_buffer);
    }
    std::mem::drop(gles);

    for transition in transitions_over {
        release(env, transition.animation);
        release(env, transition.layer);
    }

    // Assumes the windows in the list are ordered back-to-front.
    // TODO: this may not be correct once we support windowLevel.
    for root_layer in window_layers {
        // Here's where the actual drawing happens
        unsafe {
            composite_layer_recursive(
                env,
                &mut animation_state,
                root_layer,
                cumulative_transform,
                opacity,
                None,
            );
        }
    }

    // Re-borrow
    let window = env.window.as_mut().unwrap();
    let mut gles = window.make_internal_gl_ctx_current();

    // Clean up some GL state
    unsafe {
        gles.Viewport(0, 0, fb_width as _, fb_height as _);
        gles.Color4f(1.0, 1.0, 1.0, 1.0);
        gles.Disable(gles11::BLEND);
        gles.Disable(gles11::SCISSOR_TEST);
        gles.MatrixMode(gles11::PROJECTION);
        gles.LoadIdentity();
        gles.MatrixMode(gles11::MODELVIEW);
        gles.LoadIdentity();
        gles.BindBuffer(gles11::ARRAY_BUFFER, 0);
        gles.BindBuffer(gles11::ELEMENT_ARRAY_BUFFER, 0);
        assert_eq!(gles.GetError(), 0);
    }

    // Present our rendered frame (bound to TEXTURE_2D). This copies it to the
    // default framebuffer (0) so we need to unbind our internal framebuffer.
    unsafe {
        gles.BindTexture(gles11::TEXTURE_2D, texture);
        gles.BindFramebufferOES(gles11::FRAMEBUFFER_OES, default_fb);
        present_frame(
            gles.as_mut(),
            present_frame_args.0,
            present_frame_args.1,
            present_frame_args.2,
            present_frame_args.3,
            Some(&TextureCoordinates::normalized(
                fb_width,
                fb_height,
                pot_width,
                pot_height,
                current_rotation,
            )),
        );
    }
    std::mem::drop(gles);
    window.swap_window();

    animation_state.update_started_and_finished_animations(env);

    new_recomposite_next
}

/// Start and finish the animations of the layers in the tree, as
/// compositing does, without drawing anything.
fn advance_animations(env: &mut Environment, state: &mut animation::State, layer: id) {
    let host_obj = env.objc.borrow::<CALayerHostObject>(layer);
    let animated = !host_obj.animations.is_empty() || !host_obj.anonymous_animations.is_empty();
    let sublayers = host_obj.sublayers.clone();
    if animated {
        state.create_presentation_layer(env, layer);
    }
    for sublayer in sublayers {
        advance_animations(env, state, sublayer);
    }
}

/// Call `layoutIfNeeded` on the layers in the tree, parents first, as layout
/// can resize or add sublayers.
fn layout_layers(env: &mut Environment, layer: id) {
    if env.objc.borrow::<CALayerHostObject>(layer).needs_layout {
        () = msg![env; layer layoutIfNeeded];
    }
    let sublayers = env
        .objc
        .borrow::<CALayerHostObject>(layer)
        .sublayers
        .clone();
    for sublayer in sublayers {
        layout_layers(env, sublayer);
    }
}

/// Call `displayIfNeeded` on all relevant layers in the tree, so their bitmaps
/// are up to date before compositing.
fn display_layers(env: &mut Environment, root_layer: id) {
    // Tell layers to redraw themselves if needed.

    fn traverse(objc: &ObjC, layer: id, layers_needing_display: &mut Vec<id>) {
        let host_obj = objc.borrow::<CALayerHostObject>(layer);
        if host_obj.hidden {
            return;
        }
        if host_obj.needs_display {
            layers_needing_display.push(layer);
        }
        for &layer in &host_obj.sublayers {
            traverse(objc, layer, layers_needing_display);
        }
    }

    let mut layers_needing_display = Vec::new();
    traverse(&env.objc, root_layer, &mut layers_needing_display);

    for layer in layers_needing_display {
        () = msg![env; layer displayIfNeeded];
    }
}

/// Traverses the layer tree and draws each layer.
unsafe fn composite_layer_recursive(
    env: &mut Environment,
    animation_state: &mut animation::State,
    layer: id,
    cumulative_transform: Matrix<4>,
    opacity: CGFloat,
    clip: Option<Clip>,
) {
    // TODO: back-to-front drawing is not efficient, could we use front-to-back?

    // This is both acting as the presentationLayer and the private render layer
    // It might need to be reworked in the future into a guest presentationLayer
    let host_obj = animation_state.create_presentation_layer(env, layer);

    // A layer being hidden by a transition still shows the old picture.
    if host_obj.hidden && host_obj.transition.is_none() {
        return;
    }
    let motion = host_obj
        .transition
        .map(|(animation, progress)| transition_motion(env, animation, progress, host_obj.bounds));

    let window = env.window.as_mut().unwrap();
    let mut gles = window.make_internal_gl_ctx_current();

    let opacity = opacity * host_obj.opacity;
    let cumulative_transform = {
        let CALayerHostObject { bounds, .. } = host_obj;

        // Update the transform to match this layer's co-ordinate space.
        let cumulative_transform =
            <Matrix<4> as From<_>>::from(host_obj.superlayer_to_layer_transform())
                .multiply(&cumulative_transform);
        // A transition moving the new picture moves the layer and its
        // sublayers; the clip and the old picture stay where the layer is.
        let base_transform = cumulative_transform;
        let cumulative_transform = match motion {
            Some(TransitionMotion {
                new_offset: (x, y), ..
            }) if (x, y) != (0.0, 0.0) => {
                Matrix::translate_3d(x, y, 0.0).multiply(&cumulative_transform)
            }
            _ => cumulative_transform,
        };
        let cumulative_transform = match motion.and_then(|m| m.new_turn) {
            Some(turn) => turn.multiply(&cumulative_transform),
            None => cumulative_transform,
        };

        // Reposition and scale the unit quad (see ARRAY_BUFFER binding)
        // so it will have the right size in this layer's co-ordinate space.
        gles.MatrixMode(gles11::MODELVIEW);
        load_matrix(
            gles.as_mut(),
            Matrix::<4>::from(&Matrix::scale_2d(bounds.size.width, bounds.size.height))
                .multiply(&Matrix::translate_3d(bounds.origin.x, bounds.origin.y, 0.0))
                .multiply(&cumulative_transform),
        );

        (cumulative_transform, base_transform)
    };
    let (cumulative_transform, base_transform) = cumulative_transform;

    // A layer that masks to its bounds clips itself and its sublayers, and
    // so does one with a moving transition.
    let clip = if host_obj.masks_to_bounds || motion.is_some_and(|m| m.clips) {
        let clip_scale = env.framework_state.core_animation.composition.clip_scale;
        Some(bounds_clip(
            clip_scale,
            host_obj.bounds,
            &base_transform,
            clip,
        ))
    } else {
        clip
    };
    if clip.is_some_and(|[_, _, w, h]| w == 0 || h == 0) {
        return;
    }
    set_clip(gles.as_mut(), clip);

    // A flip's new side doesn't show until it turns to face the front.
    if host_obj.hidden || motion.is_some_and(|m| m.new_turn.is_none()) {
        std::mem::drop(gles);
        let animation = host_obj.transition.unwrap().0;
        draw_transition_snapshot(
            env,
            animation,
            motion.unwrap(),
            host_obj.bounds,
            base_transform,
        );
        return;
    }
    // The old picture goes under the new one when that moves in over it.
    if let Some(
        motion @ TransitionMotion {
            old_on_top: false, ..
        },
    ) = motion
    {
        std::mem::drop(gles);
        let animation = host_obj.transition.unwrap().0;
        draw_transition_snapshot(env, animation, motion, host_obj.bounds, base_transform);
        gles = env.window.as_mut().unwrap().make_internal_gl_ctx_current();
        gles.MatrixMode(gles11::MODELVIEW);
        load_matrix(
            gles.as_mut(),
            Matrix::<4>::from(&Matrix::scale_2d(
                host_obj.bounds.size.width,
                host_obj.bounds.size.height,
            ))
            .multiply(&Matrix::translate_3d(
                host_obj.bounds.origin.x,
                host_obj.bounds.origin.y,
                0.0,
            ))
            .multiply(&cumulative_transform),
        );
    }

    // Draw background color, if any
    let pattern = host_obj.background_color.map_or(nil, |c| c.pattern);
    let have_background = if pattern != nil {
        let bounds = host_obj.bounds.size;
        draw_pattern(
            gles.as_mut(),
            &mut env.objc,
            layer,
            pattern,
            bounds,
            opacity,
        );
        true
    } else if let Some(background_color) = host_obj.background_color {
        let misc = env
            .framework_state
            .core_animation
            .composition
            .misc_gl_objects
            .as_ref()
            .unwrap();

        let CGColorHostObject { r, g, b, a, .. } = background_color;
        gles.Color4f(
            r * a * opacity,
            g * a * opacity,
            b * a * opacity,
            a * opacity,
        );
        gles.Enable(gles11::BLEND);
        gles.BlendFunc(gles11::ONE, gles11::ONE_MINUS_SRC_ALPHA);

        let radius = host_obj.corner_radius;
        if radius == 0.0 {
            gles.Disable(gles11::TEXTURE_2D);
            gles.DisableClientState(gles11::TEXTURE_COORD_ARRAY);

            gles.EnableClientState(gles11::VERTEX_ARRAY);
            gles.BindBuffer(gles11::ARRAY_BUFFER, misc.basic_square_buffer);
            gles.VertexPointer(2, gles11::FLOAT, 0, 0 as *const GLvoid);

            gles.DrawElements(
                gles11::TRIANGLES,
                SQUARE_INDICES.len() as _,
                gles11::UNSIGNED_BYTE,
                0 as *const GLvoid,
            );
        } else {
            gles.Enable(gles11::TEXTURE_2D);
            gles.BindTexture(gles11::TEXTURE_2D, misc.rounded_corner_texture);
            gles.EnableClientState(gles11::TEXTURE_COORD_ARRAY);
            gles.BindBuffer(gles11::ARRAY_BUFFER, misc.rounded_tex_coord_buffer);
            gles.TexCoordPointer(2, gles11::FLOAT, 0, 0 as *const GLvoid);

            gles.EnableClientState(gles11::VERTEX_ARRAY);
            gles.BindBuffer(gles11::ARRAY_BUFFER, misc.rounded_vertex_buffer);
            upload_slice(
                gles.as_mut(),
                gles11::ARRAY_BUFFER,
                &make_9patch_coords(
                    [
                        0.0,
                        (radius / host_obj.bounds.size.width).min(0.5),
                        (1.0 - radius / host_obj.bounds.size.width).max(0.5),
                        1.0,
                    ],
                    [
                        0.0,
                        (radius / host_obj.bounds.size.height).min(0.5),
                        (1.0 - radius / host_obj.bounds.size.height).max(0.5),
                        1.0,
                    ],
                ),
                gles11::DYNAMIC_DRAW,
            );
            gles.VertexPointer(2, gles11::FLOAT, 0, 0 as *const GLvoid);

            gles.DrawElements(
                gles11::TRIANGLES,
                INDICES_PER_9PATCH as _,
                gles11::UNSIGNED_BYTE,
                0 as *const GLvoid,
            );
        };

        true
    } else {
        false
    };

    let need_texture = host_obj.presented_pixels.is_some()
        || host_obj.contents != nil
        || host_obj.cg_context.is_some();
    let need_update = need_texture
        && (!host_obj.gles_texture_is_up_to_date
            || host_obj.contents != host_obj.gles_texture_contents);

    if need_texture {
        if let Some(texture) = host_obj.gles_texture {
            gles.BindTexture(gles11::TEXTURE_2D, texture);
        } else {
            assert!(!host_obj.gles_texture_is_up_to_date);
            let mut texture = 0;
            gles.GenTextures(1, &mut texture);
            gles.BindTexture(gles11::TEXTURE_2D, texture);
            // Update original layer texture
            env.objc.borrow_mut::<CALayerHostObject>(layer).gles_texture = Some(texture);
        }
    }

    // Update original layer texture with CAEAGLLayer pixels (slow path), if any
    if need_update {
        let original_host_obj = env.objc.borrow_mut::<CALayerHostObject>(layer);
        if let Some((ref mut pixels, width, height)) = original_host_obj.presented_pixels {
            // The pixels are always RGBA, but if the layer is opaque then the
            // alpha channel is meant to be ignored. glTexImage2D() has no
            // option to ignore it, so let's manually set them to 255.
            if original_host_obj.opaque {
                let mut i = 3;
                while i < pixels.len() {
                    pixels[i] = 255;
                    i += 4;
                }
            }

            upload_rgba8_pixels(gles.as_mut(), pixels, (width, height));
        }
    }

    // Update texture with CGImageRef or CGContextRef pixels, if any
    if need_update {
        if host_obj.contents != nil {
            let image = cg_image::borrow_image(&env.objc, host_obj.contents);

            // No special handling for opacity is needed here: the alpha channel
            // on an image is meaningful and won't be ignored.
            upload_rgba8_pixels(gles.as_mut(), image.pixels(), image.dimensions());
        } else if let (None, Some(cg_context)) = (&host_obj.presented_pixels, host_obj.cg_context) {
            // A CAEAGLLayer shows its OpenGL ES frame, not what its view's
            // drawRect: drew.
            // Make sure this is in sync with the code in ca_layer.rs that
            // sets up the context!
            let (width, height, data) = cg_bitmap_context::get_data(&env.objc, cg_context);
            let size = width * height * 4;
            let pixels = env.mem.bytes_at(data.cast(), size);
            upload_rgba8_pixels(gles.as_mut(), pixels, (width, height));
        }
    }

    if need_update {
        // Update original layer fields
        let original_host_obj = env.objc.borrow_mut::<CALayerHostObject>(layer);
        original_host_obj.gles_texture_is_up_to_date = true;
        original_host_obj.gles_texture_contents = host_obj.contents;
    }

    // Draw texture, if any
    if need_texture {
        let misc = env
            .framework_state
            .core_animation
            .composition
            .misc_gl_objects
            .as_ref()
            .unwrap();

        let (u_max, v_max) = {
            let (w, h) = if let Some((_, w, h)) = &host_obj.presented_pixels {
                (*w, *h)
            } else if host_obj.contents != nil {
                let image = cg_image::borrow_image(&env.objc, host_obj.contents);
                image.dimensions()
            } else if let Some(cg_context) = host_obj.cg_context {
                let (w, h, _) = cg_bitmap_context::get_data(&env.objc, cg_context);
                (w, h)
            } else {
                (1, 1)
            };
            let (pw, ph) = to_pot_texture_dim(w, h);
            (w as f32 / pw as f32, h as f32 / ph as f32)
        };

        gles.Color4f(opacity, opacity, opacity, opacity);
        // `opaque` doesn't affect images set as contents: their alpha
        // channel is kept.
        let opaque = host_obj.opaque && host_obj.contents == nil;
        if opacity == 1.0 && opaque && !have_background {
            gles.Disable(gles11::BLEND);
        } else {
            gles.Enable(gles11::BLEND);
            gles.BlendFunc(gles11::ONE, gles11::ONE_MINUS_SRC_ALPHA);
        }

        gles.EnableClientState(gles11::VERTEX_ARRAY);
        gles.BindBuffer(gles11::ARRAY_BUFFER, misc.basic_square_buffer);
        gles.VertexPointer(2, gles11::FLOAT, 0, 0 as *const GLvoid);

        gles.EnableClientState(gles11::TEXTURE_COORD_ARRAY);
        gles.BindBuffer(gles11::ARRAY_BUFFER, 0);

        // The part of the image to show (contentsRect), from its top-left.
        let CGRect { origin, size } = host_obj.contents_rect;
        let (u0, u1) = (origin.x * u_max, (origin.x + size.width) * u_max);
        let (top, bottom) = (origin.y, origin.y + size.height);

        // Normal images will have top-to-bottom row order, but OpenGL ES
        // expects bottom-to-top, so flip the UVs in that case.
        // Drawn pictures are kept top row first too.
        let top_row_first = host_obj.contents != nil
            || (host_obj.presented_pixels.is_none() && host_obj.cg_context.is_some());
        let tex_coords: [f32; 8] = if top_row_first {
            let (v_top, v_bottom) = (top * v_max, bottom * v_max);
            [u0, v_bottom, u0, v_top, u1, v_bottom, u1, v_top]
        } else {
            let (v_top, v_bottom) = ((1.0 - top) * v_max, (1.0 - bottom) * v_max);
            [u0, v_bottom, u0, v_top, u1, v_bottom, u1, v_top]
        };

        gles.TexCoordPointer(2, gles11::FLOAT, 0, tex_coords.as_ptr() as *const GLvoid);
        gles.Enable(gles11::TEXTURE_2D);

        // An image only fills the bounds if its gravity says so.
        let gravity = host_obj.contents_gravity;
        if host_obj.contents != nil && gravity != ContentsGravity::Resize {
            let image = cg_image::borrow_image(&env.objc, host_obj.contents);
            let (w, h) = image.dimensions();
            let size = CGSize {
                width: w as CGFloat,
                height: h as CGFloat,
            };
            let rect = gravity.rect(host_obj.bounds, size);
            gles.MatrixMode(gles11::MODELVIEW);
            load_matrix(
                gles.as_mut(),
                Matrix::<4>::from(&Matrix::scale_2d(rect.size.width, rect.size.height))
                    .multiply(&Matrix::translate_3d(rect.origin.x, rect.origin.y, 0.0))
                    .multiply(&cumulative_transform),
            );
        }

        gles.DrawElements(
            gles11::TRIANGLES,
            SQUARE_INDICES.len() as _,
            gles11::UNSIGNED_BYTE,
            0 as *const GLvoid,
        );
    }

    // The border goes over the contents, inside the bounds.
    let (w, h) = (host_obj.bounds.size.width, host_obj.bounds.size.height);
    let (r, g, b, a) = host_obj.border_color;
    if host_obj.border_width > 0.0 && a > 0.0 && w > 0.0 && h > 0.0 {
        if host_obj.corner_radius > 0.0 {
            log_dbg!("TODO: rounded border on {:?}, drawn square", layer);
        }
        gles.MatrixMode(gles11::MODELVIEW);
        load_matrix(
            gles.as_mut(),
            Matrix::<4>::from(&Matrix::scale_2d(w, h))
                .multiply(&Matrix::translate_3d(
                    host_obj.bounds.origin.x,
                    host_obj.bounds.origin.y,
                    0.0,
                ))
                .multiply(&cumulative_transform),
        );
        gles.Color4f(
            r * a * opacity,
            g * a * opacity,
            b * a * opacity,
            a * opacity,
        );
        gles.Enable(gles11::BLEND);
        gles.BlendFunc(gles11::ONE, gles11::ONE_MINUS_SRC_ALPHA);
        gles.Disable(gles11::TEXTURE_2D);
        gles.DisableClientState(gles11::TEXTURE_COORD_ARRAY);
        gles.EnableClientState(gles11::VERTEX_ARRAY);
        gles.BindBuffer(gles11::ARRAY_BUFFER, 0);
        // Four strips, in unit co-ordinates.
        let bx = (host_obj.border_width / w).min(0.5);
        let by = (host_obj.border_width / h).min(0.5);
        let mut vertices: Vec<f32> = Vec::new();
        for [x0, y0, x1, y1] in [
            [0.0, 0.0, 1.0, by],
            [0.0, 1.0 - by, 1.0, 1.0],
            [0.0, by, bx, 1.0 - by],
            [1.0 - bx, by, 1.0, 1.0 - by],
        ] {
            vertices.extend_from_slice(&[x0, y0, x1, y0, x0, y1, x1, y0, x1, y1, x0, y1]);
        }
        gles.VertexPointer(2, gles11::FLOAT, 0, vertices.as_ptr() as *const GLvoid);
        gles.DrawArrays(gles11::TRIANGLES, 0, (vertices.len() / 2) as _);
    }
    std::mem::drop(gles);

    // avoid holding mutable borrow while recursing
    let mut sublayers = env
        .objc
        .borrow::<CALayerHostObject>(layer)
        .sublayers
        .clone();
    // Higher zPosition is drawn on top. The sort is stable, so layers with
    // the same zPosition keep their order.
    sublayers.sort_by(|&a, &b| {
        let a = env.objc.borrow::<CALayerHostObject>(a).z_position;
        let b = env.objc.borrow::<CALayerHostObject>(b).z_position;
        a.total_cmp(&b)
    });
    let sublayer_transform = match host_obj.sublayer_transform_about_anchor() {
        Some(t) => <Matrix<4> as From<_>>::from(t).multiply(&cumulative_transform),
        None => cumulative_transform,
    };
    for &child_layer in &sublayers {
        composite_layer_recursive(
            env,
            animation_state,
            child_layer,
            sublayer_transform,
            opacity,
            clip,
        )
    }

    // The transition covers the sublayers too.
    if let Some(
        motion @ TransitionMotion {
            old_on_top: true, ..
        },
    ) = motion
    {
        let animation = host_obj.transition.unwrap().0;
        let window = env.window.as_mut().unwrap();
        set_clip(window.make_internal_gl_ctx_current().as_mut(), clip);
        draw_transition_snapshot(env, animation, motion, host_obj.bounds, base_transform);
    }
}

/// How a transition draws the old picture and the new one, in the layer's
/// co-ordinates.
#[derive(Clone, Copy)]
struct TransitionMotion {
    new_offset: (f32, f32),
    old_offset: (f32, f32),
    old_alpha: f32,
    /// Whether the old picture is drawn over the new one.
    old_on_top: bool,
    /// Whether the pictures are clipped to the layer's bounds.
    clips: bool,
    /// How a flip turns each picture, in the layer's co-ordinates, or
    /// [None] while that picture faces away.
    new_turn: Option<Matrix<4>>,
    old_turn: Option<Matrix<4>>,
}

fn transition_motion(
    env: &mut Environment,
    animation: id,
    progress: f32,
    bounds: CGRect,
) -> TransitionMotion {
    let (transition_type, subtype, _, _) = get_transition(env, animation).unwrap();
    // The direction the new picture comes from; left is the default.
    let (dx, dy) = match subtype.as_deref() {
        Some(s) if s == kCATransitionFromRight => (1.0, 0.0),
        Some(s) if s == kCATransitionFromTop => (0.0, -1.0),
        Some(s) if s == kCATransitionFromBottom => (0.0, 1.0),
        _ => (-1.0, 0.0),
    };
    let (w, h) = (bounds.size.width, bounds.size.height);
    let coming_in = (dx * w * (1.0 - progress), dy * h * (1.0 - progress));
    let going_out = (-dx * w * progress, -dy * h * progress);
    let moving = |new_offset, old_offset, old_on_top| TransitionMotion {
        new_offset,
        old_offset,
        old_alpha: 1.0,
        old_on_top,
        clips: true,
        new_turn: Some(Matrix::identity()),
        old_turn: Some(Matrix::identity()),
    };
    match transition_type.as_str() {
        t if t == kCATransitionPush => moving(coming_in, going_out, true),
        t if t == kCATransitionMoveIn => moving(coming_in, (0.0, 0.0), false),
        t if t == kCATransitionReveal => moving((0.0, 0.0), going_out, true),
        t if t == kCATransitionOglFlip => {
            // Turns half a turn about the middle, the side the new picture
            // comes from first toward the viewer.
            let (about_y, sign) = match subtype.as_deref() {
                Some(s) if s == kCATransitionFromRight => (true, -1.0),
                Some(s) if s == kCATransitionFromTop => (false, -1.0),
                Some(s) if s == kCATransitionFromBottom => (false, 1.0),
                _ => (true, 1.0),
            };
            let angle = sign * progress * std::f32::consts::PI;
            let turn = |angle: f32| flip_turn(bounds, about_y, angle);
            TransitionMotion {
                new_offset: (0.0, 0.0),
                old_offset: (0.0, 0.0),
                old_alpha: 1.0,
                old_on_top: true,
                clips: false,
                new_turn: turn(angle - sign * std::f32::consts::PI),
                old_turn: turn(angle),
            }
        }
        // Fade: the old picture fades out over the new one.
        _ => TransitionMotion {
            new_offset: (0.0, 0.0),
            old_offset: (0.0, 0.0),
            old_alpha: 1.0 - progress,
            old_on_top: true,
            clips: false,
            new_turn: Some(Matrix::identity()),
            old_turn: Some(Matrix::identity()),
        },
    }
}

/// A turn of `angle` about the layer's middle, vertical (`about_y`) or
/// horizontal, seen in perspective; [None] if it faces away.
fn flip_turn(bounds: CGRect, about_y: bool, angle: f32) -> Option<Matrix<4>> {
    if angle.abs() >= std::f32::consts::FRAC_PI_2 {
        return None;
    }
    let cx = bounds.origin.x + bounds.size.width / 2.0;
    let cy = bounds.origin.y + bounds.size.height / 2.0;
    let rotation = Matrix::<4>::from(&if about_y {
        Matrix::y_rotation(angle)
    } else {
        Matrix::x_rotation(angle)
    });
    // Seen from twice the layer's size away. Depth then becomes 0, as
    // nothing else is drawn in 3D and the projection would clip it.
    let distance = 2.0 * bounds.size.width.max(bounds.size.height);
    let perspective = Matrix::from_columns([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, -1.0 / distance],
        [0.0, 0.0, 0.0, 1.0],
    ]);
    Some(
        Matrix::translate_3d(-cx, -cy, 0.0)
            .multiply(&rotation)
            .multiply(&perspective)
            .multiply(&Matrix::translate_3d(cx, cy, 0.0)),
    )
}

/// Draws the picture from before a transition where the layer is, moved and
/// faded as `motion` says.
unsafe fn draw_transition_snapshot(
    env: &mut Environment,
    animation: id,
    motion: TransitionMotion,
    bounds: CGRect,
    cumulative_transform: Matrix<4>,
) {
    // A flip's old side doesn't show once it turns away.
    let Some(turn) = motion.old_turn else {
        return;
    };
    let state = &env.framework_state.core_animation.composition;
    // There's none if the transition began on the first frame.
    let Some(snapshot) = state
        .transitions
        .iter()
        .find(|transition| transition.animation == animation)
        .and_then(|transition| transition.snapshot)
    else {
        return;
    };
    let (screen_width, screen_height, u_max, v_max) = state.snapshot_uv;
    let square_buffer = state.misc_gl_objects.as_ref().unwrap().basic_square_buffer;

    // Where each corner of the layer was on screen, in the snapshot. Its rows
    // are bottom-to-top.
    let mut tex_coords = [0f32; 8];
    let corners = BASIC_SQUARE_POINTS.as_chunks::<2>().0;
    for (&[u, v], coords) in corners.iter().zip(tex_coords.as_chunks_mut::<2>().0) {
        let x = bounds.origin.x + u * bounds.size.width;
        let y = bounds.origin.y + v * bounds.size.height;
        let [screen_x, screen_y, _, _] = cumulative_transform.transform([x, y, 0.0, 1.0]);
        *coords = [
            screen_x / screen_width * u_max,
            (1.0 - screen_y / screen_height) * v_max,
        ];
    }

    let window = env.window.as_mut().unwrap();
    let mut gles = window.make_internal_gl_ctx_current();
    gles.MatrixMode(gles11::MODELVIEW);
    let (ox, oy) = motion.old_offset;
    load_matrix(
        gles.as_mut(),
        Matrix::<4>::from(&Matrix::scale_2d(bounds.size.width, bounds.size.height))
            .multiply(&Matrix::translate_3d(
                bounds.origin.x + ox,
                bounds.origin.y + oy,
                0.0,
            ))
            .multiply(&turn)
            .multiply(&cumulative_transform),
    );

    let alpha = motion.old_alpha;
    gles.Color4f(alpha, alpha, alpha, alpha);
    gles.Enable(gles11::BLEND);
    gles.BlendFunc(gles11::ONE, gles11::ONE_MINUS_SRC_ALPHA);

    gles.EnableClientState(gles11::VERTEX_ARRAY);
    gles.BindBuffer(gles11::ARRAY_BUFFER, square_buffer);
    gles.VertexPointer(2, gles11::FLOAT, 0, 0 as *const GLvoid);
    gles.EnableClientState(gles11::TEXTURE_COORD_ARRAY);
    gles.BindBuffer(gles11::ARRAY_BUFFER, 0);
    gles.TexCoordPointer(2, gles11::FLOAT, 0, tex_coords.as_ptr() as *const GLvoid);

    gles.Enable(gles11::TEXTURE_2D);
    gles.BindTexture(gles11::TEXTURE_2D, snapshot);
    gles.DrawElements(
        gles11::TRIANGLES,
        SQUARE_INDICES.len() as _,
        gles11::UNSIGNED_BYTE,
        0 as *const GLvoid,
    );
}

const FLOATS_PER_POINT: usize = 2;
const BASIC_SQUARE_POINTS: [f32; 4 * FLOATS_PER_POINT] = [0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0, 0.0];
const SQUARE_INDICES: [u8; 6] = [0, 1, 2, 2, 1, 3];
const FLIPPED_SQUARE_POINTS: [f32; 4 * FLOATS_PER_POINT] = [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0];
const FLOATS_PER_9PATCH: usize = BASIC_SQUARE_POINTS.len() * 3 * 3;
const INDICES_PER_9PATCH: usize = SQUARE_INDICES.len() * 3 * 3;

fn make_9patch_coords(x_edges: [f32; 4], y_edges: [f32; 4]) -> [f32; FLOATS_PER_9PATCH] {
    let mut out_points = [0.0; FLOATS_PER_9PATCH];
    #[allow(clippy::chunks_exact_to_as_chunks)]
    for (i, out_points_chunk) in out_points
        .chunks_exact_mut(BASIC_SQUARE_POINTS.len())
        .enumerate()
    {
        let (x, y) = (i % 3, i / 3);

        for (dst_xy, src_xy) in out_points_chunk
            .chunks_exact_mut(2)
            .zip(BASIC_SQUARE_POINTS.chunks_exact(2))
        {
            let (x1, x2) = (x_edges[x], x_edges[x + 1]);
            let (y1, y2) = (y_edges[y], y_edges[y + 1]);
            dst_xy[0] = x1 + src_xy[0] * (x2 - x1);
            dst_xy[1] = y1 + src_xy[1] * (y2 - y1);
        }
    }
    out_points
}

fn make_9patch_indices() -> [u8; INDICES_PER_9PATCH] {
    let mut out_indices = [0; SQUARE_INDICES.len() * 3 * 3];
    #[allow(clippy::chunks_exact_to_as_chunks)]
    for (i, out_indices_chunk) in out_indices
        .chunks_exact_mut(SQUARE_INDICES.len())
        .enumerate()
    {
        for (out_index, in_index) in out_indices_chunk
            .iter_mut()
            .zip(SQUARE_INDICES.iter().copied())
        {
            *out_index = in_index + i as u8 * (BASIC_SQUARE_POINTS.len() / FLOATS_PER_POINT) as u8;
        }
    }
    out_indices
}

unsafe fn upload_slice<T: SafeWrite>(
    gles: &mut dyn GLES,
    target: GLenum,
    data: &[T],
    usage: GLenum,
) {
    gles.BufferData(
        target,
        std::mem::size_of_val(data) as _,
        data.as_ptr() as *const _,
        usage,
    )
}

/// Draws a pattern background: `image` tiled over the layer from its
/// top-left, at the image's size. The layer's corner radius isn't applied.
unsafe fn draw_pattern(
    gles: &mut dyn GLES,
    objc: &mut ObjC,
    layer: id,
    image: id,
    bounds: CGSize,
    opacity: f32,
) {
    let (w, h) = cg_image::borrow_image(objc, image).dimensions();
    let cached = objc.borrow::<CALayerHostObject>(layer).pattern_texture;
    gles.Enable(gles11::TEXTURE_2D);
    match cached {
        Some((cached_image, texture)) if cached_image == image => {
            gles.BindTexture(gles11::TEXTURE_2D, texture);
        }
        _ => {
            if let Some((_, old)) = cached {
                gles.DeleteTextures(1, &old);
            }
            let mut texture = 0;
            gles.GenTextures(1, &mut texture);
            gles.BindTexture(gles11::TEXTURE_2D, texture);
            let pixels = cg_image::borrow_image(objc, image).pixels();
            upload_rgba8_pixels(gles, pixels, (w, h));
            objc.borrow_mut::<CALayerHostObject>(layer).pattern_texture = Some((image, texture));
        }
    }
    if w == 0 || h == 0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let (pw, ph) = to_pot_texture_dim(w, h);
    let (u_max, v_max) = (w as f32 / pw as f32, h as f32 / ph as f32);

    // In the layer's unit square, with y going down, as the image's rows.
    let (tile_w, tile_h) = (w as f32 / bounds.width, h as f32 / bounds.height);
    let mut vertices = Vec::new();
    let mut tex_coords = Vec::new();
    let mut y0 = 0.0;
    while y0 < 1.0 {
        let y1 = (y0 + tile_h).min(1.0);
        let v = (y1 - y0) / tile_h * v_max;
        let mut x0 = 0.0;
        while x0 < 1.0 {
            let x1 = (x0 + tile_w).min(1.0);
            let u = (x1 - x0) / tile_w * u_max;
            vertices.extend([x0, y0, x1, y0, x0, y1, x0, y1, x1, y0, x1, y1]);
            tex_coords.extend([0.0, 0.0, u, 0.0, 0.0, v, 0.0, v, u, 0.0, u, v]);
            x0 = x1;
        }
        y0 = y1;
    }

    gles.Color4f(opacity, opacity, opacity, opacity);
    gles.Enable(gles11::BLEND);
    gles.BlendFunc(gles11::ONE, gles11::ONE_MINUS_SRC_ALPHA);
    gles.BindBuffer(gles11::ARRAY_BUFFER, 0);
    gles.EnableClientState(gles11::VERTEX_ARRAY);
    gles.VertexPointer(2, gles11::FLOAT, 0, vertices.as_ptr() as *const GLvoid);
    gles.EnableClientState(gles11::TEXTURE_COORD_ARRAY);
    gles.TexCoordPointer(2, gles11::FLOAT, 0, tex_coords.as_ptr() as *const GLvoid);
    gles.DrawArrays(gles11::TRIANGLES, 0, (vertices.len() / 2) as _);
}

unsafe fn upload_rgba8_pixels(gles: &mut dyn GLES, pixels: &[u8], dimensions: (u32, u32)) {
    gles.PixelStorei(gles11::UNPACK_ALIGNMENT, 1);
    let (width, height) = dimensions;
    let (pot_width, pot_height) = to_pot_texture_dim(width, height);
    if (pot_width, pot_height) == (width, height) {
        gles.TexImage2D(
            gles11::TEXTURE_2D,
            0,
            gles11::RGBA as _,
            width as _,
            height as _,
            0,
            gles11::RGBA,
            gles11::UNSIGNED_BYTE,
            pixels.as_ptr() as *const _,
        );
    } else {
        gles.TexImage2D(
            gles11::TEXTURE_2D,
            0,
            gles11::RGBA as _,
            pot_width as _,
            pot_height as _,
            0,
            gles11::RGBA,
            gles11::UNSIGNED_BYTE,
            std::ptr::null(),
        );
        gles.TexSubImage2D(
            gles11::TEXTURE_2D,
            0,
            0,
            0,
            width as _,
            height as _,
            gles11::RGBA,
            gles11::UNSIGNED_BYTE,
            pixels.as_ptr() as *const _,
        );
    }
    gles.TexParameteri(
        gles11::TEXTURE_2D,
        gles11::TEXTURE_MIN_FILTER,
        gles11::LINEAR as _,
    );
    gles.TexParameteri(
        gles11::TEXTURE_2D,
        gles11::TEXTURE_MAG_FILTER,
        gles11::LINEAR as _,
    );

    // iOS and PowerVR only support NPOT texture with CLAMP_TO_EDGE
    // It doesn't matter for texture data from an image, we don't
    // want to deal with striping from NPOT to POT conversion.
    gles.TexParameteri(
        gles11::TEXTURE_2D,
        gles11::TEXTURE_WRAP_S,
        gles11::CLAMP_TO_EDGE as _,
    );
    gles.TexParameteri(
        gles11::TEXTURE_2D,
        gles11::TEXTURE_WRAP_T,
        gles11::CLAMP_TO_EDGE as _,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frameworks::core_graphics::CGPoint;

    /// Where a point in the layer ends up after a turn, in 2D.
    fn turned(turn: Matrix<4>, x: f32, y: f32) -> (f32, f32) {
        let [x, y, _, w] = turn.transform([x, y, 0.0, 1.0]);
        (x / w, y / w)
    }

    #[test]
    fn flip_turn_in_perspective() {
        let bounds = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize {
                width: 320.0,
                height: 480.0,
            },
        };
        let flat = flip_turn(bounds, true, 0.0).unwrap();
        assert_eq!(turned(flat, 10.0, 20.0), (10.0, 20.0));

        let turn = flip_turn(bounds, true, std::f32::consts::FRAC_PI_4).unwrap();
        // The middle stays put; the left side comes nearer, so it's taller
        // than the right side, and both move in toward the middle.
        let (cx, cy) = turned(turn, 160.0, 240.0);
        assert!((cx - 160.0).abs() < 0.01 && (cy - 240.0).abs() < 0.01);
        let (left_x, left_top) = turned(turn, 0.0, 0.0);
        let (right_x, right_top) = turned(turn, 320.0, 0.0);
        assert!(left_x > 0.0 && right_x < 320.0);
        assert!(left_top < right_top);

        // Edge-on or beyond, the side faces away.
        assert!(flip_turn(bounds, true, std::f32::consts::FRAC_PI_2).is_none());
        assert!(flip_turn(bounds, false, -2.0).is_none());
    }
}
