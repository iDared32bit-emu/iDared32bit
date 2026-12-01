/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CFType` (type-generic functions etc).

use super::{CFHashCode, CFIndex};
use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::foundation::NSUInteger;
use crate::objc::{Class, ObjC};
use crate::{msg, objc};
use crate::{msg_class, Environment};

pub type CFTypeRef = objc::id;

pub fn CFRetain(env: &mut Environment, object: CFTypeRef) -> CFTypeRef {
    assert!(!object.is_null()); // not allowed, unlike for normal objc objects
    objc::retain(env, object)
}

pub fn CFRelease(env: &mut Environment, object: CFTypeRef) {
    if object.is_null() {
        return;
    }
    // Some apps try to release the same object twice when closing. The first
    // release clears the memory, so we can detect this and skip the already
    // freed object.
    if ObjC::read_isa(object, &env.mem).is_null() {
        log!(
            "Warning: CFRelease called on already-freed object {:?}",
            object
        );
        return;
    }
    objc::release(env, object);
}

pub fn CFGetRetainCount(env: &mut Environment, object: CFTypeRef) -> CFIndex {
    let count: NSUInteger = msg![env; object retainCount];
    count as CFIndex
}

pub fn CFEqual(env: &mut Environment, object1: CFTypeRef, object2: CFTypeRef) -> bool {
    if object1 == object2 {
        return true;
    }
    // TODO: other classes
    let str_class: Class = msg_class![env; NSString class];
    let object1_class: Class = msg![env; object1 class];
    assert!(msg![env; object1_class isKindOfClass:str_class]);
    let object2_class: Class = msg![env; object2 class];
    assert!(msg![env; object2_class isKindOfClass:str_class]);
    // TODO: use isEqual: once it is fixed
    msg![env; object1 isEqualToString:object2]
}

pub fn CFHash(env: &mut Environment, object: CFTypeRef) -> CFHashCode {
    msg![env; object hash]
}

pub type CFTypeID = u32;

/// Our types' IDs. iOS assigns them at start-up; games only compare them
/// with the `CF…GetTypeID()` functions'.
const TYPE_IDS: [(&str, CFTypeID); 6] = [
    ("NSString", 7),
    ("NSDictionary", 18),
    ("NSArray", 19),
    ("NSData", 20),
    ("NSNumber", 22),
    ("NSDate", 42),
];

fn type_id(class_name: &str) -> CFTypeID {
    TYPE_IDS
        .iter()
        .find(|&&(name, _)| name == class_name)
        .unwrap()
        .1
}

fn CFGetTypeID(env: &mut Environment, object: CFTypeRef) -> CFTypeID {
    let class: Class = msg![env; object class];
    for (class_name, id) in TYPE_IDS {
        let type_class = env.objc.get_known_class(class_name, &mut env.mem);
        if env.objc.class_is_subclass_of(class, type_class) {
            return id;
        }
    }
    let name = env.objc.get_class_name(class).to_owned();
    log!("TODO: CFGetTypeID() of a {}, giving 1", name);
    1
}

fn CFStringGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSString")
}
fn CFDictionaryGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSDictionary")
}
fn CFArrayGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSArray")
}
fn CFDataGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSData")
}
fn CFNumberGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSNumber")
}
fn CFDateGetTypeID(_env: &mut Environment) -> CFTypeID {
    type_id("NSDate")
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CFRetain(_)),
    export_c_func!(CFRelease(_)),
    export_c_func!(CFGetRetainCount(_)),
    export_c_func!(CFEqual(_, _)),
    export_c_func!(CFHash(_)),
    export_c_func!(CFGetTypeID(_)),
    export_c_func!(CFStringGetTypeID()),
    export_c_func!(CFDictionaryGetTypeID()),
    export_c_func!(CFArrayGetTypeID()),
    export_c_func!(CFDataGetTypeID()),
    export_c_func!(CFNumberGetTypeID()),
    export_c_func!(CFDateGetTypeID()),
];
