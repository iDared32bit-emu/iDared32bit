/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIGraphics.h`

use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_graphics::cg_bitmap_context::{
    CGBitmapContextCreate, CGBitmapContextCreateImage,
};
use crate::frameworks::core_graphics::cg_color_space::{
    CGColorSpaceCreateDeviceRGB, CGColorSpaceRelease,
};
use crate::frameworks::core_graphics::cg_context::{
    kCGBlendModeCopy, CGContextFillRect, CGContextRef, CGContextRelease, CGContextRestoreGState,
    CGContextRetain, CGContextSaveGState, CGContextSetBlendMode,
};
use crate::frameworks::core_graphics::cg_image::{
    self, kCGImageAlphaPremultipliedLast, kCGImageByteOrder32Big, CGImageRelease,
};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::image::Image;
use crate::mem::Ptr;
use crate::objc::{id, msg_class, nil};
use crate::Environment;

#[derive(Default)]
pub(super) struct State {
    pub(super) context_stack: Vec<CGContextRef>,
    /// The contexts made by `UIGraphicsBeginImageContext`, which `End` pops.
    image_contexts: Vec<CGContextRef>,
}

pub fn UIGraphicsPushContext(env: &mut Environment, context: CGContextRef) {
    CGContextRetain(env, context);
    env.framework_state
        .uikit
        .ui_graphics
        .context_stack
        .push(context);
}
pub fn UIGraphicsPopContext(env: &mut Environment) {
    let context = env.framework_state.uikit.ui_graphics.context_stack.pop();
    CGContextRelease(env, context.unwrap());
}
pub fn UIGraphicsGetCurrentContext(env: &mut Environment) -> CGContextRef {
    env.framework_state
        .uikit
        .ui_graphics
        .context_stack
        .last()
        .copied()
        .unwrap_or(nil)
}

/// A bitmap context of `size` points, made the current one.
fn UIGraphicsBeginImageContext(env: &mut Environment, size: CGSize) {
    let width = size.width.ceil().max(0.0) as u32;
    let height = size.height.ceil().max(0.0) as u32;
    let color_space = CGColorSpaceCreateDeviceRGB(env);
    let context = CGBitmapContextCreate(
        env,
        Ptr::null(),
        width,
        height,
        8,
        width * 4,
        color_space,
        kCGImageByteOrder32Big | kCGImageAlphaPremultipliedLast,
    );
    CGColorSpaceRelease(env, color_space);
    UIGraphicsPushContext(env, context);
    CGContextRelease(env, context);
    let state = &mut env.framework_state.uikit.ui_graphics;
    state.image_contexts.push(context);
}

/// What's been drawn in the current image context, as an autoreleased
/// `UIImage`, or nil if the current context isn't one.
fn UIGraphicsGetImageFromCurrentImageContext(env: &mut Environment) -> id {
    let context = UIGraphicsGetCurrentContext(env);
    let state = &env.framework_state.uikit.ui_graphics;
    if context == nil || state.image_contexts.last() != Some(&context) {
        return nil;
    }
    // Bitmap contexts keep their rows bottom-up here (layers are shown
    // flipped), so turn it the right way up, as UIKit would draw it.
    let cg_image = CGBitmapContextCreateImage(env, context);
    let image = cg_image::borrow_image(&env.objc, cg_image);
    let (width, height) = image.dimensions();
    let row = width as usize * 4;
    let pixels: Vec<u8> = image
        .pixels()
        .chunks(row.max(1))
        .rev()
        .flatten()
        .copied()
        .collect();
    CGImageRelease(env, cg_image);
    let cg_image = cg_image::from_image(env, Image::from_pixel_vec(pixels, (width, height)));
    let ui_image: id = msg_class![env; UIImage imageWithCGImage:cg_image];
    CGImageRelease(env, cg_image);
    ui_image
}

fn UIGraphicsEndImageContext(env: &mut Environment) {
    let state = &mut env.framework_state.uikit.ui_graphics;
    let current = state.context_stack.last().copied();
    if current.is_none() || state.image_contexts.last().copied() != current {
        log!("Warning: UIGraphicsEndImageContext() without a current image context");
        return;
    }
    state.image_contexts.pop();
    UIGraphicsPopContext(env);
}

/// Fills `rect` with the current colour, replacing what's there.
fn UIRectFill(env: &mut Environment, rect: CGRect) {
    let context = UIGraphicsGetCurrentContext(env);
    if context == nil {
        return;
    }
    CGContextSaveGState(env, context);
    CGContextSetBlendMode(env, context, kCGBlendModeCopy);
    CGContextFillRect(env, context, rect);
    CGContextRestoreGState(env, context);
}

/// Draws a one-point frame just inside `rect`, as [UIRectFill] does.
fn UIRectFrame(env: &mut Environment, rect: CGRect) {
    let CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    } = rect;
    let edge = |x: CGFloat, y: CGFloat, width: CGFloat, height: CGFloat| CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    };
    for edge in [
        edge(x, y, width, 1.0),
        edge(x, y + height - 1.0, width, 1.0),
        edge(x, y + 1.0, 1.0, height - 2.0),
        edge(x + width - 1.0, y + 1.0, 1.0, height - 2.0),
    ] {
        UIRectFill(env, edge);
    }
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(UIGraphicsBeginImageContext(_)),
    export_c_func!(UIGraphicsGetImageFromCurrentImageContext()),
    export_c_func!(UIGraphicsEndImageContext()),
    export_c_func!(UIRectFill(_)),
    export_c_func!(UIRectFrame(_)),
    export_c_func!(UIGraphicsPushContext(_)),
    export_c_func!(UIGraphicsPopContext()),
    export_c_func!(UIGraphicsGetCurrentContext()),
];
