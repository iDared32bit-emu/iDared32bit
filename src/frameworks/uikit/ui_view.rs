/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIView`.
//!
//! Useful resources:
//! - Apple's [View Programming Guide for iOS](https://developer.apple.com/library/archive/documentation/WindowsViews/Conceptual/ViewPG_iPhoneOS/Introduction/Introduction.html)

pub mod ui_action_sheet;
pub mod ui_alert_view;
pub mod ui_control;
pub mod ui_image_view;
pub mod ui_label;
pub mod ui_navigation_bar;
pub mod ui_page_control;
pub mod ui_picker_view;
pub mod ui_progress_view;
pub mod ui_scroll_view;
pub mod ui_table_view_cell;
pub mod ui_toolbar;
pub mod ui_web_view;
pub mod ui_window;

use core::panic;

use super::ui_graphics::{UIGraphicsPopContext, UIGraphicsPushContext};
use crate::frameworks::core_animation::ca_animation::{
    kCAFillModeBackwards, kCATransitionFromBottom, kCATransitionFromLeft, kCATransitionFromRight,
    kCATransitionFromTop, kCATransitionMoveIn, kCATransitionOglFlip, kCATransitionReveal,
    CAMediaTimingFillMode,
};
use crate::frameworks::core_animation::ca_layer::{
    drawing_rect, set_contents_gravity, ContentsGravity,
};
use crate::frameworks::core_animation::ca_media_timing_function::{
    kCAMediaTimingFunctionEaseIn, kCAMediaTimingFunctionEaseInEaseOut,
    kCAMediaTimingFunctionEaseOut, kCAMediaTimingFunctionLinear,
};
use crate::frameworks::core_animation::ca_transaction;
use crate::frameworks::core_animation::CACurrentMediaTime;
use crate::frameworks::core_foundation::time::CFTimeInterval;
use crate::frameworks::core_graphics::cg_affine_transform::CGAffineTransform;
use crate::frameworks::core_graphics::cg_color::CGColorRef;
use crate::frameworks::core_graphics::cg_context::{CGContextClearRect, CGContextRef};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::{from_rust_string, get_static_str, to_rust_string};
use crate::frameworks::foundation::{ns_array, NSInteger, NSTimeInterval, NSUInteger};
use crate::mem::{ConstVoidPtr, GuestUSize};
use crate::objc::{
    autorelease, id, msg, msg_class, msg_send, nil, objc_classes, release, retain, Class,
    ClassExports, HostObject, NSZonePtr, ObjC, SEL,
};
use crate::Environment;

// Internal keys used to store UIView animation parameters in the wrapped
// CATransaction created by beginAnimations, set by the various setAnimation*
// methods, and later read by commitAnimations.
const touchHLE_kCATransactionAnimationId: &str = "_touchHLE_kCATransactionAnimationId";
const touchHLE_kCATransactionAnimationContext: &str = "_touchHLE_kCATransactionAnimationContext";
const touchHLE_kCATransactionAnimationDelay: &str = "_touchHLE_kCATransactionAnimationDelay";
const touchHLE_kCATransactionAnimationRepeatCount: &str =
    "_touchHLE_kCATransactionAnimationRepeatCount";
const touchHLE_kCATransactionAnimationRepeatAutoreverses: &str =
    "_touchHLE_kCATransactionAnimationRepeatAutoreverses";
const touchHLE_kCATransactionAnimationDelegate: &str = "_touchHLE_kCATransactionAnimationDelegate";
const touchHLE_kCATransactionAnimationWillStartSelector: &str =
    "_touchHLE_kCATransactionAnimationWillStartSelector";
const touchHLE_kCATransactionAnimationDidStopSelector: &str =
    "_touchHLE_kCATransactionAnimationDidStopSelector";
pub const touchHLE_kCATransactionAnimationBeginsFromCurrentState: &str =
    "_touchHLE_kCATransactionAnimationBeginsFromCurrentState";
const touchHLE_kCATransactionAnimationTransition: &str =
    "_touchHLE_kCATransactionAnimationTransition";
const touchHLE_kCATransactionAnimationTransitionView: &str =
    "_touchHLE_kCATransactionAnimationTransitionView";

type UIViewAnimationCurve = NSInteger;
const UIViewAnimationCurveEaseInOut: UIViewAnimationCurve = 0;
const UIViewAnimationCurveEaseIn: UIViewAnimationCurve = 1;
const UIViewAnimationCurveEaseOut: UIViewAnimationCurve = 2;
const UIViewAnimationCurveLinear: UIViewAnimationCurve = 3;

type UIViewAnimationTransition = NSInteger;
const UIViewAnimationTransitionNone: UIViewAnimationTransition = 0;
const UIViewAnimationTransitionFlipFromLeft: UIViewAnimationTransition = 1;
const UIViewAnimationTransitionFlipFromRight: UIViewAnimationTransition = 2;
const UIViewAnimationTransitionCurlUp: UIViewAnimationTransition = 3;
const UIViewAnimationTransitionCurlDown: UIViewAnimationTransition = 4;

#[derive(Default)]
pub struct State {
    /// List of views for internal purposes. Non-retaining!
    pub(super) views: Vec<id>,
    pub ui_window: ui_window::State,
    pub animation_block_count: usize,
    /// Set by `+[UIView setAnimationsEnabled:NO]`.
    pub animations_disabled: bool,
}

pub struct UIViewHostObject {
    /// CALayer or subclass.
    layer: id,
    /// Subviews in back-to-front order. These are strong references.
    subviews: Vec<id>,
    /// The superview. This is a weak reference.
    superview: id,
    /// The view controller that controls this view. This is a weak reference
    view_controller: id,
    tag: NSInteger,
    clears_context_before_drawing: bool,
    user_interaction_enabled: bool,
    multiple_touch_enabled: bool,
    /// Whether `layoutSubviews` should be called before the next frame.
    needs_layout: bool,
    autoresizing_mask: UIViewAutoresizing,
    autoresizes_subviews: bool,
    content_mode: UIViewContentMode,
    /// Retained.
    gesture_recognizers: Vec<id>,
}
impl HostObject for UIViewHostObject {}

/// A view's gesture recognizers.
pub fn gesture_recognizers(env: &Environment, view: id) -> Vec<id> {
    env.objc
        .borrow::<UIViewHostObject>(view)
        .gesture_recognizers
        .clone()
}

type UIViewAutoresizing = NSUInteger;
const UIViewAutoresizingNone: UIViewAutoresizing = 0;
const UIViewAutoresizingFlexibleLeftMargin: UIViewAutoresizing = 1 << 0;
const UIViewAutoresizingFlexibleWidth: UIViewAutoresizing = 1 << 1;
const UIViewAutoresizingFlexibleRightMargin: UIViewAutoresizing = 1 << 2;
const UIViewAutoresizingFlexibleTopMargin: UIViewAutoresizing = 1 << 3;
const UIViewAutoresizingFlexibleHeight: UIViewAutoresizing = 1 << 4;
const UIViewAutoresizingFlexibleBottomMargin: UIViewAutoresizing = 1 << 5;

type UIViewContentMode = NSInteger;
const UIViewContentModeScaleToFill: UIViewContentMode = 0;
const UIViewContentModeRedraw: UIViewContentMode = 3;

/// How a content mode places a layer's contents.
fn contents_gravity(mode: UIViewContentMode) -> ContentsGravity {
    match mode {
        1 => ContentsGravity::ResizeAspect,
        2 => ContentsGravity::ResizeAspectFill,
        4 => ContentsGravity::Center,
        5 => ContentsGravity::Top,
        6 => ContentsGravity::Bottom,
        7 => ContentsGravity::Left,
        8 => ContentsGravity::Right,
        9 => ContentsGravity::TopLeft,
        10 => ContentsGravity::TopRight,
        11 => ContentsGravity::BottomLeft,
        12 => ContentsGravity::BottomRight,
        // Scale to fill and redraw.
        _ => ContentsGravity::Resize,
    }
}

impl Default for UIViewHostObject {
    fn default() -> UIViewHostObject {
        // The Default trait is implemented so subclasses will get the same
        // defaults.
        UIViewHostObject {
            layer: nil,
            subviews: Vec::new(),
            superview: nil,
            view_controller: nil,
            tag: 0,
            clears_context_before_drawing: true,
            user_interaction_enabled: true,
            multiple_touch_enabled: false,
            needs_layout: true,
            autoresizing_mask: UIViewAutoresizingNone,
            autoresizes_subviews: true,
            content_mode: UIViewContentModeScaleToFill,
            gesture_recognizers: Vec::new(),
        }
    }
}

#[derive(Default)]
struct UIViewAnimationDelegateHostObject {
    animation_id: id, // NSString*
    context: ConstVoidPtr,
    delegate: id,
    will_start_selector: Option<SEL>,
    did_stop_selector: Option<SEL>,
    total_animation_count: u32,
    started_animation_count: u32,
    finished_animation_count: u32,
}
impl HostObject for UIViewAnimationDelegateHostObject {}

pub fn set_view_controller(env: &mut Environment, view: id, controller: id) {
    let host_obj = env.objc.borrow_mut::<UIViewHostObject>(view);
    host_obj.view_controller = controller;
}

/// Lay out the views in the windows that need it, as UIKit does before
/// drawing each frame.
pub fn layout_if_needed(env: &mut Environment) {
    let windows = env.framework_state.uikit.ui_view.ui_window.windows.clone();
    for window in windows {
        () = msg![env; window layoutIfNeeded];
    }
}

/// Shared parts of `initWithCoder:` and `initWithFrame:`. These can't call
/// `init`: the subclass may have overridden `init` and will not expect to be
/// called here.
///
/// Do not call this in subclasses of `UIView`.
fn init_common(env: &mut Environment, this: id) -> id {
    let view_class: Class = msg![env; this class];
    let layer_class: Class = msg![env; view_class layerClass];
    let layer: id = msg![env; layer_class layer];

    // CALayer is not opaque by default, but UIView is
    () = msg![env; layer setDelegate:this];
    () = msg![env; layer setOpaque:true];

    env.objc.borrow_mut::<UIViewHostObject>(this).layer = layer;

    env.framework_state.uikit.ui_view.views.push(this);

    // As on iOS, a view that draws itself is drawn when it first appears.
    () = msg![env; this setNeedsDisplay];

    this
}

/// The selector set for a UIView animation, or else `default` if the
/// delegate implements it.
fn animation_selector(
    env: &mut Environment,
    delegate: id,
    key: &'static str,
    default: &str,
) -> Option<SEL> {
    let selector: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, key))];
    if selector != nil {
        let selector = to_rust_string(env, selector);
        return Some(env.objc.lookup_selector(&selector).unwrap());
    }
    let selector = env.objc.lookup_selector(default)?;
    let responds: bool = msg![env; delegate respondsToSelector:selector];
    responds.then_some(selector)
}

/// The window a view is in, or the view itself if it's a window.
fn window_of(env: &mut Environment, view: id) -> id {
    if view == nil {
        return nil;
    }
    let window_class = env.objc.get_known_class("UIWindow", &mut env.mem);
    let class: Class = msg![env; view class];
    if env.objc.class_is_subclass_of(class, window_class) {
        view
    } else {
        msg![env; view window]
    }
}

/// Sends `willMoveToWindow:` or `didMoveToWindow` to a view and all of its
/// subviews, parents first.
fn notify_window_move(env: &mut Environment, view: id, new_window: Option<id>) {
    match new_window {
        Some(window) => () = msg![env; view willMoveToWindow:window],
        None => () = msg![env; view didMoveToWindow],
    }
    let subviews = env.objc.borrow::<UIViewHostObject>(view).subviews.clone();
    for subview in subviews {
        notify_window_move(env, subview, new_window);
    }
}

/// What changes as `view` moves to `new_superview` (nil: removed): whether
/// its superview does, and whether its window does.
struct Move {
    superview_changes: bool,
    window_changes: bool,
}

/// The `will...` notifications, sent before a view moves.
fn will_move(env: &mut Environment, new_superview: id, view: id) -> Move {
    let old_superview = env.objc.borrow::<UIViewHostObject>(view).superview;
    let old_window = window_of(env, view);
    let new_window = window_of(env, new_superview);
    let moving = Move {
        superview_changes: old_superview != new_superview,
        window_changes: old_window != new_window,
    };
    if moving.superview_changes {
        () = msg![env; view willMoveToSuperview:new_superview];
        if old_superview != nil && new_superview != nil {
            () = msg![env; old_superview willRemoveSubview:view];
        }
    }
    if moving.window_changes {
        notify_window_move(env, view, Some(new_window));
    }
    moving
}

/// The `did...` notifications, sent after a view has moved.
fn did_move(env: &mut Environment, new_superview: id, view: id, moving: Move) {
    if moving.superview_changes {
        () = msg![env; view didMoveToSuperview];
    }
    if moving.window_changes {
        notify_window_move(env, view, None);
    }
    if moving.superview_changes && new_superview != nil {
        () = msg![env; new_superview didAddSubview:view];
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIView: UIResponder

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UIViewHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (Class)layerClass {
    env.objc.get_known_class("CALayer", &mut env.mem)
}

+ (bool)areAnimationsEnabled {
    !env.framework_state.uikit.ui_view.animations_disabled
}

+ (())setAnimationsEnabled:(bool)enabled {
    log_dbg!("[UIView setAnimationsEnabled:{}]", enabled);
    env.framework_state.uikit.ui_view.animations_disabled = !enabled;
}

+ (())setAnimationDuration:(NSTimeInterval)duration {
    log_dbg!("[UIView setAnimationDuration:{:?}]", duration);
    () = msg_class![env; CATransaction setAnimationDuration:duration];
}

+ (())setAnimationDelay:(NSTimeInterval)delay {
    log_dbg!("[UIView setAnimationDelay:{:?}]", delay);
    let value: id = msg_class![env; NSNumber numberWithDouble:delay];
    () = msg_class![env; CATransaction setValue:value forKey:(get_static_str(env, touchHLE_kCATransactionAnimationDelay))];
}

+ (())setAnimationCurve:(UIViewAnimationCurve)curve {
    log_dbg!("[UIView setAnimationCurve:{:?}]", curve);
    let timing_function: id = match curve {
        UIViewAnimationCurveEaseInOut => {
            msg_class![env; CAMediaTimingFunction functionWithName:
                (get_static_str(env, kCAMediaTimingFunctionEaseInEaseOut))]
        },
        UIViewAnimationCurveEaseIn => {
            msg_class![env; CAMediaTimingFunction functionWithName:
                (get_static_str(env, kCAMediaTimingFunctionEaseIn))]
        },
        UIViewAnimationCurveEaseOut => {
            msg_class![env; CAMediaTimingFunction functionWithName:
                (get_static_str(env, kCAMediaTimingFunctionEaseOut))]
        },
        UIViewAnimationCurveLinear => {
            msg_class![env; CAMediaTimingFunction functionWithName:
                (get_static_str(env, kCAMediaTimingFunctionLinear))]
        },
        _ => panic!("Unknown UIViewAnimationCurve {:?}", curve),
    };
    () = msg_class![env; CATransaction setAnimationTimingFunction:timing_function];
}

+ (())setAnimationRepeatAutoreverses:(bool)repeat_autoreverses {
    log_dbg!("[UIView setAnimationRepeatAutoreverses:{:?}]", repeat_autoreverses);
    let value: id = msg_class![env; NSNumber numberWithBool:repeat_autoreverses];
    () = msg_class![env; CATransaction setValue:value forKey:(get_static_str(env, touchHLE_kCATransactionAnimationRepeatAutoreverses))];
}

+ (())setAnimationRepeatCount:(f32)repeat_count {
    log_dbg!("[UIView setAnimationRepeatCount:{:?}]", repeat_count);
    assert!(repeat_count >= 0.0);
    let value: id = msg_class![env; NSNumber numberWithFloat:repeat_count];
    () = msg_class![env; CATransaction setValue:value forKey:(get_static_str(env, touchHLE_kCATransactionAnimationRepeatCount))];
}

+ (())setAnimationDelegate:(id)delegate {
    log_dbg!("[UIView setAnimationDelegate:{:?}]", delegate);
    retain(env, delegate);
    () = msg_class![env; CATransaction setValue:delegate forKey:(get_static_str(env, touchHLE_kCATransactionAnimationDelegate))];
}

+ (())setAnimationWillStartSelector:(SEL)selector {
    let selector_str = selector.as_str(&env.mem);
    log_dbg!("[UIView setAnimationWillStartSelector:{:?} ({})]", selector, selector_str);
    let selector_nsstring = from_rust_string(env, selector_str.to_string());
    () = msg_class![env; CATransaction setValue:selector_nsstring forKey:(get_static_str(env, touchHLE_kCATransactionAnimationWillStartSelector))];
}

+ (())setAnimationDidStopSelector:(SEL)selector {
    let selector_str = selector.as_str(&env.mem);
    log_dbg!("[UIView setAnimationDidStopSelector:{:?} ({})]", selector, selector_str);
    let selector_nsstring = from_rust_string(env, selector_str.to_string());
    () = msg_class![env; CATransaction setValue:selector_nsstring forKey:(get_static_str(env, touchHLE_kCATransactionAnimationDidStopSelector))];
}

+ (())setAnimationBeginsFromCurrentState:(bool)from_current {
    log_dbg!("[UIView setAnimationBeginsFromCurrentState:{}]", from_current);
    let value: id = msg_class![env; NSNumber numberWithBool:from_current];
    let key = get_static_str(env, touchHLE_kCATransactionAnimationBeginsFromCurrentState);
    () = msg_class![env; CATransaction setValue:value forKey:key];
}

// The cache flag only changes how fast it draws on iOS.
+ (())setAnimationTransition:(UIViewAnimationTransition)transition
                     forView:(id)view
                       cache:(bool)_cache {
    log_dbg!("[UIView setAnimationTransition:{} forView:{:?}]", transition, view);
    let transition: id = msg_class![env; NSNumber numberWithInteger:transition];
    () = msg_class![env; CATransaction setValue:transition forKey:(get_static_str(env, touchHLE_kCATransactionAnimationTransition))];
    () = msg_class![env; CATransaction setValue:view forKey:(get_static_str(env, touchHLE_kCATransactionAnimationTransitionView))];
}

+ (())beginAnimations:(id)animation_id // NSString*
              context:(ConstVoidPtr)context {
    log_dbg!("[UIView beginAnimations:{:?} context:{:?}]", animation_id, context);
    () = msg_class![env; CATransaction begin];
    () = msg_class![env; CATransaction setValue:animation_id forKey:(get_static_str(env, touchHLE_kCATransactionAnimationId))];
    if !context.is_null() {
        let context: id = msg_class![env; NSNumber numberWithUnsignedInt:(context.to_bits())];
        () = msg_class![env; CATransaction setValue:context forKey:(get_static_str(env, touchHLE_kCATransactionAnimationContext))];
    }
    // Default values
    () = msg_class![env; UIView setAnimationDuration:0.2];
    () = msg_class![env; UIView setAnimationCurve:UIViewAnimationCurveEaseInOut];

    env.framework_state.uikit.ui_view.animation_block_count += 1;
}

+ (())commitAnimations {
    log_dbg!("[UIView commitAnimations]");
    // iPhone OS ignores a commit with no block open.
    if env.framework_state.uikit.ui_view.animation_block_count == 0 {
        log!("[UIView commitAnimations] with no beginAnimations, ignored");
        return;
    }

    add_view_transition(env);
    // TODO: What if there's interleaved UIView animations and CATransactions?
    let animations = ca_transaction::ThreadLocalState::get_current_transaction(env).unwrap().get_animations();
    // A view that isn't in a window isn't drawn, so its changes take effect
    // at once, as on iOS, rather than wait for an animation that never runs.
    let animations: Vec<_> = animations.into_iter().filter(|&(layer, _)| layer_is_in_window(env, layer)).collect();

    let delegate: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationDelegate))];
    if animations.is_empty() && delegate == nil {
        log_dbg!("[UIView commitAnimations] with no animations and no delegate, skipping");
    } else {
        // Even if the animation block is committed with no animations,
        // we still proceed so the delegate gets called
        let animation_delegate = if delegate == nil {
            nil
        } else {
            let animation_delegate = msg_class![env; _touchHLE_UIView_AnimationDelegate new];
            () = msg![env; animation_delegate setDelegate:delegate];
            let animation_id: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationId))];
            () = msg![env; animation_delegate setAnimationId:animation_id];
            let context: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationContext))];
            if context != nil {
                let context: u32 = msg![env; context unsignedIntValue];
                let context: ConstVoidPtr = ConstVoidPtr::from_bits(context as GuestUSize);
                () = msg![env; animation_delegate setContext:context];
            }
            // Like iPhone OS, use these selectors by default if the delegate
            // implements them. Old games rely on that.
            let will_start_selector = animation_selector(
                env,
                delegate,
                touchHLE_kCATransactionAnimationWillStartSelector,
                "animationWillStart:context:",
            );
            if let Some(will_start_selector) = will_start_selector {
                () = msg![env; animation_delegate setWillStartSelector:will_start_selector];
            }
            let did_stop_selector = animation_selector(
                env,
                delegate,
                touchHLE_kCATransactionAnimationDidStopSelector,
                "animationDidStop:finished:context:",
            );
            if let Some(did_stop_selector) = did_stop_selector {
                () = msg![env; animation_delegate setDidStopSelector:did_stop_selector];
            }
            let total_animation_count = animations.len() as u32;
            () = msg![env; animation_delegate setTotalAnimationCount:total_animation_count];
            if total_animation_count == 0 {
                // Nothing to wait for: tell the delegate on the next run
                // loop pass, as if it had all finished.
                let sel = env.objc.lookup_selector("_touchHLE_finishWithoutAnimations").unwrap();
                () = msg![env; animation_delegate performSelector:sel withObject:nil afterDelay:0.0f64];
            }
            animation_delegate
        };
        let delay: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationDelay))];
        let repeat_count: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationRepeatCount))];
        let repeat_autoreverses: id = msg_class![env; CATransaction valueForKey:(get_static_str(env, touchHLE_kCATransactionAnimationRepeatAutoreverses))];
        for (layer, animation) in animations {
            log_dbg!("[UIView commitAnimations] adding animation {:?} to layer {:?}", animation, layer);
            () = msg![env; animation setDelegate:animation_delegate];
            if delay != nil {
                let delay: f32 = msg![env; delay floatValue];
                let begin_time: CFTimeInterval = CACurrentMediaTime(env) + delay as f64;
                () = msg![env; animation setBeginTime:begin_time];
                let fill_mode: CAMediaTimingFillMode = get_static_str(env, kCAFillModeBackwards);
                () = msg![env; animation setFillMode:fill_mode];
            }
            if repeat_count != nil {
                let repeat_count: f32 = msg![env; repeat_count floatValue];
                () = msg![env; animation setRepeatCount:repeat_count];
            }
            if repeat_autoreverses != nil {
                let repeat_autoreverses: bool = msg![env; repeat_autoreverses boolValue];
                () = msg![env; animation setAutoreverses:repeat_autoreverses];
            }
        }
    }

    () = msg_class![env; CATransaction commit];

    env.framework_state.uikit.ui_view.animation_block_count -= 1;
}

// TODO: accessors etc

// initWithCoder: and initWithFrame: are basically UIView's designated
// initializers. init is not, it's a shortcut for the latter.
// Subclasses need to override both.

- (id)init {
    msg![env; this initWithFrame:(<CGRect as Default>::default())]
}

- (id)initWithFrame:(CGRect)frame {
    let this = init_common(env, this);

    () = msg![env; this setFrame:frame];

    log_dbg!(
        "[(UIView*){:?} initWithFrame:{:?}] => bounds {:?}, center {:?}",
        this,
        frame,
        { let bounds: CGRect = msg![env; this bounds]; bounds },
        { let center: CGPoint = msg![env; this center]; center },
    );

    this
}

// NSCoding implementation
- (id)initWithCoder:(id)coder {
    let this = init_common(env, this);

    // TODO: decode the various other UIView properties

    let key_ns_string = get_static_str(env, "UIBounds");
    let bounds: CGRect = msg![env; coder decodeCGRectForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UICenter");
    let center: CGPoint = msg![env; coder decodeCGPointForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIHidden");
    let hidden: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIOpaque");
    let opaque: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIAlpha");
    let alpha: CGFloat = if msg![env; coder containsValueForKey:key_ns_string] {
        msg![env; coder decodeFloatForKey:key_ns_string]
    } else {
        1.0
    };

    let key_ns_string = get_static_str(env, "UIBackgroundColor");
    let bg_color: id = msg![env; coder decodeObjectForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UITag");
    let tag: NSInteger = msg![env; coder decodeIntegerForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIMultipleTouchEnabled");
    let multi_touch_enabled: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIUserInteractionDisabled");
    let user_interaction_disabled: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIClipsToBounds");
    let clips_to_bounds: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIContentMode");
    let content_mode: NSInteger = msg![env; coder decodeIntegerForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UIAutoresizingMask");
    let autoresizing_mask: NSInteger = msg![env; coder decodeIntegerForKey:key_ns_string];
    let autoresizing_mask = autoresizing_mask as UIViewAutoresizing;

    // Nibs only have this when it's on.
    let key_ns_string = get_static_str(env, "UIAutoresizeSubviews");
    let autoresizes_subviews: bool = msg![env; coder decodeBoolForKey:key_ns_string];

    let key_ns_string = get_static_str(env, "UISubviews");
    let subviews: id = msg![env; coder decodeObjectForKey:key_ns_string];
    let subview_count: NSUInteger = msg![env; subviews count];

    log_dbg!(
        "[(UIView*){:?} initWithCoder:{:?}] => bounds {}, center {}, hidden {}, bg color {:?}, tag {}, opaque {}, multi touch enabled {}, {} subviews",
        this,
        coder,
        bounds,
        center,
        hidden,
        bg_color,
        tag,
        opaque,
        multi_touch_enabled,
        subview_count,
    );

    () = msg![env; this setBounds:bounds];
    () = msg![env; this setCenter:center];
    () = msg![env; this setHidden:hidden];
    () = msg![env; this setOpaque:opaque];
    () = msg![env; this setAlpha:alpha];
    () = msg![env; this setBackgroundColor:bg_color];
    () = msg![env; this setTag:tag];
    () = msg![env; this setMultipleTouchEnabled:multi_touch_enabled];
    () = msg![env; this setUserInteractionEnabled:(!user_interaction_disabled)];
    () = msg![env; this setAutoresizingMask:autoresizing_mask];
    () = msg![env; this setContentMode:content_mode];
    () = msg![env; this setClipsToBounds:clips_to_bounds];
    () = msg![env; this setAutoresizesSubviews:autoresizes_subviews];

    for i in 0..subview_count {
        let subview: id = msg![env; subviews objectAtIndex:i];
        () = msg![env; this addSubview:subview];
    }

    this
}

- (NSInteger)tag {
    env.objc.borrow::<UIViewHostObject>(this).tag
}
- (())setTag:(NSInteger)tag {
    env.objc.borrow_mut::<UIViewHostObject>(this).tag = tag;
}

- (id)viewWithTag:(NSInteger)tag {
    let &UIViewHostObject {
        ref subviews,
        tag: view_tag,
        ..
    } = env.objc.borrow(this);
    if view_tag == tag {
        return this;
    }
    // All the descendants are searched, depth-first.
    for view in subviews.clone() {
        let found: id = msg![env; view viewWithTag:tag];
        if found != nil {
            return found;
        }
    }
    nil
}

- (bool)isUserInteractionEnabled {
    env.objc.borrow::<UIViewHostObject>(this).user_interaction_enabled
}
- (())setUserInteractionEnabled:(bool)enabled {
    env.objc.borrow_mut::<UIViewHostObject>(this).user_interaction_enabled = enabled;
}

- (bool)isMultipleTouchEnabled {
    env.objc.borrow::<UIViewHostObject>(this).multiple_touch_enabled
}
- (())setMultipleTouchEnabled:(bool)enabled {
    env.objc.borrow_mut::<UIViewHostObject>(this).multiple_touch_enabled = enabled;
}

- (())setExclusiveTouch:(bool)exclusive {
    log!("TODO: ignoring setExclusiveTouch:{} for view {:?}", exclusive, this);
}

- (())layoutSubviews {
    // On iOS 5.1 and earlier, the default implementation of this method does
    // nothing.
}

- (())setNeedsLayout {
    env.objc.borrow_mut::<UIViewHostObject>(this).needs_layout = true;
}

- (())layoutIfNeeded {
    let host_obj = env.objc.borrow_mut::<UIViewHostObject>(this);
    if std::mem::take(&mut host_obj.needs_layout) {
        () = msg![env; this layoutSubviews];
        // As on iOS, adding subviews while laying out doesn't make the view
        // lay out again (else tables and bars did so every frame).
        env.objc.borrow_mut::<UIViewHostObject>(this).needs_layout = false;
    }
    let subviews = env.objc.borrow::<UIViewHostObject>(this).subviews.clone();
    // Laying out one could remove another.
    for &subview in &subviews {
        retain(env, subview);
    }
    for subview in subviews {
        () = msg![env; subview layoutIfNeeded];
        release(env, subview);
    }
}

- (id)superview {
    env.objc.borrow::<UIViewHostObject>(this).superview
}

// A view counts as a descendant of itself, as in UIKit.
- (bool)isDescendantOfView:(id)view {
    let mut current = this;
    while current != nil {
        if current == view {
            return true;
        }
        current = env.objc.borrow::<UIViewHostObject>(current).superview;
    }
    false
}

- (id)window {
    // Looks up window in the superview hierarchy
    // TODO: cache the result somehow?
    let mut window: id = env.objc.borrow::<UIViewHostObject>(this).superview;
    let window_class = env.objc.get_known_class("UIWindow", &mut env.mem);
    while window != nil {
        let current_class: Class = msg![env; window class];
        log_dbg!("maybe window {:?} curr class {}", window, env.objc.get_class_name(current_class));
        if env.objc.class_is_subclass_of(current_class, window_class) {
            break;
        }
        window = env.objc.borrow::<UIViewHostObject>(window).superview;
    }
    log_dbg!("view {:?} has window {:?}", this, window);
    window
}

- (id)subviews {
    let views = env.objc.borrow::<UIViewHostObject>(this).subviews.clone();
    for view in &views {
        retain(env, *view);
    }
    let subs = ns_array::from_vec(env, views);
    autorelease(env, subs)
}

- (())addSubview:(id)view {
    log_dbg!("[(UIView*){:?} addSubview:{:?}] => ()", this, view);

    if view == nil {
        log_dbg!("Tolerating [(UIView*){:?} addSubview:nil]", this);
        return;
    }

    if env.objc.borrow::<UIViewHostObject>(view).superview == this {
        () = msg![env; this bringSubviewToFront:view];
    } else {
        let moving = will_move(env, this, view);
        retain(env, view);
        () = msg![env; view _touchHLE_removeFromSuperview];
        let subview_obj = env.objc.borrow_mut::<UIViewHostObject>(view);
        subview_obj.superview = this;
        let subview_layer = subview_obj.layer;
        let this_obj = env.objc.borrow_mut::<UIViewHostObject>(this);
        this_obj.subviews.push(view);
        let this_layer = this_obj.layer;
        () = msg![env; this_layer addSublayer:subview_layer];
        did_move(env, this, view, moving);
    }
    () = msg![env; this setNeedsLayout];
    () = msg![env; view setNeedsLayout];
}

- (())insertSubview:(id)view atIndex:(NSInteger)index {
    // Like addSubview:, nil is ignored, as on iOS.
    if view == nil {
        log_dbg!("Tolerating [(UIView*){:?} insertSubview:nil atIndex:]", this);
        return;
    }
    let moving = will_move(env, this, view);
    retain(env, view);
    () = msg![env; view _touchHLE_removeFromSuperview];

    let subview_obj = env.objc.borrow_mut::<UIViewHostObject>(view);
    subview_obj.superview = this;
    let subview_layer = subview_obj.layer;

    let &mut UIViewHostObject {
        ref mut subviews,
        layer: this_layer,
        ..
    } = env.objc.borrow_mut(this);

    // Past the end, it goes on top, as on iOS.
    assert!(index >= 0);
    let index = (index as usize).min(subviews.len());
    subviews.insert(index, view);

    () = msg![env; this_layer insertSublayer:subview_layer atIndex:(index as u32)];
    did_move(env, this, view, moving);
    () = msg![env; this setNeedsLayout];
    () = msg![env; view setNeedsLayout];
}

- (())insertSubview:(id)view belowSubview:(id)sibling {
    if view == nil {
        log_dbg!("Tolerating [(UIView*){:?} insertSubview:nil belowSubview:]", this);
        return;
    }
    let moving = will_move(env, this, view);
    retain(env, view);
    () = msg![env; view _touchHLE_removeFromSuperview];

    let subview_obj = env.objc.borrow_mut::<UIViewHostObject>(view);
    subview_obj.superview = this;
    let subview_layer = subview_obj.layer;

    let sibling_layer = env.objc.borrow_mut::<UIViewHostObject>(sibling).layer;

    let &mut UIViewHostObject {
        ref mut subviews,
        layer: this_layer,
        ..
    } = env.objc.borrow_mut(this);

    let idx = subviews.iter().position(|&subview2| subview2 == sibling).unwrap();
    subviews.insert(idx, view);

    () = msg![env; this_layer insertSublayer:subview_layer below:sibling_layer];
    did_move(env, this, view, moving);
    () = msg![env; this setNeedsLayout];
    () = msg![env; view setNeedsLayout];
}

- (())insertSubview:(id)view aboveSubview:(id)sibling {
    if view == nil {
        log_dbg!("Tolerating [(UIView*){:?} insertSubview:nil aboveSubview:]", this);
        return;
    }
    let moving = will_move(env, this, view);
    retain(env, view);
    () = msg![env; view _touchHLE_removeFromSuperview];

    let subview_obj = env.objc.borrow_mut::<UIViewHostObject>(view);
    subview_obj.superview = this;
    let subview_layer = subview_obj.layer;

    let sibling_layer = env.objc.borrow_mut::<UIViewHostObject>(sibling).layer;

    let &mut UIViewHostObject {
        ref mut subviews,
        layer: this_layer,
        ..
    } = env.objc.borrow_mut(this);

    let idx = subviews.iter().position(|&subview2| subview2 == sibling).unwrap();
    subviews.insert(idx + 1, view);

    () = msg![env; this_layer insertSublayer:subview_layer above:sibling_layer];
    did_move(env, this, view, moving);
    () = msg![env; this setNeedsLayout];
    () = msg![env; view setNeedsLayout];
}

- (())bringSubviewToFront:(id)subview {
    if subview == nil {
        // This happens in Touch & Go LITE. It's probably due to the ad classes
        // being replaced with fakes.
        log_dbg!("Tolerating [{:?} bringSubviewToFront:nil]", this);
        return;
    }

    let &mut UIViewHostObject {
        ref mut subviews,
        layer,
        ..
    } = env.objc.borrow_mut(this);

    let Some(idx) = subviews.iter().position(|&subview2| subview2 == subview) else {
        log_dbg!("Warning: Unable to find the subview {:?} in subviews of {:?}", subview, this);
        return;
    };
    let subview2 = subviews.remove(idx);
    assert!(subview2 == subview);
    subviews.push(subview);

    let subview_layer = env.objc.borrow::<UIViewHostObject>(subview).layer;
    () = msg![env; subview_layer removeFromSuperlayer];
    () = msg![env; layer addSublayer:subview_layer];
}

- (())sendSubviewToBack:(id)subview {
    if subview == nil {
        log_dbg!("Tolerating [{:?} sendSubviewToBack:nil]", this);
        return;
    }

    let &mut UIViewHostObject {
        ref mut subviews,
        layer,
        ..
    } = env.objc.borrow_mut(this);

    let Some(idx) = subviews.iter().position(|&subview2| subview2 == subview) else {
        log_dbg!("Warning: Unable to find the subview {:?} in subviews of {:?}", subview, this);
        return;
    };
    let subview2 = subviews.remove(idx);
    assert!(subview2 == subview);
    subviews.insert(0, subview);

    let subview_layer = env.objc.borrow::<UIViewHostObject>(subview).layer;
    () = msg![env; subview_layer removeFromSuperlayer];
    () = msg![env; layer insertSublayer:subview_layer atIndex:0u32];
}

- (())removeFromSuperview {
    let superview = env.objc.borrow::<UIViewHostObject>(this).superview;
    if superview == nil {
        return;
    }
    () = msg![env; superview willRemoveSubview:this];
    let moving = will_move(env, nil, this);
    // Kept alive for the notifications that follow.
    retain(env, this);
    () = msg![env; this _touchHLE_removeFromSuperview];
    did_move(env, nil, this, moving);
    release(env, this);
}
// Without notifications, for when a view moves to another superview.
- (())_touchHLE_removeFromSuperview {
    let &mut UIViewHostObject {
        ref mut superview,
        layer: this_layer,
        ..
    } = env.objc.borrow_mut(this);
    let superview = std::mem::take(superview);
    if superview == nil {
        return;
    }
    () = msg![env; this_layer removeFromSuperlayer];

    let UIViewHostObject { ref mut subviews, .. } = env.objc.borrow_mut(superview);
    let idx = subviews.iter().position(|&subview| subview == this).unwrap();
    let subview = subviews.remove(idx);
    assert!(subview == this);
    release(env, this);
}

// Notifications for subclasses, sent as views are added and removed.
- (())willMoveToSuperview:(id)_new_superview {}
- (())didMoveToSuperview {}
- (())willMoveToWindow:(id)_new_window {}
- (())didMoveToWindow {}
- (())didAddSubview:(id)_subview {}
- (())willRemoveSubview:(id)_subview {}

- (())dealloc {
    let UIViewHostObject {
        layer,
        superview,
        subviews,
        view_controller,
        tag: _,
        clears_context_before_drawing: _,
        user_interaction_enabled: _,
        multiple_touch_enabled: _,
        needs_layout: _,
        autoresizing_mask: _,
        autoresizes_subviews: _,
        content_mode: _,
        gesture_recognizers,
    } = std::mem::take(env.objc.borrow_mut(this));

    for recognizer in gesture_recognizers {
        () = msg![env; recognizer _touchHLE_setView:nil];
        release(env, recognizer);
    }

    release(env, layer);
    assert!(view_controller == nil);
    assert!(superview == nil);
    for subview in subviews {
        env.objc.borrow_mut::<UIViewHostObject>(subview).superview = nil;
        release(env, subview);
    }

    let state = &mut env.framework_state.uikit.ui_view.views;
    state.swap_remove(
        state.iter().position(|&v| v == this).unwrap()
    );

    env.objc.dealloc_object(this, &mut env.mem);
}

- (id)layer {
    env.objc.borrow_mut::<UIViewHostObject>(this).layer
}

// iPhone OS 3.2. A recognizer belongs to one view at a time.
- (())addGestureRecognizer:(id)recognizer {
    let old_view: id = msg![env; recognizer view];
    if old_view == this {
        return;
    }
    retain(env, recognizer);
    if old_view != nil {
        () = msg![env; old_view removeGestureRecognizer:recognizer];
    }
    () = msg![env; recognizer _touchHLE_setView:this];
    env.objc
        .borrow_mut::<UIViewHostObject>(this)
        .gesture_recognizers
        .push(recognizer);
}
- (())removeGestureRecognizer:(id)recognizer {
    let recognizers = &mut env.objc.borrow_mut::<UIViewHostObject>(this).gesture_recognizers;
    let Some(i) = recognizers.iter().position(|&r| r == recognizer) else {
        return;
    };
    recognizers.remove(i);
    () = msg![env; recognizer _touchHLE_setView:nil];
    release(env, recognizer);
}
- (id)gestureRecognizers {
    let recognizers = gesture_recognizers(env, this);
    if recognizers.is_empty() {
        return nil;
    }
    for &recognizer in &recognizers {
        retain(env, recognizer);
    }
    let array = ns_array::from_vec(env, recognizers);
    autorelease(env, array)
}
- (())setGestureRecognizers:(id)recognizers { // NSArray*
    for old in gesture_recognizers(env, this) {
        () = msg![env; this removeGestureRecognizer:old];
    }
    if recognizers == nil {
        return;
    }
    let count: NSUInteger = msg![env; recognizers count];
    for i in 0..count {
        let recognizer: id = msg![env; recognizers objectAtIndex:i];
        () = msg![env; this addGestureRecognizer:recognizer];
    }
}

- (bool)isHidden {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer isHidden]
}
- (())setHidden:(bool)hidden {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setHidden:hidden]
}

// The layer does the clipping.
- (bool)clipsToBounds {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer masksToBounds]
}
- (bool)isClipsToBounds {
    msg![env; this clipsToBounds]
}
- (())setClipsToBounds:(bool)clips {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    () = msg![env; layer setMasksToBounds:clips];
}

- (bool)isOpaque {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer isOpaque]
}
- (())setOpaque:(bool)opaque {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setOpaque:opaque]
}

- (CGFloat)alpha {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer opacity]
}
- (())setAlpha:(CGFloat)alpha {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setOpacity:alpha]
}

- (id)backgroundColor {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let cg_color: CGColorRef = msg![env; layer backgroundColor];
    msg_class![env; UIColor colorWithCGColor:cg_color]
}
- (())setBackgroundColor:(id)color { // UIColor*
    let color: CGColorRef = msg![env; color CGColor];
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setBackgroundColor:color]
}

- (())setNeedsDisplayInRect:(CGRect)rect {
    if draws_itself(env, this) {
        let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
        msg![env; layer setNeedsDisplayInRect:rect]
    }
}
- (())setNeedsDisplay {
    if draws_itself(env, this) {
        let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
        msg![env; layer setNeedsDisplay]
    }
}

- (CGRect)bounds {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer bounds]
}
- (())setBounds:(CGRect)bounds {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let old: CGRect = msg![env; layer bounds];
    () = msg![env; layer setBounds:bounds];
    if old.size != bounds.size {
        autoresize_subviews(env, this, old.size, bounds.size);
        () = msg![env; this setNeedsLayout];
    }
}
- (CGPoint)center {
    // FIXME: what happens if [layer anchorPoint] isn't (0.5, 0.5)?
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer position]
}
- (())setCenter:(CGPoint)center {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setPosition:center]
}
- (CGRect)frame {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer frame]
}
- (())setFrame:(CGRect)frame {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let old: CGRect = msg![env; layer bounds];
    () = msg![env; layer setFrame:frame];
    let new: CGRect = msg![env; layer bounds];
    if old.size != new.size {
        autoresize_subviews(env, this, old.size, new.size);
        () = msg![env; this setNeedsLayout];
    }
}
- (CGAffineTransform)transform {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer affineTransform]
}
- (())setTransform:(CGAffineTransform)transform {
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer setAffineTransform:transform]
}

- (UIViewContentMode)contentMode {
    env.objc.borrow::<UIViewHostObject>(this).content_mode
}
- (())setContentMode:(UIViewContentMode)content_mode {
    env.objc.borrow_mut::<UIViewHostObject>(this).content_mode = content_mode;
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    set_contents_gravity(env, layer, contents_gravity(content_mode));
    let redraw = content_mode == UIViewContentModeRedraw;
    () = msg![env; layer setNeedsDisplayOnBoundsChange:redraw];
}

- (bool)clearsContextBeforeDrawing {
    env.objc.borrow::<UIViewHostObject>(this).clears_context_before_drawing
}
- (())setClearsContextBeforeDrawing:(bool)v {
    env.objc.borrow_mut::<UIViewHostObject>(this).clears_context_before_drawing = v;
}

// Drawing stuff that views should override
- (())drawRect:(CGRect)_rect {
    // default implementation does nothing
}

// CALayerDelegate implementation
- (())drawLayer:(id)layer // CALayer*
      inContext:(CGContextRef)context {
    let mut bounds: CGRect = msg![env; layer bounds];
    bounds.origin = CGPoint { x: 0.0, y: 0.0 }; // FIXME: not tested
    let bounds = drawing_rect(env, layer).unwrap_or(bounds);
    if env.objc.borrow::<UIViewHostObject>(this).clears_context_before_drawing {
        CGContextClearRect(env, context, bounds);
    }
    UIGraphicsPushContext(env, context);
    () = msg![env; this drawRect:bounds];
    UIGraphicsPopContext(env);
}

// Event handling

- (bool)pointInside:(CGPoint)point
          withEvent:(id)_event { // UIEvent* (possibly nil)
    let layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    msg![env; layer containsPoint:point]
}

- (id)hitTest:(CGPoint)point
    withEvent:(id)event { // UIEvent* (possibly nil)
    if !msg![env; this pointInside:point withEvent:event] {
        return nil;
    }
    // TODO: avoid copy somehow?
    let subviews = env.objc.borrow::<UIViewHostObject>(this).subviews.clone();
    for subview in subviews.into_iter().rev() { // later views are on top
        let hidden: bool = msg![env; subview isHidden];
        let alpha: CGFloat = msg![env; subview alpha];
        let interactible: bool = msg![env; subview isUserInteractionEnabled];
        if hidden || alpha < 0.01 || !interactible {
           continue;
        }
        let point: CGPoint = msg![env; subview convertPoint:point fromView:this];
        let subview: id = msg![env; subview hitTest:point withEvent:event];
        if subview != nil {
            return subview;
        }
    }
    this
}

// Ending a view-editing session

- (bool)endEditing:(bool)force {
    assert!(force);
    let responder: id = env.framework_state.uikit.ui_responder.first_responder;
    let class = msg![env; responder class];
    let ui_text_field_class = env.objc.get_known_class("UITextField", &mut env.mem);
    let ui_text_view_class = env.objc.get_known_class("UITextView", &mut env.mem);
    if responder != nil
        && (env.objc.class_is_subclass_of(class, ui_text_field_class)
            || env.objc.class_is_subclass_of(class, ui_text_view_class))
    {
        // we need to check if text field is in the current view hierarchy
        let mut to_find = responder;
        while to_find != nil {
            if to_find == this {
                return msg![env; responder resignFirstResponder];
            }
            to_find = msg![env; to_find superview];
        }
    }
    false
}

// UIResponder implementation
// From the Apple UIView docs regarding [UIResponder nextResponder]:
// "UIView implements this method and returns the UIViewController object that
//  manages it (if it has one) or its superview (if it doesn’t)."
- (id)nextResponder {
    let host_object = env.objc.borrow::<UIViewHostObject>(this);
    if host_object.view_controller != nil {
        host_object.view_controller
    } else {
        host_object.superview
    }
}

// Co-ordinate space conversion

- (CGPoint)convertPoint:(CGPoint)point
               fromView:(id)other { // UIView*
    if other == nil {
        let window: id = msg![env; this window];
        if window == nil {
            // The top of its own tree stands in for a window, as on iOS.
            let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
            return msg![env; this_layer convertPoint:point fromLayer:nil];
        }
        return msg![env; this convertPoint:point fromView:window]
    }
    let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let other_layer = env.objc.borrow::<UIViewHostObject>(other).layer;
    msg![env; this_layer convertPoint:point fromLayer:other_layer]
}
- (CGPoint)convertPoint:(CGPoint)point
                 toView:(id)other { // UIView*
    if other == nil {
        let window: id = msg![env; this window];
        if window == nil {
            // The top of its own tree stands in for a window, as on iOS.
            let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
            return msg![env; this_layer convertPoint:point toLayer:nil];
        }
        return msg![env; this convertPoint:point toView:window]
    }
    let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let other_layer = env.objc.borrow::<UIViewHostObject>(other).layer;
    msg![env; this_layer convertPoint:point toLayer:other_layer]
}
- (CGRect)convertRect:(CGRect)rect
             fromView:(id)other { // UIView*
    if other == nil {
        let window: id = msg![env; this window];
        if window == nil {
            // The top of its own tree stands in for a window, as on iOS.
            let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
            return msg![env; this_layer convertRect:rect fromLayer:nil];
        }
        return msg![env; this convertRect:rect fromView:window]
    }
    let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let other_layer = env.objc.borrow::<UIViewHostObject>(other).layer;
    msg![env; this_layer convertRect:rect fromLayer:other_layer]
}
- (CGRect)convertRect:(CGRect)rect
               toView:(id)other { // UIView*
    if other == nil {
        let window: id = msg![env; this window];
        if window == nil {
            // The top of its own tree stands in for a window, as on iOS.
            let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
            return msg![env; this_layer convertRect:rect toLayer:nil];
        }
        return msg![env; this convertRect:rect toView:window]
    }
    let this_layer = env.objc.borrow::<UIViewHostObject>(this).layer;
    let other_layer = env.objc.borrow::<UIViewHostObject>(other).layer;
    msg![env; this_layer convertRect:rect toLayer:other_layer]
}

- (UIViewAutoresizing)autoresizingMask {
    env.objc.borrow::<UIViewHostObject>(this).autoresizing_mask
}
- (())setAutoresizingMask:(UIViewAutoresizing)mask {
    env.objc.borrow_mut::<UIViewHostObject>(this).autoresizing_mask = mask;
}
- (bool)autoresizesSubviews {
    env.objc.borrow::<UIViewHostObject>(this).autoresizes_subviews
}
- (())setAutoresizesSubviews:(bool)enabled {
    env.objc.borrow_mut::<UIViewHostObject>(this).autoresizes_subviews = enabled;
}

- (CGSize)sizeThatFits:(CGSize)size {
    // default implementation, subclasses can override
    size
}
- (())sizeToFit {
    let current_frame: CGRect = msg![env; this frame];
    let current_bounds: CGRect = msg![env; this bounds];
    let size_that_fits: CGSize = msg![env; this sizeThatFits:(current_bounds.size)];

    let new_frame = CGRect {
        origin: current_frame.origin,
        size: size_that_fits,
    };

    () = msg![env; this setFrame:new_frame];
}

- (())setContentScaleFactor:(CGFloat)factor {
    let layer: id = msg![env; this layer];
    () = msg![env; layer setContentsScale:factor];
}
- (CGFloat)contentScaleFactor {
    let layer: id = msg![env; this layer];
    msg![env; layer contentsScale]
}

@end

@implementation _touchHLE_UIView_AnimationDelegate: NSObject

+ (id)alloc {
    let host_object = Box::<UIViewAnimationDelegateHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (())setAnimationId:(id)animation_id { // NSString*
    retain(env, animation_id);
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).animation_id = animation_id;
}

- (())setContext:(ConstVoidPtr)context {
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).context = context;
}

- (())setDelegate:(id)delegate {
    retain(env, delegate);
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).delegate = delegate;
}

- (())setWillStartSelector:(SEL)selector {
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).will_start_selector = Some(selector);
}

- (())setDidStopSelector:(SEL)selector {
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).did_stop_selector = Some(selector);
}

- (())setTotalAnimationCount:(NSUInteger)count {
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).total_animation_count = count;
}

- (())dealloc {
    let UIViewAnimationDelegateHostObject {
        animation_id,
        delegate,
        ..
    } = *env.objc.borrow::<UIViewAnimationDelegateHostObject>(this);
    release(env, animation_id);
    release(env, delegate);
    env.objc.dealloc_object(this, &mut env.mem)
}

- (())_touchHLE_finishWithoutAnimations {
    // As if there were one animation, which finished at once.
    () = msg![env; this setTotalAnimationCount:1u32];
    () = msg![env; this animationDidStart:nil];
    () = msg![env; this animationDidStop:nil finished:true];
}

// CAAnimationDelegate protocol implementation
- (())animationDidStart:(id)animation { // CAAnimation*
    let UIViewAnimationDelegateHostObject {
        started_animation_count,
        delegate,
        will_start_selector,
        context,
        animation_id,
        ..
    } = *env.objc.borrow::<UIViewAnimationDelegateHostObject>(this);
    let new_started_animation_count = started_animation_count + 1;
    log_dbg!("[(_touchHLE_UIView_AnimationDelegate*){:?} animationDidStart:{:?}] started_animation_count {} -> {}", this, animation, started_animation_count, new_started_animation_count);
    if started_animation_count == 0 && delegate != nil && will_start_selector.is_some() {
        let will_start_selector = will_start_selector.unwrap();
        log_dbg!("Notifying delegate {:?} {:?} {} with args {:?}, {:?}", delegate, will_start_selector, will_start_selector.as_str(&env.mem), animation_id, context);
        if delegate_responds(env, delegate, will_start_selector) {
            () = msg_send(env, (delegate, will_start_selector, animation_id, context));
        }
    }
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).started_animation_count = new_started_animation_count;
}

- (())animationDidStop:(id)animation // CAAnimation*
              finished:(bool)finished {
    assert!(finished);
    let host_object = env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this);
    let finished_animation_count = host_object.finished_animation_count;
    let new_finished_animation_count = finished_animation_count + finished as u32;
    log_dbg!("[(_touchHLE_UIView_AnimationDelegate*){:?} animationDidStop:{:?} finished:{}] finished_animation_count {} -> {}", this, animation, finished, finished_animation_count, new_finished_animation_count);
    env.objc.borrow_mut::<UIViewAnimationDelegateHostObject>(this).finished_animation_count = new_finished_animation_count;
    let UIViewAnimationDelegateHostObject {
        total_animation_count,
        finished_animation_count,
        delegate,
        did_stop_selector,
        context,
        animation_id,
        ..
    } = *env.objc.borrow::<UIViewAnimationDelegateHostObject>(this);
    if finished_animation_count == total_animation_count && delegate != nil && did_stop_selector.is_some() {
        let did_stop_selector = did_stop_selector.unwrap();
        let finished: id = msg_class![env; NSNumber numberWithBool:finished];
        log_dbg!("Notifying delegate {:?} {:?} {} with args {:?}, {:?}, {:?}", delegate, did_stop_selector, did_stop_selector.as_str(&env.mem), animation_id, finished, context);
        if delegate_responds(env, delegate, did_stop_selector) {
            () = msg_send(env, (delegate, did_stop_selector, animation_id, finished, context));
        }
    }
}

@end

};

/// UIKit only sends an animation's selectors if the delegate has them.
fn delegate_responds(env: &mut Environment, delegate: id, selector: SEL) -> bool {
    let responds: bool = msg![env; delegate respondsToSelector:selector];
    if !responds {
        log!(
            "Animation delegate {:?} doesn't respond to {}, not sent",
            delegate,
            selector.as_str(&env.mem),
        );
    }
    responds
}

/// Whether a layer is in a window's layer tree, and so gets drawn.
/// For `setAnimationTransition:forView:cache:`: adds the transition to the
/// view's layer, to run with the block's other animations.
fn add_view_transition(env: &mut Environment) {
    let key = get_static_str(env, touchHLE_kCATransactionAnimationTransitionView);
    let view: id = msg_class![env; CATransaction valueForKey:key];
    let key = get_static_str(env, touchHLE_kCATransactionAnimationTransition);
    let transition: id = msg_class![env; CATransaction valueForKey:key];
    if view == nil || transition == nil {
        return;
    }
    let transition: NSInteger = msg![env; transition integerValue];
    let (transition_type, subtype) = match transition {
        UIViewAnimationTransitionNone => return,
        UIViewAnimationTransitionFlipFromLeft => (kCATransitionOglFlip, kCATransitionFromLeft),
        UIViewAnimationTransitionFlipFromRight => (kCATransitionOglFlip, kCATransitionFromRight),
        // TODO: a real page curl. For now, the old page slides up off the
        // new one, or the new one slides down over the old one.
        UIViewAnimationTransitionCurlUp => (kCATransitionReveal, kCATransitionFromBottom),
        UIViewAnimationTransitionCurlDown => (kCATransitionMoveIn, kCATransitionFromTop),
        _ => panic!("Unknown UIViewAnimationTransition {}", transition),
    };
    let animation: id = msg_class![env; CATransition new];
    let transition_type = get_static_str(env, transition_type);
    () = msg![env; animation setType:transition_type];
    let subtype = get_static_str(env, subtype);
    () = msg![env; animation setSubtype:subtype];
    let layer: id = msg![env; view layer];
    ca_transaction::ThreadLocalState::add_animation(env, layer, animation);
    release(env, animation);
}

fn layer_is_in_window(env: &mut Environment, mut layer: id) -> bool {
    let window_class = env.objc.get_known_class("UIWindow", &mut env.mem);
    while layer != nil {
        let delegate: id = msg![env; layer delegate];
        if delegate != nil && msg![env; delegate isKindOfClass:window_class] {
            return true;
        }
        layer = msg![env; layer superlayer];
    }
    false
}

/// When a view changes size, its subviews' flexible margins and sizes take up
/// the difference, shared in proportion to their current sizes (as Apple's
/// `UIViewAutoresizing` documentation describes).
fn autoresize_subviews(env: &mut Environment, this: id, old: CGSize, new: CGSize) {
    if !env
        .objc
        .borrow::<UIViewHostObject>(this)
        .autoresizes_subviews
    {
        return;
    }
    let subviews = env.objc.borrow::<UIViewHostObject>(this).subviews.clone();
    for subview in subviews {
        let mask = env
            .objc
            .borrow::<UIViewHostObject>(subview)
            .autoresizing_mask;
        if mask == UIViewAutoresizingNone {
            continue;
        }
        let mut frame: CGRect = msg![env; subview frame];
        let (x, width) = autoresize_axis(
            frame.origin.x,
            frame.size.width,
            old.width,
            new.width,
            [
                mask & UIViewAutoresizingFlexibleLeftMargin != 0,
                mask & UIViewAutoresizingFlexibleWidth != 0,
                mask & UIViewAutoresizingFlexibleRightMargin != 0,
            ],
        );
        let (y, height) = autoresize_axis(
            frame.origin.y,
            frame.size.height,
            old.height,
            new.height,
            [
                mask & UIViewAutoresizingFlexibleTopMargin != 0,
                mask & UIViewAutoresizingFlexibleHeight != 0,
                mask & UIViewAutoresizingFlexibleBottomMargin != 0,
            ],
        );
        frame.origin.x = x;
        frame.size.width = width;
        frame.origin.y = y;
        frame.size.height = height;
        () = msg![env; subview setFrame:frame];
    }
}

/// One axis of [autoresize_subviews]: the new position and size, given which
/// of the leading margin, size and trailing margin are flexible.
fn autoresize_axis(
    pos: CGFloat,
    size: CGFloat,
    old: CGFloat,
    new: CGFloat,
    flexible: [bool; 3],
) -> (CGFloat, CGFloat) {
    let parts = [pos, size, old - pos - size];
    let flexible_total: CGFloat = (0..3).filter(|&i| flexible[i]).map(|i| parts[i]).sum();
    let flexible_count = flexible.iter().filter(|&&f| f).count();
    if flexible_count == 0 {
        return (pos, size);
    }
    let delta = new - old;
    // Each flexible part's share of the difference.
    let share = |i: usize| -> CGFloat {
        if !flexible[i] {
            0.0
        } else if flexible_total > 0.0 {
            delta * parts[i] / flexible_total
        } else {
            delta / flexible_count as CGFloat
        }
    };
    (pos + share(0), (size + share(1)).max(0.0))
}

/// Whether this view's class overrides `drawRect:` or `drawLayer:inContext:`.
fn draws_itself(env: &mut Environment, this: id) -> bool {
    // UIView has a method called drawRect: that subclasses override if they
    // need custom drawing. touchHLE's UIView (a CALayerDelegate) provides
    // an implementation of drawLayer:inContext: that calls drawRect:.
    // This maintains a clean separation of UIView and CALayer.
    //
    // To avoid wasting space and time on unnecessary bitmaps and drawing,
    // let's optimize here by only marking the layer as needing display if
    // the UIView's subclass overrides drawRect: or drawLayer:inContext:.
    let this_class = ObjC::read_isa(this, &env.mem);

    let ui_view_class = env.objc.get_known_class("UIView", &mut env.mem);

    let draw_layer_sel = env.objc.lookup_selector("drawLayer:inContext:").unwrap();
    let draw_rect_sel = env.objc.lookup_selector("drawRect:").unwrap();

    env.objc
        .class_overrides_method_of_superclass(this_class, draw_rect_sel, ui_view_class)
        || env
            .objc
            .class_overrides_method_of_superclass(this_class, draw_layer_sel, ui_view_class)
}
