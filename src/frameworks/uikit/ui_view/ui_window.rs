/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIWindow`.
//!
//! Useful resources:
//! - [Technical Q&A QA1588: Automatic orientation support for iPhone and iPad apps](https://developer.apple.com/library/archive/qa/qa1588/_index.html)
//! - [Technical Q&A QA1688: Why won't my UIViewController rotate with the device?](https://developer.apple.com/library/archive/qa/qa1688/_index.html)

use super::UIViewHostObject;
use crate::dyld::{ConstantExports, HostConstant};
use crate::frameworks::core_graphics::cg_affine_transform::CGAffineTransform;
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string;
use crate::frameworks::uikit::ui_application::{
    UIInterfaceOrientationLandscapeLeft, UIInterfaceOrientationLandscapeRight,
    UIInterfaceOrientationPortrait, UIInterfaceOrientationPortraitUpsideDown,
};
use crate::frameworks::uikit::ui_device::{
    UIDeviceOrientationLandscapeLeft, UIDeviceOrientationLandscapeRight,
    UIDeviceOrientationPortraitUpsideDown,
};
use crate::objc::{
    id, msg, msg_class, msg_super, nil, objc_classes, release, retain, ClassExports,
};
use crate::window::DeviceOrientation;
use crate::Environment;

#[derive(Default)]
pub struct State {
    /// List of visible windows for internal purposes. Non-retaining!
    ///
    /// This is public because Core Animation also uses it.
    pub windows: Vec<id>,
    /// The most recent window which received `makeKeyAndVisible` message.
    /// Non-retaining!
    pub key_window: Option<id>,
    /// Window levels per window (UIWindowLevel).
    /// Non-retaining!
    pub window_levels: Vec<(id, CGFloat)>,
    /// Root view controller per window (iOS 4+). Retains the controller.
    root_view_controllers: Vec<(id, id)>,
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIWindow: UIView

// TODO: more?

- (id)initWithFrame:(CGRect)frame {
    let this = msg_super![env; this initWithFrame:frame];
    // Undocumented: windows seem to be hidden by default on iOS, unlike views.
    // Super call to bypass the overriden setter on this class, which would post
    // a notification.
    () = msg_super![env; this setHidden:true];

    let state = &mut env.framework_state.uikit.ui_view.ui_window;
    state.windows.push(this);
    // Default to normal window level (0.0 on iOS)
    state.window_levels.push((this, 0.0));

    log_dbg!(
        "New window: {:?}. New list of all windows: {:?}",
        this,
        state.windows,
    );

    this
}

// NSCoding implementation
- (id)initWithCoder:(id)coder {
    // Unlike windows made in code, a nib's window is only hidden if the nib
    // says so (UIHidden), which Interface Builder does unless it's "Visible
    // at Launch". Some games never make their window visible themselves.
    let this = msg_super![env; this initWithCoder:coder];

    let state = &mut env.framework_state.uikit.ui_view.ui_window;
    state.windows.push(this);
    state.window_levels.push((this, 0.0));

    log_dbg!(
        "New window: {:?}. New list of all windows: {:?}",
        this,
        state.windows,
    );

    this
}

- (())dealloc {
    let state = &mut env.framework_state.uikit.ui_view.ui_window;

    if let Some(key_window) = state.key_window {
        if key_window == this {
            state.key_window = None;
        }
    }

    let list = &mut state.windows;
    let idx = list.iter().position(|&w| w == this).unwrap();
    list.remove(idx);

    // Remove window level entry for this window
    state.window_levels.retain(|(w, _)| *w != this);

    let root_vc = state.root_view_controllers.iter().position(|&(w, _)| w == this);
    let root_vc = root_vc.map(|i| state.root_view_controllers.remove(i).1);

    log_dbg!(
        "Deallocating window {:?}. New list of all windows: {:?}",
        this,
        list,
    );
    if let Some(root_vc) = root_vc {
        release(env, root_vc);
    }
    msg_super![env; this dealloc]
}

- (id)rootViewController {
    let state = &env.framework_state.uikit.ui_view.ui_window;
    let root_vc = state.root_view_controllers.iter().find(|&&(w, _)| w == this);
    root_vc.map_or(nil, |&(_, vc)| vc)
}
- (())setRootViewController:(id)controller { // UIViewController *
    let old_vc: id = msg![env; this rootViewController];
    if old_vc == controller {
        return;
    }
    let state = &mut env.framework_state.uikit.ui_view.ui_window;
    state.root_view_controllers.retain(|&(w, _)| w != this);
    if old_vc != nil {
        let old_view: id = msg![env; old_vc view];
        () = msg![env; old_view removeFromSuperview];
        release(env, old_vc);
    }
    if controller == nil {
        return;
    }
    retain(env, controller);
    let state = &mut env.framework_state.uikit.ui_view.ui_window;
    state.root_view_controllers.push((this, controller));

    // The controller's view fills the screen, less the status bar. Adding it
    // also applies autorotation (see addSubview: below).
    let view: id = msg![env; controller view];
    let screen: id = msg_class![env; UIScreen mainScreen];
    let frame: CGRect = msg![env; screen applicationFrame];
    () = msg![env; view setFrame:frame];
    () = msg![env; this addSubview:view];
}

- (())setHidden:(bool)is_hidden {
    () = msg_super![env; this setHidden:is_hidden];

    // TODO: post UIWindowDidBecomeVisibleNotification,
    //            UIWindowDidBecomeHiddenNotification
    log_dbg!("[(UIWindow*){:?} setHidden:{:?}]", this, is_hidden);
}

- (())makeKeyWindow {
    // TODO: post UIWindowDidResignKeyNotification for previous key window
    env.framework_state.uikit.ui_view.ui_window.key_window = Some(this);

    let center: id = msg_class![env; NSNotificationCenter defaultCenter];
    let notif_name = ns_string::get_static_str(env, UIWindowDidBecomeKeyNotification);
    () = msg![env; center postNotificationName:notif_name object:this userInfo:nil];
}

- (bool)isKeyWindow {
    env.framework_state.uikit.ui_view.ui_window.key_window == Some(this)
}

- (())makeKeyAndVisible {
    // TODO: We don't currently have send any non-touch events to windows,
    // so there's no meaning in it yet.

    // FIXME: This should also bump the window to the top of the list.

    () = msg![env; this makeKeyWindow];

    // TODO: post UIWindowDidBecomeVisibleNotification
    () = msg![env; this setHidden:false];
}

// We only model the single main screen
- (id)screen {
    msg_class![env; UIScreen mainScreen]
}
- (())setScreen:(id)screen {
    log_dbg!("[(UIWindow*){:?} setScreen:{:?}]", this, screen);
}

// UIResponder implementation
// From the Apple UIView docs regarding [UIResponder nextResponder]:
// "UIWindow returns the application object."
- (id)nextResponder {
    msg_class![env; UIApplication sharedApplication]
}

- (())addSubview:(id)view {
    log_dbg!("[(UIWindow*){:?} addSubview:{:?}] => ()", this, view);

    if view == nil || env.objc.borrow::<UIViewHostObject>(view).view_controller == nil {
        () = msg_super![env; this addSubview:view];
        return;
    }

    // Below we treat a special case of adding view controller's view
    // to a window, in order to generate display related notifications

    if env.objc.borrow::<UIViewHostObject>(this).subviews.contains(&view) {
        // For the case of existing view hidden by another view,
        // we need to delay a below sequence up until obstructions are removed
        log!("TODO: case of existing view hidden by another view for sending view[Will,Did]Appear");
    }

    let vc = env.objc.borrow::<UIViewHostObject>(view).view_controller;
    // Before iOS 6, only the first view controller's view in a window is
    // rotated (QA1688). Games that add others rely on them staying as they are.
    let subviews = env.objc.borrow::<UIViewHostObject>(this).subviews.clone();
    let is_first = !subviews.iter().any(|&subview| {
        subview != view && env.objc.borrow::<UIViewHostObject>(subview).view_controller != nil
    });
    () = msg![env; vc viewWillAppear:false];
    () = msg_super![env; this addSubview:view];
    () = msg![env; vc viewDidAppear:false];
    if !is_first {
        return;
    }
    let mut rotated = false;

    // Support auto-rotation. This is currently only for apps that request a
    // non-portrait interface orientation via Info.plist, as we do not yet
    // support changes of orientation caused by device rotation (TODO).
    // FIXME: It's unclear when and where this auto-rotation is supposed to
    //        happen. It must have something to do with mounting the view
    //        controller to a window, so we do it here. QA1688 (see top of file)
    //        mentions a breaking behaviour change in iOS 6 that makes
    //        auto-rotation rely on rootViewController (a property only found in
    //        iOS 6), so the current implementation is specific to iOS <= 5.
    // FIXME: Are we supposed to notify the view somehow of the rotation?
    // FIXME: What do we do if shouldAutorotateToInterfaceOrientation:
    //        returns false? The status bar has already been rotated…
    // FIXME: The device orientation stored on env.window can come from one of
    //        three places (user/default options, setStatusBarOrientation: etc,
    //        Info.plist UIInterfaceOrientation etc). It's not clear if these
    //        are really equivalent and should all trigger autorotation.
    if let Some(orientation) = match env.window.as_ref().unwrap().current_rotation() {
        crate::window::DeviceOrientation::PortraitUpsideDown => Some(UIDeviceOrientationPortraitUpsideDown),
        crate::window::DeviceOrientation::LandscapeLeft => Some(UIDeviceOrientationLandscapeLeft),
        crate::window::DeviceOrientation::LandscapeRight => Some(UIDeviceOrientationLandscapeRight),
        // Portrait is the default, unless the view controller doesn't
        // support it: then, as on iOS, the status bar and the view turn to
        // the first other orientation it supports.
        crate::window::DeviceOrientation::Portrait => {
            let mut supported = None;
            for orientation in [
                UIInterfaceOrientationPortrait,
                UIInterfaceOrientationLandscapeRight,
                UIInterfaceOrientationLandscapeLeft,
                UIInterfaceOrientationPortraitUpsideDown,
            ] {
                if msg![env; vc shouldAutorotateToInterfaceOrientation:orientation] {
                    supported = Some(orientation);
                    break;
                }
            }
            match supported {
                Some(UIInterfaceOrientationPortrait) | None => None,
                Some(orientation) => {
                    let app: id = msg_class![env; UIApplication sharedApplication];
                    () = msg![env; app setStatusBarOrientation:orientation];
                    Some(orientation)
                }
            }
        }
    } {
        // (UIInterfaceOrientation and UIDeviceOrientation are compatible enums,
        //  here we use whichever is clearer contextually.)
        let should = msg![env; vc shouldAutorotateToInterfaceOrientation:orientation];
        log_dbg!("[{:?} shouldAutorotateToInterfaceOrientation:{:?}] => {:?}", vc, orientation, should);
        if should {
            log_dbg!("App requested autorotation; applying orientation transform to view {:?}.", view);
            let transform = match orientation {
                UIInterfaceOrientationPortraitUpsideDown => CGAffineTransform::make_rotation(-std::f32::consts::PI),
                UIInterfaceOrientationLandscapeLeft => CGAffineTransform::make_rotation(-std::f32::consts::FRAC_PI_2),
                UIInterfaceOrientationLandscapeRight => CGAffineTransform::make_rotation(std::f32::consts::FRAC_PI_2),
                _ => unimplemented!(),
            };

            let window_frame: CGRect = msg![env; this frame];
            log_dbg!("Window frame: {window_frame:?}");
            let view_frame: CGRect = msg![env; view frame];
            log_dbg!("Old view frame: {view_frame:?}");

            () = msg![env; view setTransform:transform];
            () = msg![env; vc _touchHLE_setInterfaceOrientation:orientation];
            rotated = true;

            // Re-apply the view's old frame to compensate for the rotation
            // effectively offseting its center position and changing the size.
            // FIXME: I have no idea if this is how this should be solved, but
            //        it works for DMC4 Refrain at least.

            let view_frame: CGRect = msg![env; view frame];
            log_dbg!("Old view frame after transform: {view_frame:?}");

            () = msg![env; view setFrame:window_frame];

            let view_frame: CGRect = msg![env; view frame];
            log_dbg!("New view frame after re-applying old view frame: {view_frame:?}");
        }
    }
    // Otherwise it's sized to the application frame, as iOS does for the
    // first view controller's view whatever its frame in the nib (some
    // iPad-only games keep an iPhone-sized one, which iOS resizes).
    if !rotated {
        let screen: id = msg_class![env; UIScreen mainScreen];
        let frame: CGRect = msg![env; screen applicationFrame];
        () = msg![env; view setFrame:frame];
    }
}

- (CGPoint)convertPoint:(CGPoint)point
             fromWindow:(id)other { // UIWindow*
    let this_layer: id = msg![env; this layer];
    // Resolves to nil if other is nil.
    let other_layer: id = msg![env; other layer];
    msg![env; this_layer convertPoint:point fromLayer:other_layer]
}
- (CGPoint)convertPoint:(CGPoint)point
               toWindow:(id)other { // UIWindow*
    let this_layer: id = msg![env; this layer];
    // Resolves to nil if other is nil.
    let other_layer: id = msg![env; other layer];
    msg![env; this_layer convertPoint:point toLayer:other_layer]
}

- (CGFloat)windowLevel {
    let state = &env.framework_state.uikit.ui_view.ui_window;
    if let Some((_, level)) = state.window_levels.iter().rev().find(|(w, _)| *w == this) {
        *level
    } else {
        // Default: normal level
        0.0
    }
}

- (())setWindowLevel:(CGFloat)level {
    let state = &mut env.framework_state.uikit.ui_view.ui_window;

    if let Some((_, stored_level)) = state.window_levels.iter_mut().find(|(w, _)| *w == this) {
        *stored_level = level;
    } else {
        state.window_levels.push((this, level));
    }

    log_dbg!("[(UIWindow*){:?} setWindowLevel:{}]", this, level);

    // TODO: re-order windows based on windowLevel for proper z-ordering.
}

@end

};

/// Window life-cycle notifications
/// TODO: more notifications
const UIWindowDidBecomeKeyNotification: &str = "UIWindowDidBecomeKeyNotification";
/// Keyboard notifications
/// TODO: more keyboard notifications
pub const UIKeyboardWillShowNotification: &str = "UIKeyboardWillShowNotification";
pub const UIKeyboardDidShowNotification: &str = "UIKeyboardDidShowNotification";
pub const UIKeyboardWillHideNotification: &str = "UIKeyboardWillHideNotification";
pub const UIKeyboardDidHideNotification: &str = "UIKeyboardDidHideNotification";
pub const UIKeyboardBoundsUserInfoKey: &str = "UIKeyboardBoundsUserInfoKey";
const UIKeyboardCenterBeginUserInfoKey: &str = "UIKeyboardCenterBeginUserInfoKey";
const UIKeyboardCenterEndUserInfoKey: &str = "UIKeyboardCenterEndUserInfoKey";
const UIKeyboardFrameBeginUserInfoKey: &str = "UIKeyboardFrameBeginUserInfoKey";
const UIKeyboardFrameEndUserInfoKey: &str = "UIKeyboardFrameEndUserInfoKey";
const UIKeyboardAnimationDurationUserInfoKey: &str = "UIKeyboardAnimationDurationUserInfoKey";
const UIKeyboardAnimationCurveUserInfoKey: &str = "UIKeyboardAnimationCurveUserInfoKey";

/// The `userInfo` of a keyboard notification, or nil for other names. Frames
/// are iPhone OS's keyboard in screen coordinates (sliding in from the
/// interface's bottom), not the host's own keyboard.
pub fn keyboard_user_info(env: &mut Environment, name: &str) -> id {
    let showing = match name {
        UIKeyboardWillShowNotification | UIKeyboardDidShowNotification => true,
        UIKeyboardWillHideNotification | UIKeyboardDidHideNotification => false,
        _ => return nil,
    };
    let (w, h) = env.window().portrait_size();
    let (w, h) = (w as CGFloat, h as CGFloat);
    let ipad = w >= 768.0;
    // (portrait height, landscape height)
    let (kp, kl) = if ipad { (264.0, 352.0) } else { (216.0, 162.0) };
    let rect = |x, y, width, height| CGRect {
        origin: CGPoint { x, y },
        size: CGSize { width, height },
    };
    // (on screen, off screen)
    let (on, off) = match env.window().current_rotation() {
        DeviceOrientation::Portrait => (rect(0.0, h - kp, w, kp), rect(0.0, h, w, kp)),
        DeviceOrientation::PortraitUpsideDown => (rect(0.0, 0.0, w, kp), rect(0.0, -kp, w, kp)),
        // Home button on the right: the screen's left edge is at the bottom.
        DeviceOrientation::LandscapeLeft => (rect(0.0, 0.0, kl, h), rect(-kl, 0.0, kl, h)),
        DeviceOrientation::LandscapeRight => (rect(w - kl, 0.0, kl, h), rect(w, 0.0, kl, h)),
    };
    let (begin, end) = if showing { (off, on) } else { (on, off) };
    let bounds = if on.size.width == w {
        rect(0.0, 0.0, w, kp)
    } else {
        rect(0.0, 0.0, h, kl)
    };
    let center = |r: CGRect| CGPoint {
        x: r.origin.x + r.size.width / 2.0,
        y: r.origin.y + r.size.height / 2.0,
    };

    let dict: id = msg_class![env; NSMutableDictionary dictionary];
    let values: [(&'static str, id); 7] = [
        (
            UIKeyboardBoundsUserInfoKey,
            msg_class![env; NSValue valueWithCGRect:bounds],
        ),
        (
            UIKeyboardCenterBeginUserInfoKey,
            msg_class![env; NSValue valueWithCGPoint:(center(begin))],
        ),
        (
            UIKeyboardCenterEndUserInfoKey,
            msg_class![env; NSValue valueWithCGPoint:(center(end))],
        ),
        (
            UIKeyboardFrameBeginUserInfoKey,
            msg_class![env; NSValue valueWithCGRect:begin],
        ),
        (
            UIKeyboardFrameEndUserInfoKey,
            msg_class![env; NSValue valueWithCGRect:end],
        ),
        (
            UIKeyboardAnimationDurationUserInfoKey,
            msg_class![env; NSNumber numberWithDouble:0.3f64],
        ),
        // UIViewAnimationCurveEaseInOut
        (
            UIKeyboardAnimationCurveUserInfoKey,
            msg_class![env; NSNumber numberWithInteger:0i32],
        ),
    ];
    for (key, value) in values {
        let key = ns_string::get_static_str(env, key);
        () = msg![env; dict setObject:value forKey:key];
    }
    dict
}

pub const CONSTANTS: ConstantExports = &[
    (
        "_UIWindowDidBecomeKeyNotification",
        HostConstant::NSString(UIWindowDidBecomeKeyNotification),
    ),
    (
        "_UIKeyboardWillShowNotification",
        HostConstant::NSString(UIKeyboardWillShowNotification),
    ),
    (
        "_UIKeyboardDidShowNotification",
        HostConstant::NSString(UIKeyboardDidShowNotification),
    ),
    (
        "_UIKeyboardWillHideNotification",
        HostConstant::NSString(UIKeyboardWillHideNotification),
    ),
    (
        "_UIKeyboardDidHideNotification",
        HostConstant::NSString(UIKeyboardDidHideNotification),
    ),
    (
        "_UIKeyboardBoundsUserInfoKey",
        HostConstant::NSString(UIKeyboardBoundsUserInfoKey),
    ),
    (
        "_UIKeyboardCenterBeginUserInfoKey",
        HostConstant::NSString(UIKeyboardCenterBeginUserInfoKey),
    ),
    (
        "_UIKeyboardCenterEndUserInfoKey",
        HostConstant::NSString(UIKeyboardCenterEndUserInfoKey),
    ),
    (
        "_UIKeyboardFrameBeginUserInfoKey",
        HostConstant::NSString(UIKeyboardFrameBeginUserInfoKey),
    ),
    (
        "_UIKeyboardFrameEndUserInfoKey",
        HostConstant::NSString(UIKeyboardFrameEndUserInfoKey),
    ),
    (
        "_UIKeyboardAnimationDurationUserInfoKey",
        HostConstant::NSString(UIKeyboardAnimationDurationUserInfoKey),
    ),
    (
        "_UIKeyboardAnimationCurveUserInfoKey",
        HostConstant::NSString(UIKeyboardAnimationCurveUserInfoKey),
    ),
    (
        "_UIWindowLevelNormal",
        HostConstant::Custom(|env| env.mem.alloc_and_write(0.0f32).cast().cast_const()),
    ),
    (
        "_UIWindowLevelStatusBar",
        HostConstant::Custom(|env| env.mem.alloc_and_write(1000.0f32).cast().cast_const()),
    ),
    (
        "_UIWindowLevelAlert",
        HostConstant::Custom(|env| env.mem.alloc_and_write(2000.0f32).cast().cast_const()),
    ),
];
