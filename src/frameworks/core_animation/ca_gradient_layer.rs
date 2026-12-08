/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CAGradientLayer`. Only axial (linear) gradients, the only kind iPhone OS
//! has.

use super::ca_layer::CALayerHostObject;
use crate::frameworks::core_graphics::cg_color::{to_rgba, CGColorRef};
use crate::frameworks::core_graphics::cg_context::{CGContextDrawLinearGradient, CGContextRef};
use crate::frameworks::core_graphics::cg_gradient::{self, CGGradientRelease};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect};
use crate::frameworks::foundation::NSUInteger;
use crate::objc::{id, msg, msg_super, nil, objc_classes, release, ClassExports};

#[derive(Clone)]
pub(super) struct Gradient {
    /// `NSArray*` of `CGColorRef`s, a copy.
    colors: id,
    /// `NSArray*` of `NSNumber*`s, a copy, or nil to spread colors evenly.
    locations: id,
    /// In the unit co-ordinate space of the bounds.
    start_point: CGPoint,
    end_point: CGPoint,
}

// The gradient is painted past its ends too, as on iOS.
const kCGGradientDrawsBeforeAndAfter: u32 = 3;

fn gradient(env: &crate::Environment, this: id) -> &Gradient {
    env.objc
        .borrow::<CALayerHostObject>(this)
        .gradient
        .as_ref()
        .unwrap()
}

fn gradient_mut(env: &mut crate::Environment, this: id) -> &mut Gradient {
    env.objc
        .borrow_mut::<CALayerHostObject>(this)
        .gradient
        .as_mut()
        .unwrap()
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation CAGradientLayer: CALayer

- (id)init {
    let this: id = msg_super![env; this init];
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    host_object.gradient = Some(Gradient {
        colors: nil,
        locations: nil,
        start_point: CGPoint { x: 0.5, y: 0.0 },
        end_point: CGPoint { x: 0.5, y: 1.0 },
    });
    // The gradient fills the bounds, whatever their size.
    host_object.needs_display_on_bounds_change = true;
    this
}

- (())dealloc {
    // Not there if it was never initialized.
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    if let Some(Gradient { colors, locations, .. }) = host_object.gradient.take() {
        release(env, colors);
        release(env, locations);
    }
    msg_super![env; this dealloc]
}

- (id)colors {
    gradient(env, this).colors
}
- (())setColors:(id)colors { // NSArray*
    let colors: id = msg![env; colors copy];
    let old = std::mem::replace(&mut gradient_mut(env, this).colors, colors);
    release(env, old);
    () = msg![env; this setNeedsDisplay];
}

- (id)locations {
    gradient(env, this).locations
}
- (())setLocations:(id)locations { // NSArray*
    let locations: id = msg![env; locations copy];
    let old = std::mem::replace(&mut gradient_mut(env, this).locations, locations);
    release(env, old);
    () = msg![env; this setNeedsDisplay];
}

- (CGPoint)startPoint {
    gradient(env, this).start_point
}
- (())setStartPoint:(CGPoint)point {
    gradient_mut(env, this).start_point = point;
    () = msg![env; this setNeedsDisplay];
}

- (CGPoint)endPoint {
    gradient(env, this).end_point
}
- (())setEndPoint:(CGPoint)point {
    gradient_mut(env, this).end_point = point;
    () = msg![env; this setNeedsDisplay];
}

- (())drawInContext:(CGContextRef)context {
    let &Gradient { colors, locations, start_point, end_point } = gradient(env, this);
    let count: NSUInteger = msg![env; colors count];
    if count == 0 {
        return;
    }
    // Locations that don't match the colors are ignored.
    let location_count: NSUInteger = msg![env; locations count];
    let use_locations = locations != nil && location_count == count;
    let mut stops = Vec::new();
    for i in 0..count {
        let color: CGColorRef = msg![env; colors objectAtIndex:i];
        let location: CGFloat = if use_locations {
            let number: id = msg![env; locations objectAtIndex:i];
            msg![env; number floatValue]
        } else if count > 1 {
            i as CGFloat / (count - 1) as CGFloat
        } else {
            0.0
        };
        stops.push((location, to_rgba(&env.objc, color)));
    }
    let gradient = cg_gradient::create(env, stops);
    let bounds: CGRect = msg![env; this bounds];
    let to_bounds = |p: CGPoint| CGPoint {
        x: bounds.origin.x + p.x * bounds.size.width,
        y: bounds.origin.y + p.y * bounds.size.height,
    };
    CGContextDrawLinearGradient(
        env,
        context,
        gradient,
        to_bounds(start_point),
        to_bounds(end_point),
        kCGGradientDrawsBeforeAndAfter,
    );
    CGGradientRelease(env, gradient);
}

@end

};
