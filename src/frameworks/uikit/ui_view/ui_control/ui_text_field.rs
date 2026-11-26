/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UITextField`.
//!
//! Useful resources:
//! - [UITextFieldDelegate overview](https://developer.apple.com/documentation/uikit/uitextfielddelegate?language=objc)

use super::{
    send_actions, UIControlEventEditingChanged, UIControlEventEditingDidBegin,
    UIControlEventEditingDidEnd, UIControlEventEditingDidEndOnExit,
};
use crate::dyld::{ConstantExports, HostConstant};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect};
use crate::frameworks::foundation::{ns_string, NSInteger, NSRange, NSUInteger};
use crate::frameworks::uikit::ui_font::{UITextAlignment, UITextAlignmentLeft};
use crate::frameworks::uikit::ui_view::ui_toolbar::{
    draw_text_field_border, UITextBorderStyleLine, UITextBorderStyleNone,
};
use crate::frameworks::uikit::ui_view::ui_window::{
    UIKeyboardDidHideNotification, UIKeyboardDidShowNotification, UIKeyboardWillHideNotification,
    UIKeyboardWillShowNotification,
};
use crate::impl_HostObject_with_superclass;
use crate::objc::{
    id, msg, msg_class, msg_super, nil, objc_classes, release, todo_objc_setter, ClassExports,
    NSZonePtr, SEL,
};
use crate::Environment;

pub type UIKeyboardAppearance = NSInteger;
pub type UIKeyboardType = NSInteger;
pub type UIReturnKeyType = NSInteger;
pub type UITextAutocapitalizationType = NSInteger;
pub type UITextAutocorrectionType = NSInteger;

const UITextFieldTextDidChangeNotification: &str = "UITextFieldTextDidChangeNotification";

/// `NSNotificationName` values.
pub const CONSTANTS: ConstantExports = &[(
    "_UITextFieldTextDidChangeNotification",
    HostConstant::NSString(UITextFieldTextDidChangeNotification),
)];

struct UITextFieldHostObject {
    superclass: super::UIControlHostObject,
    delegate: id,
    editing: bool,
    text_label: id,
    /// Shown in grey while there's no text.
    placeholder_label: id,
    border_style: NSInteger,
    autocapitalization_type: UITextAutocapitalizationType,
    keyboard_type: UIKeyboardType,
    return_key_type: UIReturnKeyType,
}
impl_HostObject_with_superclass!(UITextFieldHostObject);
impl Default for UITextFieldHostObject {
    fn default() -> Self {
        UITextFieldHostObject {
            superclass: Default::default(),
            delegate: nil,
            editing: false,
            text_label: nil,
            placeholder_label: nil,
            border_style: UITextBorderStyleNone,
            autocapitalization_type: 0,
            keyboard_type: 0,
            return_key_type: 0,
        }
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UITextField: UIControl

// TODO: additional rendering (e.g. placeholder, border, clear button, etc.)
// TODO: more properties
// TODO: notifications

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UITextFieldHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithFrame:(CGRect)frame {
    let this: id = msg_super![env; this initWithFrame:frame];

    () = msg![env; this setOpaque:true];
    let bg_color: id = msg_class![env; UIColor whiteColor];
    () = msg![env; this setBackgroundColor:bg_color];

    let text_label: id = msg_class![env; UILabel new];
    () = msg![env; text_label setBackgroundColor:bg_color];
    () = msg![env; text_label setTextAlignment:UITextAlignmentLeft];

    let text_color: id = msg_class![env; UIColor blackColor];
    () = msg![env; text_label setTextColor:text_color];

    let host_obj = env.objc.borrow_mut::<UITextFieldHostObject>(this);
    host_obj.text_label = text_label;

    () = msg![env; this addSubview:text_label];
    add_placeholder_label(env, this);

    this
}

- (id)initWithCoder:(id)coder {
    let this: id = msg_super![env; this initWithCoder: coder];

    // TODO: actual decoding of properties

    let text_label: id = msg_class![env; UILabel new];

    let host_obj = env.objc.borrow_mut::<UITextFieldHostObject>(this);
    host_obj.text_label = text_label;

    () = msg![env; this addSubview:text_label];
    add_placeholder_label(env, this);

    this
}

- (())dealloc {
    let UITextFieldHostObject {
        text_label,
        placeholder_label,
        ..
    } = std::mem::take(env.objc.borrow_mut(this));

    release(env, text_label);
    release(env, placeholder_label);
    msg_super![env; this dealloc]
}

- (())layoutSubviews {
    let host = env.objc.borrow::<UITextFieldHostObject>(this);
    let (text_label, placeholder_label) = (host.text_label, host.placeholder_label);
    let border_style = host.border_style;
    // The text sits inside the border.
    let inset = match border_style {
        UITextBorderStyleNone => 0.0,
        UITextBorderStyleLine => 2.0,
        _ => 8.0,
    };
    let mut frame: CGRect = msg![env; this bounds];
    frame.origin.x += inset;
    frame.size.width = (frame.size.width - inset * 2.0).max(0.0);

    () = msg![env; text_label setFrame:frame];
    () = msg![env; placeholder_label setFrame:frame];
    draw_text_field_border(env, this, border_style);
}

- (id)text {
    let text_label = env.objc.borrow_mut::<UITextFieldHostObject>(this).text_label;
    msg![env; text_label text]
}
- (())setText:(id)text { // NSString*
    let text_label = env.objc.borrow_mut::<UITextFieldHostObject>(this).text_label;
    () = msg![env; text_label setText:text];
    update_placeholder(env, this);
}

- (())setTextColor:(id)color { // UIColor*
    let text_label = env.objc.borrow_mut::<UITextFieldHostObject>(this).text_label;
    msg![env; text_label setTextColor:color]
}

- (())setTextAlignment:(UITextAlignment)text_alignment {
    let host = env.objc.borrow::<UITextFieldHostObject>(this);
    for label in [host.text_label, host.placeholder_label] {
        () = msg![env; label setTextAlignment:text_alignment];
    }
}

- (())setFont:(id)new_font { // UIFont*
    let host = env.objc.borrow::<UITextFieldHostObject>(this);
    for label in [host.text_label, host.placeholder_label] {
        () = msg![env; label setFont:new_font];
    }
}

- (())setMinimumFontSize:(CGFloat)size {
    let text_label = env.objc.borrow_mut::<UITextFieldHostObject>(this).text_label;
    () = msg![env; text_label setMinimumFontSize:size];
}

- (())setAdjustsFontSizeToFitWidth:(bool)adjusts {
    // TODO: shrink the text to fit
    todo_objc_setter!(this, adjusts);
}

- (())setClearsOnBeginEditing:(bool)clear {
    todo_objc_setter!(this, clear);
}

- (())setClearButtonMode:(NSInteger)mode {
    todo_objc_setter!(this, mode);
}

- (())setSecureTextEntry:(bool)secure {
    todo_objc_setter!(this, secure);
}

- (id)placeholder {
    let placeholder_label = env.objc.borrow::<UITextFieldHostObject>(this).placeholder_label;
    msg![env; placeholder_label text]
}
- (())setPlaceholder:(id)placeholder { // NSString*
    let placeholder_label = env.objc.borrow::<UITextFieldHostObject>(this).placeholder_label;
    () = msg![env; placeholder_label setText:placeholder];
    update_placeholder(env, this);
}

- (())setPosition:(CGPoint)position {
    todo_objc_setter!(this, position);
}

// weak/non-retaining
- (())setDelegate:(id)delegate { // something implementing UITextFieldDelegate
    log_dbg!("setDelegate:{:?}", delegate);
    let host_object = env.objc.borrow_mut::<UITextFieldHostObject>(this);
    host_object.delegate = delegate;
}
- (id)delegate {
    env.objc.borrow::<UITextFieldHostObject>(this).delegate
}

// UITextInputTraits implementation. Types are kept for their getters, but
// SDL's keyboard doesn't change with them.
- (UITextAutocapitalizationType)autocapitalizationType {
    env.objc.borrow::<UITextFieldHostObject>(this).autocapitalization_type
}
- (())setAutocapitalizationType:(UITextAutocapitalizationType)type_ {
    let host = env.objc.borrow_mut::<UITextFieldHostObject>(this);
    host.autocapitalization_type = type_;
}
- (())setAutocorrectionType:(UITextAutocorrectionType)type_ {
    todo_objc_setter!(this, type_);
}
- (UIReturnKeyType)returnKeyType {
    env.objc.borrow::<UITextFieldHostObject>(this).return_key_type
}
- (())setReturnKeyType:(UIReturnKeyType)type_ {
    env.objc.borrow_mut::<UITextFieldHostObject>(this).return_key_type = type_;
}
- (())setKeyboardAppearance:(UIKeyboardAppearance)appearance {
    todo_objc_setter!(this, appearance);
}
- (UIKeyboardType)keyboardType {
    env.objc.borrow::<UITextFieldHostObject>(this).keyboard_type
}
- (())setKeyboardType:(UIKeyboardType)type_ {
    env.objc.borrow_mut::<UITextFieldHostObject>(this).keyboard_type = type_;
}
- (NSInteger)borderStyle {
    env.objc.borrow::<UITextFieldHostObject>(this).border_style
}
- (())setBorderStyle:(NSInteger)style {
    env.objc.borrow_mut::<UITextFieldHostObject>(this).border_style = style;
    // A border is drawn as the layer's image; without one, there's none.
    let layer: id = msg![env; this layer];
    () = msg![env; layer setContents:nil];
    if style != UITextBorderStyleNone {
        let clear: id = msg_class![env; UIColor clearColor];
        () = msg![env; this setBackgroundColor:clear];
        let text_label = env.objc.borrow::<UITextFieldHostObject>(this).text_label;
        () = msg![env; text_label setBackgroundColor:clear];
        () = msg![env; this setOpaque:false];
    }
    () = msg![env; this setNeedsLayout];
}
- (())setEnablesReturnKeyAutomatically:(bool)enables {
    todo_objc_setter!(this, enables);
}

- (())touchesBegan:(id)_touches // NSSet* of UITouch*
         withEvent:(id)_event { // UIEvent*
    let _: bool = msg![env; this becomeFirstResponder];
}

- (bool)isEditing {
    env.objc.borrow::<UITextFieldHostObject>(this).editing
}

- (bool)becomeFirstResponder {
    log_dbg!("becomeFirstResponder");

    if env.objc.borrow::<UITextFieldHostObject>(this).editing {
        return true;
    }

    let delegate: id = env.objc.borrow::<UITextFieldHostObject>(this).delegate;
    let sel: SEL = env.objc.register_host_selector("textFieldShouldBeginEditing:".to_string(), &mut env.mem);
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if delegate != nil && responds && !msg![env; delegate textFieldShouldBeginEditing:this] {
        return false;
    }

    // If text is nil, it becomes an empty string
    // on becoming the first responder.
    // This behaviour was validated on the Aspen Simulator
    let text_label = env
        .objc
        .borrow_mut::<UITextFieldHostObject>(this)
        .text_label;
    let curr_text: id = msg![env; text_label text];
    if curr_text == nil {
        let empty = ns_string::get_static_str(env, "");
        () = msg![env; text_label setText:empty];
    }
    update_placeholder(env, this);

    let center: id = msg_class![env; NSNotificationCenter defaultCenter];
    let name = ns_string::get_static_str(env, UIKeyboardWillShowNotification);
    // TODO: userInfo
    let _: () = msg![env; center postNotificationName:name object:this userInfo:nil];

    env.framework_state.uikit.ui_responder.first_responder = this;
    env.on_parent_stack_in_coroutine(|window, _| window.start_text_input());

    let name = ns_string::get_static_str(env, UIKeyboardDidShowNotification);
    // TODO: userInfo
    let _: () = msg![env; center postNotificationName:name object:this userInfo:nil];

    // TODO: is it the right spot?
    env.objc.borrow_mut::<UITextFieldHostObject>(this).editing = true;

    let sel: SEL = env.objc.register_host_selector("textFieldDidBeginEditing:".to_string(), &mut env.mem);
    if msg![env; delegate respondsToSelector:sel] {
        () = msg![env; delegate textFieldDidBeginEditing:this];
    }
    send_actions(env, this, nil, UIControlEventEditingDidBegin);

    true
}

- (bool)resignFirstResponder {
    log_dbg!("resignFirstResponder");

    if !env.objc.borrow::<UITextFieldHostObject>(this).editing {
        return true;
    }

    let delegate: id = env.objc.borrow::<UITextFieldHostObject>(this).delegate;
    let sel: SEL = env.objc.register_host_selector("textFieldShouldEndEditing:".to_string(), &mut env.mem);
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if delegate != nil && responds && !msg![env; delegate textFieldShouldEndEditing:this] {
        return false;
    }

    let center: id = msg_class![env; NSNotificationCenter defaultCenter];
    let name = ns_string::get_static_str(env, UIKeyboardWillHideNotification);
    // TODO: userInfo
    let _: () = msg![env; center postNotificationName:name object:this userInfo:nil];

    env.framework_state.uikit.ui_responder.first_responder = nil;
    env.on_parent_stack_in_coroutine(|window, _| window.stop_text_input());

    let name = ns_string::get_static_str(env, UIKeyboardDidHideNotification);
    // TODO: userInfo
    let _: () = msg![env; center postNotificationName:name object:this userInfo:nil];

    // TODO: is it the right spot?
    env.objc.borrow_mut::<UITextFieldHostObject>(this).editing = false;

    let sel: SEL = env.objc.register_host_selector("textFieldDidEndEditing:".to_string(), &mut env.mem);
    if msg![env; delegate respondsToSelector:sel] {
        () = msg![env; delegate textFieldDidEndEditing:this];
    }
    send_actions(env, this, nil, UIControlEventEditingDidEnd);

    true
}

@end

};

/// The placeholder label, behind the text, in iPhone OS's grey.
fn add_placeholder_label(env: &mut Environment, this: id) {
    let label: id = msg_class![env; UILabel new];
    let clear: id = msg_class![env; UIColor clearColor];
    () = msg![env; label setBackgroundColor:clear];
    let grey: id = msg_class![env; UIColor colorWithWhite:(0.7 as CGFloat) alpha:(1.0 as CGFloat)];
    () = msg![env; label setTextColor:grey];
    let text_label = env.objc.borrow::<UITextFieldHostObject>(this).text_label;
    let font: id = msg![env; text_label font];
    () = msg![env; label setFont:font];
    () = msg![env; this insertSubview:label belowSubview:text_label];
    env.objc
        .borrow_mut::<UITextFieldHostObject>(this)
        .placeholder_label = label;
}

/// Shows the placeholder only while there's no text.
fn update_placeholder(env: &mut Environment, this: id) {
    let host = env.objc.borrow::<UITextFieldHostObject>(this);
    let (text_label, placeholder_label) = (host.text_label, host.placeholder_label);
    let text: id = msg![env; text_label text];
    let empty = text == nil || {
        let length: NSUInteger = msg![env; text length];
        length == 0
    };
    () = msg![env; placeholder_label setHidden:(!empty)];
}

pub fn handle_text(env: &mut Environment, text_field: id, text: String) {
    log_dbg!("Calling handle_text for {:?} with '{}'", text_field, text);
    let txt = ns_string::from_rust_string(env, text);
    let txt_len: NSUInteger = msg![env; txt length];
    assert_eq!(txt_len, 1);

    let text_label = env
        .objc
        .borrow_mut::<UITextFieldHostObject>(text_field)
        .text_label;
    let mut curr_text = msg![env; text_label text];
    if curr_text == nil {
        curr_text = ns_string::get_static_str(env, "");
    }
    log_dbg!(
        "handle_text, curr_text: {}",
        ns_string::to_rust_string(env, curr_text)
    );

    let len = msg![env; curr_text length];
    let range = NSRange {
        location: len,
        length: 0,
    };

    let delegate: id = env
        .objc
        .borrow::<UITextFieldHostObject>(text_field)
        .delegate;
    let sel: SEL = env.objc.register_host_selector(
        "textField:shouldChangeCharactersInRange:replacementString:".to_string(),
        &mut env.mem,
    );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    let should = delegate == nil
        || !responds
        || msg![env; delegate textField:text_field shouldChangeCharactersInRange:range replacementString:txt];
    if should {
        let new_text: id = msg![env; curr_text stringByAppendingString:txt];
        log_dbg!(
            "handle_text, new_text: {}",
            ns_string::to_rust_string(env, new_text)
        );
        // TODO: refactor this to proper update() method
        () = msg![env; text_label setText:new_text];
        () = msg![env; text_field setNeedsDisplay];
        release(env, new_text);
        update_placeholder(env, text_field);
        text_did_change(env, text_field);
    }
    release(env, txt);
}

pub fn handle_backspace(env: &mut Environment, text_field: id) {
    log_dbg!("Calling handle_backspace for {:?}", text_field);
    let text_label = env
        .objc
        .borrow_mut::<UITextFieldHostObject>(text_field)
        .text_label;
    let curr_text: id = msg![env; text_label text];

    let len: NSUInteger = msg![env; curr_text length];
    if len == 0 {
        return;
    }
    let range = NSRange {
        location: len - 1,
        length: 1,
    };
    let empty = ns_string::get_static_str(env, "");

    let delegate: id = env
        .objc
        .borrow::<UITextFieldHostObject>(text_field)
        .delegate;
    let sel: SEL = env.objc.register_host_selector(
        "textField:shouldChangeCharactersInRange:replacementString:".to_string(),
        &mut env.mem,
    );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    let should = delegate == nil
        || !responds
        || msg![env; delegate textField:text_field shouldChangeCharactersInRange:range replacementString:empty];
    if should {
        // Autoreleased, so not released here.
        let new_text: id = msg![env; curr_text substringToIndex:(len-1)];
        log_dbg!(
            "handle_backspace, new_text: {}",
            ns_string::to_rust_string(env, new_text)
        );
        // TODO: refactor this to proper update() method
        () = msg![env; text_label setText:new_text];
        () = msg![env; text_field setNeedsDisplay];
        update_placeholder(env, text_field);
        text_did_change(env, text_field);
    }
}

/// Like on iOS, only edits by the user (not setText:) notify.
fn text_did_change(env: &mut Environment, text_field: id) {
    send_actions(env, text_field, nil, UIControlEventEditingChanged);
    let center: id = msg_class![env; NSNotificationCenter defaultCenter];
    let name = ns_string::get_static_str(env, UITextFieldTextDidChangeNotification);
    // TODO: userInfo
    let _: () = msg![env; center postNotificationName:name object:text_field userInfo:nil];
}

pub fn handle_return(env: &mut Environment, text_field: id) {
    log_dbg!("Calling handle_return for {:?}", text_field);
    let delegate: id = env
        .objc
        .borrow::<UITextFieldHostObject>(text_field)
        .delegate;
    let sel: SEL = env
        .objc
        .register_host_selector("textFieldShouldReturn:".to_string(), &mut env.mem);
    let should = !msg![env; delegate respondsToSelector:sel]
        || msg![env; delegate textFieldShouldReturn:text_field];
    // As on iOS, the keyboard is hidden if anything handles the event.
    if should && send_actions(env, text_field, nil, UIControlEventEditingDidEndOnExit) {
        let _: bool = msg![env; text_field resignFirstResponder];
    }
}
