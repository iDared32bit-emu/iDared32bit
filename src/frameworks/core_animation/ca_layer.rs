/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CALayer`.

use crate::dyld::{ConstantExports, HostConstant};
use crate::frameworks::core_animation::ca_animation::get_transition;
use crate::frameworks::core_animation::ca_transaction;
use crate::frameworks::core_animation::ca_transform_3d::CATransform3D;
use crate::frameworks::core_foundation::time::CFTimeInterval;
use crate::frameworks::core_graphics::cg_affine_transform::{
    CGAffineTransform, CGAffineTransformIdentity,
};
use crate::frameworks::core_graphics::cg_bitmap_context::{
    CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetHeight,
    CGBitmapContextGetWidth,
};
use crate::frameworks::core_graphics::cg_color::{self, CGColorHostObject, CGColorRef};
use crate::frameworks::core_graphics::cg_color_space::CGColorSpaceCreateDeviceRGB;
use crate::frameworks::core_graphics::cg_context::{
    set_ctm, CGContextClearRect, CGContextClipToRect, CGContextConcatCTM, CGContextDrawImage,
    CGContextFillRect, CGContextGetCTM, CGContextRef, CGContextRelease, CGContextRestoreGState,
    CGContextSaveGState, CGContextScaleCTM, CGContextSetRGBFillColor, CGContextTranslateCTM,
};
use crate::frameworks::core_graphics::cg_image::{
    self, kCGImageAlphaPremultipliedLast, kCGImageByteOrder32Big, CGImageRelease,
};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::{self, get_static_str, to_rust_string};
use crate::frameworks::uikit::ui_view::touchHLE_kCATransactionAnimationBeginsFromCurrentState;
use crate::image::Image;
use crate::mem::{GuestUSize, Ptr};
use crate::objc::{
    autorelease, id, msg, msg_class, msg_super, nil, objc_classes, release, retain,
    todo_objc_setter, Class, ClassExports, HostObject, ObjC, IMP, SEL,
};
use crate::Environment;
use std::collections::{HashMap, HashSet};

#[derive(Clone)]
pub(super) struct CALayerHostObject {
    /// Possibly nil, usually a UIView. This is a weak reference.
    delegate: id,
    /// Sublayers in back-to-front order. These are strong references.
    pub(super) sublayers: Vec<id>,
    /// The superlayer. This is a weak reference.
    superlayer: id,
    pub(super) bounds: CGRect,
    pub(super) position: CGPoint,
    pub(super) anchor_point: CGPoint,
    pub(super) affine_transform: CGAffineTransform,
    /// Applied to the sublayers, about the anchor point.
    pub(super) sublayer_transform: CATransform3D,
    pub(super) hidden: bool,
    pub(super) opaque: bool,
    pub(super) opacity: f32,
    pub(super) z_position: CGFloat,
    pub(super) background_color: Option<CGColorHostObject>,
    pub(super) corner_radius: CGFloat,
    /// Drawn over the contents, inside the bounds. Pattern colours are
    /// drawn as their plain colour (clear).
    pub(super) border_width: CGFloat,
    pub(super) border_color: (CGFloat, CGFloat, CGFloat, CGFloat),
    /// Sizes OpenGL ES drawables; drawn layers are still drawn at 1x.
    pub(super) contents_scale: CGFloat,
    pub(super) needs_display: bool,
    /// What `setNeedsDisplayInRect:` marked, `None` for the whole layer.
    needs_display_rect: Option<CGRect>,
    /// The part being redrawn while `display` draws.
    drawing_rect: Option<CGRect>,
    pub(super) needs_layout: bool,
    pub(super) needs_display_on_bounds_change: bool,
    /// `CGImageRef*`
    pub(super) contents: id,
    /// The part of `contents` to show, in unit co-ordinates.
    pub(super) contents_rect: CGRect,
    /// `NSDictionary*`, keys to actions; `NSNull` turns one off.
    actions: id,
    /// Values of subclasses' `@dynamic` properties (strong references).
    dynamic_values: HashMap<String, id>,
    /// For CAEAGLLayer only
    pub(super) drawable_properties: id,
    /// For CAGradientLayer only
    pub(super) gradient: Option<super::ca_gradient_layer::Gradient>,
    /// For CAEAGLLayer only (internal state for compositor)
    pub(super) presented_pixels: Option<(Vec<u8>, u32, u32)>,
    /// Internal, only exposed when calling `drawLayer:inContext:`
    pub(super) cg_context: Option<CGContextRef>,
    /// Internal state for compositor
    pub(super) gles_texture: Option<crate::gles::gles11_raw::types::GLuint>,
    /// Internal state for compositor
    pub(super) gles_texture_is_up_to_date: bool,
    /// Internal state for compositor: the `contents` the texture was made
    /// from, which an animation can change without `setContents:`.
    pub(super) gles_texture_contents: id,
    /// Internal state for compositor: a pattern background's
    /// `CGImageRef` and its texture.
    pub(super) pattern_texture: Option<(id, crate::gles::gles11_raw::types::GLuint)>,
    pub(super) animations: HashMap<String, id>, // CAAnimation*
    pub(super) anonymous_animations: HashSet<id>, // CAAnimation*
    /// Presentation layer only: a transition and how far it's gone (0 to 1),
    /// for the compositor.
    pub(super) transition: Option<(id, f32)>,
    /// Where `contents` goes in the bounds.
    pub(super) contents_gravity: ContentsGravity,
    /// Whether the contents and sublayers are clipped to the bounds.
    pub(super) masks_to_bounds: bool,
}

/// Where a layer's `contents` go in its bounds. This is set from a view's
/// `contentMode`, so `Top` and so on mean the top as seen on screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ContentsGravity {
    Resize,
    ResizeAspect,
    ResizeAspectFill,
    Center,
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ContentsGravity {
    /// Where contents of `size` go in `bounds`. They aren't clipped.
    pub(super) fn rect(self, bounds: CGRect, size: CGSize) -> CGRect {
        use ContentsGravity::*;
        let size = match self {
            Resize => return bounds,
            ResizeAspect | ResizeAspectFill => {
                let (sx, sy) = (
                    bounds.size.width / size.width,
                    bounds.size.height / size.height,
                );
                let scale = if self == ResizeAspect {
                    sx.min(sy)
                } else {
                    sx.max(sy)
                };
                CGSize {
                    width: size.width * scale,
                    height: size.height * scale,
                }
            }
            _ => size,
        };
        // How far across and down: 0 is left or top, 1 is right or bottom.
        let (fx, fy) = match self {
            Top => (0.5, 0.0),
            Bottom => (0.5, 1.0),
            Left => (0.0, 0.5),
            Right => (1.0, 0.5),
            TopLeft => (0.0, 0.0),
            TopRight => (1.0, 0.0),
            BottomLeft => (0.0, 1.0),
            BottomRight => (1.0, 1.0),
            _ => (0.5, 0.5),
        };
        CGRect {
            origin: CGPoint {
                x: bounds.origin.x + ((bounds.size.width - size.width) * fx).round(),
                y: bounds.origin.y + ((bounds.size.height - size.height) * fy).round(),
            },
            size,
        }
    }
}

/// For `UIView`'s `contentMode`.
pub fn set_contents_gravity(env: &mut Environment, layer: id, gravity: ContentsGravity) {
    env.objc
        .borrow_mut::<CALayerHostObject>(layer)
        .contents_gravity = gravity;
}
impl HostObject for CALayerHostObject {}

impl CALayerHostObject {
    /// Internal helper method: generate a transformation matrix to transform
    /// from the superlayer's co-ordinate space (the space that the layer's
    /// position is specified in) to the layer's internal co-ordinate space
    /// (the space that the layer's bounds and its sublayers' positions are
    /// specified in).
    pub(super) fn superlayer_to_layer_transform(&self) -> CGAffineTransform {
        CGAffineTransform::make_translation(-self.bounds.origin.x, -self.bounds.origin.y)
            .concat(CGAffineTransform::make_translation(
                -self.bounds.size.width * self.anchor_point.x,
                -self.bounds.size.height * self.anchor_point.y,
            ))
            .concat(self.affine_transform)
            .concat(CGAffineTransform::make_translation(
                self.position.x,
                self.position.y,
            ))
    }

    /// `sublayerTransform` about the anchor point, within the layer's own
    /// co-ordinate space, or `None` for the identity.
    pub(super) fn sublayer_transform_about_anchor(&self) -> Option<CATransform3D> {
        if self.sublayer_transform == CGAffineTransformIdentity.into() {
            return None;
        }
        let x = self.bounds.origin.x + self.bounds.size.width * self.anchor_point.x;
        let y = self.bounds.origin.y + self.bounds.size.height * self.anchor_point.y;
        let t = CATransform3D::make_translation(-x, -y, 0.0);
        let t = CATransform3D::concat(t, self.sublayer_transform);
        Some(CATransform3D::concat(
            t,
            CATransform3D::make_translation(x, y, 0.0),
        ))
    }
}

pub const kCAFilterLinear: &str = "kCAFilterLinear";
pub const kCAFilterNearest: &str = "kCAFilterNearest";
pub const kCAFilterTrilinear: &str = "kCAFilterTrilinear";

pub const CONSTANTS: ConstantExports = &[
    ("_kCAFilterLinear", HostConstant::NSString(kCAFilterLinear)),
    (
        "_kCAFilterNearest",
        HostConstant::NSString(kCAFilterNearest),
    ),
    (
        "_kCAFilterTrilinear",
        HostConstant::NSString(kCAFilterTrilinear),
    ),
    ("_kCAGravityCenter", HostConstant::NSString("center")),
    ("_kCAGravityTop", HostConstant::NSString("top")),
    ("_kCAGravityBottom", HostConstant::NSString("bottom")),
    ("_kCAGravityLeft", HostConstant::NSString("left")),
    ("_kCAGravityRight", HostConstant::NSString("right")),
    ("_kCAGravityTopLeft", HostConstant::NSString("topLeft")),
    ("_kCAGravityTopRight", HostConstant::NSString("topRight")),
    (
        "_kCAGravityBottomLeft",
        HostConstant::NSString("bottomLeft"),
    ),
    (
        "_kCAGravityBottomRight",
        HostConstant::NSString("bottomRight"),
    ),
    ("_kCAGravityResize", HostConstant::NSString("resize")),
    (
        "_kCAGravityResizeAspect",
        HostConstant::NSString("resizeAspect"),
    ),
    (
        "_kCAGravityResizeAspectFill",
        HostConstant::NSString("resizeAspectFill"),
    ),
];

/// `kCAGravity…` names. iOS's layers aren't flipped, but the names assume
/// y goes up, so "top" puts contents at the bottom of the screen, as on iOS.
const GRAVITY_NAMES: [(&str, ContentsGravity); 12] = [
    ("center", ContentsGravity::Center),
    ("top", ContentsGravity::Bottom),
    ("bottom", ContentsGravity::Top),
    ("left", ContentsGravity::Left),
    ("right", ContentsGravity::Right),
    ("topLeft", ContentsGravity::BottomLeft),
    ("topRight", ContentsGravity::BottomRight),
    ("bottomLeft", ContentsGravity::TopLeft),
    ("bottomRight", ContentsGravity::TopRight),
    ("resize", ContentsGravity::Resize),
    ("resizeAspect", ContentsGravity::ResizeAspect),
    ("resizeAspectFill", ContentsGravity::ResizeAspectFill),
];

/// `renderInContext:` for one layer and its sublayers, in the context's
/// user space as UIKit sets it up (y down), with the root's own bounds.
fn render_layer(env: &mut Environment, layer: id, context: CGContextRef, is_root: bool) {
    () = msg![env; layer displayIfNeeded];
    let host_obj = env.objc.borrow::<CALayerHostObject>(layer);
    if host_obj.hidden || host_obj.opacity <= 0.0 {
        return;
    }
    if host_obj.opacity < 1.0 || host_obj.corner_radius > 0.0 {
        log_once!("TODO: renderInContext: ignores opacity and corner radius");
    }
    let &CALayerHostObject {
        bounds,
        position,
        anchor_point,
        affine_transform,
        masks_to_bounds,
        contents,
        contents_gravity,
        cg_context,
        ..
    } = host_obj;
    let background = host_obj
        .background_color
        .as_ref()
        .map(|c| (c.r, c.g, c.b, c.a));
    let presented = host_obj
        .presented_pixels
        .as_ref()
        .map(|(pixels, w, h)| Image::from_pixel_vec(pixels.clone(), (*w, *h)));

    CGContextSaveGState(env, context);
    if !is_root {
        CGContextTranslateCTM(env, context, position.x, position.y);
        CGContextConcatCTM(env, context, affine_transform);
        CGContextTranslateCTM(
            env,
            context,
            -(bounds.origin.x + anchor_point.x * bounds.size.width),
            -(bounds.origin.y + anchor_point.y * bounds.size.height),
        );
    }
    if masks_to_bounds {
        CGContextClipToRect(env, context, bounds);
    }
    if let Some((r, g, b, a)) = background {
        CGContextSetRGBFillColor(env, context, r, g, b, a);
        CGContextFillRect(env, context, bounds);
    }
    // Drawn pictures are kept top row first, like images.
    let drawn = (contents == nil && presented.is_none())
        .then_some(cg_context)
        .flatten()
        .map(|cg_context| CGBitmapContextCreateImage(env, cg_context));
    if contents != nil || drawn.is_some() {
        // Upright images, turned over to draw the right way up.
        let image_ref = drawn.unwrap_or(contents);
        let image = cg_image::borrow_image(&env.objc, image_ref);
        let (w, h) = image.dimensions();
        let size = CGSize {
            width: w as CGFloat,
            height: h as CGFloat,
        };
        let rect = contents_gravity.rect(bounds, size);
        CGContextSaveGState(env, context);
        CGContextTranslateCTM(env, context, 0.0, rect.origin.y + rect.size.height);
        CGContextScaleCTM(env, context, 1.0, -1.0);
        let rect = CGRect {
            origin: CGPoint {
                x: rect.origin.x,
                y: 0.0,
            },
            size: rect.size,
        };
        CGContextDrawImage(env, context, rect, image_ref);
        CGContextRestoreGState(env, context);
        if let Some(drawn) = drawn {
            CGImageRelease(env, drawn);
        }
    } else if let Some(image) = presented {
        // GL pictures are kept bottom-up, so need no turning.
        let image = cg_image::from_image(env, image);
        CGContextDrawImage(env, context, bounds, image);
        CGImageRelease(env, image);
    }
    let mut sublayers = env
        .objc
        .borrow::<CALayerHostObject>(layer)
        .sublayers
        .clone();
    // Higher zPosition is drawn on top, as when compositing.
    sublayers.sort_by(|&a, &b| {
        let a = env.objc.borrow::<CALayerHostObject>(a).z_position;
        let b = env.objc.borrow::<CALayerHostObject>(b).z_position;
        a.total_cmp(&b)
    });
    let sublayer_transform = env
        .objc
        .borrow::<CALayerHostObject>(layer)
        .sublayer_transform_about_anchor();
    if let Some(transform) = sublayer_transform {
        if !transform.is_affine() {
            log_once!("TODO: renderInContext: draws sublayers without 3D");
        }
        CGContextConcatCTM(env, context, transform.affine_part());
    }
    for sublayer in sublayers {
        render_layer(env, sublayer, context, /* is_root: */ false);
    }
    CGContextRestoreGState(env, context);
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation CALayer: NSObject

+ (id)alloc {
    let host_object = Box::new(CALayerHostObject {
        delegate: nil,
        sublayers: Vec::new(),
        superlayer: nil,
        bounds: CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width: 0.0, height: 0.0 }
        },
        position: CGPoint { x: 0.0, y: 0.0 },
        anchor_point: CGPoint { x: 0.5, y: 0.5 },
        affine_transform: CGAffineTransformIdentity,
        sublayer_transform: CGAffineTransformIdentity.into(),
        hidden: false,
        opaque: false,
        opacity: 1.0,
        z_position: 0.0,
        background_color: None, // transparency
        corner_radius: 0.0,
        border_width: 0.0,
        border_color: (0.0, 0.0, 0.0, 1.0), // opaque black, as on iOS
        contents_scale: 1.0,
        needs_display: false,
        needs_display_rect: None,
        drawing_rect: None,
        needs_layout: false,
        needs_display_on_bounds_change: false,
        contents: nil,
        contents_rect: CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: CGSize { width: 1.0, height: 1.0 }
        },
        actions: nil,
        dynamic_values: HashMap::new(),
        drawable_properties: nil,
        gradient: None,
        presented_pixels: None,
        cg_context: None,
        gles_texture: None,
        gles_texture_is_up_to_date: false,
        gles_texture_contents: nil,
        pattern_texture: None,
        animations: HashMap::new(),
        anonymous_animations: HashSet::new(),
        transition: None,
        contents_gravity: ContentsGravity::Resize,
        masks_to_bounds: false,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (id)layer {
    let new_layer: id = msg![env; this alloc];
    msg![env; new_layer init]
}

// A new copy as it's on screen now, mid-animation, of the same class. Not
// in a layer tree: no superlayer or sublayers.
- (id)presentationLayer {
    let now = super::animation::State::current_presentation(env, this);
    let class: id = msg![env; this class];
    let copy: id = msg![env; class alloc];
    if let Some(color) = &now.background_color {
        retain(env, color.pattern);
    }
    retain(env, now.contents);
    for &value in now.dynamic_values.values() {
        retain(env, value);
    }
    let host = env.objc.borrow_mut::<CALayerHostObject>(copy);
    host.delegate = now.delegate;
    host.bounds = now.bounds;
    host.position = now.position;
    host.anchor_point = now.anchor_point;
    host.affine_transform = now.affine_transform;
    host.sublayer_transform = now.sublayer_transform;
    host.hidden = now.hidden;
    host.opaque = now.opaque;
    host.opacity = now.opacity;
    host.z_position = now.z_position;
    host.background_color = now.background_color;
    host.corner_radius = now.corner_radius;
    host.border_width = now.border_width;
    host.border_color = now.border_color;
    host.contents_scale = now.contents_scale;
    host.contents = now.contents;
    host.contents_rect = now.contents_rect;
    host.dynamic_values = now.dynamic_values;
    host.contents_gravity = now.contents_gravity;
    host.masks_to_bounds = now.masks_to_bounds;
    autorelease(env, copy)
}

- (())dealloc {
    let &mut CALayerHostObject {
        actions,
        drawable_properties,
        contents,
        superlayer,
        cg_context,
        ref mut sublayers,
        background_color,
        ..
    } = env.objc.borrow_mut(this);
    let sublayers = std::mem::take(sublayers);
    // TODO: delete the layer's textures too.
    if let Some(color) = background_color {
        release(env, color.pattern);
    }

    if drawable_properties != nil {
        release(env, drawable_properties);
    }
    release(env, actions);
    let dynamic_values = std::mem::take(
        &mut env.objc.borrow_mut::<CALayerHostObject>(this).dynamic_values,
    );
    for (_, value) in dynamic_values {
        release(env, value);
    }

    if contents != nil {
        release(env, contents);
    }

    if let Some(cg_context) = cg_context {
        CGContextRelease(env, cg_context);
    }

    assert!(superlayer == nil);
    for sublayer in sublayers {
        env.objc.borrow_mut::<CALayerHostObject>(sublayer).superlayer = nil;
        release(env, sublayer);
    }

    env.objc.dealloc_object(this, &mut env.mem)
}

- (bool)respondsToSelector:(SEL)selector {
    let class = ObjC::read_isa(this, &env.mem);
    msg_super![env; this respondsToSelector:selector]
        || resolve_dynamic_property(env, class, selector).is_some()
}

- (id)delegate {
    env.objc.borrow::<CALayerHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<CALayerHostObject>(this).delegate = delegate;
}

- (id)superlayer {
    env.objc.borrow::<CALayerHostObject>(this).superlayer
}
// TODO: sublayers accessors

- (())addSublayer:(id)layer {
    if env.objc.borrow::<CALayerHostObject>(layer).superlayer == this {
        // Already a sublayer: it moves to the top.
        let sublayers = &mut env.objc.borrow_mut::<CALayerHostObject>(this).sublayers;
        sublayers.retain(|&sublayer| sublayer != layer);
        sublayers.push(layer);
    } else {
        retain(env, layer);
        () = msg![env; layer removeFromSuperlayer];
        env.objc.borrow_mut::<CALayerHostObject>(layer).superlayer = this;
        env.objc.borrow_mut::<CALayerHostObject>(this).sublayers.push(layer);
    }
}

- (())insertSublayer:(id)layer atIndex:(u32)idx {
    retain(env, layer);
    () = msg![env; layer removeFromSuperlayer];
    env.objc.borrow_mut::<CALayerHostObject>(layer).superlayer = this;

    let CALayerHostObject { ref mut sublayers, .. } = env.objc.borrow_mut(this);
    // Past the end, it goes on top, as on iOS.
    let idx = usize::try_from(idx).unwrap().min(sublayers.len());
    sublayers.insert(idx, layer);
}

- (())insertSublayer:(id)layer below:(id)sibling {
    retain(env, layer);
    () = msg![env; layer removeFromSuperlayer];
    env.objc.borrow_mut::<CALayerHostObject>(layer).superlayer = this;

    let CALayerHostObject { ref mut sublayers, .. } = env.objc.borrow_mut(this);
    let idx = sublayers.iter().position(|&sublayer| sublayer == sibling).unwrap();
    sublayers.insert(idx, layer);
}

- (())insertSublayer:(id)layer above:(id)sibling {
    retain(env, layer);
    () = msg![env; layer removeFromSuperlayer];
    env.objc.borrow_mut::<CALayerHostObject>(layer).superlayer = this;

    let CALayerHostObject { ref mut sublayers, .. } = env.objc.borrow_mut(this);
    let idx = sublayers.iter().position(|&sublayer| sublayer == sibling).unwrap();
    sublayers.insert(idx + 1, layer);
}

- (())removeFromSuperlayer {
    let CALayerHostObject { ref mut superlayer, .. } = env.objc.borrow_mut(this);
    let superlayer = std::mem::take(superlayer);
    if superlayer == nil {
        return;
    }

    let CALayerHostObject { ref mut sublayers, .. } = env.objc.borrow_mut(superlayer);
    let idx = sublayers.iter().position(|&sublayer| sublayer == this).unwrap();
    let sublayer = sublayers.remove(idx);
    assert!(sublayer == this);
    release(env, this);
}

- (CGRect)bounds {
    env.objc.borrow::<CALayerHostObject>(this).bounds
}
- (())setBounds:(CGRect)bounds {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_bounds = std::mem::replace(&mut host_object.bounds, bounds);
    // A new size needs its sublayers laid out again.
    if old_bounds.size != bounds.size {
        host_object.needs_layout = true;
    }
    if is_implicit_animation_enabled(env, this) && old_bounds != bounds {
        let old_bounds: id = msg_class![env; NSValue valueWithCGRect:old_bounds];
        let bounds: id = msg_class![env; NSValue valueWithCGRect:bounds];
        add_default_implied_basic_animation(env, this, "bounds", old_bounds, bounds);
    }
    if env.objc.borrow::<CALayerHostObject>(this).needs_display_on_bounds_change {
        () = msg![env; this setNeedsDisplay];
    }
}

- (CGPoint)position {
    env.objc.borrow::<CALayerHostObject>(this).position
}
- (())setPosition:(CGPoint)position {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_position = std::mem::replace(&mut host_object.position, position);
    if is_implicit_animation_enabled(env, this) && old_position != position {
        let old_position: id = msg_class![env; NSValue valueWithCGPoint:old_position];
        let position: id = msg_class![env; NSValue valueWithCGPoint:position];
        add_default_implied_basic_animation(env, this, "position", old_position, position);
    }
}

- (CGPoint)anchorPoint {
    env.objc.borrow::<CALayerHostObject>(this).anchor_point
}
- (())setAnchorPoint:(CGPoint)anchor_point {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_anchor_point = std::mem::replace(&mut host_object.anchor_point, anchor_point);
    if is_implicit_animation_enabled(env, this) && old_anchor_point != anchor_point {
        let old_anchor_point: id = msg_class![env; NSValue valueWithCGPoint:old_anchor_point];
        let anchor_point: id = msg_class![env; NSValue valueWithCGPoint:anchor_point];
        add_default_implied_basic_animation(env, this, "anchorPoint", old_anchor_point, anchor_point);
    }
}

// Layers' key paths reach into their transform, position and bounds.
- (())setValue:(id)value
    forKeyPath:(id)key_path { // NSString*
    let path = to_rust_string(env, key_path);
    let (head, field) = path.split_once('.').unwrap_or((&path, ""));
    match head {
        "position" if matches!(field, "x" | "y") => {
            let number: CGFloat = msg![env; value floatValue];
            let mut position: CGPoint = msg![env; this position];
            if field == "x" {
                position.x = number;
            } else {
                position.y = number;
            }
            () = msg![env; this setPosition:position];
        }
        "bounds" if matches!(field, "origin.x" | "origin.y" | "size.width" | "size.height") => {
            let number: CGFloat = msg![env; value floatValue];
            let mut bounds: CGRect = msg![env; this bounds];
            match field {
                "origin.x" => bounds.origin.x = number,
                "origin.y" => bounds.origin.y = number,
                "size.width" => bounds.size.width = number,
                _ => bounds.size.height = number,
            }
            () = msg![env; this setBounds:bounds];
        }
        "transform" if !field.is_empty() => {
            let number: CGFloat = msg![env; value floatValue];
            let mut transform: CGAffineTransform = msg![env; this affineTransform];
            assert!(
                super::animation::set_transform_key(&mut transform, &path, number),
                "Layer key path {path}"
            );
            () = msg![env; this setAffineTransform:transform];
        }
        _ => () = msg_super![env; this setValue:value forKeyPath:key_path],
    }
}

// Draws from the model layer tree, ignoring animations, as on iOS.
- (())renderInContext:(CGContextRef)context {
    render_layer(env, this, context, /* is_root: */ true);
}

- (CGAffineTransform)affineTransform {
    env.objc.borrow::<CALayerHostObject>(this).affine_transform
}
- (CATransform3D)transform {
    env.objc.borrow::<CALayerHostObject>(this).affine_transform.into()
}
- (())setTransform:(CATransform3D)transform {
    if !transform.is_affine() {
        log_once!("Warning: only the 2D part of 3D layer transforms is supported.");
    }
    () = msg![env; this setAffineTransform:(transform.affine_part())];
}
- (id)actions {
    env.objc.borrow::<CALayerHostObject>(this).actions
}
- (())setActions:(id)actions { // NSDictionary*
    let actions: id = msg![env; actions copy];
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old = std::mem::replace(&mut host_object.actions, actions);
    release(env, old);
}

// Not animated implicitly, unlike on iOS.
- (CATransform3D)sublayerTransform {
    env.objc.borrow::<CALayerHostObject>(this).sublayer_transform
}
- (())setSublayerTransform:(CATransform3D)transform {
    env.objc.borrow_mut::<CALayerHostObject>(this).sublayer_transform = transform;
}
- (())setAffineTransform:(CGAffineTransform)affine_transform {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_affine_transform = std::mem::replace(&mut host_object.affine_transform, affine_transform);
    if is_implicit_animation_enabled(env, this) && old_affine_transform != affine_transform {
        let old_transform: id = msg_class![env; NSValue valueWithCATransform3D:(CATransform3D::from(old_affine_transform))];
        let transform: id = msg_class![env; NSValue valueWithCATransform3D:(CATransform3D::from(affine_transform))];
        add_default_implied_basic_animation(env, this, "transform", old_transform, transform);
    }
}

- (CGRect)frame {
    let host_obj @ &CALayerHostObject {
        bounds,
        ..
    } = env.objc.borrow(this);
    host_obj.superlayer_to_layer_transform().apply_to_rect(CGRect {
        origin: CGPoint { x: bounds.origin.x, y: bounds.origin.y },
        size: bounds.size,
    })
}
- (())setFrame:(CGRect)frame {
    let CALayerHostObject {
        anchor_point,
        affine_transform,
        ..
    } = env.objc.borrow_mut(this);

    let inverse_transform = CGAffineTransform::make_translation(
        -frame.size.width * anchor_point.x,
        -frame.size.height * anchor_point.y,
    )
    .concat(*affine_transform).invert();

    // Not the same as ::apply_to_size() as this does not ignore translation.
    let transformed_size = inverse_transform.apply_to_rect(CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: frame.size
    }).size;
    let transformed_offset = inverse_transform.apply_to_point(CGPoint { x: 0.0, y: 0.0 });

    let new_position = CGPoint {
        x: frame.origin.x + transformed_offset.x,
        y: frame.origin.y + transformed_offset.y,
    };
    () = msg![env; this setPosition:new_position];
    let new_bounds = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: transformed_size,
    };
    () = msg![env; this setBounds:new_bounds];
}

- (bool)isHidden {
    env.objc.borrow::<CALayerHostObject>(this).hidden
}
- (())setHidden:(bool)hidden {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_hidden = std::mem::replace(&mut host_object.hidden, hidden);
    if is_implicit_animation_enabled(env, this) && old_hidden != hidden {
        // i kinda hate this
        let old_hidden: id = msg_class![env; NSNumber numberWithBool:old_hidden];
        let hidden: id = msg_class![env; NSNumber numberWithBool:hidden];
        add_default_implied_basic_animation(env, this, "hidden", old_hidden, hidden);
    }
}

- (bool)masksToBounds {
    env.objc.borrow::<CALayerHostObject>(this).masks_to_bounds
}
- (())setMasksToBounds:(bool)masks {
    env.objc.borrow_mut::<CALayerHostObject>(this).masks_to_bounds = masks;
}

- (bool)isOpaque {
    env.objc.borrow::<CALayerHostObject>(this).opaque
}
- (())setOpaque:(bool)opaque {
    env.objc.borrow_mut::<CALayerHostObject>(this).opaque = opaque;
}

- (CGFloat)zPosition {
    env.objc.borrow::<CALayerHostObject>(this).z_position
}
- (())setZPosition:(CGFloat)z_position {
    env.objc.borrow_mut::<CALayerHostObject>(this).z_position = z_position;
}

- (f32)opacity {
    env.objc.borrow::<CALayerHostObject>(this).opacity
}
- (())setOpacity:(f32)opacity {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_opacity = std::mem::replace(&mut host_object.opacity, opacity);
    if is_implicit_animation_enabled(env, this) && old_opacity != opacity {
        let old_opacity: id = msg_class![env; NSNumber numberWithFloat:old_opacity];
        let opacity: id = msg_class![env; NSNumber numberWithFloat:opacity];
        add_default_implied_basic_animation(env, this, "opacity", old_opacity, opacity);
    }
}

- (CGColorRef)backgroundColor {
    if let Some(bg_color) = env.objc.borrow::<CALayerHostObject>(this).background_color {
        let class = env.objc.get_known_class("_touchHLE_CGColor", &mut env.mem);
        retain(env, bg_color.pattern);
        let obj = env.objc.alloc_object(class, Box::new(bg_color), &mut env.mem);
        autorelease(env, obj)
    } else {
        nil
    }
}
- (())setBackgroundColor:(CGColorRef)new_color_ref {
    let old_color_ref = msg![env; this backgroundColor];
    let new_color = if new_color_ref == nil {
        None
    } else {
        Some(*env.objc.borrow::<CGColorHostObject>(new_color_ref))
    };
    if let Some(color) = new_color {
        retain(env, color.pattern);
    }
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_color = std::mem::replace(&mut host_object.background_color, new_color);
    if let Some(color) = old_color {
        release(env, color.pattern);
    }
    if is_implicit_animation_enabled(env, this) && old_color_ref != nil && new_color_ref != nil {
        add_default_implied_basic_animation(env, this, "backgroundColor", old_color_ref, new_color_ref);
    }
}

- (CGFloat)borderWidth {
    env.objc.borrow::<CALayerHostObject>(this).border_width
}
- (())setBorderWidth:(CGFloat)width {
    env.objc.borrow_mut::<CALayerHostObject>(this).border_width = width;
}
- (CGColorRef)borderColor {
    let color = env.objc.borrow::<CALayerHostObject>(this).border_color;
    let color = cg_color::from_rgba(env, color);
    autorelease(env, color)
}
- (())setBorderColor:(CGColorRef)color {
    let rgba = if color == nil {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        let &CGColorHostObject { r, g, b, a, pattern, .. } = env.objc.borrow(color);
        if pattern != nil {
            log!("TODO: pattern colour border on layer {:?}, drawn clear", this);
        }
        (r, g, b, a)
    };
    env.objc.borrow_mut::<CALayerHostObject>(this).border_color = rgba;
}

- (CGFloat)cornerRadius {
    env.objc.borrow::<CALayerHostObject>(this).corner_radius
}
- (())setCornerRadius:(CGFloat)corner_radius {
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old_corner_radius = std::mem::replace(&mut host_object.corner_radius, corner_radius);
    if is_implicit_animation_enabled(env, this) && old_corner_radius != corner_radius {
        let old_corner_radius: id = msg_class![env; NSNumber numberWithFloat:old_corner_radius];
        let corner_radius: id = msg_class![env; NSNumber numberWithFloat:corner_radius];
        add_default_implied_basic_animation(env, this, "cornerRadius", old_corner_radius, corner_radius);
    }
}

- (CGFloat)contentsScale {
    env.objc.borrow::<CALayerHostObject>(this).contents_scale
}
- (())setContentsScale:(CGFloat)contents_scale {
    env.objc.borrow_mut::<CALayerHostObject>(this).contents_scale = contents_scale;
}

- (bool)needsDisplay {
    env.objc.borrow::<CALayerHostObject>(this).needs_display
}
- (())setNeedsDisplay {
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    host_obj.needs_display = true;
    host_obj.needs_display_rect = None;
}

- (bool)needsLayout {
    env.objc.borrow::<CALayerHostObject>(this).needs_layout
}
- (())setNeedsLayout {
    env.objc.borrow_mut::<CALayerHostObject>(this).needs_layout = true;
}
- (())layoutIfNeeded {
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    if std::mem::take(&mut host_obj.needs_layout) {
        () = msg![env; this layoutSublayers];
    }
}
// Subclasses lay out their sublayers here; by default the delegate may.
- (())layoutSublayers {
    let delegate = env.objc.borrow::<CALayerHostObject>(this).delegate;
    if delegate != nil {
        let class = ObjC::read_isa(delegate, &env.mem);
        if env.objc.class_has_method_named(class, "layoutSublayersOfLayer:") {
            () = msg![env; delegate layoutSublayersOfLayer:this];
        }
    }
}

- (bool)needsDisplayOnBoundsChange {
    env.objc.borrow::<CALayerHostObject>(this).needs_display_on_bounds_change
}
- (())setNeedsDisplayOnBoundsChange:(bool)value {
    env.objc.borrow_mut::<CALayerHostObject>(this).needs_display_on_bounds_change = value;
}

// Only this part is cleared and redrawn; the rest keeps its pixels.
- (())setNeedsDisplayInRect:(CGRect)rect {
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    host_obj.needs_display_rect = match host_obj.needs_display_rect {
        _ if !host_obj.needs_display => Some(rect),
        Some(old) => Some(rect_union(old, rect)),
        None => None,
    };
    host_obj.needs_display = true;
}
- (())displayIfNeeded {
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    if std::mem::take(&mut host_obj.needs_display) {
        () = msg![env; this display];
    }
}

- (())display {
    let delegate = env.objc.borrow::<CALayerHostObject>(this).delegate;
    let delegate_class = (delegate != nil).then(|| ObjC::read_isa(delegate, &env.mem));
    let delegate_has = |env: &Environment, name| {
        delegate_class.is_some_and(|class| env.objc.class_has_method_named(class, name))
    };

    // According to the Core Animation Programming Guide, a layer delegate must
    // provide either displayLayer: or drawLayer:inContext:, and the former is
    // called if both are defined.

    if delegate_has(env, "displayLayer:") {
        () = msg![env; delegate displayLayer:this];
        return;
    }
    // Without a delegate that draws, only a subclass's drawInContext: does.
    let class = ObjC::read_isa(this, &env.mem);
    let sel = env.objc.lookup_selector("drawInContext:").unwrap();
    let overridden = matches!(env.objc.get_class_method(class, sel).imp, IMP::Guest(_))
        || env.objc.borrow::<CALayerHostObject>(this).gradient.is_some();
    if !overridden && !delegate_has(env, "drawLayer:inContext:") {
        return;
    }

    let &mut CALayerHostObject {
        cg_context,
        ref mut needs_display_rect,
        ref mut gles_texture_is_up_to_date,
        bounds: CGRect { origin, size },
        ..
    } = env.objc.borrow_mut(this);

    *gles_texture_is_up_to_date = false;
    let dirty = needs_display_rect.take();

    // The app picker draws at the screen's real resolution, so its text is
    // sharp. For apps this is 1.
    let scale = env.window.as_ref().map_or(1.0, |window| window.ui_scale());

    // TODO: more correctly handle non-integer sizes?
    let int_width = (size.width * scale).round() as GuestUSize;
    let int_height = (size.height * scale).round() as GuestUSize;

    let need_new_context = cg_context.is_none_or(|existing|
            CGBitmapContextGetWidth(env, existing) != int_width ||
            CGBitmapContextGetHeight(env, existing) != int_height
    );
    let cg_context = if need_new_context {
        if let Some(old_context) = cg_context {
            CGContextRelease(env, old_context);
        }

        // Make sure this is in sync with the code in composition.rs that
        // uploads the texture!
        // TODO: is this the right color space?
        let color_space = CGColorSpaceCreateDeviceRGB(env);
        let cg_context = CGBitmapContextCreate(
            env,
            Ptr::null(),
            int_width,
            int_height,
            8, // bpp
            int_width.checked_mul(4).unwrap(),
            color_space,
            kCGImageByteOrder32Big | kCGImageAlphaPremultipliedLast
        );
        crate::frameworks::core_graphics::cg_bitmap_context::set_top_row_first(&mut env.objc, cg_context);
        env.objc.borrow_mut::<CALayerHostObject>(this).cg_context = Some(cg_context);
        cg_context
    } else {
        cg_context.unwrap()
    };

    let ctm = CGContextGetCTM(env, cg_context);
    CGContextScaleCTM(env, cg_context, scale, scale);
    CGContextTranslateCTM(env, cg_context, -origin.x, -origin.y);
    // A new context has nothing to keep, so it's drawn whole.
    let rect = dirty.filter(|_| !need_new_context);
    CGContextSaveGState(env, cg_context);
    if let Some(rect) = rect {
        CGContextClipToRect(env, cg_context, rect);
    }
    // TODO: move clearing to UIKit (clearsContextBeforeDrawing)?
    CGContextClearRect(env, cg_context, rect.unwrap_or(CGRect { origin, size }));
    env.objc.borrow_mut::<CALayerHostObject>(this).drawing_rect = rect;
    () = msg![env; this drawInContext:cg_context];
    env.objc.borrow_mut::<CALayerHostObject>(this).drawing_rect = None;
    CGContextRestoreGState(env, cg_context);
    set_ctm(env, cg_context, ctm);
}

- (())drawInContext:(CGContextRef)context {
    let delegate = env.objc.borrow::<CALayerHostObject>(this).delegate;
    if delegate != nil {
        let class = ObjC::read_isa(delegate, &env.mem);
        if env.objc.class_has_method_named(class, "drawLayer:inContext:") {
            () = msg![env; delegate drawLayer:this inContext:context];
        }
    }
}

// CGImageRef*
- (id)sublayers {
    let sublayers = env.objc.borrow::<CALayerHostObject>(this).sublayers.clone();
    if sublayers.is_empty() {
        return nil;
    }
    for &sublayer in &sublayers {
        retain(env, sublayer);
    }
    let array = crate::frameworks::foundation::ns_array::from_vec(env, sublayers);
    autorelease(env, array)
}

- (id)contents {
    env.objc.borrow::<CALayerHostObject>(this).contents
}
- (())setContents:(id)new_contents {
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    host_obj.gles_texture_is_up_to_date = false;
    let old_contents = std::mem::replace(&mut host_obj.contents, new_contents);
    retain(env, new_contents);
    release(env, old_contents);
}

- (id)contentsGravity {
    let gravity = env.objc.borrow::<CALayerHostObject>(this).contents_gravity;
    let &(name, _) = GRAVITY_NAMES.iter().find(|&&(_, g)| g == gravity).unwrap();
    get_static_str(env, name)
}
- (())setContentsGravity:(id)name { // NSString*
    let name = to_rust_string(env, name);
    let Some(&(_, gravity)) = GRAVITY_NAMES.iter().find(|&&(n, _)| n == name) else {
        log!("Unknown contents gravity {:?}, ignored", name);
        return;
    };
    set_contents_gravity(env, this, gravity);
}

- (CGRect)contentsRect {
    env.objc.borrow::<CALayerHostObject>(this).contents_rect
}
- (())setContentsRect:(CGRect)rect {
    // TODO: implicit animation
    env.objc.borrow_mut::<CALayerHostObject>(this).contents_rect = rect;
}

- (())setEdgeAntialiasingMask:(u32)mask {
    todo_objc_setter!(this, mask);
}

- (())setMagnificationFilter:(id)filter {
    todo_objc_setter!(this, ns_string::to_rust_string(env, filter));
}

- (())setMinificationFilter:(id)filter {
    todo_objc_setter!(this, ns_string::to_rust_string(env, filter));
}

- (bool)containsPoint:(CGPoint)point {
    let bounds: CGRect = msg![env; this bounds];
    let x_range = bounds.origin.x..(bounds.origin.x + bounds.size.width);
    let y_range = bounds.origin.y..(bounds.origin.y + bounds.size.height);
    let CGPoint {x, y} = point;
    x_range.contains(&x) && y_range.contains(&y)
}

- (CGPoint)convertPoint:(CGPoint)point
              fromLayer:(id)other { // CALayer*

    if this == other {
        return point;
    }

    let res = transform_for_conversion(env, this, other).apply_to_point(point);
    log_dbg!("Converted {point:?} from {other:?} to {this:?}: {res:?}");
    res
}
- (CGPoint)convertPoint:(CGPoint)point
                toLayer:(id)other { // CALayer*
    if this == other {
        return point;
    }

    let res = transform_for_conversion(env, other, this).apply_to_point(point);
    log_dbg!("Converted {point:?} from {this:?} to {other:?}: {res:?}");
    res
}
- (CGRect)convertRect:(CGRect)rect
            fromLayer:(id)other { // CALayer*

    if this == other {
        return rect;
    }

    let res = transform_for_conversion(env, this, other).apply_to_rect(rect);
    log_dbg!("Converted {rect:?} from {other:?} to {this:?}: {res:?}");
    res
}
- (CGRect)convertRect:(CGRect)rect
              toLayer:(id)other { // CALayer*
    if this == other {
        return rect;
    }

    let res = transform_for_conversion(env, other, this).apply_to_rect(rect);
    log_dbg!("Converted {rect:?} from {this:?} to {other:?}: {res:?}");
    res
}

- (())addAnimation:(id)anim // CAAnimation*
            forKey:(id)key { // NSString*
    // Like Core Animation, keep a copy, so the app can reuse the original.
    let anim: id = msg![env; anim copy];
    if get_transition(env, anim).is_some() {
        // The compositor keeps a picture of the layer from before.
        super::composition::add_transition(env, this, anim);
    }
    let duration: CFTimeInterval = msg![env; anim duration];
    if duration == 0.0 {
        // From the docs:
        //  If the duration property of the animation is zero or negative, the
        //  duration is changed to the current value of the
        //  kCATransactionAnimationDuration transaction property (if set) or to
        //  the default value of 0.25 seconds.
        let duration: CFTimeInterval = msg_class![env; CATransaction animationDuration];
        () = msg![env; anim setDuration:duration];
    }

    if key == nil {
        log_dbg!("[(CALayer*){:?} addAnimation:{:?} forKey:{:?}]", this, anim, key);
        let inserted = env.objc.borrow_mut::<CALayerHostObject>(this).anonymous_animations.insert(anim);
        assert!(inserted);
    } else {
        let key_string = to_rust_string(env, key);
        log_dbg!("[(CALayer*){:?} addAnimation:{:?} forKey:{:?} ({:?})]", this, anim, key, key_string);
        let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
        // An animation with the same key replaces the old one.
        if let Some(old) = host_obj.animations.insert(key_string.to_string(), anim) {
            release(env, old);
        }
    }
}

- (id)animationForKey:(id)key { // NSString*
    let key_string = to_rust_string(env, key);
    let host_obj = env.objc.borrow::<CALayerHostObject>(this);
    host_obj.animations.get(&*key_string).copied().unwrap_or(nil)
}

- (())removeAnimationForKey:(id)key { // NSString*
    let key_string = to_rust_string(env, key);
    log_dbg!("[(CALayer*){:?} removeAnimationForKey:{:?} ({:?})]", this, key, key_string);
    if let Some(anim) = env.objc.borrow_mut::<CALayerHostObject>(this).animations.remove(&*key_string) {
        release(env, anim);
    };
}

- (())removeAllAnimations {
    log_dbg!("[(CALayer*){:?} removeAllAnimations]", this);
    let host_obj = env.objc.borrow_mut::<CALayerHostObject>(this);
    let animations: Vec<id> = host_obj.animations.drain().map(|(_, anim)| anim)
        .chain(host_obj.anonymous_animations.drain())
        .collect();
    for anim in animations {
        release(env, anim);
    }
}

// TODO: more

@end

};

/// From a layer's co-ordinate space to its superlayer's, with the
/// superlayer's `sublayerTransform` (only its 2D part).
fn to_superlayer_transform(objc: &ObjC, layer: id) -> CGAffineTransform {
    let host_obj: &CALayerHostObject = objc.borrow(layer);
    let transform = host_obj.superlayer_to_layer_transform();
    if host_obj.superlayer == nil {
        return transform;
    }
    let superlayer: &CALayerHostObject = objc.borrow(host_obj.superlayer);
    match superlayer.sublayer_transform_about_anchor() {
        Some(sublayer_transform) => transform.concat(sublayer_transform.affine_part()),
        None => transform,
    }
}

pub fn remove_anonymous_animation(env: &mut Environment, layer: id, animation: id) {
    let removed = env
        .objc
        .borrow_mut::<CALayerHostObject>(layer)
        .anonymous_animations
        .remove(&animation);
    // It may already be gone, e.g. after -removeAllAnimations.
    if removed {
        release(env, animation);
    }
}

fn transform_for_conversion(env: &mut Environment, this: id, other: id) -> CGAffineTransform {
    // The convertPoint methods can be used in two ways:
    // - If two layers are provided (one as the receiver, one as a parameter),
    //   then the layers are required to have a common ancestor, and it will be
    //   used to provide a reference for converting the point/rect.
    // - If one layer is provided, and the other layer is nil, then the layer
    //   is resolved to the co-ordinate space of the origin of the layer at the
    //   top of the hierarchy. This is effectively the same as screen space, or
    //   the co-ordinate space that windows live in.
    let need_common_ancestor = this != nil && other != nil;
    assert!(!(this == nil && other == nil));

    // This algorithm attempts to efficiently find the common ancestor of the
    // two layers by walking up each layer's superlayer chain, one at a time,
    // alternating between layers until it finds a match.
    // For the single-layer case, it of course only walks its superlayer chain.

    // Maps of layer pointers to transforms that map that layer's co-ordinate
    // space to that of the starting layer for the iteration.
    let mut this_map = HashMap::from([(this, CGAffineTransformIdentity)]);
    let mut other_map = HashMap::from([(other, CGAffineTransformIdentity)]);
    // Current iteration state.
    let mut this_superlayer = this;
    let mut this_transform = CGAffineTransformIdentity;
    let mut other_superlayer = other;
    let mut other_transform = CGAffineTransformIdentity;
    let (common_ancestor, this_transform, other_transform) = loop {
        if this_superlayer != nil {
            let this_hostobj: &CALayerHostObject = env.objc.borrow(this_superlayer);
            let next = this_hostobj.superlayer;
            let next_transform =
                this_transform.concat(to_superlayer_transform(&env.objc, this_superlayer));
            if need_common_ancestor && next != nil {
                if let Some(&other_transform) = other_map.get(&next) {
                    break (next, next_transform, other_transform);
                }
                this_map.insert(next, next_transform);
            }
            this_superlayer = next;
            this_transform = next_transform;
        }

        if other_superlayer != nil {
            let other_hostobj: &CALayerHostObject = env.objc.borrow(other_superlayer);
            let next = other_hostobj.superlayer;
            let next_transform =
                other_transform.concat(to_superlayer_transform(&env.objc, other_superlayer));
            if need_common_ancestor && next != nil {
                if let Some(&this_transform) = this_map.get(&next) {
                    break (next, this_transform, next_transform);
                }
                other_map.insert(next, next_transform);
            }
            other_superlayer = next;
            other_transform = next_transform;
        }

        // Not in the same tree (e.g. different windows, or not in one yet):
        // as on iOS, both trees' roots count as the same space.
        if this_superlayer == nil && other_superlayer == nil {
            if need_common_ancestor {
                log_dbg!("Layers {this:?} and {other:?} have no common ancestor");
            }
            break (nil, this_transform, other_transform);
        }
    };

    if need_common_ancestor {
        log_dbg!("{this:?} and {other:?}'s common ancestor: {common_ancestor:?}",);
    }
    log_dbg!("{this:?}'s transform in {common_ancestor:?}: {this_transform:?}");
    log_dbg!("{other:?}'s transform in {common_ancestor:?}: {other_transform:?}");
    let other_to_this = other_transform.concat(this_transform.invert());
    log_dbg!("Transform from {other:?} to {this:?}: {other_to_this:?}");
    other_to_this
}

/// Like `+[CALayer resolveInstanceMethod:]`: a subclass's `@dynamic`
/// properties get accessors that keep their values in the layer.
pub fn resolve_dynamic_property(env: &mut Environment, class: Class, selector: SEL) -> Option<IMP> {
    let ca_layer = env.objc.get_known_class("CALayer", &mut env.mem);
    if !env.objc.class_is_subclass_of(class, ca_layer) {
        return None;
    }
    let name = selector.as_str(&env.mem).to_string();
    let (_, attributes, is_setter) = env.objc.find_dynamic_property(&env.mem, class, &name)?;
    if !attributes.starts_with("T@") {
        unimplemented!("CALayer @dynamic property {name} ({attributes})");
    }
    static GETTER: fn(&mut Environment, id, SEL) -> id = get_dynamic_property;
    static SETTER: fn(&mut Environment, id, SEL, id) = set_dynamic_property;
    let (types, imp) = if is_setter {
        ("v12@0:4@8", IMP::Host(&SETTER))
    } else {
        ("@8@0:4", IMP::Host(&GETTER))
    };
    env.objc
        .add_host_method(class, selector, types, imp.clone());
    Some(imp)
}

fn dynamic_property(env: &mut Environment, this: id, selector: SEL) -> (String, String) {
    let class = ObjC::read_isa(this, &env.mem);
    let selector = selector.as_str(&env.mem).to_string();
    let (name, attributes, _) = env
        .objc
        .find_dynamic_property(&env.mem, class, &selector)
        .unwrap();
    (name, attributes)
}

fn get_dynamic_property(env: &mut Environment, this: id, selector: SEL) -> id {
    let (name, _) = dynamic_property(env, this, selector);
    let host_object = env.objc.borrow::<CALayerHostObject>(this);
    host_object
        .dynamic_values
        .get(&name)
        .copied()
        .unwrap_or(nil)
}

// Values are always kept, as in CALayer's own storage, and copied for
// copy properties.
fn set_dynamic_property(env: &mut Environment, this: id, selector: SEL, value: id) {
    let (name, attributes) = dynamic_property(env, this, selector);
    let value = if attributes.split(',').any(|a| a == "C") {
        msg![env; value copy]
    } else {
        retain(env, value)
    };
    let host_object = env.objc.borrow_mut::<CALayerHostObject>(this);
    let old = host_object.dynamic_values.insert(name, value);
    release(env, old.unwrap_or(nil));
}

fn add_default_implied_basic_animation(
    env: &mut Environment,
    layer: id,
    key_path: &'static str,
    from_value: id,
    to_value: id,
) {
    let actions = env.objc.borrow::<CALayerHostObject>(layer).actions;
    if actions != nil {
        let key = get_static_str(env, key_path);
        let action: id = msg![env; actions objectForKey:key];
        let null: id = msg_class![env; NSNull null];
        if action == null {
            return;
        }
        if action != nil {
            log!("TODO: layer action {action:?} for {key_path}, using default");
        }
    }
    let from_value = if begins_from_current_state(env, layer) {
        current_value(env, layer, key_path).unwrap_or(from_value)
    } else {
        from_value
    };
    let key_path = get_static_str(env, key_path);
    let animation = msg_class![env; CABasicAnimation animationWithKeyPath:key_path];
    () = msg![env; animation setFromValue: from_value];
    () = msg![env; animation setToValue: to_value];
    ca_transaction::ThreadLocalState::add_animation(env, layer, animation);
}

/// For `+[UIView setAnimationBeginsFromCurrentState:]`.
fn begins_from_current_state(env: &mut Environment, layer: id) -> bool {
    if env.framework_state.uikit.ui_view.animation_block_count == 0 {
        return false;
    }
    let delegate = msg![env; layer delegate];
    let uiview_class = env.objc.get_known_class("UIView", &mut env.mem);
    let delegate_is_uiview: bool = msg![env; delegate isKindOfClass:uiview_class];
    if !delegate_is_uiview {
        return false;
    }
    let key = get_static_str(env, touchHLE_kCATransactionAnimationBeginsFromCurrentState);
    let value: id = msg_class![env; CATransaction valueForKey:key];
    value != nil && msg![env; value boolValue]
}

/// A property's value as it's on screen now, mid-animation. Colours aren't
/// handled: they start from the old value.
fn current_value(env: &mut Environment, layer: id, key_path: &str) -> Option<id> {
    let now = super::animation::State::current_presentation(env, layer);
    Some(match key_path {
        "bounds" => msg_class![env; NSValue valueWithCGRect:(now.bounds)],
        "position" => msg_class![env; NSValue valueWithCGPoint:(now.position)],
        "anchorPoint" => msg_class![env; NSValue valueWithCGPoint:(now.anchor_point)],
        "transform" => {
            let transform = CATransform3D::from(now.affine_transform);
            msg_class![env; NSValue valueWithCATransform3D:transform]
        }
        "hidden" => msg_class![env; NSNumber numberWithBool:(now.hidden)],
        "opacity" => msg_class![env; NSNumber numberWithFloat:(now.opacity)],
        "cornerRadius" => msg_class![env; NSNumber numberWithFloat:(now.corner_radius)],
        _ => return None,
    })
}

// TODO: Remove once CAActions are implemented
fn is_implicit_animation_enabled(env: &mut Environment, layer: id) -> bool {
    // CALayers have implicit animations enabled by default, but UIKit doesn't
    // unless there's an active UIView animation block, and animations haven't
    // been turned off.
    if ca_transaction::ThreadLocalState::get_current_transaction(env)
        .is_some_and(|transaction| transaction.disables_actions())
    {
        return false;
    }
    let delegate = msg![env; layer delegate];
    let uiview_class = env.objc.get_known_class("UIView", &mut env.mem);
    let delegate_is_uiview: bool = msg![env; delegate isKindOfClass:uiview_class];
    let ui_view = &env.framework_state.uikit.ui_view;
    !delegate_is_uiview || (ui_view.animation_block_count > 0 && !ui_view.animations_disabled)
}

fn rect_union(a: CGRect, b: CGRect) -> CGRect {
    let x = a.origin.x.min(b.origin.x);
    let y = a.origin.y.min(b.origin.y);
    let right = (a.origin.x + a.size.width).max(b.origin.x + b.size.width);
    let bottom = (a.origin.y + a.size.height).max(b.origin.y + b.size.height);
    CGRect {
        origin: CGPoint { x, y },
        size: CGSize {
            width: right - x,
            height: bottom - y,
        },
    }
}

/// The part of `layer` being redrawn, if `display` isn't drawing it whole.
pub fn drawing_rect(env: &Environment, layer: id) -> Option<CGRect> {
    env.objc.borrow::<CALayerHostObject>(layer).drawing_rect
}
