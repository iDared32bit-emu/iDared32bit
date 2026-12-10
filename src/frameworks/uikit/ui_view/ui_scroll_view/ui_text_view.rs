/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UITextView`.

use crate::dyld::{ConstantExports, HostConstant};
use crate::frameworks::core_graphics::cg_context::CGContextSetRGBFillColor;
use crate::frameworks::core_graphics::cg_geometry::CGPointZero;
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::{from_rust_string, get_static_str, to_rust_string};
use crate::frameworks::foundation::{NSInteger, NSRange, NSUInteger};
use crate::frameworks::uikit::ui_color;
use crate::frameworks::uikit::ui_font::{
    break_lines_with_font, UILineBreakModeTailTruncation, UILineBreakModeWordWrap, UITextAlignment,
    UITextAlignmentLeft,
};
use crate::frameworks::uikit::ui_graphics::UIGraphicsGetCurrentContext;
use crate::frameworks::uikit::ui_view::ui_control::ui_text_field::{
    UIKeyboardAppearance, UIKeyboardType, UIReturnKeyType, UITextAutocapitalizationType,
    UITextAutocorrectionType,
};
use crate::frameworks::uikit::ui_view::ui_window::{
    keyboard_user_info, UIKeyboardDidHideNotification, UIKeyboardDidShowNotification,
    UIKeyboardWillHideNotification, UIKeyboardWillShowNotification,
};
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_class, msg_send, msg_super, nil, objc_classes,
    release, retain, todo_objc_setter, ClassExports, NSZonePtr, SEL,
};
use crate::Environment;

type UIDataDetectorTypes = NSUInteger;

const UITextViewTextDidBeginEditingNotification: &str = "UITextViewTextDidBeginEditingNotification";
const UITextViewTextDidChangeNotification: &str = "UITextViewTextDidChangeNotification";
const UITextViewTextDidEndEditingNotification: &str = "UITextViewTextDidEndEditingNotification";

/// `NSNotificationName` values.
pub const CONSTANTS: ConstantExports = &[
    (
        "_UITextViewTextDidBeginEditingNotification",
        HostConstant::NSString(UITextViewTextDidBeginEditingNotification),
    ),
    (
        "_UITextViewTextDidChangeNotification",
        HostConstant::NSString(UITextViewTextDidChangeNotification),
    ),
    (
        "_UITextViewTextDidEndEditingNotification",
        HostConstant::NSString(UITextViewTextDidEndEditingNotification),
    ),
];

pub struct UITextViewHostObject {
    superclass: super::UIScrollViewHostObject,
    editable: bool,
    editing: bool,
    /// The cursor or selection: location and length.
    selected_range: (NSUInteger, NSUInteger),
    /// `NSString*`
    text: id,
    /// `UIFont*`
    font: id,
    /// `UIColor*`
    text_color: id,
    text_alignment: UITextAlignment,
}
impl_HostObject_with_superclass!(UITextViewHostObject);
impl Default for UITextViewHostObject {
    fn default() -> Self {
        UITextViewHostObject {
            superclass: Default::default(),
            // Text views are editable unless told otherwise.
            editable: true,
            editing: false,
            selected_range: (0, 0),
            font: nil,
            text: nil,
            text_color: nil,
            text_alignment: UITextAlignmentLeft,
        }
    }
}

// Update contentOffset and contentSize when anything that potentially affects
// contentSize like font and text change.
fn update_scroll(env: &mut Environment, this: id) {
    let bounds: CGRect = msg![env; this bounds];
    let bound_size = bounds.size;
    let font: id = msg![env; this font];
    let text: id = msg![env; this text];

    // Calculate our new contentSize: as wide as the view, as tall as the
    // text needs, so long text can scroll.
    let max_size = CGSize {
        width: bound_size.width,
        height: CGFloat::MAX,
    };
    let calculated_size: CGSize = msg![env; text sizeWithFont:font constrainedToSize:max_size];
    () = msg![env; this setContentSize:calculated_size];

    // Reset contentOffset if we have now gone out of bounds of contentSize,
    // otherwise ignore.
    let current_content_offset: CGPoint = msg![env; this contentOffset];
    if current_content_offset.x > calculated_size.width - bounds.size.width
        || current_content_offset.y > calculated_size.height - bounds.size.height
    {
        () = msg![env; this setContentOffset:(CGPoint { x: 0.0, y: 0.0 })];
    }
}
pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UITextView: UIScrollView

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UITextViewHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithFrame:(CGRect)frame {
    let this: id = msg_super![env; this initWithFrame:frame];
    // TODO: refactor to a common init with `initWithCoder:`
    // These aren't redundant, the setters fetch the real defaults.
    () = msg![env; this setFont:nil];
    () = msg![env; this setTextColor:nil];
    this
}

- (id)initWithCoder:(id)coder {
    let this: id = msg_super![env; this initWithCoder:coder];
    // A missing font or colour gets the default from the setter.
    for (key, setter) in [
        ("UIFont", "setFont:"),
        ("UITextColor", "setTextColor:"),
        ("UIText", "setText:"),
    ] {
        let key = get_static_str(env, key);
        let value: id = msg![env; coder decodeObjectForKey:key];
        let sel = env.objc.register_host_selector(setter.to_string(), &mut env.mem);
        () = msg_send(env, (this, sel, value));
    }
    let key = get_static_str(env, "UITextAlignment");
    let alignment: NSInteger = msg![env; coder decodeIntegerForKey:key];
    () = msg![env; this setTextAlignment:alignment];
    let key = get_static_str(env, "UIEditable");
    // Text views are editable unless the nib says otherwise.
    let editable: bool = if msg![env; coder containsValueForKey:key] {
        msg![env; coder decodeBoolForKey:key]
    } else {
        true
    };
    () = msg![env; this setEditable:editable];
    this
}

- (())dealloc {
    let UITextViewHostObject {
        superclass: _,
        editable: _,
        editing: _,
        selected_range: _,
        font,
        text,
        text_color,
        text_alignment: _
    } = std::mem::take(env.objc.borrow_mut(this));

    release(env, font);
    release(env, text_color);
    release(env, text);
    msg_super![env; this dealloc]
}

- (id)text {
    env.objc.borrow::<UITextViewHostObject>(this).text
}
- (())setText:(id)new_text { // NSString*
    let hostobj  = env.objc.borrow_mut::<UITextViewHostObject>(this);
    let old_text = std::mem::replace(&mut hostobj.text, new_text);
    retain(env, new_text);
    release(env, old_text);
    // The cursor goes to the end, as on iOS.
    let length = text_length(env, this);
    env.objc.borrow_mut::<UITextViewHostObject>(this).selected_range = (length, 0);
    update_scroll(env,this);
    () = msg![env; this setNeedsDisplay];
}

- (id)textColor {
    env.objc.borrow::<UITextViewHostObject>(this).text_color
}
- (())setTextColor:(id)new_text_color { // UIColor*
    let new_text_color: id = if new_text_color == nil {
        msg_class![env; UIColor blackColor]
    } else {
        new_text_color
    };

    let hostobj  = env.objc.borrow_mut::<UITextViewHostObject>(this);
    let old_text_color = std::mem::replace(&mut hostobj.text_color, new_text_color);
    retain(env, new_text_color);
    release(env, old_text_color);
    () = msg![env; this setNeedsDisplay];
}

- (UITextAlignment)textAlignment {
    env.objc.borrow::<UITextViewHostObject>(this).text_alignment
}
- (())setTextAlignment:(UITextAlignment)new_text_alignment {
    env.objc.borrow_mut::<UITextViewHostObject>(this).text_alignment = new_text_alignment;
    () = msg![env; this setNeedsDisplay];
}

- (id)font {
    env.objc.borrow::<UITextViewHostObject>(this).font
}
- (())setFont:(id)new_font { // UIFont*
    let new_font: id = if new_font == nil {
        // reset to default
        let size: CGFloat = 17.0;
        msg_class![env; UIFont systemFontOfSize:size]
    } else {
        new_font
    };

    let hostobj  = env.objc.borrow_mut::<UITextViewHostObject>(this);
    let old_font = std::mem::replace(&mut hostobj.font, new_font);
    retain(env, new_font);
    release(env, old_font);
    update_scroll(env,this);
    () = msg![env; this setNeedsDisplay];
}

- (())flashScrollIndicators {
    // TODO
}

- (NSRange)selectedRange {
    let (location, length) = env.objc.borrow::<UITextViewHostObject>(this).selected_range;
    NSRange { location, length }
}
- (())setSelectedRange:(NSRange)range {
    let text_length = text_length(env, this);
    let location = range.location.min(text_length);
    let length = range.length.min(text_length - location);
    env.objc.borrow_mut::<UITextViewHostObject>(this).selected_range = (location, length);
}

- (bool)isEditable {
    env.objc.borrow::<UITextViewHostObject>(this).editable
}
- (())setEditable:(bool)editable {
    env.objc.borrow_mut::<UITextViewHostObject>(this).editable = editable;
}

// UIResponder implementation

- (bool)canBecomeFirstResponder {
    env.objc.borrow::<UITextViewHostObject>(this).editable
}
- (bool)isFirstResponder {
    env.objc.borrow::<UITextViewHostObject>(this).editing
}

- (bool)becomeFirstResponder {
    let host = env.objc.borrow::<UITextViewHostObject>(this);
    if host.editing {
        return true;
    }
    if !host.editable || !delegate_allows(env, this, "textViewShouldBeginEditing:") {
        return false;
    }
    let previous = env.framework_state.uikit.ui_responder.first_responder;
    if previous != nil && !msg![env; previous resignFirstResponder] {
        return false;
    }

    post(env, this, UIKeyboardWillShowNotification);
    env.framework_state.uikit.ui_responder.first_responder = this;
    env.on_parent_stack_in_coroutine(|window, _| window.start_text_input());
    post(env, this, UIKeyboardDidShowNotification);

    env.objc.borrow_mut::<UITextViewHostObject>(this).editing = true;
    tell_delegate(env, this, "textViewDidBeginEditing:");
    post(env, this, UITextViewTextDidBeginEditingNotification);
    true
}

- (bool)resignFirstResponder {
    if !env.objc.borrow::<UITextViewHostObject>(this).editing {
        return true;
    }
    if !delegate_allows(env, this, "textViewShouldEndEditing:") {
        return false;
    }

    post(env, this, UIKeyboardWillHideNotification);
    env.framework_state.uikit.ui_responder.first_responder = nil;
    env.on_parent_stack_in_coroutine(|window, _| window.stop_text_input());
    post(env, this, UIKeyboardDidHideNotification);

    env.objc.borrow_mut::<UITextViewHostObject>(this).editing = false;
    tell_delegate(env, this, "textViewDidEndEditing:");
    post(env, this, UITextViewTextDidEndEditingNotification);
    true
}

// A tap (not a scroll) on an editable text view starts editing.
- (())touchesEnded:(id)touches // NSSet* of UITouch*
         withEvent:(id)event { // UIEvent*
    let dragging: bool = msg![env; this isDragging];
    () = msg_super![env; this touchesEnded:touches withEvent:event];
    if !dragging {
        let _: bool = msg![env; this becomeFirstResponder];
    }
}

- (())scrollRangeToVisible:(NSRange)range {
    let &mut UITextViewHostObject {
        font,
        text,
        ..
    } = env.objc.borrow_mut(this);

    if range.location > msg![env; text length] {
        return;
    }

    let bounds: CGRect = msg![env; this bounds];
    let bound_size = bounds.size;

    let text = to_rust_string(env, text);

    let lines = break_lines_with_font(env, font, &text, Some((bound_size, UILineBreakModeWordWrap)));

    let mut line_count = 0;
    let mut current_position = 0;

    for (_, line) in lines {
        current_position += line.len();

        if let Some(offset) = text[current_position..].find(|c: char| !c.is_whitespace()) {
            current_position += offset;
        } else {
            current_position = text.len();
        }

        if range.location <= current_position as u32 {
            break;
        }

        line_count += 1;
    }

    let line_height: CGFloat = msg![env; font lineHeight];
    let leading: CGFloat = msg![env; font leading];

    let height_to_range_start = (line_count + 1) as f32 * line_height - leading;

    let content_offset: CGPoint = msg![env; this contentOffset];

    if height_to_range_start - line_height < content_offset.y {
        let new_scroll_y = CGPoint {x: 0.0, y: line_count as f32 * line_height};
        () = msg![env; this setContentOffset:new_scroll_y];
    }
    else if height_to_range_start > content_offset.y + bound_size.height {
        let new_scroll_y = CGPoint {x: 0.0, y: height_to_range_start- bound_size.height};
        () = msg![env; this setContentOffset:new_scroll_y];
    }

    update_scroll(env, this);
}

// UITextInputTraits implementation. SDL's keyboard is always lowercase with
// no autocorrection, whatever the game asks for.
- (())setAutocapitalizationType:(UITextAutocapitalizationType)type_ {
    todo_objc_setter!(this, type_);
}
- (())setAutocorrectionType:(UITextAutocorrectionType)type_ {
    todo_objc_setter!(this, type_);
}
- (())setReturnKeyType:(UIReturnKeyType)type_ {
    todo_objc_setter!(this, type_);
}
- (())setKeyboardAppearance:(UIKeyboardAppearance)appearance {
    todo_objc_setter!(this, appearance);
}
- (())setKeyboardType:(UIKeyboardType)type_ {
    todo_objc_setter!(this, type_);
}
- (())setEnablesReturnKeyAutomatically:(bool)enables {
    todo_objc_setter!(this, enables);
}

- (())setDataDetectorTypes:(UIDataDetectorTypes)types {
    todo_objc_setter!(this, types);
}

- (())drawRect:(CGRect)_rect {
    let bounds: CGRect = msg![env; this bounds];
    let context = UIGraphicsGetCurrentContext(env);

    let &mut UITextViewHostObject {
        superclass: _,
        editable: _,
        editing: _,
        selected_range: _,
        font,
        text,
        text_color,
        text_alignment
    } = env.objc.borrow_mut(this);

    let (r, g, b, a) = ui_color::get_rgba(&env.objc, text_color);
    CGContextSetRGBFillColor(env, context, r, g, b, a);

    let content_offset: CGPoint = msg![env; this contentOffset];
    let rect = CGRect {
        origin: CGPointZero,
        // If size is not expanded by the offset,
        // the text is rendered truncated.
        size: CGSize {
            width: bounds.size.width + content_offset.x,
            height: bounds.size.height + content_offset.y,
        }
    };

    log_dbg!("UItextView text rendering in rect {:?}", rect);
    let _size: CGSize = msg![env; text drawInRect:rect
                                         withFont:font
                                    lineBreakMode:UILineBreakModeTailTruncation
                                        alignment:text_alignment];
}

@end

};

fn post(env: &mut Environment, this: id, name: &'static str) {
    let center: id = msg_class![env; NSNotificationCenter defaultCenter];
    let info = keyboard_user_info(env, name);
    let name = get_static_str(env, name);
    () = msg![env; center postNotificationName:name object:this userInfo:info];
}

fn delegate_sel(env: &mut Environment, this: id, name: &str) -> Option<(id, SEL)> {
    let delegate: id = msg![env; this delegate];
    let sel = env
        .objc
        .register_host_selector(name.to_string(), &mut env.mem);
    let responds: bool = delegate != nil && msg![env; delegate respondsToSelector:sel];
    responds.then_some((delegate, sel))
}

fn delegate_allows(env: &mut Environment, this: id, name: &str) -> bool {
    match delegate_sel(env, this, name) {
        Some((delegate, sel)) => msg_send(env, (delegate, sel, this)),
        None => true,
    }
}

fn tell_delegate(env: &mut Environment, this: id, name: &str) {
    if let Some((delegate, sel)) = delegate_sel(env, this, name) {
        () = msg_send(env, (delegate, sel, this));
    }
}

/// Replaces `range` of the text with what the user typed, if the delegate
/// lets it, as the keyboard does.
fn edit(env: &mut Environment, this: id, range: NSRange, replacement: id) {
    let location = range.location;
    let sel = "textView:shouldChangeTextInRange:replacementText:";
    if let Some((delegate, sel)) = delegate_sel(env, this, sel) {
        let copy = NSRange { ..range };
        let allowed: bool = msg_send(env, (delegate, sel, this, copy, replacement));
        if !allowed {
            return;
        }
    }
    let mut text: id = msg![env; this text];
    if text == nil {
        text = get_static_str(env, "");
    }
    let new_text: id = msg![env; text stringByReplacingCharactersInRange:range
                                                             withString:replacement];
    () = msg![env; this setText:new_text];
    let replacement_length: NSUInteger = msg![env; replacement length];
    let cursor = location + replacement_length;
    env.objc
        .borrow_mut::<UITextViewHostObject>(this)
        .selected_range = (cursor, 0);
    tell_delegate(env, this, "textViewDidChange:");
    post(env, this, UITextViewTextDidChangeNotification);
}

fn text_length(env: &mut Environment, this: id) -> NSUInteger {
    let text: id = msg![env; this text];
    if text == nil {
        0
    } else {
        msg![env; text length]
    }
}

/// Typed text replaces the selection. Return types a newline, as on iOS.
pub fn handle_text(env: &mut Environment, this: id, text: String) {
    let (location, length) = env.objc.borrow::<UITextViewHostObject>(this).selected_range;
    let text = from_rust_string(env, text);
    edit(env, this, NSRange { location, length }, text);
    release(env, text);
}

/// Deletes the selection, or else the character before the cursor.
pub fn handle_backspace(env: &mut Environment, this: id) {
    let range = match env.objc.borrow::<UITextViewHostObject>(this).selected_range {
        (0, 0) => return,
        (location, 0) => NSRange {
            location: location - 1,
            length: 1,
        },
        (location, length) => NSRange { location, length },
    };
    let empty = get_static_str(env, "");
    edit(env, this, range, empty);
}
