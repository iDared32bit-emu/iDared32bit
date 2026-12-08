/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UITableViewCell`.
//!
//! An optional image, then the text label, and in the styles other than the
//! default one a detail label too. Fonts, colours and spacing are from memory
//! of iPhone OS 3, not measured. Accessory types aren't drawn yet.

use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::get_static_str;
use crate::frameworks::foundation::NSInteger;
use crate::frameworks::uikit::ui_font::{UITextAlignmentCenter, UITextAlignmentRight};
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_class, msg_super, nil, objc_classes, release,
    retain, ClassExports, NSZonePtr,
};
use crate::Environment;

pub type UITableViewCellStyle = NSInteger;
const UITableViewCellStyleDefault: UITableViewCellStyle = 0;
/// Detail at the right, in blue.
const UITableViewCellStyleValue1: UITableViewCellStyle = 1;
/// A small blue right-aligned title, then the detail.
const UITableViewCellStyleValue2: UITableViewCellStyle = 2;
/// Detail under the title, in grey.
const UITableViewCellStyleSubtitle: UITableViewCellStyle = 3;

type UITableViewCellAccessoryType = NSInteger;
const UITableViewCellAccessoryNone: UITableViewCellAccessoryType = 0;

type UITableViewCellSelectionStyle = NSInteger;
const UITableViewCellSelectionStyleNone: UITableViewCellSelectionStyle = 0;
const UITableViewCellSelectionStyleBlue: UITableViewCellSelectionStyle = 1;

pub type UITableViewCellEditingStyle = NSInteger;
pub const UITableViewCellEditingStyleNone: UITableViewCellEditingStyle = 0;
pub const UITableViewCellEditingStyleDelete: UITableViewCellEditingStyle = 1;
pub const UITableViewCellEditingStyleInsert: UITableViewCellEditingStyle = 2;

/// The default height of a row.
pub const DEFAULT_ROW_HEIGHT: CGFloat = 44.0;

/// How far the content moves right while editing, to make room for the
/// delete or insert control. Taps left of this are on the control.
pub const EDITING_INDENT: CGFloat = 32.0;
const EDITING_CONTROL_SIZE: CGFloat = 22.0;
const DELETE_BUTTON_SIZE: CGSize = CGSize {
    width: 64.0,
    height: 30.0,
};
const DELETE_BUTTON_MARGIN: CGFloat = 8.0;

/// Where the Delete button is, in a cell's co-ordinates.
pub fn delete_button_rect(bounds: CGRect) -> CGRect {
    CGRect {
        origin: CGPoint {
            x: bounds.size.width - DELETE_BUTTON_SIZE.width - DELETE_BUTTON_MARGIN,
            y: ((bounds.size.height - DELETE_BUTTON_SIZE.height) / 2.0).round(),
        },
        size: DELETE_BUTTON_SIZE,
    }
}

pub struct UITableViewCellHostObject {
    superclass: super::UIViewHostObject,
    /// These views are strong references.
    content_view: id,
    text_label: id,
    /// nil in the default style.
    detail_text_label: id,
    style: UITableViewCellStyle,
    /// Made when first asked for.
    image_view: id,
    background_view: id,
    selected_background_view: id,
    /// `NSString*`
    reuse_identifier: id,
    accessory_type: UITableViewCellAccessoryType,
    /// Shown at the right instead of the accessory type. Strong reference.
    accessory_view: id,
    selection_style: UITableViewCellSelectionStyle,
    selected: bool,
    highlighted: bool,
    editing: bool,
    editing_style: UITableViewCellEditingStyle,
    showing_delete_confirmation: bool,
    /// The editing control (a circle with bars in it) and the Delete
    /// button, made when first needed. Strong references.
    editing_control: id,
    delete_button: id,
}
impl_HostObject_with_superclass!(UITableViewCellHostObject);
impl Default for UITableViewCellHostObject {
    fn default() -> Self {
        UITableViewCellHostObject {
            superclass: Default::default(),
            content_view: nil,
            text_label: nil,
            detail_text_label: nil,
            style: UITableViewCellStyleDefault,
            image_view: nil,
            background_view: nil,
            selected_background_view: nil,
            reuse_identifier: nil,
            accessory_type: UITableViewCellAccessoryNone,
            accessory_view: nil,
            selection_style: UITableViewCellSelectionStyleBlue,
            selected: false,
            highlighted: false,
            editing: false,
            editing_style: UITableViewCellEditingStyleDelete,
            showing_delete_confirmation: false,
            editing_control: nil,
            delete_button: nil,
        }
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UITableViewCell: UIView

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UITableViewCellHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

// Deprecated in iPhone OS 3.0, but older games use it. As there, it calls
// the newer one (some games' cells override it to call that on super).
- (id)initWithFrame:(CGRect)frame
    reuseIdentifier:(id)reuse_identifier { // NSString*
    let this: id = msg![env; this initWithStyle:UITableViewCellStyleDefault
                                reuseIdentifier:reuse_identifier];
    () = msg![env; this setFrame:frame];
    this
}

- (id)initWithStyle:(UITableViewCellStyle)style
    reuseIdentifier:(id)reuse_identifier { // NSString*
    let style = if (UITableViewCellStyleDefault..=UITableViewCellStyleSubtitle).contains(&style) {
        style
    } else {
        log!("UITableViewCell style {} is unknown, using the default style", style);
        UITableViewCellStyleDefault
    };
    let frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize { width: 320.0, height: DEFAULT_ROW_HEIGHT },
    };
    let this: id = msg_super![env; this initWithFrame:frame];
    let reuse_identifier: id = msg![env; reuse_identifier copy];

    let bounds: CGRect = msg![env; this bounds];
    let selected_background_view: id = msg_class![env; UIView alloc];
    let selected_background_view: id =
        msg![env; selected_background_view initWithFrame:bounds];
    let blue: id = msg_class![env; UIColor colorWithRed:(0.02 as CGFloat)
                                                  green:(0.45 as CGFloat)
                                                   blue:(0.88 as CGFloat)
                                                  alpha:(1.0 as CGFloat)];
    () = msg![env; selected_background_view setBackgroundColor:blue];
    () = msg![env; selected_background_view setHidden:true];
    () = msg![env; this addSubview:selected_background_view];

    let content_view: id = msg_class![env; UIView alloc];
    let content_view: id = msg![env; content_view initWithFrame:bounds];
    let clear: id = msg_class![env; UIColor clearColor];
    () = msg![env; content_view setBackgroundColor:clear];
    () = msg![env; this addSubview:content_view];

    let white: id = msg_class![env; UIColor whiteColor];
    let make_label = |env: &mut Environment, bold, size: CGFloat, color: id| {
        let label: id = msg_class![env; UILabel new];
        let font: id = if bold {
            msg_class![env; UIFont boldSystemFontOfSize:size]
        } else {
            msg_class![env; UIFont systemFontOfSize:size]
        };
        () = msg![env; label setFont:font];
        if color != nil {
            () = msg![env; label setTextColor:color];
        }
        () = msg![env; label setBackgroundColor:clear];
        () = msg![env; label setHighlightedTextColor:white];
        () = msg![env; content_view addSubview:label];
        label
    };
    let blue = color(env, 0.22, 0.33, 0.53);
    let (text_label, detail_text_label) = match style {
        UITableViewCellStyleValue1 => (
            make_label(env, true, 17.0, nil),
            make_label(env, false, 17.0, blue),
        ),
        UITableViewCellStyleValue2 => {
            let title_blue = color(env, 0.32, 0.4, 0.57);
            let text_label = make_label(env, true, 12.0, title_blue);
            () = msg![env; text_label setTextAlignment:UITextAlignmentRight];
            (text_label, make_label(env, true, 15.0, nil))
        }
        UITableViewCellStyleSubtitle => {
            let gray: id = msg_class![env; UIColor grayColor];
            (
                make_label(env, true, 18.0, nil),
                make_label(env, false, 14.0, gray),
            )
        }
        _ => (make_label(env, true, 20.0, nil), nil),
    };
    if style == UITableViewCellStyleValue1 {
        () = msg![env; detail_text_label setTextAlignment:UITextAlignmentRight];
    }

    let host = env.objc.borrow_mut::<UITableViewCellHostObject>(this);
    host.content_view = content_view;
    host.text_label = text_label;
    host.detail_text_label = detail_text_label;
    host.style = style;
    host.selected_background_view = selected_background_view;
    host.reuse_identifier = reuse_identifier;
    this
}

- (())dealloc {
    let &UITableViewCellHostObject {
        content_view,
        text_label,
        detail_text_label,
        image_view,
        background_view,
        selected_background_view,
        reuse_identifier,
        editing_control,
        delete_button,
        accessory_view,
        ..
    } = env.objc.borrow(this);
    release(env, accessory_view);
    release(env, editing_control);
    release(env, delete_button);
    release(env, content_view);
    release(env, text_label);
    release(env, detail_text_label);
    release(env, image_view);
    release(env, background_view);
    release(env, selected_background_view);
    release(env, reuse_identifier);
    msg_super![env; this dealloc]
}

- (id)reuseIdentifier {
    env.objc.borrow::<UITableViewCellHostObject>(this).reuse_identifier
}
- (())prepareForReuse {
    () = msg![env; this setSelected:false animated:false];
    () = msg![env; this setHighlighted:false animated:false];
}

- (id)contentView {
    env.objc.borrow::<UITableViewCellHostObject>(this).content_view
}
- (id)textLabel {
    env.objc.borrow::<UITableViewCellHostObject>(this).text_label
}
- (id)detailTextLabel {
    env.objc.borrow::<UITableViewCellHostObject>(this).detail_text_label
}
- (id)imageView {
    let image_view = env.objc.borrow::<UITableViewCellHostObject>(this).image_view;
    if image_view != nil {
        return image_view;
    }
    let image_view: id = msg_class![env; UIImageView new];
    let content_view: id = msg![env; this contentView];
    () = msg![env; content_view addSubview:image_view];
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).image_view = image_view;
    () = msg![env; this setNeedsLayout];
    image_view
}

- (id)backgroundView {
    env.objc.borrow::<UITableViewCellHostObject>(this).background_view
}
- (())setBackgroundView:(id)view { // UIView*
    let old = env.objc.borrow::<UITableViewCellHostObject>(this).background_view;
    if old == view {
        return;
    }
    () = msg![env; old removeFromSuperview];
    release(env, old);
    let view: id = msg![env; view retain];
    if view != nil {
        // Behind everything else.
        () = msg![env; this insertSubview:view atIndex:0i32];
    }
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).background_view = view;
    () = msg![env; this setNeedsLayout];
}

- (id)selectedBackgroundView {
    env.objc.borrow::<UITableViewCellHostObject>(this).selected_background_view
}
- (())setSelectedBackgroundView:(id)view { // UIView*
    let old = env.objc.borrow::<UITableViewCellHostObject>(this).selected_background_view;
    if old == view {
        return;
    }
    () = msg![env; old removeFromSuperview];
    release(env, old);
    let view: id = msg![env; view retain];
    if view != nil {
        // Behind the content, in front of the background view.
        let content_view: id = msg![env; this contentView];
        () = msg![env; this insertSubview:view belowSubview:content_view];
    }
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).selected_background_view = view;
    () = msg![env; this _touchHLE_updateSelection];
}

// The deprecated text properties are the text label's.
- (id)text {
    let label: id = msg![env; this textLabel];
    msg![env; label text]
}
- (())setText:(id)text { // NSString*
    let label: id = msg![env; this textLabel];
    () = msg![env; label setText:text];
}
- (id)font {
    let label: id = msg![env; this textLabel];
    msg![env; label font]
}
- (())setFont:(id)font { // UIFont*
    let label: id = msg![env; this textLabel];
    () = msg![env; label setFont:font];
}
- (id)textColor {
    let label: id = msg![env; this textLabel];
    msg![env; label textColor]
}
- (())setTextColor:(id)color { // UIColor*
    let label: id = msg![env; this textLabel];
    () = msg![env; label setTextColor:color];
}
- (id)image {
    let image_view: id = msg![env; this imageView];
    msg![env; image_view image]
}
- (())setImage:(id)image { // UIImage*
    let image_view: id = msg![env; this imageView];
    () = msg![env; image_view setImage:image];
    () = msg![env; this setNeedsLayout];
}

- (UITableViewCellAccessoryType)accessoryType {
    env.objc.borrow::<UITableViewCellHostObject>(this).accessory_type
}
- (())setAccessoryType:(UITableViewCellAccessoryType)accessory_type {
    if accessory_type != UITableViewCellAccessoryNone {
        log!("TODO: UITableViewCell accessory {} isn't drawn", accessory_type);
    }
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).accessory_type = accessory_type;
}

- (id)accessoryView {
    env.objc.borrow::<UITableViewCellHostObject>(this).accessory_view
}
- (())setAccessoryView:(id)view { // UIView*
    retain(env, view);
    let old = std::mem::replace(
        &mut env.objc.borrow_mut::<UITableViewCellHostObject>(this).accessory_view,
        view,
    );
    if old != nil {
        let superview: id = msg![env; old superview];
        if superview == this {
            () = msg![env; old removeFromSuperview];
        }
        release(env, old);
    }
    if view != nil {
        () = msg![env; this addSubview:view];
    }
    () = msg![env; this setNeedsLayout];
}

- (UITableViewCellSelectionStyle)selectionStyle {
    env.objc.borrow::<UITableViewCellHostObject>(this).selection_style
}
- (())setSelectionStyle:(UITableViewCellSelectionStyle)style {
    if style > UITableViewCellSelectionStyleBlue {
        log!("TODO: UITableViewCell selection style {}, using blue", style);
    }
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).selection_style = style;
    () = msg![env; this _touchHLE_updateSelection];
}

- (bool)isSelected {
    env.objc.borrow::<UITableViewCellHostObject>(this).selected
}
- (())setSelected:(bool)selected {
    () = msg![env; this setSelected:selected animated:false];
}
- (())setSelected:(bool)selected animated:(bool)_animated {
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).selected = selected;
    () = msg![env; this _touchHLE_updateSelection];
}
- (bool)isHighlighted {
    env.objc.borrow::<UITableViewCellHostObject>(this).highlighted
}
- (())setHighlighted:(bool)highlighted {
    () = msg![env; this setHighlighted:highlighted animated:false];
}
- (())setHighlighted:(bool)highlighted animated:(bool)_animated {
    env.objc.borrow_mut::<UITableViewCellHostObject>(this).highlighted = highlighted;
    () = msg![env; this _touchHLE_updateSelection];
}

- (bool)isEditing {
    env.objc.borrow::<UITableViewCellHostObject>(this).editing
}
- (())setEditing:(bool)editing {
    () = msg![env; this setEditing:editing animated:false];
}
// Changes straight away, even when animated.
- (())setEditing:(bool)editing animated:(bool)_animated {
    let host = env.objc.borrow_mut::<UITableViewCellHostObject>(this);
    if host.editing == editing {
        return;
    }
    host.editing = editing;
    () = msg![env; this setNeedsLayout];
}
- (UITableViewCellEditingStyle)editingStyle {
    env.objc.borrow::<UITableViewCellHostObject>(this).editing_style
}
- (bool)showingDeleteConfirmation {
    env.objc.borrow::<UITableViewCellHostObject>(this).showing_delete_confirmation
}
// The table view decides these.
- (())_touchHLE_setEditingStyle:(UITableViewCellEditingStyle)style {
    let host = env.objc.borrow_mut::<UITableViewCellHostObject>(this);
    if host.editing_style == style {
        return;
    }
    host.editing_style = style;
    () = msg![env; this setNeedsLayout];
}
- (())_touchHLE_setShowingDeleteConfirmation:(bool)showing {
    let host = env.objc.borrow_mut::<UITableViewCellHostObject>(this);
    if host.showing_delete_confirmation == showing {
        return;
    }
    host.showing_delete_confirmation = showing;
    () = msg![env; this setNeedsLayout];
}

// Shows the selected background and highlighted text while the cell is
// selected or highlighted.
- (())_touchHLE_updateSelection {
    let &UITableViewCellHostObject {
        text_label,
        selected_background_view,
        selection_style,
        selected,
        highlighted,
        ..
    } = env.objc.borrow(this);
    let shown = (selected || highlighted) && selection_style != UITableViewCellSelectionStyleNone;
    () = msg![env; selected_background_view setHidden:(!shown)];
    () = msg![env; text_label setHighlighted:shown];
}

- (())layoutSubviews {
    let bounds: CGRect = msg![env; this bounds];
    let &UITableViewCellHostObject {
        content_view,
        text_label,
        image_view,
        background_view,
        selected_background_view,
        ..
    } = env.objc.borrow(this);
    if background_view != nil {
        () = msg![env; background_view setFrame:bounds];
    }
    () = msg![env; selected_background_view setFrame:bounds];

    // While editing, the content moves over for the editing control.
    let editing = env.objc.borrow::<UITableViewCellHostObject>(this).editing;
    let indent = if editing { EDITING_INDENT } else { 0.0 };
    // The accessory view sits at the right, 10pt in, and the content stops
    // 10pt before it.
    let accessory_view = env.objc.borrow::<UITableViewCellHostObject>(this).accessory_view;
    let mut accessory_space = 0.0;
    if accessory_view != nil {
        let mut frame: CGRect = msg![env; accessory_view frame];
        frame.origin = CGPoint {
            x: bounds.origin.x + bounds.size.width - 10.0 - frame.size.width,
            y: bounds.origin.y + ((bounds.size.height - frame.size.height) / 2.0).round(),
        };
        () = msg![env; accessory_view setFrame:frame];
        accessory_space = frame.size.width + 20.0;
    }
    let content_frame = CGRect {
        origin: CGPoint {
            x: bounds.origin.x + indent,
            y: bounds.origin.y,
        },
        size: CGSize {
            width: (bounds.size.width - indent - accessory_space).max(0.0),
            height: bounds.size.height,
        },
    };
    () = msg![env; content_view setFrame:content_frame];
    layout_editing_views(env, this, bounds);

    // The image is at the left, centred vertically, then the text.
    let mut text_x: CGFloat = 10.0;
    if image_view != nil {
        let image: id = msg![env; image_view image];
        if image != nil {
            let size: CGSize = msg![env; image size];
            let frame = CGRect {
                origin: CGPoint {
                    x: 10.0,
                    y: ((bounds.size.height - size.height) / 2.0).round(),
                },
                size,
            };
            () = msg![env; image_view setFrame:frame];
            text_x += size.width + 10.0;
        }
    }
    let width = (content_frame.size.width - text_x - 10.0).max(0.0);
    let height = bounds.size.height;
    let &UITableViewCellHostObject { detail_text_label, style, .. } = env.objc.borrow(this);
    let rect = |x: CGFloat, y: CGFloat, width: CGFloat, height: CGFloat| CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width: width.max(0.0), height },
    };
    let fitted = |env: &mut Environment, label: id| -> CGSize {
        let max = CGSize { width, height };
        msg![env; label sizeThatFits:max]
    };
    match style {
        UITableViewCellStyleValue1 => {
            // The detail at the right, the title taking what's left.
            let detail = fitted(env, detail_text_label).width.min(width);
            let frame = rect(text_x + width - detail, 0.0, detail, height);
            () = msg![env; detail_text_label setFrame:frame];
            let frame = rect(text_x, 0.0, width - detail - 10.0, height);
            () = msg![env; text_label setFrame:frame];
        }
        UITableViewCellStyleValue2 => {
            // A fixed column for the title, then the detail.
            let title_width = 67.0;
            let frame = rect(text_x, 0.0, title_width, height);
            () = msg![env; text_label setFrame:frame];
            let x = text_x + title_width + 6.0;
            let frame = rect(x, 0.0, width - title_width - 6.0, height);
            () = msg![env; detail_text_label setFrame:frame];
        }
        UITableViewCellStyleSubtitle => {
            // Both lines, centred together.
            let title = fitted(env, text_label).height;
            let detail = fitted(env, detail_text_label).height;
            let top = ((height - title - detail) / 2.0).round();
            let frame = rect(text_x, top, width, title);
            () = msg![env; text_label setFrame:frame];
            let frame = rect(text_x, top + title, width, detail);
            () = msg![env; detail_text_label setFrame:frame];
        }
        _ => {
            let frame = rect(text_x, 0.0, width, height);
            () = msg![env; text_label setFrame:frame];
        }
    }
}

@end

};

fn color(env: &mut Environment, r: CGFloat, g: CGFloat, b: CGFloat) -> id {
    msg_class![env; UIColor colorWithRed:r green:g blue:b alpha:(1.0 as CGFloat)]
}

/// A plain view that taps go through (to the table view).
fn make_view(env: &mut Environment, frame: CGRect, background: id) -> id {
    let view: id = msg_class![env; UIView alloc];
    let view: id = msg![env; view initWithFrame:frame];
    () = msg![env; view setBackgroundColor:background];
    () = msg![env; view setUserInteractionEnabled:false];
    view
}

/// The editing control: a red circle with a minus to delete (turned upright
/// while the Delete button shows), or a green one with a plus to insert.
fn make_editing_control(env: &mut Environment) -> id {
    let size = EDITING_CONTROL_SIZE;
    let frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: size,
            height: size,
        },
    };
    let control = make_view(env, frame, nil);
    let layer: id = msg![env; control layer];
    () = msg![env; layer setCornerRadius:(size / 2.0)];
    let white: id = msg_class![env; UIColor whiteColor];
    let (long, short) = (12.0, 3.0);
    for (tag, width, height) in [(1, long, short), (2, short, long)] {
        let bar_frame = CGRect {
            origin: CGPoint {
                x: (size - width) / 2.0,
                y: (size - height) / 2.0,
            },
            size: CGSize { width, height },
        };
        let bar = make_view(env, bar_frame, white);
        () = msg![env; bar setTag:(tag as NSInteger)];
        () = msg![env; control addSubview:bar];
        release(env, bar);
    }
    control
}

fn make_delete_button(env: &mut Environment) -> id {
    let red = color(env, 0.86, 0.13, 0.13);
    let frame = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: DELETE_BUTTON_SIZE,
    };
    let button = make_view(env, frame, red);
    let layer: id = msg![env; button layer];
    () = msg![env; layer setCornerRadius:(6.0 as CGFloat)];
    let label: id = msg_class![env; UILabel alloc];
    let label: id = msg![env; label initWithFrame:frame];
    let title = get_static_str(env, "Delete");
    () = msg![env; label setText:title];
    let font: id = msg_class![env; UIFont boldSystemFontOfSize:(15.0 as CGFloat)];
    () = msg![env; label setFont:font];
    let white: id = msg_class![env; UIColor whiteColor];
    () = msg![env; label setTextColor:white];
    let clear: id = msg_class![env; UIColor clearColor];
    () = msg![env; label setBackgroundColor:clear];
    () = msg![env; label setTextAlignment:UITextAlignmentCenter];
    () = msg![env; button addSubview:label];
    release(env, label);
    button
}

fn layout_editing_views(env: &mut Environment, this: id, bounds: CGRect) {
    let &UITableViewCellHostObject {
        editing,
        editing_style,
        showing_delete_confirmation,
        mut editing_control,
        mut delete_button,
        ..
    } = env.objc.borrow(this);

    let show_control = editing && editing_style != UITableViewCellEditingStyleNone;
    if show_control && editing_control == nil {
        editing_control = make_editing_control(env);
        () = msg![env; this addSubview:editing_control];
        env.objc
            .borrow_mut::<UITableViewCellHostObject>(this)
            .editing_control = editing_control;
    }
    if editing_control != nil {
        () = msg![env; editing_control setHidden:(!show_control)];
        let insert = editing_style == UITableViewCellEditingStyleInsert;
        let background = if insert {
            color(env, 0.2, 0.7, 0.2)
        } else {
            color(env, 0.86, 0.13, 0.13)
        };
        () = msg![env; editing_control setBackgroundColor:background];
        let horizontal: id = msg![env; editing_control viewWithTag:(1 as NSInteger)];
        let vertical: id = msg![env; editing_control viewWithTag:(2 as NSInteger)];
        () = msg![env; horizontal setHidden:(!insert && showing_delete_confirmation)];
        () = msg![env; vertical setHidden:(!insert && !showing_delete_confirmation)];
        let frame = CGRect {
            origin: CGPoint {
                x: ((EDITING_INDENT - EDITING_CONTROL_SIZE) / 2.0).round(),
                y: ((bounds.size.height - EDITING_CONTROL_SIZE) / 2.0).round(),
            },
            size: CGSize {
                width: EDITING_CONTROL_SIZE,
                height: EDITING_CONTROL_SIZE,
            },
        };
        () = msg![env; editing_control setFrame:frame];
        () = msg![env; this bringSubviewToFront:editing_control];
    }

    if showing_delete_confirmation && delete_button == nil {
        delete_button = make_delete_button(env);
        () = msg![env; this addSubview:delete_button];
        env.objc
            .borrow_mut::<UITableViewCellHostObject>(this)
            .delete_button = delete_button;
    }
    if delete_button != nil {
        () = msg![env; delete_button setHidden:(!showing_delete_confirmation)];
        () = msg![env; delete_button setFrame:(delete_button_rect(bounds))];
        () = msg![env; this bringSubviewToFront:delete_button];
    }
}
