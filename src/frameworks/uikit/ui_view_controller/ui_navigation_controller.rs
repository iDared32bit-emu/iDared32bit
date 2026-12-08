/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UINavigationController`.

use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::{ns_array, NSUInteger};
use crate::frameworks::uikit::ui_application::UIInterfaceOrientation;
use crate::objc::{
    autorelease, id, impl_HostObject_with_superclass, msg, msg_class, msg_super, nil, objc_classes,
    release, retain, ClassExports, NSZonePtr, SEL,
};
use crate::Environment;

// TODO: animations

#[derive(Default)]
struct UINavigationControllerHostObject {
    superclass: super::UIViewControllerHostObject,
    /// something implementing UINavigationControllerDelegate
    delegate: id,
    /// Navigation stack of view controllers, non-retaining
    /// (we explicitly retain/release on push/pop messages)
    navigation_stack: Vec<id>,
    /// `UINavigationBar*`, made when first needed. Retained.
    navigation_bar: id,
    navigation_bar_hidden: bool,
    /// `UIToolbar*`, made when first needed. Retained.
    toolbar: id,
    /// The toolbar is hidden unless asked for.
    toolbar_shown: bool,
}

/// A navigation bar's height.
const BAR_HEIGHT: CGFloat = 44.0;
impl_HostObject_with_superclass!(UINavigationControllerHostObject);

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UINavigationController: UIViewController

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UINavigationControllerHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (())dealloc {
    let host_object = env.objc.borrow_mut::<UINavigationControllerHostObject>(this);
    let stack = std::mem::take(&mut host_object.navigation_stack);
    let bar = std::mem::replace(&mut host_object.navigation_bar, nil);
    let toolbar = std::mem::replace(&mut host_object.toolbar, nil);
    release(env, toolbar);
    for vc in stack {
        () = msg![env; vc _touchHLE_setNavigationController:nil];
        release(env, vc);
    }
    if bar != nil {
        () = msg![env; bar setDelegate:nil];
        release(env, bar);
    }
    msg_super![env; this dealloc]
}

// At the top of its view, showing the top view controller's item.
- (id)navigationBar {
    let bar = env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_bar;
    if bar != nil {
        return bar;
    }
    let view: id = msg![env; this view];
    let bounds: CGRect = msg![env; view bounds];
    let frame = CGRect {
        origin: bounds.origin,
        size: CGSize { width: bounds.size.width, height: BAR_HEIGHT },
    };
    let bar: id = msg_class![env; UINavigationBar alloc];
    let bar: id = msg![env; bar initWithFrame:frame];
    () = msg![env; bar setAutoresizingMask:(UIViewAutoresizingFlexibleWidth as NSUInteger)];
    () = msg![env; bar setDelegate:this];
    () = msg![env; view addSubview:bar];
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_bar = bar;
    bar
}

// At the bottom of its view, showing the top view controller's
// `toolbarItems`. Hidden unless asked for.
- (id)toolbar {
    let toolbar = env.objc.borrow::<UINavigationControllerHostObject>(this).toolbar;
    if toolbar != nil {
        return toolbar;
    }
    let view: id = msg![env; this view];
    let bounds: CGRect = msg![env; view bounds];
    let frame = CGRect {
        origin: CGPoint {
            x: bounds.origin.x,
            y: bounds.origin.y + bounds.size.height - BAR_HEIGHT,
        },
        size: CGSize { width: bounds.size.width, height: BAR_HEIGHT },
    };
    let toolbar: id = msg_class![env; UIToolbar alloc];
    let toolbar: id = msg![env; toolbar initWithFrame:frame];
    let mask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleTopMargin;
    () = msg![env; toolbar setAutoresizingMask:mask];
    let shown = env.objc.borrow::<UINavigationControllerHostObject>(this).toolbar_shown;
    () = msg![env; toolbar setHidden:(!shown)];
    () = msg![env; view addSubview:toolbar];
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).toolbar = toolbar;
    update_toolbar_items(env, this);
    toolbar
}
- (bool)isToolbarHidden {
    !env.objc.borrow::<UINavigationControllerHostObject>(this).toolbar_shown
}
- (())setToolbarHidden:(bool)hidden {
    () = msg![env; this setToolbarHidden:hidden animated:false];
}
// TODO: animation
- (())setToolbarHidden:(bool)hidden animated:(bool)_animated {
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).toolbar_shown = !hidden;
    let toolbar: id = msg![env; this toolbar];
    () = msg![env; toolbar setHidden:hidden];
    let top_vc: id = msg![env; this topViewController];
    if top_vc != nil {
        let self_view: id = msg![env; this view];
        let vc_view: id = msg![env; top_vc view];
        place_under_bar(env, this, self_view, vc_view);
    }
}

// The bar's back button pops the top view controller. Popping a view
// controller pops its item from the bar too, which is then allowed.
- (bool)navigationBar:(id)_bar shouldPopItem:(id)item { // UINavigationItem*
    let top_vc: id = msg![env; this topViewController];
    let stack_len = env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack.len();
    if top_vc == nil || stack_len < 2 {
        return true;
    }
    let top_item: id = msg![env; top_vc navigationItem];
    if item != top_item {
        return true;
    }
    let _: id = msg![env; this popViewControllerAnimated:true];
    false
}

- (id)initWithRootViewController:(id)root_vc { // UIViewController *
    () = msg![env; this pushViewController:root_vc animated:false];
    this
}

// weak/non-retaining
- (())setDelegate:(id)delegate { // something implementing UINavigationControllerDelegate
    log_dbg!("[(UINavigationController*){:?} setDelegate:{:?}]", this, delegate);
    let host_object = env.objc.borrow_mut::<UINavigationControllerHostObject>(this);
    host_object.delegate = delegate;
}
- (id)delegate {
    env.objc.borrow::<UINavigationControllerHostObject>(this).delegate
}

- (())pushViewController:(id)view_controller // UIViewController *
                animated:(bool)_animated {
    let stack = &mut env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_stack;
    assert!(!stack.contains(&view_controller));
    stack.push(view_controller);
    retain(env, view_controller);

    let delegate = env.objc.borrow::<UINavigationControllerHostObject>(this).delegate;
    let sel: SEL = env
        .objc
        .register_host_selector(
            "navigationController:willShowViewController:animated:".to_string(),
            &mut env.mem
        );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate navigationController:this willShowViewController:view_controller animated:false];
    }
    () = msg![env; view_controller _touchHLE_setNavigationController:this];
    let self_view: id = msg![env; this view];
    let vc_view: id = msg![env; view_controller view];
    let bar: id = msg![env; this navigationBar];
    let item: id = msg![env; view_controller navigationItem];
    () = msg![env; bar pushNavigationItem:item animated:false];
    update_toolbar_items(env, this);
    place_under_bar(env, this, self_view, vc_view);
    // TODO: animations
    () = msg![env; view_controller viewWillAppear:false];
    () = msg![env; self_view insertSubview:vc_view belowSubview:bar];
    () = msg![env; view_controller viewDidAppear:false];
    let sel: SEL = env
        .objc
        .register_host_selector(
            "navigationController:didShowViewController:animated:".to_string(),
            &mut env.mem
        );
    let responds: bool  = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate navigationController:this didShowViewController:view_controller animated:false];
    }
}

- (id)popViewControllerAnimated:(bool)animated {
    let (popped_vc, previous_vc) = {
        let host_object =
            env.objc.borrow::<UINavigationControllerHostObject>(this);
        let stack = &host_object.navigation_stack;

        if stack.len() <= 1 {
            return nil;
        }

        (stack[stack.len() - 1], stack[stack.len() - 2])
    };

    let delegate =
        env.objc.borrow::<UINavigationControllerHostObject>(this).delegate;

    // Notify the delegate before changing the visible controller.
    let sel: SEL = env.objc.register_host_selector(
        "navigationController:willShowViewController:animated:".to_string(),
        &mut env.mem,
    );

    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate
            navigationController:this
            willShowViewController:previous_vc
            animated:animated];
    }

    // Notify both controllers of the transition.
    () = msg![env; popped_vc viewWillDisappear:animated];
    () = msg![env; previous_vc viewWillAppear:animated];

    // Remove the top controller's view.
    // The previous controller's view is already underneath it.
    let popped_view: id = msg![env; popped_vc view];
    () = msg![env; popped_view removeFromSuperview];

    // Update the navigation stack.
    {
        let stack = &mut env
            .objc
            .borrow_mut::<UINavigationControllerHostObject>(this)
            .navigation_stack;

        stack.pop();
    }
    () = msg![env; popped_vc _touchHLE_setNavigationController:nil];
    let bar: id = msg![env; this navigationBar];
    let _: id = msg![env; bar popNavigationItemAnimated:false];
    update_toolbar_items(env, this);

    // Finish the appearance transition.
    () = msg![env; popped_vc viewDidDisappear:animated];
    () = msg![env; previous_vc viewDidAppear:animated];

    // Notify the delegate after the transition.
    let sel: SEL = env.objc.register_host_selector(
        "navigationController:didShowViewController:animated:".to_string(),
        &mut env.mem,
    );

    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate
            navigationController:this
            didShowViewController:previous_vc
            animated:animated];
    }

    // The navigation stack owned a retain on this controller.
    // Transfer that ownership to the autorelease pool.
    autorelease(env, popped_vc)
}

- (id)popToViewController:(id)view_controller // UIViewController *
                 animated:(bool)animated {
    let popped_vcs = {
        let stack = &env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack;
        let index = stack.iter().position(|&vc| vc == view_controller);
        // iOS raises an exception for a controller not on the stack.
        let index = index.expect("popToViewController: not on the stack");
        stack[index + 1..].to_vec()
    };
    // Only the top controller disappears; the ones below it were hidden.
    let Some(&top_vc) = popped_vcs.last() else {
        let popped = ns_array::from_vec(env, vec![]);
        return autorelease(env, popped);
    };

    let delegate = env.objc.borrow::<UINavigationControllerHostObject>(this).delegate;
    let sel: SEL = env.objc.register_host_selector(
        "navigationController:willShowViewController:animated:".to_string(),
        &mut env.mem,
    );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate
            navigationController:this
            willShowViewController:view_controller
            animated:animated];
    }

    () = msg![env; top_vc viewWillDisappear:animated];
    () = msg![env; view_controller viewWillAppear:animated];

    for &vc in &popped_vcs {
        let view: id = msg![env; vc view];
        () = msg![env; view removeFromSuperview];
    }
    let new_len = env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack.len() - popped_vcs.len();
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_stack.truncate(new_len);
    let bar: id = msg![env; this navigationBar];
    for &vc in &popped_vcs {
        () = msg![env; vc _touchHLE_setNavigationController:nil];
        let _: id = msg![env; bar popNavigationItemAnimated:false];
    }
    update_toolbar_items(env, this);

    () = msg![env; top_vc viewDidDisappear:animated];
    () = msg![env; view_controller viewDidAppear:animated];

    let sel: SEL = env.objc.register_host_selector(
        "navigationController:didShowViewController:animated:".to_string(),
        &mut env.mem,
    );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg![env; delegate
            navigationController:this
            didShowViewController:view_controller
            animated:animated];
    }

    // The stack's retains on the popped controllers pass to the array.
    let popped = ns_array::from_vec(env, popped_vcs);
    autorelease(env, popped)
}

- (id)popToRootViewControllerAnimated:(bool)animated {
    let stack = &env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack;
    let Some(&root) = stack.first() else {
        return nil;
    };
    msg![env; this popToViewController:root animated:animated]
}

- (id)topViewController {
    if let Some(top_vc) = env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack.last() {
        *top_vc
    } else {
        nil
    }
}

// Before iOS 6, a navigation controller rotates as its top view controller
// allows.
- (bool)shouldAutorotateToInterfaceOrientation:(UIInterfaceOrientation)orientation {
    let top_vc: id = msg![env; this topViewController];
    if top_vc == nil {
        return msg_super![env; this shouldAutorotateToInterfaceOrientation:orientation];
    }
    msg![env; top_vc shouldAutorotateToInterfaceOrientation:orientation]
}

- (id)viewControllers {
    let vcs = env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_stack.to_vec();
    for vc in &vcs {
        retain(env, *vc);
    }
    let res = ns_array::from_vec(env, vcs);
    autorelease(env, res)
}
- (())setViewControllers:(id)controllers { // NSArray *
    msg![env; this setViewControllers:controllers animated:false]
}

- (())setViewControllers:(id)controllers // NSArray *
                animated:(bool)animated {
    assert!(!animated);

    // Clean existing view controllers
    let self_view = env.objc.borrow::<UINavigationControllerHostObject>(this).superclass.view;
    let mut stack = std::mem::take(&mut env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_stack);
    // TODO: shall we drain in reverse order? does it matter?
    for controller in stack.drain(..) {
        let vc_view = env.objc.borrow::<super::UIViewControllerHostObject>(controller).view;
        let vc_view_superview = msg![env; vc_view superview];
        assert_eq!(self_view, vc_view_superview);
        // TODO: view{Will,Did}Disappear: messages for vc?
        () = msg![env; vc_view removeFromSuperview];
        () = msg![env; controller _touchHLE_setNavigationController:nil];

        release(env, controller);
    }
    let bar: id = msg![env; this navigationBar];
    let no_items: id = msg_class![env; NSArray array];
    () = msg![env; bar setItems:no_items];

    let mut tmp_stack: Vec<id> = Vec::new();
    let count: NSUInteger = msg![env; controllers count];
    // TODO: zero count
    assert!(count > 0);
    for i in 0..(count - 1) {
        let next: id = msg![env; controllers objectAtIndex:i];
        tmp_stack.push(next);
        retain(env, next);
        () = msg![env; next _touchHLE_setNavigationController:this];
        let item: id = msg![env; next navigationItem];
        () = msg![env; bar pushNavigationItem:item animated:false];
    }
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_stack = tmp_stack;

    // The n-1 element in the controllers array is special and need to be pushed
    // TODO: double check this behavior
    let last_vc: id = msg![env; controllers objectAtIndex:(count - 1)];
    () = msg![env; this pushViewController:last_vc animated:animated];
}

- (bool)isNavigationBarHidden {
    env.objc.borrow::<UINavigationControllerHostObject>(this).navigation_bar_hidden
}
- (())setNavigationBarHidden:(bool)hidden {
    // TODO: animation
    () = msg![env; this setNavigationBarHidden:hidden animated:false];
}
- (())setNavigationBarHidden:(bool)hidden animated:(bool)_animated {
    env.objc.borrow_mut::<UINavigationControllerHostObject>(this).navigation_bar_hidden = hidden;
    let bar: id = msg![env; this navigationBar];
    () = msg![env; bar setHidden:hidden];
    let top_vc: id = msg![env; this topViewController];
    if top_vc != nil {
        let self_view: id = msg![env; this view];
        let vc_view: id = msg![env; top_vc view];
        place_under_bar(env, this, self_view, vc_view);
    }
}

@end

};

const UIViewAutoresizingFlexibleWidth: NSUInteger = 1 << 1;
const UIViewAutoresizingFlexibleTopMargin: NSUInteger = 1 << 3;
const UIViewAutoresizingFlexibleHeight: NSUInteger = 1 << 4;

/// Shows the top view controller's items in the toolbar, if there is one.
fn update_toolbar_items(env: &mut Environment, this: id) {
    let toolbar = env
        .objc
        .borrow::<UINavigationControllerHostObject>(this)
        .toolbar;
    if toolbar == nil {
        return;
    }
    let top_vc: id = msg![env; this topViewController];
    let items: id = if top_vc == nil {
        nil
    } else {
        msg![env; top_vc toolbarItems]
    };
    () = msg![env; toolbar setItems:items animated:false];
}

/// Sizes a view controller's view to fill the space under the bar and above
/// the toolbar, or the whole view while they're hidden.
fn place_under_bar(env: &mut Environment, this: id, self_view: id, vc_view: id) {
    let hidden = env
        .objc
        .borrow::<UINavigationControllerHostObject>(this)
        .navigation_bar_hidden;
    let bar_height = if hidden { 0.0 } else { BAR_HEIGHT };
    let toolbar_height = if env
        .objc
        .borrow::<UINavigationControllerHostObject>(this)
        .toolbar_shown
    {
        BAR_HEIGHT
    } else {
        0.0
    };
    let bounds: CGRect = msg![env; self_view bounds];
    let frame = CGRect {
        origin: CGPoint {
            x: bounds.origin.x,
            y: bounds.origin.y + bar_height,
        },
        size: CGSize {
            width: bounds.size.width,
            height: (bounds.size.height - bar_height - toolbar_height).max(0.0),
        },
    };
    () = msg![env; vc_view setFrame:frame];
    let mask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    () = msg![env; vc_view setAutoresizingMask:mask];
}
