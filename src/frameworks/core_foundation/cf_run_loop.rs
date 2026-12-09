/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CFRunLoop`.
//!
//! This is not even toll-free bridged to `NSRunLoop` in Apple's implementation,
//! but here it is the same type.

use crate::dyld::{export_c_func, ConstantExports, FunctionExports, HostConstant};
use crate::frameworks::core_foundation::cf_allocator::CFAllocatorRef;
use crate::frameworks::core_foundation::time::CFTimeInterval;
use crate::frameworks::foundation::ns_run_loop::{
    add_source, remove_source, run_run_loop, run_run_loop_single_iteration, stop_run_loop,
};
use crate::frameworks::foundation::{ns_string, NSInteger};
use crate::frameworks::uikit;
use crate::mem::{ConstPtr, GuestUSize};
use crate::objc::{id, msg, msg_class, objc_classes, ClassExports};
use crate::Environment;
use std::time::{Duration, Instant};

pub type CFRunLoopRef = super::CFTypeRef;
pub type CFRunLoopMode = super::cf_string::CFStringRef;
type CFRunLoopSourceRef = super::CFTypeRef;

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

// A version 0 source. Nothing can signal it yet (no CFRunLoopSourceSignal),
// so its perform callback is never called: it only keeps a run loop running.
@implementation _touchHLE_CFRunLoopSource: NSObject
@end

};

fn CFRunLoopGetCurrent(env: &mut Environment) -> CFRunLoopRef {
    msg_class![env; NSRunLoop currentRunLoop]
}

pub fn CFRunLoopGetMain(env: &mut Environment) -> CFRunLoopRef {
    msg_class![env; NSRunLoop mainRunLoop]
}

fn CFRunLoopRun(env: &mut Environment) {
    let current_run_loop = CFRunLoopGetCurrent(env);
    run_run_loop(
        env,
        current_run_loop,
        /* single_iteration: */ false,
        None,
    );
}

fn CFRunLoopStop(env: &mut Environment, run_loop: CFRunLoopRef) {
    stop_run_loop(env, run_loop);
}

fn CFRunLoopRunInMode(
    env: &mut Environment,
    mode: CFRunLoopMode,
    seconds: CFTimeInterval,
    _return_something: bool,
) -> i32 {
    let default_mode = ns_string::get_static_str(env, kCFRunLoopDefaultMode);
    let common_modes = ns_string::get_static_str(env, kCFRunLoopCommonModes);
    if !msg![env; mode isEqualToString:default_mode]
        && !msg![env; mode isEqualToString:common_modes]
    {
        // Other modes (e.g. UITrackingRunLoopMode) only have UIKit's events
        // here: we don't record timers' modes, and display links are timers,
        // so running them could re-enter a game's frame.
        // TODO: timers added for the common modes.
        let deadline = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
        loop {
            if env.current_thread == 0 {
                uikit::handle_events(env);
            }
            let now = Instant::now();
            if now >= deadline {
                return 3; // kCFRunLoopRunTimedOut
            }
            env.sleep((deadline - now).min(Duration::from_millis(1000 / 60)));
        }
    }
    let current_run_loop = CFRunLoopGetCurrent(env);
    if seconds == 0.0 {
        run_run_loop_single_iteration(env, current_run_loop);
    } else {
        let limit_date: id = msg_class![env; NSDate dateWithTimeIntervalSinceNow:seconds];
        () = msg![env; current_run_loop runUntilDate:limit_date];
    }
    1 // kCFRunLoopRunFinished
}

fn CFRunLoopSourceCreate(
    env: &mut Environment,
    _allocator: CFAllocatorRef,
    _order: NSInteger,
    context: ConstPtr<GuestUSize>, // CFRunLoopSourceContext*
) -> CFRunLoopSourceRef {
    // version, info, retain, release, copyDescription, equal, hash,
    // schedule, cancel, perform.
    let fields: Vec<GuestUSize> = (0..10).map(|i| env.mem.read(context + i)).collect();
    // TODO: version 1 (Mach port) sources.
    assert_eq!(fields[0], 0, "CFRunLoopSource version");
    // TODO: call these.
    assert!(
        fields[2..9].iter().all(|&f| f == 0),
        "CFRunLoopSource callbacks: {fields:x?}",
    );
    msg_class![env; _touchHLE_CFRunLoopSource new]
}

fn CFRunLoopAddSource(
    env: &mut Environment,
    run_loop: CFRunLoopRef,
    source: CFRunLoopSourceRef,
    mode: CFRunLoopMode,
) {
    let default_mode = ns_string::get_static_str(env, kCFRunLoopDefaultMode);
    let common_modes = ns_string::get_static_str(env, kCFRunLoopCommonModes);
    // TODO: other modes
    assert!(
        msg![env; mode isEqualToString:default_mode]
            || msg![env; mode isEqualToString:common_modes]
    );
    add_source(env, run_loop, source);
}

fn CFRunLoopRemoveSource(
    env: &mut Environment,
    run_loop: CFRunLoopRef,
    source: CFRunLoopSourceRef,
    _mode: CFRunLoopMode,
) {
    remove_source(env, run_loop, source);
}

pub const kCFRunLoopCommonModes: &str = "kCFRunLoopCommonModes";
pub const kCFRunLoopDefaultMode: &str = "kCFRunLoopDefaultMode";

pub const CONSTANTS: ConstantExports = &[
    (
        "_kCFRunLoopCommonModes",
        HostConstant::NSString(kCFRunLoopCommonModes),
    ),
    (
        "_kCFRunLoopDefaultMode",
        HostConstant::NSString(kCFRunLoopDefaultMode),
    ),
];

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CFRunLoopGetCurrent()),
    export_c_func!(CFRunLoopGetMain()),
    export_c_func!(CFRunLoopRun()),
    export_c_func!(CFRunLoopStop(_)),
    export_c_func!(CFRunLoopRunInMode(_, _, _)),
    export_c_func!(CFRunLoopSourceCreate(_, _, _)),
    export_c_func!(CFRunLoopAddSource(_, _, _)),
    export_c_func!(CFRunLoopRemoveSource(_, _, _)),
];
