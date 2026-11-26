/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIProgressView`.

use crate::frameworks::core_graphics::cg_context::{
    CGContextAddLineToPoint, CGContextBeginPath, CGContextMoveToPoint, CGContextRef,
    CGContextSetLineCap, CGContextSetLineWidth, CGContextSetRGBStrokeColor, CGContextStrokePath,
};
use crate::frameworks::core_graphics::cg_path::kCGLineCapRound;
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::get_static_str;
use crate::frameworks::foundation::NSInteger;
use crate::frameworks::uikit::ui_graphics::UIGraphicsGetCurrentContext;
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_super, objc_classes, ClassExports, NSZonePtr,
};
use crate::Environment;

type UIProgressViewStyle = NSInteger;
const UIProgressViewStyleDefault: UIProgressViewStyle = 0;
const UIProgressViewStyleBar: UIProgressViewStyle = 1;

pub struct UIProgressViewHostObject {
    superclass: super::UIViewHostObject,
    style: UIProgressViewStyle,
    /// From 0 to 1.
    progress: f32,
}
impl_HostObject_with_superclass!(UIProgressViewHostObject);

/// The bar's height: iPhone OS draws it at this height whatever the frame.
fn style_height(style: UIProgressViewStyle) -> CGFloat {
    if style == UIProgressViewStyleBar {
        11.0
    } else {
        9.0
    }
}

/// A rounded bar from `x0` to `x1`, `width` tall, centred on `y`.
fn bar(
    env: &mut Environment,
    context: CGContextRef,
    (x0, x1, y): (CGFloat, CGFloat, CGFloat),
    width: CGFloat,
    [r, g, b]: [CGFloat; 3],
) {
    // Round caps reach past the ends by half the width.
    let r_cap = width / 2.0;
    let (x0, x1) = (x0 + r_cap, (x1 - r_cap).max(x0 + r_cap));
    CGContextSetLineWidth(env, context, width);
    CGContextSetRGBStrokeColor(env, context, r, g, b, 1.0);
    CGContextBeginPath(env, context);
    CGContextMoveToPoint(env, context, x0, y);
    CGContextAddLineToPoint(env, context, x1, y);
    CGContextStrokePath(env, context);
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIProgressView: UIView

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UIProgressViewHostObject {
        superclass: Default::default(),
        style: UIProgressViewStyleDefault,
        progress: 0.0,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithFrame:(CGRect)frame {
    let this: id = msg_super![env; this initWithFrame:frame];
    () = msg![env; this setOpaque:false];
    this
}

- (id)initWithProgressViewStyle:(UIProgressViewStyle)style {
    let frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 0.0,
            height: style_height(style),
        },
    };
    let this: id = msg![env; this initWithFrame:frame];
    env.objc.borrow_mut::<UIProgressViewHostObject>(this).style = style;
    this
}

- (id)initWithCoder:(id)coder {
    let this: id = msg_super![env; this initWithCoder:coder];
    () = msg![env; this setOpaque:false];
    let key = get_static_str(env, "UIProgressViewStyle");
    let style: NSInteger = msg![env; coder decodeIntegerForKey:key];
    let key = get_static_str(env, "UIProgress");
    let progress: f32 = msg![env; coder decodeFloatForKey:key];
    let host_obj = env.objc.borrow_mut::<UIProgressViewHostObject>(this);
    host_obj.style = style;
    host_obj.progress = progress.clamp(0.0, 1.0);
    this
}

- (UIProgressViewStyle)progressViewStyle {
    env.objc.borrow::<UIProgressViewHostObject>(this).style
}
- (())setProgressViewStyle:(UIProgressViewStyle)style {
    env.objc.borrow_mut::<UIProgressViewHostObject>(this).style = style;
    () = msg![env; this setNeedsDisplay];
}

- (f32)progress {
    env.objc.borrow::<UIProgressViewHostObject>(this).progress
}
- (())setProgress:(f32)progress {
    let progress = if progress.is_nan() {
        0.0
    } else {
        progress.clamp(0.0, 1.0)
    };
    let host_obj = env.objc.borrow_mut::<UIProgressViewHostObject>(this);
    if host_obj.progress != progress {
        host_obj.progress = progress;
        () = msg![env; this setNeedsDisplay];
    }
}

- (CGSize)sizeThatFits:(CGSize)size {
    let style = env.objc.borrow::<UIProgressViewHostObject>(this).style;
    CGSize {
        width: size.width,
        height: style_height(style),
    }
}

// Colours are approximations of iPhone OS 3's look, not measured: a white
// track and blue bar for the default style, darker greys for the bar style.
- (())drawRect:(CGRect)_rect {
    let bounds: CGRect = msg![env; this bounds];
    let &UIProgressViewHostObject {
        style, progress, ..
    } = env.objc.borrow(this);
    let (border, track, fill) = if style == UIProgressViewStyleBar {
        ([0.2, 0.2, 0.2], [0.45, 0.45, 0.45], [0.85, 0.85, 0.85])
    } else {
        ([0.55, 0.55, 0.55], [1.0, 1.0, 1.0], [0.24, 0.49, 0.86])
    };
    let height = style_height(style).min(bounds.size.height);
    let x0 = bounds.origin.x;
    let x1 = x0 + bounds.size.width;
    let y = bounds.origin.y + height / 2.0;

    let context = UIGraphicsGetCurrentContext(env);
    CGContextSetLineCap(env, context, kCGLineCapRound);
    bar(env, context, (x0, x1, y), height, border);
    bar(env, context, (x0 + 1.0, x1 - 1.0, y), height - 2.0, track);
    if progress > 0.0 {
        let x = x0 + bounds.size.width * progress;
        bar(env, context, (x0, x.max(x0 + height), y), height, fill);
    }
}

@end

};
