/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CFURL`.
//!
//! This is toll-free bridged to `NSURL` in Apple's implementation. Here it is
//! the same type.

use std::collections::HashSet;
use std::sync::LazyLock;

use super::cf_allocator::{kCFAllocatorDefault, CFAllocatorRef};
use super::CFIndex;
use crate::dyld::{export_c_func, ConstantExports, FunctionExports, HostConstant};
use crate::frameworks::core_foundation::cf_string::{
    kCFStringEncodingASCII, kCFStringEncodingUTF8, CFStringConvertEncodingToNSStringEncoding,
    CFStringEncoding, CFStringRef,
};
use crate::frameworks::foundation::ns_string::{
    from_rust_string, get_static_str, to_rust_string, NSUTF8StringEncoding,
};
use crate::frameworks::foundation::{ns_url, NSUInteger};
use crate::mem::{ConstPtr, MutPtr, Ptr};
use crate::objc::{id, msg, msg_class, nil, release, retain};
use crate::Environment;
use std::fmt::Write;

pub type CFURLRef = super::CFTypeRef;

type CFURLPathStyle = CFIndex;
const kCFURLPOSIXPathStyle: CFURLPathStyle = 0;
#[allow(dead_code)]
const kCFURLHFSPathStyle: CFURLPathStyle = 1;
#[allow(dead_code)]
const kCFURLWindowsPathStyle: CFURLPathStyle = 2;

pub fn CFURLGetFileSystemRepresentation(
    env: &mut Environment,
    url: CFURLRef,
    resolve_against_base: bool,
    buffer: MutPtr<u8>,
    buffer_size: CFIndex,
) -> bool {
    if resolve_against_base {
        // this function usually called to resolve resources from the main
        // bundle
        // thus, the url should already be an absolute path name
        // TODO: use absoluteURL instead once implemented
        let path = msg![env; url path];
        // TODO: avoid copy
        assert!(to_rust_string(env, path).starts_with('/'));
    }
    let buffer_size: NSUInteger = buffer_size.try_into().unwrap();

    if !resolve_against_base {
        if let Some(relative) = ns_url::relative_path(env, url) {
            return msg![env; relative getFileSystemRepresentation:buffer
                                                         maxLength:buffer_size];
        }
    }
    msg![env; url getFileSystemRepresentation:buffer
                                    maxLength:buffer_size]
}

pub fn CFURLCreateFromFileSystemRepresentation(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    buffer: ConstPtr<u8>,
    buffer_size: CFIndex,
    is_directory: bool,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented

    let buffer_size: NSUInteger = buffer_size.try_into().unwrap();
    // The path ends at a NUL: some games pass their whole char[] buffer.
    let bytes = env.mem.bytes_at(buffer, buffer_size);
    let length = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let length: NSUInteger = length.try_into().unwrap();

    let string: id = msg_class![env; NSString alloc];
    let string: id = msg![env; string initWithBytes:buffer
                                             length:length
                                           encoding:NSUTF8StringEncoding];

    let url: id = msg_class![env; NSURL alloc];
    let res = msg![env; url initFileURLWithPath:string isDirectory:is_directory];
    release(env, string);
    res
}

fn CFURLCreateWithBytes(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url_bytes: ConstPtr<u8>,
    length: CFIndex,
    encoding: CFStringEncoding,
    base_url: CFURLRef,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    assert!([kCFStringEncodingASCII, kCFStringEncodingUTF8].contains(&encoding)); // TODO
    assert!(base_url.is_null()); // TODO

    // TODO: interpret percent escape sequences using encoding as well
    let encoding = CFStringConvertEncodingToNSStringEncoding(env, encoding);
    let length: NSUInteger = length.try_into().unwrap();

    if length == 0 {
        return Ptr::null();
    }

    let string: id = msg_class![env; NSString alloc];
    let string: id = msg![env; string initWithBytes:url_bytes
                                             length:length
                                           encoding:encoding];

    // A full URL, else (as before) taken to be a file path.
    let url: id = msg_class![env; NSURL alloc];
    let res = if to_rust_string(env, string).contains("://") {
        msg![env; url initWithString:string]
    } else {
        msg![env; url initFileURLWithPath:string]
    };
    release(env, string);
    res
}

fn CFURLCreateAbsoluteURLWithBytes(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url_bytes: ConstPtr<u8>,
    length: CFIndex,
    encoding: CFStringEncoding,
    base_url: CFURLRef,
    _use_compatibility_mode: bool, // only matters for odd URLs
) -> CFURLRef {
    let url = if base_url.is_null() {
        CFURLCreateWithBytes(env, allocator, url_bytes, length, encoding, base_url)
    } else {
        assert!([kCFStringEncodingASCII, kCFStringEncodingUTF8].contains(&encoding)); // TODO
        let encoding = CFStringConvertEncodingToNSStringEncoding(env, encoding);
        let length: NSUInteger = length.try_into().unwrap();
        let string: id = msg_class![env; NSString alloc];
        let string: id = msg![env; string initWithBytes:url_bytes
                                                 length:length
                                               encoding:encoding];
        let url: id = msg_class![env; NSURL alloc];
        let url: id = msg![env; url initWithString:string relativeToURL:base_url];
        release(env, string);
        url
    };
    if url == nil {
        return nil;
    }
    let res: id = msg![env; url absoluteURL];
    retain(env, res);
    release(env, url);
    res
}

fn CFURLCreateWithFileSystemPath(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    file_path: CFStringRef,
    style: CFURLPathStyle,
    is_directory: bool,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    assert_eq!(style, kCFURLPOSIXPathStyle);
    let url: id = msg_class![env; NSURL alloc];
    msg![env; url initFileURLWithPath:file_path isDirectory:is_directory]
}

fn CFURLCreateWithString(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url_string: CFStringRef,
    base_url: CFURLRef,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    assert!(base_url.is_null()); // TODO
    let url: id = msg_class![env; NSURL alloc];
    msg![env; url initWithString:url_string]
}

fn CFURLCopyAbsoluteURL(env: &mut Environment, url: CFURLRef) -> CFURLRef {
    let absolute: CFURLRef = msg![env; url absoluteURL];
    retain(env, absolute)
}

pub fn CFURLCopyPathExtension(env: &mut Environment, url: CFURLRef) -> CFStringRef {
    let path = msg![env; url path];
    let ext = msg![env; path pathExtension];
    msg![env; ext copy]
}

fn CFURLCopyFileSystemPath(
    env: &mut Environment,
    url: CFURLRef,
    style: CFURLPathStyle,
) -> CFStringRef {
    assert_eq!(style, kCFURLPOSIXPathStyle);
    let path: CFStringRef = msg![env; url path];
    msg![env; path copy]
}

fn CFURLCreateCopyAppendingPathComponent(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url: CFURLRef,
    path_component: CFStringRef,
    is_directory: bool,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    let new_url =
        msg![env; url URLByAppendingPathComponent:path_component isDirectory:is_directory];
    msg![env; new_url copy]
}

fn CFURLCreateCopyDeletingLastPathComponent(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url: CFURLRef,
) -> CFURLRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    let new_url = msg![env; url URLByDeletingLastPathComponent];
    msg![env; new_url copy]
}

fn CFURLHasDirectoryPath(env: &mut Environment, url: CFURLRef) -> bool {
    assert!(!url.is_null());

    let path = msg![env; url path];
    if msg![env; path isEqual:(get_static_str(env, "//"))] {
        // Special case
        return false;
    }
    // Note: cannot use `lastPathComponent` here!
    let components: id = msg![env; path pathComponents];
    let count: NSUInteger = msg![env; components count];
    if count == 0 {
        return false;
    }
    let last: id = msg![env; components objectAtIndex:(count - 1)];
    msg![env; last isEqual:(get_static_str(env, "/"))]
        || msg![env; last isEqual:(get_static_str(env, "."))]
        || msg![env; last isEqual:(get_static_str(env, ".."))]
}

// The # sign and square brackets [] should be reserved, but from testing
// they're not.
const unescaped_url_chars: &str =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~!$&'()*+,/:;=?@";
static UNESCAPED_URL_CHARS: LazyLock<HashSet<char>> =
    LazyLock::new(|| HashSet::from_iter(unescaped_url_chars.chars()));

pub fn CFURLCreateStringByAddingPercentEscapes(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    original_string: CFStringRef,
    to_leave_unescaped: CFStringRef,
    to_be_escaped: CFStringRef,
    encoding: CFStringEncoding,
) -> CFStringRef {
    fn percent_encode(string: &mut String, c: char) {
        let mut buf = [0; 4];
        c.encode_utf8(&mut buf);
        for b in buf.iter().take(c.len_utf8()) {
            let _ = write!(string, "%{:02X}", b);
        }
    }
    // This has (kinda) weird semantics if a character is specified to be both
    // escaped and unescaped. If a character is specified twice, it will do the
    // opposite of what it originally does (url safe chars are escaped and vice
    // versa)
    assert_eq!(encoding, kCFStringEncodingUTF8);
    assert_eq!(allocator, kCFAllocatorDefault);
    let leave_unescaped: HashSet<char> = if to_leave_unescaped != nil {
        HashSet::from_iter(to_rust_string(env, to_leave_unescaped).chars())
    } else {
        HashSet::new()
    };
    let escaped: HashSet<char> = if to_be_escaped != nil {
        HashSet::from_iter(to_rust_string(env, to_be_escaped).chars())
    } else {
        HashSet::new()
    };
    let original = to_rust_string(env, original_string);
    let mut final_string = String::with_capacity(original.len());
    for c in original.chars() {
        if UNESCAPED_URL_CHARS.contains(&c) {
            if escaped.contains(&c) {
                percent_encode(&mut final_string, c);
            } else {
                final_string.push(c);
            }
        } else {
            if leave_unescaped.contains(&c) {
                final_string.push(c);
            } else {
                percent_encode(&mut final_string, c);
            }
        }
    }
    log_dbg!("CFURLCreateStringByAddingPercentEscapes(original_string: {original}, to_leave_unescaped: {leave_unescaped:?}, to_be_escaped: {escaped:?}) -> {final_string}");
    from_rust_string(env, final_string)
}

const kCFURLFileExists: &str = "kCFURLFileExists";
const kCFURLFileLength: &str = "kCFURLFileLength";
const kCFURLResourceNotFoundError: i32 = -12;

/// The old resource API: only properties of local files are supported.
fn CFURLCreatePropertyFromResource(
    env: &mut Environment,
    allocator: CFAllocatorRef,
    url: CFURLRef,
    property: CFStringRef,
    error_code: MutPtr<i32>,
) -> super::CFTypeRef {
    assert!(allocator == kCFAllocatorDefault || env.mem.read(allocator).is_system_default()); // unimplemented
    let path: id = msg![env; url path];
    let path = to_rust_string(env, path);
    let path = crate::fs::GuestPath::new(&path);
    let property = to_rust_string(env, property);
    let (value, error): (id, i32) = match &*property {
        kCFURLFileExists => {
            let exists = env.fs.exists(path);
            let number: id = msg_class![env; NSNumber alloc];
            (msg![env; number initWithBool:exists], 0)
        }
        kCFURLFileLength => match env.fs.size(path) {
            Ok(size) => {
                let number: id = msg_class![env; NSNumber alloc];
                (msg![env; number initWithLongLong:(size as i64)], 0)
            }
            Err(()) => (nil, kCFURLResourceNotFoundError),
        },
        _ => unimplemented!("CFURLCreatePropertyFromResource {:?}", property),
    };
    if !error_code.is_null() {
        env.mem.write(error_code, error);
    }
    value
}

pub const CONSTANTS: ConstantExports = &[
    (
        "_kCFURLFileExists",
        HostConstant::NSString(kCFURLFileExists),
    ),
    (
        "_kCFURLFileLength",
        HostConstant::NSString(kCFURLFileLength),
    ),
];

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CFURLCreatePropertyFromResource(_, _, _, _)),
    export_c_func!(CFURLGetFileSystemRepresentation(_, _, _, _)),
    export_c_func!(CFURLCreateFromFileSystemRepresentation(_, _, _, _)),
    export_c_func!(CFURLCreateWithBytes(_, _, _, _, _)),
    export_c_func!(CFURLCreateAbsoluteURLWithBytes(_, _, _, _, _, _)),
    export_c_func!(CFURLCreateWithFileSystemPath(_, _, _, _)),
    export_c_func!(CFURLCreateWithString(_, _, _)),
    export_c_func!(CFURLCopyAbsoluteURL(_)),
    export_c_func!(CFURLCopyPathExtension(_)),
    export_c_func!(CFURLCopyFileSystemPath(_, _)),
    export_c_func!(CFURLCreateCopyAppendingPathComponent(_, _, _, _)),
    export_c_func!(CFURLCreateCopyDeletingLastPathComponent(_, _)),
    export_c_func!(CFURLHasDirectoryPath(_)),
    export_c_func!(CFURLCreateStringByAddingPercentEscapes(_, _, _, _, _)),
];
