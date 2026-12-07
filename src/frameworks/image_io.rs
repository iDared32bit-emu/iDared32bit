/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! The Image I/O framework: `CGImageSource` for image files.
//!
//! Files are decoded whole when the source is made, so a source is always
//! complete. Only one image per file, and no EXIF metadata is read.

use crate::dyld::{export_c_func, ConstantExports, FunctionExports, HostConstant, HostDylib};
use crate::frameworks::core_foundation::cf_dictionary::CFDictionaryRef;
use crate::frameworks::core_foundation::{CFIndex, CFTypeRef};
use crate::frameworks::core_graphics::cg_image::{self, CGImageRef};
use crate::frameworks::foundation::{ns_dictionary, ns_string, ns_url};
use crate::image::Image;
use crate::objc::{id, msg_class, nil, objc_classes, ClassExports, HostObject, NSZonePtr};
use crate::Environment;

pub const DYLIB: HostDylib = HostDylib {
    path: "/System/Library/Frameworks/ImageIO.framework/ImageIO",
    aliases: &[],
    class_exports: &[CLASSES],
    constant_exports: &[CONSTANTS],
    function_exports: &[FUNCTIONS],
};

type CGImageSourceRef = CFTypeRef;
type CGImageSourceStatus = i32;
const kCGImageStatusUnknownType: CGImageSourceStatus = -3;
const kCGImageStatusComplete: CGImageSourceStatus = 0;

const kCGImagePropertyOrientation: &str = "Orientation";
const kCGImagePropertyPixelWidth: &str = "PixelWidth";
const kCGImagePropertyPixelHeight: &str = "PixelHeight";

struct CGImageSourceHostObject {
    /// [None] if the file couldn't be decoded.
    image: Option<Image>,
}
impl HostObject for CGImageSourceHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation _touchHLE_CGImageSource: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(CGImageSourceHostObject { image: None });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

@end

};

fn CGImageSourceCreateWithURL(
    env: &mut Environment,
    url: id, // CFURLRef
    _options: CFDictionaryRef,
) -> CGImageSourceRef {
    let Some(path) = ns_url::to_rust_path_if_local(env, url) else {
        return nil;
    };
    let Ok(bytes) = env.fs.read(&path) else {
        log!("CGImageSourceCreateWithURL: can't read {:?}", path);
        return nil;
    };
    let image = Image::from_bytes(&bytes)
        .inspect_err(|e| {
            log!("CGImageSourceCreateWithURL({path:?}): {e}");
        })
        .ok();
    let source: id = msg_class![env; _touchHLE_CGImageSource alloc];
    env.objc.borrow_mut::<CGImageSourceHostObject>(source).image = image;
    source
}

fn CGImageSourceGetStatus(env: &mut Environment, source: CGImageSourceRef) -> CGImageSourceStatus {
    match env.objc.borrow::<CGImageSourceHostObject>(source).image {
        Some(_) => kCGImageStatusComplete,
        None => kCGImageStatusUnknownType,
    }
}

fn CGImageSourceCreateImageAtIndex(
    env: &mut Environment,
    source: CGImageSourceRef,
    index: CFIndex,
    _options: CFDictionaryRef,
) -> CGImageRef {
    let host_object = env.objc.borrow::<CGImageSourceHostObject>(source);
    match &host_object.image {
        Some(image) if index == 0 => {
            let image = image.clone();
            cg_image::from_image(env, image)
        }
        _ => nil,
    }
}

fn CGImageSourceCopyPropertiesAtIndex(
    env: &mut Environment,
    source: CGImageSourceRef,
    index: CFIndex,
    _options: CFDictionaryRef,
) -> CFDictionaryRef {
    let host_object = env.objc.borrow::<CGImageSourceHostObject>(source);
    let (width, height) = match &host_object.image {
        Some(image) if index == 0 => image.dimensions(),
        _ => return nil,
    };
    // No orientation, as EXIF isn't read: images are drawn as stored.
    let width_key = ns_string::get_static_str(env, kCGImagePropertyPixelWidth);
    let height_key = ns_string::get_static_str(env, kCGImagePropertyPixelHeight);
    let width: id = msg_class![env; NSNumber numberWithUnsignedInt:width];
    let height: id = msg_class![env; NSNumber numberWithUnsignedInt:height];
    ns_dictionary::dict_from_keys_and_objects(env, &[(width_key, width), (height_key, height)])
}

pub const CONSTANTS: ConstantExports = &[
    (
        "_kCGImagePropertyOrientation",
        HostConstant::NSString(kCGImagePropertyOrientation),
    ),
    (
        "_kCGImagePropertyPixelWidth",
        HostConstant::NSString(kCGImagePropertyPixelWidth),
    ),
    (
        "_kCGImagePropertyPixelHeight",
        HostConstant::NSString(kCGImagePropertyPixelHeight),
    ),
];

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CGImageSourceCreateWithURL(_, _)),
    export_c_func!(CGImageSourceGetStatus(_)),
    export_c_func!(CGImageSourceCreateImageAtIndex(_, _, _)),
    export_c_func!(CGImageSourceCopyPropertiesAtIndex(_, _, _)),
];
