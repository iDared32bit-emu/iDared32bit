/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Image decoding.
//!
//! Currently, supports PNG (treated as 8-bit sRGB), JPEG, BMP and GIF files.
//!
//! Implemented as a wrapper around the C library stb_image, since it supports
//! "CgBI" PNG files (an Apple proprietary extension used in iPhone OS apps).
//!
//! This module also exposes decompression for Imagination Technologies' PVRTC
//! format, implementing as a wrapper around their decoder from the PowerVR
//! SDK.
//!
//! References:
//! - "Supported Image Formats" in [Loading Images](https://developer.apple.com/library/archive/documentation/2DDrawing/Conceptual/DrawingPrintingiOS/LoadingImages/LoadingImages.html)

use std::ffi::{c_int, c_uchar, CStr};

use touchHLE_pvrt_decompress_wrapper::*;
use touchHLE_stb_image_wrapper::*;

pub struct Image {
    pixels: PixelStore,
    dimensions: (u32, u32),
    /// Decoded from a file without alpha (e.g. JPEG, or PNG without
    /// transparency), so every pixel is opaque.
    opaque: bool,
}

enum PixelStore {
    StbImage(*mut c_uchar),
    Vec(Vec<u8>),
}

const PNG_MAGIC_NUMBER: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

impl Image {
    pub fn from_bytes(bytes: &[u8]) -> Result<Image, String> {
        Self::decode(bytes, /* premultiply_png: */ true)
    }

    /// Like [Self::from_bytes], for a PNG from [Self::to_png], whose pixels
    /// are already premultiplied.
    pub fn from_png_premultiplied(bytes: &[u8]) -> Result<Image, String> {
        Self::decode(bytes, /* premultiply_png: */ false)
    }

    /// Encodes the pixels as they are, premultiplied, as a PNG. Read it back
    /// with [Self::from_png_premultiplied].
    pub fn to_png(&self) -> Vec<u8> {
        let mut png = Vec::new();
        let (width, height) = self.dimensions;
        write_png(
            (&mut png as *mut Vec<u8>).cast(),
            width.try_into().unwrap(),
            height.try_into().unwrap(),
            self.pixels(),
            (width * 4).try_into().unwrap(),
        );
        png
    }

    /// Encodes the image as a PNG with straight alpha, as image files have
    /// it. Empty if encoding failed.
    pub fn to_png_straight(&self) -> Vec<u8> {
        let mut rgba = self.pixels().to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = pixel[3] as u32;
            if alpha != 0 && alpha != 255 {
                for channel in &mut pixel[..3] {
                    let straight = (*channel as u32 * 255 + alpha / 2) / alpha;
                    *channel = straight.min(255) as u8;
                }
            }
        }
        let mut png = Vec::new();
        let (width, height) = self.dimensions;
        let ok = write_png(
            (&mut png as *mut Vec<u8>).cast(),
            width.try_into().unwrap(),
            height.try_into().unwrap(),
            &rgba,
            (width * 4).try_into().unwrap(),
        );
        if ok == 0 {
            png.clear();
        }
        png
    }

    /// Encodes the image as a JPEG of `quality` (1 to 100). JPEG has no
    /// alpha, so the premultiplied colours come out as if over black, as
    /// on iOS. Empty if encoding failed.
    pub fn to_jpeg(&self, quality: i32) -> Vec<u8> {
        let mut jpeg = Vec::new();
        let (width, height) = self.dimensions;
        let ok = unsafe {
            stbi_write_jpg_to_func(
                Some(write_cb),
                (&mut jpeg as *mut Vec<u8>).cast(),
                width.try_into().unwrap(),
                height.try_into().unwrap(),
                4,
                self.pixels().as_ptr().cast(),
                quality,
            )
        };
        if ok == 0 {
            jpeg.clear();
        }
        jpeg
    }

    fn decode(bytes: &[u8], premultiply_png: bool) -> Result<Image, String> {
        let len: c_int = bytes.len().try_into().unwrap();

        let mut x: c_int = 0;
        let mut y: c_int = 0;
        let mut channels_in_file: c_int = 0;

        // TODO: we're currently assuming this is sRGB, can we check somehow?

        let pixels = unsafe {
            // stb_image's support for CgBI images is a bit incomplete:
            // - If we don't ask it to "convert to RGB" for us, it will load
            //   CgBI PNGs in BGR and normal PNGs as RGB, with no way to
            //   distinguish them!
            // - If we don't ask it to "unpremultiply" for us, it won't do the
            //   RGB conversion.
            // So this is the only correct way to use it. :(
            stbi_convert_iphone_png_to_rgb(1);
            stbi_set_unpremultiply_on_load(1);
            stbi_load_from_memory(
                bytes.as_ptr(),
                len,
                &mut x,
                &mut y,
                &mut channels_in_file,
                4,
            )
        };
        if pixels.is_null() {
            let reason = unsafe { CStr::from_ptr(stbi_failure_reason()) };
            return Err(reason.to_str().unwrap().to_string());
        }

        let width: u32 = x.try_into().unwrap();
        let height: u32 = y.try_into().unwrap();

        // (Un-un-)premultiply pixels to match iPhone OS's image loading.
        if premultiply_png && bytes.starts_with(&PNG_MAGIC_NUMBER) {
            let len = width as usize * height as usize * 4;
            let pixels = unsafe { std::slice::from_raw_parts_mut(pixels, len) };
            let mut i = 0;
            while i < pixels.len() {
                let a = pixels[i + 3] as f32 / 255.0;
                pixels[i] = (pixels[i] as f32 * a) as u8;
                pixels[i + 1] = (pixels[i + 1] as f32 * a) as u8;
                pixels[i + 2] = (pixels[i + 2] as f32 * a) as u8;
                i += 4;
            }
        }

        Ok(Image {
            pixels: PixelStore::StbImage(pixels),
            dimensions: (width, height),
            // Grey or RGB, without alpha or a transparent colour.
            opaque: matches!(channels_in_file, 1 | 3),
        })
    }

    /// TODO: This shouldn't really exist, it's a workaround for `CGImage`
    /// relying on this type and should be removed once it can be refactored.
    pub fn from_pixel_vec(pixels: Vec<u8>, dimensions: (u32, u32)) -> Image {
        assert!(dimensions.0 as usize * 4 * dimensions.1 as usize == pixels.len());
        Image {
            pixels: PixelStore::Vec(pixels),
            dimensions,
            opaque: false,
        }
    }

    /// See [Image::opaque].
    pub fn is_opaque(&self) -> bool {
        self.opaque
    }

    pub fn dimensions(&self) -> (u32, u32) {
        self.dimensions
    }

    /// Get image data as bytes (8 bits per channel sRGB RGBA with premultiplied
    /// alpha). Rows are in top-to-bottom order.
    pub fn pixels(&self) -> &[u8] {
        match self.pixels {
            PixelStore::Vec(ref vec) => vec,
            PixelStore::StbImage(ptr) => unsafe {
                std::slice::from_raw_parts(
                    ptr,
                    self.dimensions.0 as usize * self.dimensions.1 as usize * 4,
                )
            },
        }
    }

    fn pixels_mut(&mut self) -> &mut [u8] {
        match self.pixels {
            PixelStore::Vec(ref mut vec) => vec,
            PixelStore::StbImage(ptr) => unsafe {
                std::slice::from_raw_parts_mut(
                    ptr,
                    self.dimensions.0 as usize * self.dimensions.1 as usize * 4,
                )
            },
        }
    }

    /// Get value of a pixel as linear RGBA (not sRGB!) with premultiplied
    /// alpha. 0 on the y axis is the top of the image.
    ///
    /// Returns [None] if `at` is out-of-bounds.
    pub fn get_pixel(&self, at: (i32, i32)) -> Option<(f32, f32, f32, f32)> {
        let (x, y) = at;
        let (x_usize, y_usize) = (x as usize, y as usize);
        let (width, height) = self.dimensions;
        let (width, height) = (width as usize, height as usize);
        if x >= 0 && x_usize < width && y >= 0 && y_usize < height {
            let rgba = &self.pixels()[y_usize * width * 4 + x_usize * 4..][..4];
            let [r, g, b, a]: [u8; 4] = rgba.try_into().unwrap();
            Some((
                gamma_decode(r as f32 / 255.0),
                gamma_decode(g as f32 / 255.0),
                gamma_decode(b as f32 / 255.0),
                a as f32 / 255.0, // alpha is linear
            ))
        } else {
            None
        }
    }

    // TODO: Eventually this should be in Core Animation instead?
    /// Modify the image to mask it with one to four anti-aliased rounded
    /// corners.
    pub fn round_corners(&mut self, radius: f32, four_corners: bool) {
        let (width, height) = self.dimensions();
        let (w_usize, h_usize) = (width as usize, height as usize);
        let (w, h) = (width as f32, height as f32);

        let (right_corners_begin, bottom_corners_begin) = if four_corners {
            (w - radius - 1.0, h - radius - 1.0)
        } else {
            (f32::INFINITY, f32::INFINITY)
        };
        for y_usize in 0..h_usize {
            for x_usize in 0..w_usize {
                let x = x_usize as f32;
                let y = y_usize as f32;

                let corner_x = (radius - x).max(x - right_corners_begin);
                let corner_y = (radius - y).max(y - bottom_corners_begin);
                let corner_circle_distance = corner_x.hypot(corner_y);
                let icon_opacity = if corner_x > 0.0 && corner_y > 0.0 {
                    // Bad approximation of the pixel coverage of a filled arc.
                    let distance = (corner_circle_distance - radius).clamp(0.0, 1.0);
                    let area = distance * distance;
                    1.0 - area
                } else {
                    1.0
                };
                let rgba = &mut self.pixels_mut()[y_usize * w_usize * 4 + x_usize * 4..][..4];
                for channel in rgba.iter_mut() {
                    *channel = (*channel as f32 * icon_opacity) as u8;
                }
            }
        }
    }
}

/// stb_image_write's callback: appends to the `Vec<u8>` at `context`.
unsafe extern "C" fn write_cb(
    context: *mut std::ffi::c_void,
    data: *mut std::ffi::c_void,
    size: std::ffi::c_int,
) {
    if context.is_null() || data.is_null() || size <= 0 {
        return;
    }
    let out: &mut Vec<u8> = &mut *(context as *mut Vec<u8>);
    let bytes = std::slice::from_raw_parts(data as *const u8, size as usize);
    out.extend_from_slice(bytes);
}

/// Encodes `rgba` pixel data as PNG,
/// writing chunks via a callback into `ctx_ptr`.
/// Returns non-zero on success, zero on failure.
pub fn write_png(ctx_ptr: *mut std::ffi::c_void, w: i32, h: i32, rgba: &[u8], stride: i32) -> i32 {
    unsafe {
        stbi_write_png_to_func(
            Some(write_cb),
            ctx_ptr,
            w,
            h,
            4,
            rgba.as_ptr().cast(),
            stride,
        )
    }
}

impl Clone for Image {
    fn clone(&self) -> Image {
        // Note: implicitly converts pixel storage from StbImage to Vec
        // (if needed)
        let mut image = Image::from_pixel_vec(self.pixels().to_vec(), self.dimensions);
        image.opaque = self.opaque;
        image
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        match self.pixels {
            PixelStore::StbImage(ptr) => unsafe { stbi_image_free(ptr.cast()) },
            PixelStore::Vec(_) => (),
        }
    }
}

/// Approximate implementation of sRGB gamma encoding.
pub fn gamma_encode(intensity: f32) -> f32 {
    // TODO: This doesn't implement the linear section near zero.
    intensity.powf(1.0 / 2.2)
}
/// Approximate implementation of sRGB gamma decoding.
pub fn gamma_decode(intensity: f32) -> f32 {
    // TODO: This doesn't implement the linear section near zero.
    intensity.powf(2.2)
}

/// Decodes Imagination Technologies' PVRTC texture compression format to
/// RGBA (8 bits per channel).
pub fn decode_pvrtc(pvrtc_data: &[u8], is_2bit: bool, width: u32, height: u32) -> Vec<u32> {
    // This formula is from the IMG_texture_compression_pvrtc extension spec.
    let expected_size = if is_2bit {
        (width.max(16) as usize * height.max(8) as usize * 2).div_ceil(8)
    } else {
        (width.max(8) as usize * height.max(8) as usize * 4).div_ceil(8)
    };
    assert!(pvrtc_data.len() == expected_size);

    let rgba8_word_count = width as usize * height as usize;
    let mut rgba8_data = Vec::with_capacity(rgba8_word_count);
    unsafe {
        let consumed_size = touchHLE_decompress_pvrtc(
            pvrtc_data.as_ptr() as *const _,
            is_2bit,
            width,
            height,
            // The interface says `uint8_t *` but the source seems to work with
            // 32-bit words, so using Vec<u32> seems more appropriate.
            rgba8_data.as_mut_ptr() as *mut u8,
        );
        assert_eq!(consumed_size as usize, expected_size);
        rgba8_data.set_len(rgba8_word_count);
    };
    rgba8_data
}
