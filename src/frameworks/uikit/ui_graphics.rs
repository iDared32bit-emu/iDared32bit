/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIGraphics.h`

use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_graphics::cg_context::{
    kCGBlendModeCopy, CGContextFillRect, CGContextRef, CGContextRelease, CGContextRestoreGState,
    CGContextRetain, CGContextSaveGState, CGContextSetBlendMode,
};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::objc::nil;
use crate::Environment;

#[derive(Default)]
pub(super) struct State {
    pub(super) context_stack: Vec<CGContextRef>,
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
    export_c_func!(UIRectFill(_)),
    export_c_func!(UIRectFrame(_)),
    export_c_func!(UIGraphicsPushContext(_)),
    export_c_func!(UIGraphicsPopContext()),
    export_c_func!(UIGraphicsGetCurrentContext()),
];
