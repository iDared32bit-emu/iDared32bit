/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CGImage.h`

use super::cg_color_space::{
    kCGColorSpaceGenericRGB, kCGColorSpaceModelRGB, CGColorSpaceCreateWithName,
    CGColorSpaceGetModel, CGColorSpaceRef,
};
use super::cg_data_provider::{self, CGDataProviderRef};
use super::cg_geometry::{CGPointZero, CGRectIntegral, CGRectIntersection, CGRectNull};
use super::{CGFloat, CGRect, CGSize};
use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_foundation::{CFRelease, CFRetain, CFTypeRef};
use crate::frameworks::foundation::ns_string;
use crate::image::Image;
use crate::mem::{ConstPtr, GuestUSize};
use crate::objc::{
    autorelease, nil, objc_classes, release, retain, ClassExports, HostObject, ObjC,
};
use crate::Environment;

pub type CGImageAlphaInfo = u32;
pub const kCGImageAlphaNone: CGImageAlphaInfo = 0;
pub const kCGImageAlphaPremultipliedLast: CGImageAlphaInfo = 1;
pub const kCGImageAlphaPremultipliedFirst: CGImageAlphaInfo = 2;
pub const kCGImageAlphaLast: CGImageAlphaInfo = 3;
pub const kCGImageAlphaFirst: CGImageAlphaInfo = 4;
pub const kCGImageAlphaNoneSkipLast: CGImageAlphaInfo = 5;
pub const kCGImageAlphaNoneSkipFirst: CGImageAlphaInfo = 6;
pub const kCGImageAlphaOnly: CGImageAlphaInfo = 7;

pub type CGImageByteOrderInfo = u32;
pub const kCGImageByteOrderMask: CGImageByteOrderInfo = 0x7000;
pub const kCGImageByteOrderDefault: CGImageByteOrderInfo = 0 << 12;
#[allow(dead_code)]
pub const kCGImageByteOrder16Little: CGImageByteOrderInfo = 1 << 12;
pub const kCGImageByteOrder32Little: CGImageByteOrderInfo = 2 << 12;
#[allow(dead_code)]
pub const kCGImageByteOrder16Big: CGImageByteOrderInfo = 3 << 12;
pub const kCGImageByteOrder32Big: CGImageByteOrderInfo = 4 << 12;

pub type CGBitmapInfo = u32;
pub const kCGBitmapAlphaInfoMask: CGBitmapInfo = 0x1F; // huh, it's not 0x7?
pub const kCGBitmapByteOrderMask: CGBitmapInfo = kCGImageByteOrderMask;
// TODO: other stuff in this enum (for now, always assert the rest is 0)

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

// CGImage seems to be a CFType-based type, but in our implementation those
// are just Objective-C types, so we need a class for it, but its name is not
// visible anywhere.
@implementation _touchHLE_CGImage: NSObject

- (())dealloc {
    let source = env.objc.borrow_mut::<CGImageHostObject>(this).source.take();
    if let Some(source) = source {
        release(env, source.provider);
    }
    env.objc.dealloc_object(this, &mut env.mem)
}

@end

};

struct CGImageHostObject {
    image: Image,
    /// For an image over memory the app can change, where to read it again.
    source: Option<ImageSource>,
    /// An image mask (`CGImageMaskCreate`): only its alpha is used, and it's
    /// drawn in the fill colour.
    is_mask: bool,
}

/// `CGImageCreate`'s arguments, for an image made over a data provider
/// whose memory the app keeps (`CGDataProviderCreateWithData`). On iOS such
/// an image shows what's in that memory when it's used (emulators draw
/// their frames this way), so it's read again before being copied or drawn.
struct ImageSource {
    /// Retained.
    provider: CGDataProviderRef,
    size: (GuestUSize, GuestUSize),
    layout: (GuestUSize, GuestUSize, GuestUSize),
    alpha_info: CGImageAlphaInfo,
    byte_order: CGImageByteOrderInfo,
}

/// Reads an image over app memory again (see [ImageSource]).
pub(crate) fn refresh(env: &mut Environment, image: CGImageRef) {
    let Some(source) = &env.objc.borrow::<CGImageHostObject>(image).source else {
        return;
    };
    let &ImageSource {
        provider,
        size,
        layout,
        alpha_info,
        byte_order,
    } = source;
    let bytes = cg_data_provider::borrow_bytes(env, provider);
    let pixels = convert_to_rgba(bytes, size, layout, alpha_info, byte_order);
    env.objc.borrow_mut::<CGImageHostObject>(image).image = Image::from_pixel_vec(pixels, size);
}
impl HostObject for CGImageHostObject {}

pub type CGImageRef = CFTypeRef;
pub fn CGImageRelease(env: &mut Environment, c: CGImageRef) {
    if !c.is_null() {
        CFRelease(env, c);
    }
}
pub fn CGImageRetain(env: &mut Environment, c: CGImageRef) -> CGImageRef {
    if !c.is_null() {
        CFRetain(env, c)
    } else {
        c
    }
}

/// Shortcut for use by `UIImage`: directly construct a `CGImage` instance from
/// an [Image] instance.
pub fn from_image(env: &mut Environment, image: Image) -> CGImageRef {
    let host_obj = Box::new(CGImageHostObject {
        image,
        source: None,
        is_mask: false,
    });
    let class = env.objc.get_known_class("_touchHLE_CGImage", &mut env.mem);
    env.objc.alloc_object(class, host_obj, &mut env.mem)
}

/// Shortcut for use by `CGBitmapContext` etc: borrow the [Image] from a
/// `CGImage` instance.
pub fn borrow_image(objc: &ObjC, image: CGImageRef) -> &Image {
    &objc.borrow::<CGImageHostObject>(image).image
}

/// Whether an image is an image mask (`CGImageMaskCreate`).
pub fn is_mask(objc: &ObjC, image: CGImageRef) -> bool {
    objc.borrow::<CGImageHostObject>(image).is_mask
}

/// Shortcut used by the app picker, counterpart to [borrow_image].
/// FIXME: This should not exist!
pub fn borrow_image_mut(objc: &mut ObjC, image: CGImageRef) -> &mut Image {
    &mut objc.borrow_mut::<CGImageHostObject>(image).image
}

// TODO: More create methods.

fn CGImageCreate(
    env: &mut Environment,
    width: GuestUSize,
    height: GuestUSize,
    bits_per_component: GuestUSize,
    bits_per_pixel: GuestUSize,
    bytes_per_row: GuestUSize,
    colorspace: CGColorSpaceRef,
    bitmap_info: CGBitmapInfo,
    provider: CGDataProviderRef,
    decode: ConstPtr<CGFloat>,
    _should_interpolate: bool, // TODO
    _intent: i32,              // TODO (should be CGColorRenderingIntent)
) -> CGImageRef {
    log_dbg!(
        "CGImageCreate w {}, h {}, bpc {}, bpp {}, bpr {}, bi {}",
        width,
        height,
        bits_per_component,
        bits_per_pixel,
        bytes_per_row,
        bitmap_info
    );
    assert!(decode.is_null()); // TODO
    assert_eq!(CGColorSpaceGetModel(env, colorspace), kCGColorSpaceModelRGB);

    let byte_order = bitmap_info & kCGBitmapByteOrderMask;
    let alpha_info = bitmap_info & kCGBitmapAlphaInfoMask;
    assert_eq!(alpha_info | byte_order, bitmap_info); // TODO: float formats
    let bytes = cg_data_provider::borrow_bytes(env, provider);
    let pixels = convert_to_rgba(
        bytes,
        (width, height),
        (bits_per_component, bits_per_pixel, bytes_per_row),
        alpha_info,
        byte_order,
    );

    let image = Image::from_pixel_vec(pixels, (width, height));
    let image = from_image(env, image);
    if cg_data_provider::is_app_memory(env, provider) {
        retain(env, provider);
        env.objc.borrow_mut::<CGImageHostObject>(image).source = Some(ImageSource {
            provider,
            size: (width, height),
            layout: (bits_per_component, bits_per_pixel, bytes_per_row),
            alpha_info,
            byte_order,
        });
    }
    image
}

/// Reads `CGImageCreate`'s pixels into premultiplied RGBA, 8 bits each:
/// 8-bit components in 24 or 32 bits, or 5-bit ones in 16 bits.
fn convert_to_rgba(
    bytes: &[u8],
    (width, height): (GuestUSize, GuestUSize),
    (bpc, bpp, bytes_per_row): (GuestUSize, GuestUSize, GuestUSize),
    alpha_info: CGImageAlphaInfo,
    byte_order: CGImageByteOrderInfo,
) -> Vec<u8> {
    let alpha_first = matches!(
        alpha_info,
        kCGImageAlphaPremultipliedFirst | kCGImageAlphaFirst | kCGImageAlphaNoneSkipFirst
    );
    let alpha_last = matches!(
        alpha_info,
        kCGImageAlphaPremultipliedLast | kCGImageAlphaLast | kCGImageAlphaNoneSkipLast
    );
    let has_alpha = matches!(
        alpha_info,
        kCGImageAlphaPremultipliedFirst
            | kCGImageAlphaPremultipliedLast
            | kCGImageAlphaFirst
            | kCGImageAlphaLast
    );
    let straight = matches!(alpha_info, kCGImageAlphaFirst | kCGImageAlphaLast);
    let bytes_per_pixel = (bpp / 8) as usize;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height as usize {
        let row = &bytes[y * bytes_per_row as usize..];
        for x in 0..width as usize {
            let p = &row[x * bytes_per_pixel..][..bytes_per_pixel];
            // Components in memory order: alpha (or the skipped bits) first
            // or last, then red, green and blue.
            let [r, g, b, a] = match (bpc, bpp) {
                (8, 32) => {
                    let mut p: [u8; 4] = p.try_into().unwrap();
                    if byte_order == kCGImageByteOrder32Little {
                        p.reverse();
                    }
                    match (alpha_first, alpha_last) {
                        (true, _) => [p[1], p[2], p[3], p[0]],
                        (_, true) => p,
                        _ => panic!("32 bits per pixel without alpha"),
                    }
                }
                (8, 24) if alpha_info == kCGImageAlphaNone => [p[0], p[1], p[2], 255],
                (5, 16) if !has_alpha => {
                    let v = if byte_order == kCGImageByteOrder16Little {
                        u16::from_le_bytes([p[0], p[1]])
                    } else {
                        u16::from_be_bytes([p[0], p[1]])
                    };
                    // The unused bit is first (the top one) or last.
                    let v = if alpha_last { v >> 1 } else { v };
                    let c = |shift: u16| {
                        let c = ((v >> shift) & 31) as u8;
                        (c << 3) | (c >> 2)
                    };
                    [c(10), c(5), c(0), 255]
                }
                _ => unimplemented!(
                    "CGImageCreate: {bpc} bits per component, {bpp} per pixel, alpha {alpha_info}"
                ),
            };
            let a = if has_alpha { a } else { 255 };
            let pm = |c: u8| {
                if straight {
                    ((c as u32 * a as u32 + 127) / 255) as u8
                } else {
                    c
                }
            };
            pixels.extend_from_slice(&[pm(r), pm(g), pm(b), a]);
        }
    }
    pixels
}

/// Samples of 1, 2, 4 or 8 bits, where 0 is painted and the maximum isn't
/// (or the other way round with a decode array of `[1, 0]`). Kept as black
/// with the painted amount as alpha.
fn CGImageMaskCreate(
    env: &mut Environment,
    width: GuestUSize,
    height: GuestUSize,
    bits_per_component: GuestUSize,
    bits_per_pixel: GuestUSize,
    bytes_per_row: GuestUSize,
    provider: CGDataProviderRef,
    decode: ConstPtr<CGFloat>,
    _should_interpolate: bool, // TODO
) -> CGImageRef {
    let bpc = bits_per_component;
    assert!(matches!(bpc, 1 | 2 | 4 | 8) && bits_per_pixel == bpc);
    let inverted = if decode.is_null() {
        false
    } else {
        let decode = [env.mem.read(decode), env.mem.read(decode + 1)];
        assert!(matches!(decode, [0.0, 1.0] | [1.0, 0.0]), "{decode:?}");
        decode == [1.0, 0.0]
    };
    let max = (1u32 << bpc) - 1;
    let bytes = cg_data_provider::borrow_bytes(env, provider);
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    for y in 0..height as usize {
        let row = &bytes[y * bytes_per_row as usize..];
        for x in 0..width as usize {
            let bit = x * bpc as usize;
            let byte = row[bit / 8] as u32;
            let sample = (byte >> (8 - bpc as usize - bit % 8)) & max;
            let painted = if inverted { sample } else { max - sample };
            pixels.extend_from_slice(&[0, 0, 0, (painted * 255 / max) as u8]);
        }
    }
    let image = Image::from_pixel_vec(pixels, (width, height));
    let image = from_image(env, image);
    env.objc.borrow_mut::<CGImageHostObject>(image).is_mask = true;
    image
}

fn CGImageCreateCopy(env: &mut Environment, image: CGImageRef) -> CGImageRef {
    if image.is_null() {
        return image;
    }
    refresh(env, image);
    let new_image = env.objc.borrow::<CGImageHostObject>(image).image.clone();
    from_image(env, new_image)
}

fn CGImageCreateCopyWithColorSpace(
    env: &mut Environment,
    image: CGImageRef,
    color_space: CGColorSpaceRef,
) -> CGImageRef {
    let image_color_space = CGImageGetColorSpace(env, image);
    assert_eq!(
        CGColorSpaceGetModel(env, image_color_space),
        CGColorSpaceGetModel(env, color_space)
    );
    // If color space matches, we could just create a copy.
    let new_image = env.objc.borrow::<CGImageHostObject>(image).image.clone();
    from_image(env, new_image)
}

fn CGImageCreateWithPNGDataProvider(
    env: &mut Environment,
    source: CGDataProviderRef,
    decode: ConstPtr<CGFloat>,
    _should_interpolate: bool, // TODO
    _intent: i32,              // TODO (should be CGColorRenderingIntent)
) -> CGImageRef {
    assert!(decode.is_null()); // TODO

    let bytes = cg_data_provider::borrow_bytes(env, source);
    let Ok(image) = Image::from_bytes(bytes) else {
        // Docs don't say what happens on failure, but this would make sense.
        return nil;
    };

    from_image(env, image)
}

fn CGImageCreateWithJPEGDataProvider(
    env: &mut Environment,
    source: CGDataProviderRef,
    decode: ConstPtr<CGFloat>,
    _should_interpolate: bool, // TODO
    _intent: i32,              // TODO (should be CGColorRenderingIntent)
) -> CGImageRef {
    assert!(decode.is_null());

    let bytes = cg_data_provider::borrow_bytes(env, source);
    let Ok(image) = Image::from_bytes(bytes) else {
        // Docs don't say what happens on failure, but this would make sense.
        return nil;
    };

    from_image(env, image)
}

fn CGImageGetAlphaInfo(env: &mut Environment, image: CGImageRef) -> CGImageAlphaInfo {
    // our Image type always returns premultiplied RGBA
    // (the premultiplied part must match what the real UIImage does, but
    // considering CgBI's design, maybe the order doesn't?)
    // Files without alpha have none on iOS: some games make their own
    // transparency then (a key colour). Our pixels still take 32 bits.
    if borrow_image(&env.objc, image).is_opaque() {
        kCGImageAlphaNoneSkipLast
    } else {
        kCGImageAlphaPremultipliedLast
    }
}

fn CGImageGetColorSpace(env: &mut Environment, _image: CGImageRef) -> CGColorSpaceRef {
    // Caller must release
    // FIXME: what if a loaded image is not sRGB?

    let srgb_name = ns_string::get_static_str(env, kCGColorSpaceGenericRGB);
    CGColorSpaceCreateWithName(env, srgb_name)
}

pub fn CGImageGetWidth(env: &mut Environment, image: CGImageRef) -> GuestUSize {
    let (width, _height) = env
        .objc
        .borrow::<CGImageHostObject>(image)
        .image
        .dimensions();
    width
}
pub fn CGImageGetHeight(env: &mut Environment, image: CGImageRef) -> GuestUSize {
    let (_width, height) = env
        .objc
        .borrow::<CGImageHostObject>(image)
        .image
        .dimensions();
    height
}
fn CGImageGetBitsPerPixel(_env: &mut Environment, _image: CGImageRef) -> GuestUSize {
    32
}
fn CGImageGetBytesPerRow(env: &mut Environment, image: CGImageRef) -> GuestUSize {
    let (width, _height) = env
        .objc
        .borrow::<CGImageHostObject>(image)
        .image
        .dimensions();
    width * 4
}

fn CGImageGetDataProvider(env: &mut Environment, image: CGImageRef) -> CGDataProviderRef {
    // CGImageGetDataProvider() seems to be intended to return the underlying
    // data provider that is retained by the CGImage. That's not how CGImage is
    // implemented here though, so instead we make a data provider that
    // retains the CGImage: exactly the opposite approach!
    let cg_data_provider = cg_data_provider::from_cg_image(env, image);
    // CGImageGetDataProvider() isn't meant to return a new object, so the
    // caller won't free this. The CGImage can't retain the CGDataProvider
    // without causing a cycle, so let's autorelease it instead.
    autorelease(env, cg_data_provider)
}

fn CGImageGetBitsPerComponent(_: &mut Environment, _: CGImageRef) -> GuestUSize {
    8 // Fix this when we support anything else
}

fn CGImageCreateWithImageInRect(
    env: &mut Environment,
    image: CGImageRef,
    rect: CGRect,
) -> CGImageRef {
    refresh(env, image);
    let (img_w, img_h) = borrow_image(&env.objc, image).dimensions();
    log_dbg!(
        "CGImageCreateWithImageInRect: rect {:?}, img dim {:?}",
        rect,
        (img_w, img_h)
    );
    let rect = CGRectIntegral(env, rect);
    let intersect = CGRectIntersection(
        env,
        rect,
        CGRect {
            origin: CGPointZero,
            size: CGSize {
                width: img_w as CGFloat,
                height: img_h as CGFloat,
            },
        },
    );
    assert!(intersect != CGRectNull);
    let (x, y, w, h) = (
        intersect.origin.x as u32,
        intersect.origin.y as u32,
        intersect.size.width as u32,
        intersect.size.height as u32,
    );
    assert_eq!(32, CGImageGetBitsPerPixel(env, image));
    let mut new_pixels = Vec::with_capacity((w * h * 4) as usize);
    let old_pixels = borrow_image(&env.objc, image).pixels();
    for i in 0..h {
        new_pixels.extend_from_slice(
            &old_pixels[((y + i) * img_w * 4 + x * 4) as usize..][..(w * 4) as usize],
        );
    }
    // Note: instead of keeping reference to the orig image,
    // we're creating a copy here
    let new_img = Image::from_pixel_vec(new_pixels, (w, h));
    from_image(env, new_img)
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CGImageRelease(_)),
    export_c_func!(CGImageRetain(_)),
    export_c_func!(CGImageCreate(_, _, _, _, _, _, _, _, _, _, _)),
    export_c_func!(CGImageMaskCreate(_, _, _, _, _, _, _, _)),
    export_c_func!(CGImageCreateCopy(_)),
    export_c_func!(CGImageCreateCopyWithColorSpace(_, _)),
    export_c_func!(CGImageCreateWithPNGDataProvider(_, _, _, _)),
    export_c_func!(CGImageCreateWithJPEGDataProvider(_, _, _, _)),
    export_c_func!(CGImageGetAlphaInfo(_)),
    export_c_func!(CGImageGetColorSpace(_)),
    export_c_func!(CGImageGetWidth(_)),
    export_c_func!(CGImageGetHeight(_)),
    export_c_func!(CGImageGetBitsPerPixel(_)),
    export_c_func!(CGImageGetBytesPerRow(_)),
    export_c_func!(CGImageGetDataProvider(_)),
    export_c_func!(CGImageGetBitsPerComponent(_)),
    export_c_func!(CGImageCreateWithImageInRect(_, _)),
];
