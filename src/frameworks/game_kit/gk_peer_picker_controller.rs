/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `GKPeerPickerController`.
//!
//! As no other device is ever found (see `gk_session`), showing it acts as
//! if the user cancelled straight away.

use crate::frameworks::foundation::NSUInteger;
use crate::objc::{id, msg, nil, objc_classes, ClassExports, HostObject, NSZonePtr};

#[derive(Default)]
struct GKPeerPickerControllerHostObject {
    /// Not retained, as on iOS.
    delegate: id,
    connection_types: NSUInteger,
    visible: bool,
}
impl HostObject for GKPeerPickerControllerHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation GKPeerPickerController: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(GKPeerPickerControllerHostObject {
        // GKPeerPickerConnectionTypeNearby
        connection_types: 1,
        ..Default::default()
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)delegate {
    env.objc.borrow::<GKPeerPickerControllerHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<GKPeerPickerControllerHostObject>(this).delegate = delegate;
}

- (NSUInteger)connectionTypesMask {
    env.objc.borrow::<GKPeerPickerControllerHostObject>(this).connection_types
}
- (())setConnectionTypesMask:(NSUInteger)mask {
    env.objc.borrow_mut::<GKPeerPickerControllerHostObject>(this).connection_types = mask;
}

- (bool)isVisible {
    env.objc.borrow::<GKPeerPickerControllerHostObject>(this).visible
}

- (())show {
    log!(
        "[(GKPeerPickerController*){:?} show]: no other device will be found, so it's cancelled",
        this,
    );
    env.objc.borrow_mut::<GKPeerPickerControllerHostObject>(this).visible = true;
    // As on iOS, the delegate hears of it later, from the run loop.
    let sel = env.objc.lookup_selector("_touchHLE_cancel").unwrap();
    () = msg![env; this performSelector:sel withObject:nil afterDelay:0.0f64];
}
- (())dismiss {
    env.objc.borrow_mut::<GKPeerPickerControllerHostObject>(this).visible = false;
}

- (())_touchHLE_cancel {
    let host_object = env.objc.borrow_mut::<GKPeerPickerControllerHostObject>(this);
    if !std::mem::take(&mut host_object.visible) {
        return;
    }
    let delegate = host_object.delegate;
    if delegate == nil {
        return;
    }
    let sel = env.objc.lookup_selector("peerPickerControllerDidCancel:");
    if let Some(sel) = sel.filter(|&sel| env.objc.object_has_method(&env.mem, delegate, sel)) {
        () = msg![env; delegate performSelector:sel withObject:this];
    }
}

@end

};
