/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CGBitmapContext.h`

use super::cg_affine_transform::{CGAffineTransform, CGAffineTransformIdentity};
use super::cg_color_space::{
    kCGColorSpaceGenericGray, kCGColorSpaceGenericRGB, kCGColorSpaceModelMonochrome,
    CGColorSpaceHostObject, CGColorSpaceRef,
};
use super::cg_context::{
    blend_mode_name, kCGBlendModeClear, kCGBlendModeColor, kCGBlendModeCopy, kCGBlendModeDarken,
    kCGBlendModeHue, kCGBlendModeLighten, kCGBlendModeLuminosity, kCGBlendModeMultiply,
    kCGBlendModeNormal, kCGBlendModeSaturation, kCGBlendModeScreen, kCGBlendModeSourceAtop,
    kCGBlendModeSourceIn, kCGBlendModeSourceOut, CGBlendMode, CGContextHostObject, CGContextRef,
    CGContextSubclass,
};
use super::cg_gradient::{self, CGGradientRef};
use super::cg_image::{
    self, kCGBitmapAlphaInfoMask, kCGBitmapByteOrderMask, kCGImageAlphaFirst, kCGImageAlphaLast,
    kCGImageAlphaNone, kCGImageAlphaNoneSkipFirst, kCGImageAlphaNoneSkipLast, kCGImageAlphaOnly,
    kCGImageAlphaPremultipliedFirst, kCGImageAlphaPremultipliedLast, kCGImageByteOrder32Big,
    kCGImageByteOrder32Little, kCGImageByteOrderDefault, CGBitmapInfo, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGImageRef,
};
use super::cg_path::{kCGLineCapButt, kCGLineCapRound, kCGLineCapSquare};
use super::{CGFloat, CGPoint, CGRect};
use crate::dyld::{export_c_func, FunctionExports};
use crate::image::{gamma_decode, gamma_encode, Image};
use crate::mem::{GuestUSize, Mem, MutVoidPtr, Ptr};
use crate::objc::ObjC;
use crate::Environment;
use std::rc::Rc;

#[derive(Copy, Clone)]
pub(super) struct CGBitmapContextData {
    pub(super) data: MutVoidPtr,
    pub(super) data_is_owned: bool,
    width: GuestUSize,
    height: GuestUSize,
    bits_per_component: GuestUSize,
    bytes_per_row: GuestUSize,
    color_space: &'static str,
    alpha_info: CGImageAlphaInfo,
    byte_order: CGImageByteOrderInfo,
    /// Rows in memory from y = 0 down, as UIKit's flipped contexts keep them.
    top_row_first: bool,
}

pub fn CGBitmapContextCreate(
    env: &mut Environment,
    data: MutVoidPtr,
    width: GuestUSize,
    height: GuestUSize,
    bits_per_component: GuestUSize,
    bytes_per_row: GuestUSize,
    color_space: CGColorSpaceRef,
    bitmap_info: u32,
) -> CGContextRef {
    assert!(bits_per_component == 8); // TODO: support other bit depths

    let color_space = env.objc.borrow::<CGColorSpaceHostObject>(color_space).name;

    let component_count = match color_space {
        kCGColorSpaceGenericRGB => components_for_rgb(bitmap_info).unwrap(),
        kCGColorSpaceGenericGray => components_for_gray(bitmap_info).unwrap(),
        _ => unimplemented!("support other color spaces"),
    };

    let (data, data_is_owned, bytes_per_row) = if data.is_null() {
        let bytes_per_row = if bytes_per_row == 0 {
            width.checked_mul(component_count).unwrap()
        } else {
            bytes_per_row
        };
        let total_size = bytes_per_row.checked_mul(height).unwrap();
        let data = env.mem.alloc(total_size);
        (data, true, bytes_per_row)
    } else {
        // Zero is fine when there are no pixels (e.g. an empty string's
        // texture).
        assert!(bytes_per_row != 0 || width == 0 || height == 0);
        (data, false, bytes_per_row)
    };

    let host_object = CGContextHostObject {
        subclass: CGContextSubclass::CGBitmapContext(CGBitmapContextData {
            data,
            data_is_owned,
            width,
            height,
            bits_per_component,
            bytes_per_row,
            color_space,
            alpha_info: bitmap_info & kCGBitmapAlphaInfoMask,
            byte_order: bitmap_info & kCGBitmapByteOrderMask,
            top_row_first: false,
        }),
        // TODO: is this the correct default?
        rgb_fill_color: (0.0, 0.0, 0.0, 0.0),
        rgb_stroke_color: (0.0, 0.0, 0.0, 0.0),
        font: Ptr::null(),
        font_size: 14.0,
        transform: CGAffineTransformIdentity,
        blend_mode: kCGBlendModeNormal,
        text_transform: None,
        text_position: CGPoint { x: 0.0, y: 0.0 },
        state_stack: Vec::new(),
        line_cap: kCGLineCapButt,
        line_width: 1.0,
        // Device gray, as on iOS.
        fill_color_space: kCGColorSpaceModelMonochrome,
        stroke_color_space: kCGColorSpaceModelMonochrome,
        path: tiny_skia::PathBuilder::new(),
        clip: None,
        should_antialias: true,
    };
    let isa = env
        .objc
        .get_known_class("_touchHLE_CGContext", &mut env.mem);
    env.objc
        .alloc_object(isa, Box::new(host_object), &mut env.mem)
}

fn CGBitmapContextGetData(env: &mut Environment, context: CGContextRef) -> MutVoidPtr {
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    bitmap_data.data
}

pub fn CGBitmapContextGetWidth(env: &mut Environment, context: CGContextRef) -> GuestUSize {
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    bitmap_data.width
}

pub fn CGBitmapContextGetHeight(env: &mut Environment, context: CGContextRef) -> GuestUSize {
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    bitmap_data.height
}

fn CGBitmapContextGetBytesPerRow(env: &mut Environment, context: CGContextRef) -> GuestUSize {
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    bitmap_data.bytes_per_row
}

pub fn CGBitmapContextCreateImage(env: &mut Environment, context: CGContextRef) -> CGImageRef {
    // TODO: Image::from_pixel_vec() should not exist, and this function should
    // support any bitmap format.
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    assert!(
        bitmap_data.bits_per_component == 8
            && bitmap_data.color_space == kCGColorSpaceGenericRGB
            && matches!(
                bitmap_data.alpha_info,
                kCGImageAlphaNoneSkipLast
                    | kCGImageAlphaPremultipliedLast
                    | kCGImageAlphaNoneSkipFirst
                    | kCGImageAlphaPremultipliedFirst
            )
    );
    // Convert to RGBA.
    let (r, g, b, a) = pixel_offsets(&bitmap_data);
    let row_bytes = env.mem.bytes_at(
        bitmap_data.data.cast(),
        bitmap_data.bytes_per_row * bitmap_data.height,
    );
    let mut pixels = Vec::with_capacity((bitmap_data.width * bitmap_data.height * 4) as usize);
    // A 0x0 context has no rows (and may have 0 bytes per row).
    for row in row_bytes.chunks(bitmap_data.bytes_per_row.max(1) as usize) {
        for pixel in row[..(bitmap_data.width * 4) as usize].chunks(4) {
            pixels.extend([pixel[r], pixel[g], pixel[b], a.map_or(255, |a| pixel[a])]);
        }
    }
    cg_image::from_image(
        env,
        Image::from_pixel_vec(pixels, (bitmap_data.width, bitmap_data.height)),
    )
}

fn components_for_rgb(bitmap_info: CGBitmapInfo) -> Result<GuestUSize, ()> {
    let byte_order = bitmap_info & kCGBitmapByteOrderMask;
    if byte_order == kCGImageByteOrder32Little {
        // Only makes sense for 4-byte pixels. See pixel_offsets.
        return match components_for_rgb(bitmap_info & !kCGBitmapByteOrderMask) {
            Ok(4) => Ok(4),
            _ => Err(()),
        };
    }
    if byte_order != kCGImageByteOrderDefault && byte_order != kCGImageByteOrder32Big {
        return Err(()); // TODO: handle other byte orders
    }

    let alpha_info = bitmap_info & kCGBitmapAlphaInfoMask;
    if (alpha_info | byte_order) != bitmap_info {
        return Err(()); // TODO: handle other cases (float)
    }
    match alpha_info & kCGBitmapAlphaInfoMask {
        kCGImageAlphaNone => Ok(3), // RGB
        kCGImageAlphaPremultipliedLast
        | kCGImageAlphaPremultipliedFirst
        | kCGImageAlphaLast
        | kCGImageAlphaFirst
        | kCGImageAlphaNoneSkipLast
        | kCGImageAlphaNoneSkipFirst => Ok(4), // RGBA/ARGB/RGBX/XRGB
        kCGImageAlphaOnly => Ok(1), // A
        _ => Err(()),               // unknown values
    }
}

fn components_for_gray(bitmap_info: CGBitmapInfo) -> Result<GuestUSize, ()> {
    let byte_order = bitmap_info & kCGBitmapByteOrderMask;
    if byte_order != kCGImageByteOrderDefault && byte_order != kCGImageByteOrder32Big {
        return Err(()); // TODO: handle other byte orders
    }

    let alpha_info = bitmap_info & kCGBitmapAlphaInfoMask;
    if (alpha_info | byte_order) != bitmap_info {
        return Err(()); // TODO: handle other cases (float)
    }
    match alpha_info & kCGBitmapAlphaInfoMask {
        kCGImageAlphaNone => Ok(1), // gray
        kCGImageAlphaPremultipliedLast
        | kCGImageAlphaPremultipliedFirst
        | kCGImageAlphaLast
        | kCGImageAlphaFirst
        | kCGImageAlphaNoneSkipLast
        | kCGImageAlphaNoneSkipFirst => Ok(2), // gray + alpha
        kCGImageAlphaOnly => Ok(1), // A
        _ => Err(()),               // unknown values
    }
}

fn bytes_per_pixel(data: &CGBitmapContextData) -> GuestUSize {
    let &CGBitmapContextData {
        bits_per_component,
        color_space,
        alpha_info,
        ..
    } = data;
    assert!(bits_per_component == 8);
    match color_space {
        kCGColorSpaceGenericRGB => components_for_rgb(alpha_info).unwrap(),
        kCGColorSpaceGenericGray => components_for_gray(alpha_info).unwrap(),
        _ => unimplemented!("support other color spaces"),
    }
}

fn get_pixels<'a>(data: &CGBitmapContextData, mem: &'a mut Mem) -> &'a mut [u8] {
    let pixel_data_size = data.height.checked_mul(data.bytes_per_row).unwrap();
    mem.bytes_at_mut(data.data.cast(), pixel_data_size)
}

/// Blends two RGBA non gamma-encoded values, with straight alpha,
/// using a blend mode.
fn blend_straight(
    bg: (f32, f32, f32, f32),
    fg: (f32, f32, f32, f32),
    blend_mode: CGBlendMode,
) -> (f32, f32, f32, f32) {
    assert_eq!(blend_mode, kCGBlendModeNormal); // TODO
    if fg.3 == 0.0 {
        // If fg.3 == 0.0 we attempt to blend fully transparent color.
        bg
    } else {
        let neg_fg_a = 1.0 - fg.3;
        let new_a = fg.3 + bg.3 * neg_fg_a; // Can't be 0 if fg.3 != 0
        (
            (fg.0 * fg.3 + bg.0 * bg.3 * neg_fg_a) / new_a,
            (fg.1 * fg.3 + bg.1 * bg.3 * neg_fg_a) / new_a,
            (fg.2 * fg.3 + bg.2 * bg.3 * neg_fg_a) / new_a,
            new_a,
        )
    }
}

/// Blends two RGBA non gamma-encoded values, with premultiplied alpha,
/// using a blend mode.
/// See [Blending](https://www.w3.org/TR/compositing-1/#blending) for details.
fn blend_premultiplied(
    bg: (f32, f32, f32, f32),
    fg: (f32, f32, f32, f32),
    blend_mode: CGBlendMode,
) -> (f32, f32, f32, f32) {
    if blend_mode == kCGBlendModeCopy {
        return fg;
    }

    let neg_bg_a = 1.0 - bg.3;
    let neg_fg_a = 1.0 - fg.3;
    let standard_alpha = fg.3 + bg.3 * neg_fg_a;

    // Blend
    let (blend_res, keep_fg_out, keep_bg_out, new_a) = match blend_mode {
        kCGBlendModeNormal => (
            (bg.3 * fg.0, bg.3 * fg.1, bg.3 * fg.2),
            true,
            true,
            standard_alpha,
        ),
        kCGBlendModeMultiply => (
            (bg.0 * fg.0, bg.1 * fg.1, bg.2 * fg.2),
            true,
            true,
            standard_alpha,
        ),
        kCGBlendModeScreen => (
            (
                fg.3 * bg.0 + bg.3 * fg.0 - bg.0 * fg.0,
                fg.3 * bg.1 + bg.3 * fg.1 - bg.1 * fg.1,
                fg.3 * bg.2 + bg.3 * fg.2 - bg.2 * fg.2,
            ),
            true,
            true,
            standard_alpha,
        ),
        kCGBlendModeDarken => (
            (
                (fg.3 * bg.0).min(bg.3 * fg.0),
                (fg.3 * bg.1).min(bg.3 * fg.1),
                (fg.3 * bg.2).min(bg.3 * fg.2),
            ),
            true,
            true,
            standard_alpha,
        ),
        kCGBlendModeLighten => (
            (
                (fg.3 * bg.0).max(bg.3 * fg.0),
                (fg.3 * bg.1).max(bg.3 * fg.1),
                (fg.3 * bg.2).max(bg.3 * fg.2),
            ),
            true,
            true,
            standard_alpha,
        ),
        kCGBlendModeSourceIn => (
            (bg.3 * fg.0, bg.3 * fg.1, bg.3 * fg.2),
            false,
            false,
            fg.3 * bg.3,
        ),
        kCGBlendModeSourceOut => ((0.0, 0.0, 0.0), true, false, fg.3 * neg_bg_a),
        kCGBlendModeSourceAtop => ((bg.3 * fg.0, bg.3 * fg.1, bg.3 * fg.2), false, true, bg.3),
        kCGBlendModeHue | kCGBlendModeSaturation | kCGBlendModeColor | kCGBlendModeLuminosity => {
            // These work on straight colors.
            let straight = |c: (f32, f32, f32, f32)| {
                if c.3 == 0.0 {
                    (0.0, 0.0, 0.0)
                } else {
                    (c.0 / c.3, c.1 / c.3, c.2 / c.3)
                }
            };
            let (cb, cs) = (straight(bg), straight(fg));
            let b = match blend_mode {
                kCGBlendModeHue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
                kCGBlendModeSaturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
                kCGBlendModeColor => set_lum(cs, lum(cb)),
                _ => set_lum(cb, lum(cs)),
            };
            let a = fg.3 * bg.3;
            ((a * b.0, a * b.1, a * b.2), true, true, standard_alpha)
        }
        _ => unimplemented!(
            "blend mode {} / {}",
            blend_mode,
            blend_mode_name(blend_mode)
        ),
    };

    // Compose
    let fg_out = if keep_fg_out { neg_bg_a } else { 0.0 };
    let bg_out = if keep_bg_out { neg_fg_a } else { 0.0 };
    (
        fg.0 * fg_out + blend_res.0 + bg.0 * bg_out,
        fg.1 * fg_out + blend_res.1 + bg.1 * bg_out,
        fg.2 * fg_out + blend_res.2 + bg.2 * bg_out,
        new_a,
    )
}

// Helpers for the non-separable blend modes, from the same spec.
type Rgb = (f32, f32, f32);
fn lum(c: Rgb) -> f32 {
    0.3 * c.0 + 0.59 * c.1 + 0.11 * c.2
}
fn clip_color(c: Rgb) -> Rgb {
    let l = lum(c);
    let n = c.0.min(c.1).min(c.2);
    let x = c.0.max(c.1).max(c.2);
    let f = |v: f32| {
        let v = if n < 0.0 {
            l + (v - l) * l / (l - n)
        } else {
            v
        };
        if x > 1.0 {
            l + (v - l) * (1.0 - l) / (x - l)
        } else {
            v
        }
    };
    (f(c.0), f(c.1), f(c.2))
}
fn set_lum(c: Rgb, l: f32) -> Rgb {
    let d = l - lum(c);
    clip_color((c.0 + d, c.1 + d, c.2 + d))
}
fn sat(c: Rgb) -> f32 {
    c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2)
}
fn set_sat(c: Rgb, s: f32) -> Rgb {
    let (n, x) = (c.0.min(c.1).min(c.2), c.0.max(c.1).max(c.2));
    let f = |v: f32| {
        if x == n {
            0.0
        } else if v == x {
            s
        } else if v == n {
            0.0
        } else {
            (v - n) * s / (x - n)
        }
    };
    (f(c.0), f(c.1), f(c.2))
}

/// per component offsets (r, g, b, a)
fn pixel_offsets(data: &CGBitmapContextData) -> (usize, usize, usize, Option<usize>) {
    let (r, g, b, a) = pixel_offsets_big_endian(data);
    if data.byte_order == kCGImageByteOrder32Little {
        // The same 32-bit pixel with its bytes the other way round.
        (3 - r, 3 - g, 3 - b, a.map(|a| 3 - a))
    } else {
        (r, g, b, a)
    }
}

fn pixel_offsets_big_endian(data: &CGBitmapContextData) -> (usize, usize, usize, Option<usize>) {
    match data.color_space {
        kCGColorSpaceGenericRGB => {
            match data.alpha_info {
                kCGImageAlphaNone => (0, 1, 2, None),
                kCGImageAlphaPremultipliedLast | kCGImageAlphaLast => (0, 1, 2, Some(3)),
                kCGImageAlphaPremultipliedFirst | kCGImageAlphaFirst => (1, 2, 3, Some(0)),
                kCGImageAlphaNoneSkipLast => (0, 1, 2, None),
                kCGImageAlphaNoneSkipFirst => (1, 2, 3, None),
                kCGImageAlphaOnly => (0, 0, 0, Some(0)),
                _ => unreachable!(), // checked by bytes_per_pixel
            }
        }
        kCGColorSpaceGenericGray => {
            // TODO: this is probably isn't doing RGB to grayscale conversion
            // properly
            match data.alpha_info {
                kCGImageAlphaNone => (0, 0, 0, None),
                kCGImageAlphaPremultipliedLast | kCGImageAlphaLast => (0, 0, 0, Some(1)),
                kCGImageAlphaPremultipliedFirst | kCGImageAlphaFirst => (1, 1, 1, Some(0)),
                kCGImageAlphaNoneSkipLast => (0, 0, 0, None),
                kCGImageAlphaNoneSkipFirst => (1, 1, 1, None),
                kCGImageAlphaOnly => (0, 0, 0, Some(0)),
                _ => unreachable!(), // checked by bytes_per_pixel
            }
        }
        _ => unimplemented!(),
    }
}

/// Get gamma-decoded RGBA value.
fn get_pixel(
    data: &CGBitmapContextData,
    pixels: &mut [u8],
    first_component_idx: usize,
) -> (f32, f32, f32, f32) {
    let pixel_offset = pixel_offsets(data);
    let pixel = (
        pixels[first_component_idx + pixel_offset.0] as f32 / 255.0,
        pixels[first_component_idx + pixel_offset.1] as f32 / 255.0,
        pixels[first_component_idx + pixel_offset.2] as f32 / 255.0,
        if let Some(alpha_offest) = pixel_offset.3 {
            pixels[first_component_idx + alpha_offest] as f32 / 255.0
        } else {
            1.0
        },
    );

    (
        gamma_decode(pixel.0),
        gamma_decode(pixel.1),
        gamma_decode(pixel.2),
        pixel.3,
    )
}

fn put_pixel(
    data: &CGBitmapContextData,
    pixels: &mut [u8],
    coords: (i32, i32),
    pixel: (CGFloat, CGFloat, CGFloat, CGFloat),
    blend: bool,
    blend_mode: CGBlendMode,
) {
    let (x, y) = coords;
    if x < 0 || y < 0 {
        return;
    }
    let (x, y) = (x as GuestUSize, y as GuestUSize);
    if x >= data.width || y >= data.height {
        return;
    }

    // CG's co-ordinate system puts the origin in the bottom-left corner, but it
    // *seems* like the rows are nonetheless in top-to-bottom order?
    let y = if data.top_row_first {
        y
    } else {
        data.height - 1 - y
    };

    let pixel_size = bytes_per_pixel(data);
    let first_component_idx = (y * data.bytes_per_row + x * pixel_size) as usize;

    let bg_pixel = get_pixel(data, pixels, first_component_idx);

    // Blending like this must be done in linear RGB, so this must come before
    // gamma encoding.
    let (r, g, b, a) = if blend && blend_mode == kCGBlendModeClear {
        // Whatever is drawn, the result is transparent (black without
        // alpha). This ignores how much of the pixel a shape covers too.
        (0.0, 0.0, 0.0, 0.0)
    } else if blend {
        match data.alpha_info {
            kCGImageAlphaLast | kCGImageAlphaFirst => blend_straight(bg_pixel, pixel, blend_mode),
            kCGImageAlphaPremultipliedLast | kCGImageAlphaPremultipliedFirst => {
                blend_premultiplied(bg_pixel, pixel, blend_mode)
            }
            kCGImageAlphaOnly => (
                pixel.0,
                pixel.1,
                pixel.2,
                pixel.3 + bg_pixel.3 * (1.0 - pixel.3),
            ),
            // No alpha channel: the bitmap is opaque, so blend with the
            // source premultiplied; the result's alpha is dropped.
            _ => {
                let (r, g, b, a) = pixel;
                blend_premultiplied(bg_pixel, (r * a, g * a, b * a, a), blend_mode)
            }
        }
    } else {
        pixel
    };

    // Alpha is always linear.
    let (r, g, b) = (gamma_encode(r), gamma_encode(g), gamma_encode(b));
    let pixel_offset = pixel_offsets(data);
    match data.alpha_info {
        kCGImageAlphaOnly => {
            pixels[first_component_idx] = (a * 255.0) as u8;
        }
        _ => {
            pixels[first_component_idx + pixel_offset.0] = (r * 255.0) as u8;
            pixels[first_component_idx + pixel_offset.1] = (g * 255.0) as u8;
            pixels[first_component_idx + pixel_offset.2] = (b * 255.0) as u8;
            if let Some(alpha_offset) = pixel_offset.3 {
                pixels[first_component_idx + alpha_offset] = (a * 255.0) as u8;
            }
        }
    }
}

/// Abstract interface for use by host code that wants to draw in a bitmap
/// context.
pub struct CGBitmapContextDrawer<'a> {
    bitmap_info: CGBitmapContextData,
    rgb_fill_color: (CGFloat, CGFloat, CGFloat, CGFloat),
    blend_mode: CGBlendMode,
    transform: CGAffineTransform,
    clip: Option<Rc<tiny_skia::Mask>>,
    pixels: &'a mut [u8],
}
impl CGBitmapContextDrawer<'_> {
    pub fn new<'a>(
        objc: &ObjC,
        mem: &'a mut Mem,
        context: CGContextRef,
    ) -> CGBitmapContextDrawer<'a> {
        let &CGContextHostObject {
            subclass: CGContextSubclass::CGBitmapContext(bitmap_info),
            rgb_fill_color,
            transform,
            blend_mode,
            ref clip,
            ..
        } = objc.borrow(context);

        let pixels = get_pixels(&bitmap_info, mem);

        CGBitmapContextDrawer {
            bitmap_info,
            rgb_fill_color,
            blend_mode,
            transform,
            clip: clip.clone(),
            pixels,
        }
    }

    pub fn width(&self) -> GuestUSize {
        self.bitmap_info.width
    }
    pub fn height(&self) -> GuestUSize {
        self.bitmap_info.height
    }
    /// How much the current transform scales things up, at least 1. Text is
    /// rasterized at this scale so that it's sharp.
    pub fn transform_scale(&self) -> CGFloat {
        let CGAffineTransform { a, b, c, d, .. } = self.transform;
        a.hypot(b).max(c.hypot(d)).max(1.0)
    }
    /// Get the current fill color. The returned color is linear RGB, not sRGB.
    /// It has premultiplied alpha if the context does.
    pub fn rgb_fill_color(&self) -> (CGFloat, CGFloat, CGFloat, CGFloat) {
        self.color_for_drawing(self.rgb_fill_color)
    }
    /// Converts an sRGB color, with straight alpha, as
    /// [Self::rgb_fill_color] does.
    pub fn color_for_drawing(
        &self,
        color: (CGFloat, CGFloat, CGFloat, CGFloat),
    ) -> (CGFloat, CGFloat, CGFloat, CGFloat) {
        let multiply_by = if self.is_premultiplied() {
            color.3
        } else {
            1.0
        };
        // Multiplying before decoding matches the Simulator's output.
        (
            gamma_decode(color.0 * multiply_by),
            gamma_decode(color.1 * multiply_by),
            gamma_decode(color.2 * multiply_by),
            color.3, // alpha is always linear
        )
    }
    fn is_premultiplied(&self) -> bool {
        matches!(
            self.bitmap_info.alpha_info,
            kCGImageAlphaPremultipliedLast | kCGImageAlphaPremultipliedFirst
        )
    }
    /// Draws `color` (from [Self::color_for_drawing]) where a mask covers
    /// the bitmap, partly covered pixels being partly transparent.
    pub fn fill_mask(
        &mut self,
        mask: &tiny_skia::Mask,
        color: (CGFloat, CGFloat, CGFloat, CGFloat),
    ) {
        let width = mask.width() as usize;
        for (i, &coverage) in mask.data().iter().enumerate() {
            if coverage == 0 {
                continue;
            }
            let color = self.with_coverage(color, coverage);
            let coords = ((i % width) as i32, (i / width) as i32);
            self.put_pixel(coords, color, /* blend: */ true);
        }
    }
    /// Makes a color partly transparent, for a partly covered pixel.
    fn with_coverage(
        &self,
        color: (CGFloat, CGFloat, CGFloat, CGFloat),
        coverage: u8,
    ) -> (CGFloat, CGFloat, CGFloat, CGFloat) {
        let c = coverage as f32 / 255.0;
        if self.is_premultiplied() {
            (color.0 * c, color.1 * c, color.2 * c, color.3 * c)
        } else {
            (color.0, color.1, color.2, color.3 * c)
        }
    }
    /// Set the pixel at `coords` to `color`. `color` must be linear RGB, not
    /// sRGB! Note that `coords` are absolute: you must do transformation
    /// yourself.
    pub fn put_pixel(
        &mut self,
        coords: (i32, i32),
        color: (CGFloat, CGFloat, CGFloat, CGFloat),
        blend: bool,
    ) {
        let mut color = color;
        if let Some(clip) = &self.clip {
            let (x, y) = coords;
            if x < 0 || y < 0 || x >= clip.width() as i32 || y >= clip.height() as i32 {
                return;
            }
            let coverage = clip.data()[y as usize * clip.width() as usize + x as usize];
            // Without blending, a partly covered pixel can't be partly set.
            if coverage == 0 || (!blend && coverage < 128) {
                return;
            }
            if blend {
                color = self.with_coverage(color, coverage);
            }
        }
        put_pixel(
            &self.bitmap_info,
            self.pixels,
            coords,
            color,
            blend,
            self.blend_mode,
        )
    }

    /// Takes a [CGRect] and applies the current transform to it, and iterates
    /// over the transformed, clipped, absolute integer pixel co-ordinates in
    /// raster order for the target bitmap while providing floating-point
    /// co-ordinates from (0,0) to (1,1) as a reference for sampling e.g. a
    /// texture.
    pub fn iter_transformed_pixels(
        &self,
        untransformed_rect: CGRect,
    ) -> impl Iterator<Item = ((i32, i32), (f32, f32))> {
        let bounding_rect = self.transform.apply_to_rect(untransformed_rect);

        let x_start = bounding_rect.origin.x.round().max(0.0) as GuestUSize;
        let y_start = bounding_rect.origin.y.round().max(0.0) as GuestUSize;
        let x_end = (bounding_rect.origin.x + bounding_rect.size.width)
            .round()
            .min(self.width() as f32) as GuestUSize;
        let y_end = (bounding_rect.origin.y + bounding_rect.size.height)
            .round()
            .min(self.height() as f32) as GuestUSize;

        let inverse_transform = self.transform.invert();

        // TODO: Doing a matrix multiply per-pixel is not optimally efficient.
        // A scanline rasterizer would be better, though we should probably use
        // an existing library for this.
        (y_start..y_end).flat_map(move |y| {
            (x_start..x_end).flat_map(move |x| {
                let untransformed = inverse_transform.apply_to_point(CGPoint {
                    x: x as f32 + 0.5,
                    y: y as f32 + 0.5,
                });
                let x_within =
                    (untransformed.x - untransformed_rect.origin.x) / untransformed_rect.size.width;
                let y_within = (untransformed.y - untransformed_rect.origin.y)
                    / untransformed_rect.size.height;
                if !(0.0..1.0).contains(&x_within) || !(0.0..1.0).contains(&y_within) {
                    None
                } else {
                    Some(((x as i32, y as i32), (x_within, y_within)))
                }
            })
        })
    }
}

#[cfg(test)]
#[test]
fn test_iter_transformed_pixels() {
    use super::CGSize;

    fn make_context(
        width: GuestUSize,
        height: GuestUSize,
        transform: CGAffineTransform,
    ) -> CGBitmapContextDrawer<'static> {
        CGBitmapContextDrawer {
            bitmap_info: CGBitmapContextData {
                data: crate::mem::Ptr::null(),
                data_is_owned: false,
                width,
                height,
                bits_per_component: 8,
                bytes_per_row: 3 * width,
                color_space: "kCGColorSpaceGenericRGB",
                alpha_info: 0,
                byte_order: kCGImageByteOrderDefault,
                top_row_first: false,
            },
            rgb_fill_color: (0.0, 0.0, 0.0, 0.0),
            blend_mode: kCGBlendModeNormal,
            transform,
            clip: None,
            pixels: &mut [],
        }
    }

    let square_2x2_at_0_0 = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 2.0,
            height: 2.0,
        },
    };
    let square_2x2_at_2_2 = CGRect {
        origin: CGPoint { x: 2.0, y: 2.0 },
        size: CGSize {
            width: 2.0,
            height: 2.0,
        },
    };
    let square_4x4_at_0_0 = CGRect {
        origin: CGPoint { x: 0.0, y: 0.0 },
        size: CGSize {
            width: 4.0,
            height: 4.0,
        },
    };

    let upright_square_2x2_at_0_0 = [
        ((0, 0), (0.25, 0.25)),
        ((1, 0), (0.75, 0.25)),
        ((0, 1), (0.25, 0.75)),
        ((1, 1), (0.75, 0.75)),
    ];
    let inverted_square_2x2_at_0_0 = [
        ((0, 0), (0.75, 0.75)),
        ((1, 0), (0.25, 0.75)),
        ((0, 1), (0.75, 0.25)),
        ((1, 1), (0.25, 0.25)),
    ];
    let corner_pixel_of_upright_square_2x2_at_1_1 = [((1, 1), (0.25, 0.25))];

    // Constructed by hand so the results are precise
    let rotation_by_180deg = CGAffineTransform {
        a: -1.0,
        c: 0.0,
        b: 0.0,
        d: -1.0,
        tx: 0.0,
        ty: 0.0,
    };

    assert!(make_context(2, 2, CGAffineTransformIdentity)
        .iter_transformed_pixels(square_2x2_at_0_0)
        .eq(upright_square_2x2_at_0_0.into_iter()));
    assert!(
        make_context(2, 2, CGAffineTransform::make_translation(-2.0, -2.0))
            .iter_transformed_pixels(square_2x2_at_2_2)
            .eq(upright_square_2x2_at_0_0.into_iter())
    );
    assert!(
        make_context(2, 2, CGAffineTransform::make_translation(-1.0, -1.0))
            .iter_transformed_pixels(square_2x2_at_2_2)
            .eq(corner_pixel_of_upright_square_2x2_at_1_1.into_iter())
    );
    assert!(make_context(2, 2, CGAffineTransform::make_scale(0.5, 0.5))
        .iter_transformed_pixels(square_4x4_at_0_0)
        .eq(upright_square_2x2_at_0_0.into_iter()));
    assert!(make_context(2, 2, rotation_by_180deg.translate(-2.0, -2.0))
        .iter_transformed_pixels(square_2x2_at_0_0)
        .eq(inverted_square_2x2_at_0_0.into_iter()));
}

/// Implementation of `CGContextFillRect` (`clear` == [false]) and
/// `CGContextClearRect` (`clear` == [true]) for `CGBitmapContext`.
pub(super) fn fill_rect(env: &mut Environment, context: CGContextRef, rect: CGRect, clear: bool) {
    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let color = if clear {
        (0.0, 0.0, 0.0, 0.0)
    } else {
        drawer.rgb_fill_color()
    };
    // TODO: correct anti-aliasing
    for ((x, y), _) in drawer.iter_transformed_pixels(rect) {
        drawer.put_pixel((x, y), color, /* blend: */ !clear)
    }
}

/// Implementation of `CGContextFillEllipseInRect`
pub(super) fn fill_ellipse(env: &mut Environment, context: CGContextRef, rect: CGRect) {
    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let color = drawer.rgb_fill_color();

    for ((x, y), (u, v)) in drawer.iter_transformed_pixels(rect) {
        let dx_sqr = (2.0 * u - 1.0).powi(2);
        let dy_sqr = (2.0 * v - 1.0).powi(2);

        // TODO: correct anti-aliasing
        if dx_sqr + dy_sqr <= 1.0 {
            drawer.put_pixel((x, y), color, /* blend: */ true);
        }
    }
}

/// Implementation of `CGContextDrawImage` for `CGBitmapContext`.
pub(super) fn draw_image(
    env: &mut Environment,
    context: CGContextRef,
    rect: CGRect,
    image: CGImageRef,
) {
    let is_mask = cg_image::is_mask(&env.objc, image);
    let image = cg_image::borrow_image(&env.objc, image);

    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);

    //let _ = std::fs::write(
    //  format!(
    //      "image-{:?}-{:?}.data",
    //      (image as *const _ as *const ()),
    //      image.dimensions()
    //  ),
    //  image.pixels()
    //);

    //let _ = std::fs::write(
    //  format!(
    //      "bitmap-{:?}-{:?}-before.data",
    //      (image as *const _ as *const ()),
    //      (drawer.width(), drawer.height())
    //  ),
    //  &drawer.pixels
    //);

    let (image_width, image_height) = image.dimensions();

    // TODO: non-nearest-neighbour filtering? (what does CG actually do?)

    for ((x, y), (texel_x, texel_y)) in drawer.iter_transformed_pixels(rect) {
        let texel_x = (image_width as f32 * texel_x) as i32;
        // Image is in top-to-bottom order, but the bitmap is bottom-to-top
        let texel_y = (image_height as f32 * (1.0 - texel_y)) as i32;
        // FIXME: might need alpha format conversion here
        if let Some(color) = image.get_pixel((texel_x, texel_y)) {
            let color = if is_mask {
                let coverage = (color.3 * 255.0).round() as u8;
                drawer.with_coverage(drawer.rgb_fill_color(), coverage)
            } else {
                color
            };
            drawer.put_pixel((x, y), color, /* blend: */ true)
        }
    }

    //let _ = std::fs::write(
    //  format!(
    //      "bitmap-{:?}-{:?}-after.data",
    //      (image as *const _ as *const ()),
    //      (drawer.width(), drawer.height())
    //  ),
    //  &drawer.pixels
    //);
}

/// Keeps the context's rows from y = 0 down in memory. A layer's drawing
/// is in UIKit's co-ordinates, so this lays its memory out as iOS does, top
/// row first, for games that write the pixels themselves.
pub fn set_top_row_first(objc: &mut ObjC, context: CGContextRef) {
    let host_obj = objc.borrow_mut::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(ref mut bitmap_data) = host_obj.subclass;
    bitmap_data.top_row_first = true;
}

#[allow(rustdoc::broken_intra_doc_links)] // https://github.com/rust-lang/rust/issues/83049
/// Shortcut for [crate::frameworks::core_animation::composition]. This is a
/// workaround for not having a `&mut Environment` that should eventually be
/// removed somehow (TODO).
pub fn get_data(objc: &ObjC, context: CGContextRef) -> (GuestUSize, GuestUSize, MutVoidPtr) {
    let host_obj = objc.borrow::<CGContextHostObject>(context);
    let CGContextSubclass::CGBitmapContext(bitmap_data) = host_obj.subclass;
    (bitmap_data.width, bitmap_data.height, bitmap_data.data)
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CGBitmapContextCreate(_, _, _, _, _, _, _)),
    export_c_func!(CGBitmapContextCreateImage(_)),
    export_c_func!(CGBitmapContextGetData(_)),
    export_c_func!(CGBitmapContextGetWidth(_)),
    export_c_func!(CGBitmapContextGetHeight(_)),
    export_c_func!(CGBitmapContextGetBytesPerRow(_)),
];

pub(super) fn to_skia_transform(t: CGAffineTransform) -> tiny_skia::Transform {
    tiny_skia::Transform::from_row(t.a, t.b, t.c, t.d, t.tx, t.ty)
}

/// Implementation of `CGContextFillPath` and `CGContextStrokePath`, for a
/// path in device space.
pub(super) fn draw_path(
    env: &mut Environment,
    context: CGContextRef,
    path: &tiny_skia::Path,
    stroke: bool,
) {
    let host_obj = env.objc.borrow::<CGContextHostObject>(context);
    let (transform, line_width, line_cap, stroke_color, anti_alias) = (
        host_obj.transform,
        host_obj.line_width,
        host_obj.line_cap,
        host_obj.rgb_stroke_color,
        host_obj.should_antialias,
    );
    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let Some(mut mask) = tiny_skia::Mask::new(drawer.width(), drawer.height()) else {
        return;
    };
    let (path, color) = if stroke {
        // Stroked in user space, so the line's width is transformed too.
        let line_cap = match line_cap {
            kCGLineCapRound => tiny_skia::LineCap::Round,
            kCGLineCapSquare => tiny_skia::LineCap::Square,
            _ => tiny_skia::LineCap::Butt,
        };
        let style = tiny_skia::Stroke {
            width: line_width,
            line_cap,
            // iOS's defaults, which can't be changed yet.
            line_join: tiny_skia::LineJoin::Miter,
            miter_limit: 10.0,
            dash: None,
        };
        let ts = to_skia_transform(transform);
        // Zero width draws the thinnest line: one pixel, in device space.
        let stroked = if line_width == 0.0 {
            let style = tiny_skia::Stroke {
                width: 1.0,
                ..style
            };
            path.stroke(&style, 1.0)
        } else {
            ts.invert()
                .and_then(|inverse| path.clone().transform(inverse))
                .and_then(|path| path.stroke(&style, drawer.transform_scale()))
                .and_then(|path| path.transform(ts))
        };
        let Some(path) = stroked else {
            return;
        };
        (path, drawer.color_for_drawing(stroke_color))
    } else {
        (path.clone(), drawer.rgb_fill_color())
    };
    mask.fill_path(
        &path,
        tiny_skia::FillRule::Winding,
        anti_alias,
        tiny_skia::Transform::identity(),
    );
    drawer.fill_mask(&mask, color);
}

const kCGGradientDrawsBeforeStartLocation: u32 = 1;
const kCGGradientDrawsAfterEndLocation: u32 = 2;

/// Implementation of `CGContextDrawLinearGradient`: the whole bitmap is
/// painted, but beyond the ends only if `options` say so.
pub(super) fn draw_linear_gradient(
    env: &mut Environment,
    context: CGContextRef,
    gradient: CGGradientRef,
    start: CGPoint,
    end: CGPoint,
    options: u32,
) {
    let stops = cg_gradient::stops(&env.objc, gradient).to_vec();
    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let length_squared = dx * dx + dy * dy;
    if stops.is_empty() || length_squared == 0.0 {
        return;
    }
    let inverse = drawer.transform.invert();
    for y in 0..drawer.height() {
        for x in 0..drawer.width() {
            let p = inverse.apply_to_point(CGPoint {
                x: x as f32 + 0.5,
                y: y as f32 + 0.5,
            });
            let t = ((p.x - start.x) * dx + (p.y - start.y) * dy) / length_squared;
            if (t < 0.0 && options & kCGGradientDrawsBeforeStartLocation == 0)
                || (t > 1.0 && options & kCGGradientDrawsAfterEndLocation == 0)
            {
                continue;
            }
            let color = cg_gradient::color_at(&stops, t.clamp(0.0, 1.0));
            let color = drawer.color_for_drawing(color);
            drawer.put_pixel((x as i32, y as i32), color, /* blend: */ true);
        }
    }
}
