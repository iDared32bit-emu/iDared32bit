/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CFHost`, and socket streams to one.
//!
//! There's no network access, so a host can be made but nothing can connect
//! to it: socket streams aren't made, as when that fails on iOS.

use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_foundation::cf_allocator::{kCFAllocatorDefault, CFAllocatorRef};
use crate::frameworks::core_foundation::cf_string::CFStringRef;
use crate::frameworks::core_foundation::CFTypeRef;
use crate::frameworks::foundation::ns_string;
use crate::mem::MutPtr;
use crate::objc::{
    id, msg, msg_class, nil, objc_classes, release, ClassExports, HostObject, NSZonePtr,
};
use crate::Environment;

type CFHostRef = CFTypeRef;
type CFReadStreamRef = CFTypeRef;
type CFWriteStreamRef = CFTypeRef;
type UInt32 = u32;
type CFHostInfoType = i32;

/// `kCFStreamErrorDomainNetDB`: errors are getaddrinfo's `EAI_*` codes.
pub const NET_DB_ERROR_DOMAIN: i32 = 12;
/// `EAI_NONAME`, what getaddrinfo gives offline.
const EAI_NONAME: i32 = 8;

struct CFHostHostObject {
    /// `NSString*`
    name: id,
}
impl HostObject for CFHostHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation _touchHLE_CFHost: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(CFHostHostObject { name: nil });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (())dealloc {
    let name = env.objc.borrow::<CFHostHostObject>(this).name;
    release(env, name);
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

};

fn CFHostCreateWithName(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    hostname: CFStringRef,
) -> CFHostRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    let name: id = msg![env; hostname copy];
    let host: id = msg_class![env; _touchHLE_CFHost alloc];
    env.objc.borrow_mut::<CFHostHostObject>(host).name = name;
    host
}

fn CFStreamCreatePairWithSocketToCFHost(
    env: &mut Environment,
    _allocator: CFAllocatorRef,
    host: CFHostRef,
    port: UInt32,
    read_stream: MutPtr<CFReadStreamRef>,
    write_stream: MutPtr<CFWriteStreamRef>,
) {
    let name = env.objc.borrow::<CFHostHostObject>(host).name;
    log!(
        "CFStreamCreatePairWithSocketToCFHost({:?}, {}): network access is disabled, so no streams are made",
        ns_string::to_rust_string(env, name),
        port,
    );
    for stream in [read_stream, write_stream] {
        if !stream.is_null() {
            env.mem.write(stream, nil);
        }
    }
}

/// Without a client set, this resolves synchronously, which offline fails.
fn CFHostStartInfoResolution(
    env: &mut Environment,
    host: CFHostRef,
    info: CFHostInfoType,
    error: MutPtr<i32>, // CFStreamError*: CFIndex domain, SInt32 error
) -> bool {
    let name = env.objc.borrow::<CFHostHostObject>(host).name;
    log!(
        "CFHostStartInfoResolution({:?}, {}): network access is disabled, so this fails",
        ns_string::to_rust_string(env, name),
        info,
    );
    if !error.is_null() {
        env.mem.write(error, NET_DB_ERROR_DOMAIN);
        env.mem.write(error + 1, EAI_NONAME);
    }
    false
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CFHostCreateWithName(_, _)),
    export_c_func!(CFStreamCreatePairWithSocketToCFHost(_, _, _, _, _)),
    export_c_func!(CFHostStartInfoResolution(_, _, _)),
];
