/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! The Core Location framework.
//!
//! Proper implementation of this framework _could_ make sense on Android,
//! but it seems like early iOS games were using it exclusively to
//! ~~spy on~~ track users without actual location-based gameplay.
//!
//! Some apps (e.g. maps) would _require_ location support to work properly,
//! but it is not the current focus of the touchHLE. The current focus is,
//! you know, **GAMES**.

use crate::dyld::{ConstantExports, HostConstant, HostDylib};
use crate::environment::Environment;
use crate::frameworks::foundation::{ns_string, NSInteger};
use crate::objc::{id, msg, msg_class, nil, objc_classes, ClassExports, HostObject, NSZonePtr};

pub const DYLIB: HostDylib = HostDylib {
    path: "/System/Library/Frameworks/CoreLocation.framework/CoreLocation",
    aliases: &[],
    class_exports: &[CLASSES],
    constant_exports: &[CONSTANTS],
    function_exports: &[],
};

type CLLocationAccuracy = f64;
type CLLocationDegrees = f64;
type CLLocationDistance = f64;

const kCLErrorDomain: &str = "kCLErrorDomain";
const kCLErrorDenied: NSInteger = 1;

/// There's no location here, so it's as if Location Services were off.
#[derive(Default)]
struct CLLocationManagerHostObject {
    /// Not retained, as on iOS.
    delegate: id,
}
impl HostObject for CLLocationManagerHostObject {}

const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation CLLocationManager: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<CLLocationManagerHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (bool)headingAvailable {
    false
}

// iPhone OS 4.0 made this a class method.
+ (bool)locationServicesEnabled {
    false
}
- (bool)locationServicesEnabled {
    false
}

- (id)delegate {
    env.objc.borrow::<CLLocationManagerHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<CLLocationManagerHostObject>(this).delegate = delegate;
}

- (id)location {
    // No location has ever been found.
    nil
}

- (bool)headingAvailable {
    false
}

- (())startUpdatingHeading {
    // TODO
}
- (())stopUpdatingHeading {
    // TODO
}

- (())startUpdatingLocation {
    log!(
        "[(CLLocationManager*){:?} startUpdatingLocation]: there's no location, so it fails as if Location Services were off",
        this,
    );
    // As on iOS, the delegate hears of it later, from the run loop.
    let sel = env.objc.lookup_selector("_touchHLE_didFail").unwrap();
    () = msg![env; this performSelector:sel withObject:nil afterDelay:0.0f64];
}
- (())stopUpdatingLocation {
    // TODO
}

- (())setDesiredAccuracy:(CLLocationAccuracy)_acc {
    // TODO
}
- (())setHeadingFilter:(CLLocationDegrees)_filter {
    // TODO
}
- (())setDistanceFilter:(CLLocationDistance)_filter {
    // TODO
}

- (())_touchHLE_didFail {
    let delegate = env.objc.borrow::<CLLocationManagerHostObject>(this).delegate;
    did_fail(env, this, delegate);
}

@end

@implementation CLHeading: NSObject
// TODO
@end

};

fn did_fail(env: &mut Environment, manager: id, delegate: id) {
    if delegate == nil {
        return;
    }
    let sel = env
        .objc
        .lookup_selector("locationManager:didFailWithError:")
        .unwrap();
    if !env.objc.object_has_method(&env.mem, delegate, sel) {
        return;
    }
    let domain = ns_string::get_static_str(env, kCLErrorDomain);
    let error: id = msg_class![env; NSError errorWithDomain:domain
                                                      code:kCLErrorDenied
                                                  userInfo:nil];
    () = msg![env; delegate performSelector:sel withObject:manager withObject:error];
}

const CONSTANTS: ConstantExports = &[
    ("_kCLErrorDomain", HostConstant::NSString(kCLErrorDomain)),
    (
        "_kCLHeadingFilterNone",
        HostConstant::Custom(|env| env.mem.alloc_and_write(-1f64).cast().cast_const()),
    ),
    (
        "_kCLLocationAccuracyBest",
        HostConstant::Custom(|env| env.mem.alloc_and_write(-1f64).cast().cast_const()),
    ),
    (
        "_kCLLocationAccuracyNearestTenMeters",
        HostConstant::Custom(|env| env.mem.alloc_and_write(10f64).cast().cast_const()),
    ),
    (
        "_kCLLocationAccuracyHundredMeters",
        HostConstant::Custom(|env| env.mem.alloc_and_write(100f64).cast().cast_const()),
    ),
    (
        "_kCLLocationAccuracyKilometer",
        HostConstant::Custom(|env| env.mem.alloc_and_write(1000f64).cast().cast_const()),
    ),
    (
        "_kCLLocationAccuracyThreeKilometers",
        HostConstant::Custom(|env| env.mem.alloc_and_write(3000f64).cast().cast_const()),
    ),
    (
        "_kCLDistanceFilterNone",
        HostConstant::Custom(|env| env.mem.alloc_and_write(-1f64).cast().cast_const()),
    ),
];
