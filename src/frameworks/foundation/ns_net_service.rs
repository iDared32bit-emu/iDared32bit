/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSNetService` and `NSNetServiceBrowser` (Bonjour).
//!
//! There's no Bonjour here, so nothing is ever found on the network, and
//! publishing and resolving fail. Games' local multiplayer can't be used, but
//! they get the delegate calls they'd get when Bonjour fails, as on iOS.

use super::ns_run_loop::add_perform_request;
use super::{ns_string, NSInteger};
use crate::dyld::{ConstantExports, HostConstant};
use crate::environment::Environment;
use crate::objc::{
    id, msg, msg_class, nil, objc_classes, release, ClassExports, HostObject, NSZonePtr, SEL,
};

const NSNetServicesErrorCode: &str = "NSNetServicesErrorCode";
const NSNetServicesErrorDomain: &str = "NSNetServicesErrorDomain";
const NSNetServicesUnknownError: NSInteger = -72000;
const NSNetServicesTimeoutError: NSInteger = -72007;
/// `kCFStreamErrorDomainNetServices`, the domain of the errors above.
pub const NET_SERVICES_ERROR_DOMAIN: i32 = 10;

pub const CONSTANTS: ConstantExports = &[
    (
        "_NSNetServicesErrorCode",
        HostConstant::NSString(NSNetServicesErrorCode),
    ),
    (
        "_NSNetServicesErrorDomain",
        HostConstant::NSString(NSNetServicesErrorDomain),
    ),
];

#[derive(Default)]
struct NSNetServiceHostObject {
    domain: id,
    type_: id,
    name: id,
    port: NSInteger,
    /// Not retained, as on iOS.
    delegate: id,
}
impl HostObject for NSNetServiceHostObject {}

#[derive(Default)]
struct NSNetServiceBrowserHostObject {
    /// Not retained, as on iOS.
    delegate: id,
    searching: bool,
}
impl HostObject for NSNetServiceBrowserHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSNetService: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<NSNetServiceHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithDomain:(id)domain // NSString*
                type:(id)type_ // NSString*
                name:(id)name // NSString*
                port:(NSInteger)port {
    let domain: id = msg![env; domain copy];
    let type_: id = msg![env; type_ copy];
    let name: id = msg![env; name copy];
    let host_object = env.objc.borrow_mut::<NSNetServiceHostObject>(this);
    let old = [host_object.domain, host_object.type_, host_object.name];
    host_object.domain = domain;
    host_object.type_ = type_;
    host_object.name = name;
    host_object.port = port;
    for old in old {
        release(env, old);
    }
    this
}
- (id)initWithDomain:(id)domain // NSString*
                type:(id)type_ // NSString*
                name:(id)name { // NSString*
    // A service to resolve: its port isn't known yet.
    msg![env; this initWithDomain:domain type:type_ name:name port:(-1 as NSInteger)]
}

- (id)delegate {
    env.objc.borrow::<NSNetServiceHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<NSNetServiceHostObject>(this).delegate = delegate;
}

- (id)domain {
    env.objc.borrow::<NSNetServiceHostObject>(this).domain
}
- (id)type {
    env.objc.borrow::<NSNetServiceHostObject>(this).type_
}
- (id)name {
    env.objc.borrow::<NSNetServiceHostObject>(this).name
}
- (NSInteger)port {
    env.objc.borrow::<NSNetServiceHostObject>(this).port
}
- (id)hostName {
    // Only known once resolved, which never happens here.
    nil
}

- (())scheduleInRunLoop:(id)_run_loop // NSRunLoop*
                forMode:(id)_mode { // NSString*
    // TODO: run loops other than the current one
}
- (())removeFromRunLoop:(id)_run_loop // NSRunLoop*
                forMode:(id)_mode { // NSString*
}

- (())publish {
    log_service(env, this, "publish: there's no Bonjour, so it fails");
    perform_later(env, this, "_touchHLE_didNotPublish", None);
}
- (())resolveWithTimeout:(f64)timeout { // NSTimeInterval
    log_service(env, this, "resolveWithTimeout: there's no Bonjour, so it times out");
    perform_later(env, this, "_touchHLE_didNotResolve", Some(timeout));
}
- (())resolve {
    // Deprecated; iOS gave up after 5 seconds.
    msg![env; this resolveWithTimeout:5.0f64]
}
- (())stop {
    let delegate = env.objc.borrow::<NSNetServiceHostObject>(this).delegate;
    notify(env, delegate, "netServiceDidStop:", this);
}

- (())_touchHLE_didNotPublish {
    let delegate = env.objc.borrow::<NSNetServiceHostObject>(this).delegate;
    notify_error(env, delegate, "netService:didNotPublish:", this, NSNetServicesUnknownError);
}
- (())_touchHLE_didNotResolve {
    let delegate = env.objc.borrow::<NSNetServiceHostObject>(this).delegate;
    notify_error(env, delegate, "netService:didNotResolve:", this, NSNetServicesTimeoutError);
}

- (())dealloc {
    let &NSNetServiceHostObject { domain, type_, name, .. } = env.objc.borrow(this);
    release(env, domain);
    release(env, type_);
    release(env, name);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

@implementation NSNetServiceBrowser: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<NSNetServiceBrowserHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)delegate {
    env.objc.borrow::<NSNetServiceBrowserHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<NSNetServiceBrowserHostObject>(this).delegate = delegate;
}

- (())scheduleInRunLoop:(id)_run_loop // NSRunLoop*
                forMode:(id)_mode { // NSString*
    // TODO: run loops other than the current one
}
- (())removeFromRunLoop:(id)_run_loop // NSRunLoop*
                forMode:(id)_mode { // NSString*
}

- (())searchForServicesOfType:(id)type_ // NSString*
                     inDomain:(id)domain { // NSString*
    log!(
        "[(NSNetServiceBrowser*){:?} searchForServicesOfType:{:?} inDomain:{:?}]: there's no Bonjour, so nothing will be found",
        this,
        ns_string::to_rust_string(env, type_),
        ns_string::to_rust_string(env, domain),
    );
    env.objc.borrow_mut::<NSNetServiceBrowserHostObject>(this).searching = true;
    let delegate = env.objc.borrow::<NSNetServiceBrowserHostObject>(this).delegate;
    notify(env, delegate, "netServiceBrowserWillSearch:", this);
}

- (())stop {
    let host_object = env.objc.borrow_mut::<NSNetServiceBrowserHostObject>(this);
    if !std::mem::take(&mut host_object.searching) {
        return;
    }
    let delegate = host_object.delegate;
    notify(env, delegate, "netServiceBrowserDidStopSearch:", this);
}

@end

};

fn log_service(env: &mut Environment, service: id, what: &str) {
    let name = env.objc.borrow::<NSNetServiceHostObject>(service).name;
    let type_ = env.objc.borrow::<NSNetServiceHostObject>(service).type_;
    let name = if name == nil {
        "(null)".into()
    } else {
        ns_string::to_rust_string(env, name).into_owned()
    };
    let type_ = if type_ == nil {
        "(null)".into()
    } else {
        ns_string::to_rust_string(env, type_).into_owned()
    };
    log!(
        "[(NSNetService*){:?} ({:?}, {:?}) {}",
        service,
        name,
        type_,
        what
    );
}

/// As on iOS, the delegate hears of it later, from the current run loop.
fn perform_later(env: &mut Environment, target: id, selector: &str, delay: Option<f64>) {
    let run_loop: id = msg_class![env; NSRunLoop currentRunLoop];
    let sel = env.objc.lookup_selector(selector).unwrap();
    add_perform_request(env, run_loop, target, sel, nil, delay, false);
}

fn delegate_responds(env: &mut Environment, delegate: id, selector: &str) -> Option<SEL> {
    if delegate == nil {
        return None;
    }
    let sel = env.objc.lookup_selector(selector)?;
    env.objc
        .object_has_method(&env.mem, delegate, sel)
        .then_some(sel)
}

fn notify(env: &mut Environment, delegate: id, selector: &str, sender: id) {
    if let Some(sel) = delegate_responds(env, delegate, selector) {
        () = msg![env; delegate performSelector:sel withObject:sender];
    }
}

fn notify_error(env: &mut Environment, delegate: id, selector: &str, sender: id, code: NSInteger) {
    let Some(sel) = delegate_responds(env, delegate, selector) else {
        return;
    };
    let code: id = msg_class![env; NSNumber numberWithInteger:code];
    let domain: id = msg_class![env; NSNumber numberWithInt:NET_SERVICES_ERROR_DOMAIN];
    let code_key = ns_string::get_static_str(env, NSNetServicesErrorCode);
    let domain_key = ns_string::get_static_str(env, NSNetServicesErrorDomain);
    let errors: id = msg_class![env; NSMutableDictionary dictionary];
    () = msg![env; errors setObject:code forKey:code_key];
    () = msg![env; errors setObject:domain forKey:domain_key];
    () = msg![env; delegate performSelector:sel withObject:sender withObject:errors];
}
