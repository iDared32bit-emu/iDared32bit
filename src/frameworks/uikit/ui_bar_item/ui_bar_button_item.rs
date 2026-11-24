/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIBarButtonItem`.

use super::UIBarItemHostObject;
use crate::frameworks::core_graphics::cg_image::{self, CGImageRef, CGImageRelease};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::{get_static_str, to_rust_string};
use crate::frameworks::foundation::NSInteger;
use crate::frameworks::uikit::ui_font::UITextAlignmentCenter;
use crate::frameworks::uikit::ui_view::ui_control::UIControlEventTouchUpInside;
use crate::image::Image;
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_class, msg_send, msg_super, nil, objc_classes,
    release, retain, ClassExports, NSZonePtr, SEL,
};

pub type UIBarButtonItemStyle = NSInteger;
pub const UIBarButtonItemStylePlain: UIBarButtonItemStyle = 0;
pub const UIBarButtonItemStyleBordered: UIBarButtonItemStyle = 1;
pub const UIBarButtonItemStyleDone: UIBarButtonItemStyle = 2;

pub type UIBarButtonSystemItem = NSInteger;
pub const UIBarButtonSystemItemDone: UIBarButtonSystemItem = 0;
pub const UIBarButtonSystemItemCancel: UIBarButtonSystemItem = 1;
pub const UIBarButtonSystemItemFlexibleSpace: UIBarButtonSystemItem = 5;
pub const UIBarButtonSystemItemFixedSpace: UIBarButtonSystemItem = 6;
pub const UIBarButtonSystemItemStop: UIBarButtonSystemItem = 14;

pub struct UIBarButtonItemHostObject {
    superclass: UIBarItemHostObject,
    pub style: UIBarButtonItemStyle,
    /// Weak reference.
    pub target: id,
    pub action: Option<SEL>,
    pub system_item: Option<UIBarButtonSystemItem>,
    /// Internal UIControl used for rendering and touch handling in UIToolbar.
    pub custom_view: id,
    /// Internal UILabel within custom_view, exposed for sizing queries.
    pub label: id,
    /// `UIImage*` for an item with an image, and the `UIImageView*` in
    /// custom_view that shows it.
    image: id,
    image_view: id,
    pub width: CGFloat,
}

impl_HostObject_with_superclass!(UIBarButtonItemHostObject);

impl Default for UIBarButtonItemHostObject {
    fn default() -> Self {
        Self {
            superclass: Default::default(),
            style: UIBarButtonItemStylePlain,
            target: nil,
            action: None,
            system_item: None,
            custom_view: nil,
            label: nil,
            image: nil,
            image_view: nil,
            width: 0.0,
        }
    }
}

fn make_label(env: &mut crate::Environment, title: id) -> id {
    // As on iPhone OS 3: white bold text, drawn over the button background
    // that UIToolbar draws.
    let font: id = msg_class![env; UIFont boldSystemFontOfSize:12_f32];
    let title_color: id = msg_class![env; UIColor whiteColor];
    let item_bg_color: id = msg_class![env; UIColor clearColor];
    let init_frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 0.0,
            height: 44.0,
        },
    };
    let label: id = msg_class![env; UILabel new];
    let label: id = msg![env; label initWithFrame:init_frame];
    () = msg![env; label setTextAlignment:UITextAlignmentCenter];
    () = msg![env; label setText:title];
    () = msg![env; label setTextColor:title_color];
    () = msg![env; label setFont:font];
    () = msg![env; label setBackgroundColor:item_bg_color];
    label
}

/// The button's control sends the item's action through it, so a target or
/// action set later (e.g. by a nib) is used, and the sender is the item.
fn make_custom_view(env: &mut crate::Environment, label: id, item: id) -> id {
    let init_frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 0.0,
            height: 44.0,
        },
    };
    let control: id = msg_class![env; UIControl alloc];
    let control: id = msg![env; control initWithFrame:init_frame];
    if label != nil {
        () = msg![env; control addSubview:label];
    }
    let action = env
        .objc
        .register_host_selector("_touchHLE_sendAction".to_string(), &mut env.mem);
    () = msg![env; control addTarget:item action:action forControlEvents:UIControlEventTouchUpInside];
    control
}

/// The image iPhone OS draws for a bar item: its shape (alpha) in white.
fn white_image(env: &mut crate::Environment, image: id) -> id {
    let cg_image: CGImageRef = msg![env; image CGImage];
    let source = cg_image::borrow_image(&env.objc, cg_image);
    let dimensions = source.dimensions();
    // Premultiplied, so white is the alpha in every channel.
    let pixels = source.pixels().chunks(4).flat_map(|p| [p[3]; 4]).collect();
    let white = cg_image::from_image(env, Image::from_pixel_vec(pixels, dimensions));
    let scale: CGFloat = msg![env; image scale];
    let res: id = msg_class![env; UIImage imageWithCGImage:white scale:scale orientation:0];
    CGImageRelease(env, white);
    res
}

/// The Stop item's icon: a bold X, 20pt square, drawn at 2x.
fn stop_image(env: &mut crate::Environment) -> id {
    use tiny_skia::{Color, Paint, PathBuilder, Pixmap, Stroke, Transform};
    const SIZE: u32 = 40;
    let mut pixmap = Pixmap::new(SIZE, SIZE).unwrap();
    let mut paint = Paint::default();
    paint.set_color(Color::WHITE);
    paint.anti_alias = true;
    let stroke = Stroke {
        width: 5.0,
        line_cap: tiny_skia::LineCap::Round,
        ..Default::default()
    };
    let (a, b) = (8.0, SIZE as f32 - 8.0);
    let mut cross = PathBuilder::new();
    cross.move_to(a, a);
    cross.line_to(b, b);
    cross.move_to(b, a);
    cross.line_to(a, b);
    let cross = cross.finish().unwrap();
    pixmap.stroke_path(&cross, &paint, &stroke, Transform::identity(), None);
    let image = Image::from_pixel_vec(pixmap.take(), (SIZE, SIZE));
    let cg_image = cg_image::from_image(env, image);
    let res: id = msg_class![env; UIImage imageWithCGImage:cg_image scale:2.0f32 orientation:0];
    CGImageRelease(env, cg_image);
    res
}

/// Sizes an image item's view to its image, with 10pt either side.
fn show_image(env: &mut crate::Environment, this: id, image: id) {
    let host = env.objc.borrow::<UIBarButtonItemHostObject>(this);
    let (custom_view, image_view) = (host.custom_view, host.image_view);
    let size: CGSize = if image == nil {
        CGSize {
            width: 0.0,
            height: 0.0,
        }
    } else {
        msg![env; image size]
    };
    let white = if image == nil {
        nil
    } else {
        white_image(env, image)
    };
    () = msg![env; image_view setImage:white];
    let frame = CGRect {
        origin: CGPoint { x: 10.0, y: 0.0 },
        size,
    };
    () = msg![env; image_view setFrame:frame];
    let frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: size.width + 20.0,
            height: size.height,
        },
    };
    () = msg![env; custom_view setFrame:frame];
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIBarButtonItem: UIBarItem

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UIBarButtonItemHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithCustomView:(id)customView {
    log_dbg!(
        "[(UIBarButtonItem*){:?} initWithCustomView:{:?}]",
        this,
        customView
    );

    {
        let host = env.objc.borrow_mut::<UIBarButtonItemHostObject>(this);
        host.custom_view = customView;
    }

    if customView != nil {
        retain(env, customView);
    }

    msg_super![env; this init]
}

- (id)initWithTitle:(id)title
                style:(UIBarButtonItemStyle)style
                target:(id)target
                action:(SEL)action
{
    log_dbg!(
        "[(UIBarButtonItem*){:?} initWithTitle:{:?} style:{:?} target:{:?} action:{:?}]",
        this,
        to_rust_string(env, title),
        style,
        target,
        action
    );

    let label = make_label(env, title);
    let custom_view = make_custom_view(env, label, this);

    {
        let host = env.objc.borrow_mut::<UIBarButtonItemHostObject>(this);
        host.superclass.title = title;
        host.style = style;
        host.target = target;
        host.action = Some(action);
        host.custom_view = custom_view;
        host.label = label;
    }

    if title != nil {
        retain(env, title);
    }
    retain(env, custom_view);

    msg_super![env; this init]
}

// TODO: a bordered or Done style has no button background behind it.
- (id)initWithImage:(id)image // UIImage*
              style:(UIBarButtonItemStyle)style
             target:(id)target
             action:(SEL)action {
    let custom_view = make_custom_view(env, nil, this);
    let image_view: id = msg_class![env; UIImageView new];
    () = msg![env; custom_view addSubview:image_view];
    release(env, image_view);
    retain(env, image);
    {
        let host = env.objc.borrow_mut::<UIBarButtonItemHostObject>(this);
        host.style = style;
        host.target = target;
        host.action = Some(action);
        host.custom_view = custom_view;
        host.image = image;
        host.image_view = image_view;
    }
    show_image(env, this, image);
    msg_super![env; this init]
}

- (id)image {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).image
}

- (())setImage:(id)image { // UIImage*
    let host = env.objc.borrow_mut::<UIBarButtonItemHostObject>(this);
    if host.image_view == nil {
        log!("TODO: setImage: on a UIBarButtonItem without an image");
        return;
    }
    retain(env, image);
    let old = std::mem::replace(
        &mut env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).image,
        image,
    );
    release(env, old);
    show_image(env, this, image);
}

- (id)initWithBarButtonSystemItem:(UIBarButtonSystemItem)system_item
                            target:(id)target
                            action:(SEL)action
{
    log_dbg!(
        "[(UIBarButtonItem*){:?} initWithBarButtonSystemItem:{} target:{:?} action:{:?}]",
        this,
        system_item,
        target,
        action
    );

    let (title, label, style) = match system_item {
        UIBarButtonSystemItemDone => {
            let title = get_static_str(env, "Done");
            let label = make_label(env, title);
            (title, label, UIBarButtonItemStyleDone)
        }
        UIBarButtonSystemItemCancel => {
            let title = get_static_str(env, "Cancel");
            let label = make_label(env, title);
            (title, label, UIBarButtonItemStyleBordered)
        }

        UIBarButtonSystemItemFlexibleSpace
        | UIBarButtonSystemItemFixedSpace => {
            (nil, nil, UIBarButtonItemStylePlain)
        }

        UIBarButtonSystemItemStop => {
            let image = stop_image(env);
            let this: id = msg![env; this initWithImage:image
                                                  style:UIBarButtonItemStyleBordered
                                                 target:target
                                                 action:action];
            env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).system_item =
                Some(system_item);
            return this;
        }

        _ => unimplemented!(
            "UIBarButtonSystemItem {} rendering not implemented",
            system_item
        ),
    };

    let custom_view = make_custom_view(env, label, this);

    {
        let host = env.objc.borrow_mut::<UIBarButtonItemHostObject>(this);
        host.superclass.title = title;
        host.style = style;
        host.system_item = Some(system_item);
        host.target = target;
        host.action = Some(action);
        host.custom_view = custom_view;
        host.label = label;
    }

    if title != nil {
        retain(env, title);
    }
    retain(env, custom_view);

    msg_super![env; this init]
}

- (id)customView {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).custom_view
}

- (id)label {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).label
}

- (id)title {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).superclass.title
}

- (())setTitle:(id)title {
    let label = env.objc.borrow::<UIBarButtonItemHostObject>(this).label;
    let old_title = env.objc.borrow::<UIBarButtonItemHostObject>(this).superclass.title;
    retain(env, title);
    release(env, old_title);
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).superclass.title = title;
    if label != nil {
        () = msg![env; label setText:title];
    }
}

- (UIBarButtonItemStyle)style {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).style
}

- (())setStyle:(UIBarButtonItemStyle)style {
    match style {
        UIBarButtonItemStylePlain
        | UIBarButtonItemStyleBordered
        | UIBarButtonItemStyleDone => {}
        _ => unimplemented!("UIBarButtonItemStyle {}", style),
    }
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).style = style;
}

- (id)target {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).target
}

// Like a control's, the target isn't retained.
- (())setTarget:(id)target {
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).target = target;
}

- (())_touchHLE_sendAction {
    let host = env.objc.borrow::<UIBarButtonItemHostObject>(this);
    let (target, action) = (host.target, host.action);
    // No action: something else handles taps (e.g. a back button).
    let Some(action) = action else {
        return;
    };
    if target == nil {
        log!("TODO: UIBarButtonItem {:?} action with no target", this);
        return;
    }
    let sel_str = action.as_str(&env.mem);
    match sel_str.bytes().filter(|&b| b == b':').count() {
        0 => msg_send(env, (target, action)),
        1 => msg_send(env, (target, action, this)),
        _ => msg_send(env, (target, action, this, nil)),
    }
}

// NSCoding implementation
- (id)initWithCoder:(id)coder {
    let key = get_static_str(env, "UIIsSystemItem");
    let is_system_item: bool = msg![env; coder decodeBoolForKey:key];
    let key = get_static_str(env, "UIStyle");
    let style: NSInteger = msg![env; coder decodeIntegerForKey:key];
    // Any selector: the action is cleared below.
    let action = env
        .objc
        .register_host_selector("_touchHLE_sendAction".to_string(), &mut env.mem);
    let this: id = if is_system_item {
        let key = get_static_str(env, "UISystemItem");
        let item: NSInteger = msg![env; coder decodeIntegerForKey:key];
        msg![env; this initWithBarButtonSystemItem:item target:nil action:action]
    } else if msg![env; coder containsValueForKey:(get_static_str(env, "UIImage"))] {
        let key = get_static_str(env, "UIImage");
        let image: id = msg![env; coder decodeObjectForKey:key];
        msg![env; this initWithImage:image style:style target:nil action:action]
    } else {
        let key = get_static_str(env, "UITitle");
        let title: id = msg![env; coder decodeObjectForKey:key];
        msg![env; this initWithTitle:title style:style target:nil action:action]
    };
    // The nib connects the target and action afterwards.
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).action = None;
    this
}

- (CGFloat)width {
    env.objc.borrow::<UIBarButtonItemHostObject>(this).width
}

- (())setWidth:(CGFloat)width {
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).width = width;
}

- (CGSize)sizeThatFits:(CGSize)size {
    let host = env.objc.borrow::<UIBarButtonItemHostObject>(this);
    let label = host.label;
    let custom_view = host.custom_view;
    if label != nil {
        let label_size: CGSize = msg![env; label sizeThatFits:size];
        // 10pt either side of the title, as on iPhone OS 3.
        CGSize {
            width: label_size.width + 20.0,
            height: size.height,
        }
    } else if custom_view != nil {
        // Custom views keep their own size.
        let bounds: CGRect = msg![env; custom_view bounds];
        bounds.size
    } else {
        CGSize { width: 0.0, height: size.height }
    }
}

- (SEL)action {
    match env.objc.borrow::<UIBarButtonItemHostObject>(this).action {
        Some(sel) => sel,
        None => {
            log!("Warning: UIBarButtonItem has no action set!");
            env.objc.lookup_selector("undefinedSelector").unwrap()
        }
    }
}

- (())setAction:(SEL)action {
    env.objc.borrow_mut::<UIBarButtonItemHostObject>(this).action = Some(action);
}

- (())dealloc {
    let UIBarButtonItemHostObject {
        superclass,
        style: _,
        target,
        action: _,
        system_item: _,
        custom_view,
        label,
        image,
        image_view: _,
        width: _,
    } = std::mem::take(env.objc.borrow_mut(this));
    release(env, image);

    log_dbg!(
        "dealloc [(UIBarButtonItem*){:?} title {:?}, target {:?}, custom_view {:?}, label {:?}]",
        this, superclass.title, target, custom_view, label
    );

    release(env, superclass.title);
    release(env, custom_view);
    msg_super![env; this dealloc]
}

@end

};
