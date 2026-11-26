/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIColor`.

use super::ui_graphics::UIGraphicsGetCurrentContext;
use crate::frameworks::core_graphics::cg_color::{CGColorRef, CGColorRelease, CGColorRetain};
use crate::frameworks::core_graphics::cg_context::CGContextSetRGBFillColor;
use crate::frameworks::core_graphics::{cg_color, CGFloat};
use crate::frameworks::foundation::ns_string::{get_static_str, to_rust_string};
use crate::frameworks::foundation::NSInteger;
use crate::mem::MutPtr;
use crate::objc::{
    autorelease, id, msg, msg_class, msg_send, nil, objc_classes, release, retain, ClassExports,
    HostObject, NSZonePtr, ObjC, SEL,
};
use crate::Environment;
use std::collections::HashMap;

#[derive(Default)]
pub struct State {
    standard_colors: HashMap<SEL, id>,
}

fn get_standard_color(
    env: &mut Environment,
    sel: SEL,
    r: CGFloat,
    g: CGFloat,
    b: CGFloat,
    a: CGFloat,
) -> id {
    if let Some(&existing) = env.framework_state.uikit.ui_color.standard_colors.get(&sel) {
        existing
    } else {
        let new: id = msg_class![env; _touchHLE_UIColor_Static alloc];
        let new: id = msg![env; new initWithRed:r green:g blue:b alpha:a];
        env.framework_state
            .uikit
            .ui_color
            .standard_colors
            .insert(sel, new);
        new
    }
}

struct UIColorHostObject {
    cg_color: CGColorRef,
}
impl HostObject for UIColorHostObject {}

/// HSB (hue, saturation and brightness, all 0 to 1) to RGB.
fn hsb_to_rgb(h: CGFloat, s: CGFloat, v: CGFloat) -> (CGFloat, CGFloat, CGFloat) {
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    // Six sectors of 60°; a hue of 1 is red again.
    let h = (h.clamp(0.0, 1.0) * 6.0) % 6.0;
    let sector = h.floor();
    let f = h - sector;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match sector as u8 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIColor: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UIColorHostObject {
        cg_color: nil,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (id)colorWithCGColor:(CGColorRef)cg_color {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithCGColor:cg_color];
    autorelease(env, new)
}

+ (id)colorWithPatternImage:(id)image { // UIImage*
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithPatternImage:image];
    autorelease(env, new)
}

+ (id)colorWithRed:(CGFloat)r
             green:(CGFloat)g
              blue:(CGFloat)b
             alpha:(CGFloat)a {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithRed:r green:g blue:b alpha:a];
    autorelease(env, new)
}

+ (id)colorWithHue:(CGFloat)h
         saturation:(CGFloat)s
         brightness:(CGFloat)v
              alpha:(CGFloat)a {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithHue:h saturation:s brightness:v alpha:a];
    autorelease(env, new)
}

+ (id)colorWithWhite:(CGFloat)w alpha:(CGFloat)a {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithWhite:w alpha:a];
    autorelease(env, new)
}

+ (id)clearColor    { get_standard_color(env, _cmd, 0.0, 0.0, 0.0, 0.0) }
+ (id)blackColor    { get_standard_color(env, _cmd, 0.0, 0.0, 0.0, 1.0) }
+ (id)whiteColor    { get_standard_color(env, _cmd, 1.0, 1.0, 1.0, 1.0) }
+ (id)darkGrayColor {
    get_standard_color(env, _cmd, 1.0/3.0, 1.0/3.0, 1.0/3.0, 1.0)
}
+ (id)grayColor {
    get_standard_color(env, _cmd, 1.0/2.0, 1.0/2.0, 1.0/2.0, 1.0)
}
+ (id)lightGrayColor {
    get_standard_color(env, _cmd, 2.0/3.0, 2.0/3.0, 2.0/3.0, 1.0)
}
+ (id)blueColor     { get_standard_color(env, _cmd, 0.0, 0.0, 1.0, 1.0) }
+ (id)brownColor    { get_standard_color(env, _cmd, 0.6, 0.4, 0.2, 1.0) }
+ (id)cyanColor     { get_standard_color(env, _cmd, 0.0, 1.0, 1.0, 1.0) }
+ (id)greenColor    { get_standard_color(env, _cmd, 0.0, 1.0, 0.0, 1.0) }
+ (id)magentaColor  { get_standard_color(env, _cmd, 1.0, 0.0, 1.0, 1.0) }
+ (id)orangeColor   { get_standard_color(env, _cmd, 1.0, 0.5, 0.0, 1.0) }
+ (id)purpleColor   { get_standard_color(env, _cmd, 0.5, 0.0, 1.5, 1.0) }
+ (id)redColor      { get_standard_color(env, _cmd, 1.0, 0.0, 0.0, 1.0) }
+ (id)yellowColor   { get_standard_color(env, _cmd, 1.0, 1.0, 0.0, 1.0) }
// The dark grey behind "flipside" screens on iPhone OS 3.
+ (id)viewFlipsideBackgroundColor {
    get_standard_color(env, _cmd, 0.122, 0.129, 0.141, 1.0)
}

// TODO: pattern colours. iPhone OS 3 draws this with thin vertical stripes;
// here it's their base colour.
+ (id)groupTableViewBackgroundColor {
    log!("TODO: groupTableViewBackgroundColor is drawn without its stripes");
    get_standard_color(env, _cmd, 0.773, 0.8, 0.831, 1.0)
}

// TODO: more initializers, set methods, more accessors

- (id)initWithCGColor:(CGColorRef)cg_color {
    CGColorRetain(env, cg_color);
    env.objc.borrow_mut::<UIColorHostObject>(this).cg_color = cg_color;
    this
}

- (id)initWithPatternImage:(id)image { // UIImage*
    let cg_image: id = msg![env; image CGImage];
    let cg_color = cg_color::from_pattern(env, cg_image);
    env.objc.borrow_mut::<UIColorHostObject>(this).cg_color = cg_color;
    this
}

- (id)initWithWhite:(CGFloat)w alpha:(CGFloat)a {
    let w = w.clamp(0.0, 1.0);
    let a = a.clamp(0.0, 1.0);

    env.objc.borrow_mut::<UIColorHostObject>(this).cg_color = cg_color::from_rgba(env, (w, w, w, a));

    this
}

- (id)initWithRed:(CGFloat)r
            green:(CGFloat)g
             blue:(CGFloat)b
            alpha:(CGFloat)a {
    env.objc.borrow_mut::<UIColorHostObject>(this).cg_color = cg_color::from_rgba(env, (r, g, b, a));
    this
}

- (id)initWithHue:(CGFloat)h
       saturation:(CGFloat)s
       brightness:(CGFloat)v
            alpha:(CGFloat)a {
    let (r, g, b) = hsb_to_rgb(h, s, v);
    msg![env; this initWithRed:r green:g blue:b alpha:a]
}

// NSCoding implementation
- (id)initWithCoder:(id)coder {
    // A named colour, such as groupTableViewBackgroundColor, is that colour
    // if we have it. Otherwise its components (if it has any) are used.
    // Pattern colours have only the name, as UIPatternSelector.
    let mut name = None;
    for key in ["UISystemColorName", "UIPatternSelector"] {
        let key = get_static_str(env, key);
        if !msg![env; coder containsValueForKey:key] {
            continue;
        }
        let name_ns: id = msg![env; coder decodeObjectForKey:key];
        let name_str = to_rust_string(env, name_ns).to_string();
        let class: id = msg![env; this class];
        let sel = env
            .objc
            .lookup_selector(&name_str)
            .filter(|&sel| msg![env; class respondsToSelector:sel]);
        if let Some(sel) = sel {
            let color: id = msg_send(env, (class, sel));
            release(env, this);
            return retain(env, color);
        }
        name = Some(name_str);
    }

    let key_ns_string = get_static_str(env, "UIAlpha");
    let a: CGFloat = msg![env; coder decodeFloatForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIColorComponentCount");
    let count: NSInteger = msg![env; coder decodeIntegerForKey:key_ns_string];

    match count {
        4 => {
            let key_ns_string = get_static_str(env, "UIRed");

            // Both RGBA and HSBA colors have 4 components.
            // We assume presence of the red component as the indication of RGBA
            // TODO: support HSBA decoding too
            assert!(msg![env; coder containsValueForKey:key_ns_string]);

            let r: CGFloat = msg![env; coder decodeFloatForKey:key_ns_string];

            let key_ns_string = get_static_str(env, "UIGreen");
            let g: CGFloat = msg![env; coder decodeFloatForKey:key_ns_string];

            let key_ns_string = get_static_str(env, "UIBlue");
            let b: CGFloat = msg![env; coder decodeFloatForKey:key_ns_string];

            log_dbg!(
                "[(UIColor*){:?} initWithCoder:{:?}] => count {}, r {}, g {}, b {}, a {}",
                this, coder, count, r, g, b, a
            );

            msg![env; this initWithRed:r green:g blue:b alpha:a]
        }
        2 => {
            let key_ns_string = get_static_str(env, "UIWhite");
            let w: CGFloat = msg![env; coder decodeFloatForKey:key_ns_string];

            log_dbg!(
                "[(UIColor*){:?} initWithCoder:{:?}] => count {}, w {}, a {}",
                this, coder, count, w, a
            );

            msg![env; this initWithWhite:w alpha:a]
        }
        _ => match name {
            Some(name) => unimplemented!("system colour {}", name),
            None => unimplemented!("UIColor with {} components", count),
        },
    }
}

- (bool)getRed:(MutPtr<CGFloat>)r
         green:(MutPtr<CGFloat>)g
          blue:(MutPtr<CGFloat>)b
         alpha:(MutPtr<CGFloat>)a {
    let color = env.objc.borrow::<UIColorHostObject>(this).cg_color;
    let (r_, g_, b_, a_) = cg_color::to_rgba(&env.objc, color);
    env.mem.write(r, r_);
    env.mem.write(g, g_);
    env.mem.write(b, b_);
    env.mem.write(a, a_);
    true
}

- (())set {
    msg![env; this setFill]
    // TODO: set stroke color as well
}

- (())setFill {
    let context = UIGraphicsGetCurrentContext(env);
    assert_ne!(context, nil);
    let (r, g, b, a) = get_rgba(&env.objc, this);
    CGContextSetRGBFillColor(env, context, r, g, b, a);
}

- (CGColorRef)CGColor {
    env.objc.borrow::<UIColorHostObject>(this).cg_color
}

- (())dealloc {
    let color = env.objc.borrow_mut::<UIColorHostObject>(this).cg_color;
    CGColorRelease(env, color);

    env.objc.dealloc_object(this, &mut env.mem)
}

- (id)colorWithAlphaComponent:(CGFloat)a {
    let a = a.clamp(0.0, 1.0);
    let (r, g, b, _) = get_rgba(&env.objc, this);
    msg_class![env; UIColor colorWithRed:r green:g blue:b alpha:a]
}

@end

// Undocumented classes used in NIBs
@implementation UICGColor: UIColor
@end
@implementation UIDeviceRGBColor: UIColor
@end

// Special subclass for standard colors with a static lifetime.
// See `get_standard_color`.
@implementation _touchHLE_UIColor_Static: UIColor

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UIColorHostObject {
        cg_color: nil,
    });
    env.objc.alloc_static_object(this, host_object, &mut env.mem)
}

- (id) retain { this }
- (()) release {}
- (id) autorelease { this }

@end

};

/// Shortcut for use in Core Animation's compositor: get the RGBA triple for a
/// `UIColor*`.
pub fn get_rgba(objc: &ObjC, ui_color: id) -> (CGFloat, CGFloat, CGFloat, CGFloat) {
    let color = objc.borrow::<UIColorHostObject>(ui_color).cg_color;
    cg_color::to_rgba(objc, color)
}

#[cfg(test)]
mod tests {
    use super::hsb_to_rgb;

    #[test]
    fn hsb() {
        assert_eq!(hsb_to_rgb(0.0, 1.0, 1.0), (1.0, 0.0, 0.0));
        assert_eq!(hsb_to_rgb(1.0, 1.0, 1.0), (1.0, 0.0, 0.0));
        assert_eq!(hsb_to_rgb(0.5, 1.0, 1.0), (0.0, 1.0, 1.0));
        assert_eq!(hsb_to_rgb(0.25, 0.0, 0.5), (0.5, 0.5, 0.5));
        let (r, g, b) = hsb_to_rgb(1.0 / 3.0, 1.0, 1.0);
        assert!(r.abs() < 1e-6 && (g - 1.0).abs() < 1e-6 && b.abs() < 1e-6);
    }
}
