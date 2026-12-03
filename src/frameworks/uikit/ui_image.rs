/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIImage`.

use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_graphics::cg_context::{
    CGContextClipToRect, CGContextDrawImage, CGContextRef, CGContextRestoreGState,
    CGContextSaveGState, CGContextScaleCTM, CGContextTranslateCTM,
};
use crate::frameworks::core_graphics::cg_image::{self, CGImageRef, CGImageRelease, CGImageRetain};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::get_static_str;
use crate::frameworks::foundation::{ns_data, ns_string, NSInteger};
use crate::frameworks::uikit::ui_graphics::UIGraphicsGetCurrentContext;
use crate::fs::GuestPath;
use crate::image::Image;
use crate::mem::{GuestUSize, MutVoidPtr};
use crate::objc::{
    autorelease, id, msg, msg_class, msg_send, nil, objc_classes, release, retain, ClassExports,
    HostObject, NSZonePtr, SEL,
};
use crate::Environment;
use std::collections::HashMap;

const CACHE_SIZE: usize = 60;

#[derive(Default)]
pub struct State {
    /// Cache of images for `[UIImage imageNamed:]` method.
    /// Images are explicitly retained.
    cached_images: HashMap<String, id>,
}
impl State {
    fn get(env: &Environment) -> &Self {
        &env.framework_state.uikit.ui_image
    }
    fn get_mut(env: &mut Environment) -> &mut Self {
        &mut env.framework_state.uikit.ui_image
    }
}

struct UIImageHostObject {
    cg_image: CGImageRef,
    /// Pixels per point, e.g. 2.0 for a Retina image.
    scale: CGFloat,
}
impl HostObject for UIImageHostObject {}

/// Draws an image the right way up in a UIKit context. `CGContextDrawImage`
/// alone draws it upside down there, as Quartz's y axis points up.
fn draw_upright(env: &mut Environment, context: CGContextRef, rect: CGRect, image: CGImageRef) {
    CGContextSaveGState(env, context);
    CGContextTranslateCTM(env, context, 0.0, rect.origin.y + rect.size.height);
    CGContextScaleCTM(env, context, 1.0, -1.0);
    let rect = CGRect {
        origin: CGPoint {
            x: rect.origin.x,
            y: 0.0,
        },
        size: rect.size,
    };
    CGContextDrawImage(env, context, rect, image);
    CGContextRestoreGState(env, context);
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIImage: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UIImageHostObject {
        cg_image: nil,
        scale: 1.0,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (id)imageWithCGImage:(CGImageRef)cg_image {
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithCGImage:cg_image];
    autorelease(env, new)
}

+ (id)imageWithCGImage:(CGImageRef)cg_image
                  scale:(CGFloat)scale
            orientation:(NSInteger)orientation { // UIImageOrientation
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithCGImage:cg_image scale:scale orientation:orientation];
    autorelease(env, new)
}

+ (id)imageNamed:(id)name { // NSString*
    // As on iOS, there's no image without a name. (pathForResource: would
    // give the bundle's first file for an empty one.)
    let len: crate::frameworks::foundation::NSUInteger = msg![env; name length];
    if len == 0 {
        log!("Warning: [UIImage imageNamed:] with no name => nil");
        return nil;
    }
    // TODO: figure out whether this is actually correct in all cases
    let bundle: id = msg_class![env; NSBundle mainBundle];
    let path: id = msg![env; bundle pathForResource:name ofType:nil];
    let name_str = ns_string::to_rust_string(env, name).to_string();
    if path == nil {
        log!("Warning: [UIImage imageNamed:{:?}] => nil", name_str);
        return nil;
    }
    // TODO: find a better eviction policy
    if State::get(env).cached_images.len() > CACHE_SIZE {
        let cache = std::mem::take(&mut State::get_mut(env).cached_images);
        log_dbg!("Evicting {} images from UIImage cache.", cache.len());
        for (_, img) in cache {
            release(env, img);
        }
    }
    if !State::get(env).cached_images.contains_key(&name_str) {
        let img = msg![env; this imageWithContentsOfFile:path];
        retain(env, img);
        State::get_mut(env).cached_images.insert(name_str.clone(), img);
    }
    *State::get(env).cached_images.get(&name_str).unwrap()
}

+ (id)imageWithContentsOfFile:(id)path { // NSString*
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithContentsOfFile:path];
    autorelease(env, new)
}

+ (id)imageWithData:(id)data { // NSData*
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithData:data];
    autorelease(env, new)
}

- (())dealloc {
    let &UIImageHostObject { cg_image, .. } = env.objc.borrow(this);
    CGImageRelease(env, cg_image);

    env.objc.dealloc_object(this, &mut env.mem)
}

- (id)initWithCGImage:(CGImageRef)cg_image {
    CGImageRetain(env, cg_image);
    env.objc.borrow_mut::<UIImageHostObject>(this).cg_image = cg_image;
    this
}

- (id)initWithCGImage:(CGImageRef)cg_image
                 scale:(CGFloat)scale
           orientation:(NSInteger)orientation { // UIImageOrientation
    // TODO: images and views would have to draw these rotated or mirrored.
    if orientation != 0 {
        unimplemented!("UIImage with UIImageOrientation {}", orientation);
    }
    let this: id = msg![env; this initWithCGImage:cg_image];
    env.objc.borrow_mut::<UIImageHostObject>(this).scale = scale;
    this
}

- (id)initWithContentsOfFile:(id)path { // NSString*
    if path == nil {
        return nil;
    }
    let path = ns_string::to_rust_string(env, path); // TODO: avoid copy
    let Ok(bytes) = env.fs.read(GuestPath::new(&path)) else {
        log!("Warning: couldn't read image file at {:?}, returning nil", path);
        release(env, this);
        return nil;
    };
    // TODO: Real error handling. For now, most errors are likely to be caused
    //       by a functionality gap in touchHLE, not the app actually trying to
    //       load a broken file, so panicking is most useful.
    let image = Image::from_bytes(&bytes).unwrap();
    let cg_image = cg_image::from_image(env, image);
    env.objc.borrow_mut::<UIImageHostObject>(this).cg_image = cg_image;
    this
}

- (id)initWithData:(id)data { // NSData*
    if data == nil {
        release(env, this);
        return nil;
    }
    let slice = ns_data::to_rust_slice(env, data);
    // TODO: refactor common parts
    let Ok(image) = Image::from_bytes(slice) else {
        log!("Warning: couldn't decode image data, returning nil");
        release(env, this);
        return nil;
    };
    let cg_image = cg_image::from_image(env, image);
    env.objc.borrow_mut::<UIImageHostObject>(this).cg_image = cg_image;
    this
}

- (id)stretchableImageWithLeftCapWidth:(NSInteger)_leftCapWidth
                          topCapHeight:(NSInteger)_topCapHeight {
    log!("TODO: properly support stretchableImageWithLeftCapWidth:topCapHeight:");
    retain(env, this)
}

// TODO: more init methods
// TODO: more accessors

- (CGImageRef)CGImage {
    env.objc.borrow::<UIImageHostObject>(this).cg_image
}

// TODO: should have UIImageOrientation type
- (NSInteger)imageOrientation {
    // FIXME: load image orientation info from file?
    0 // UIImageOrientationUp
}

// In points: the image's pixels divided by its scale.
- (CGSize)size {
    let &UIImageHostObject { cg_image, scale } = env.objc.borrow(this);
    let (width, height) = cg_image::borrow_image(&env.objc, cg_image).dimensions();
    CGSize {
        width: width as CGFloat / scale,
        height: height as CGFloat / scale,
    }
}

- (CGFloat)scale {
    // TODO: load @2x images with a scale of 2
    env.objc.borrow::<UIImageHostObject>(this).scale
}

- (())drawInRect:(CGRect)rect {
    let context = UIGraphicsGetCurrentContext(env);
    let image = env.objc.borrow::<UIImageHostObject>(this).cg_image;
    draw_upright(env, context, rect, image);
}

- (())drawAtPoint:(CGPoint)point {
    let context = UIGraphicsGetCurrentContext(env);
    if context == nil {
        log!("Warning: [(UIImage*){:?} drawAtPoint:{:?}] is called with nil context, ignoring.", this, point);
        return;
    }
    let image = env.objc.borrow::<UIImageHostObject>(this).cg_image;
    let rect = CGRect {
        origin: point,
        size: msg![env; this size],
    };
    draw_upright(env, context, rect, image);
}

// Tiles the image over the rect, lined up with the context's origin.
- (())drawAsPatternInRect:(CGRect)rect {
    let context = UIGraphicsGetCurrentContext(env);
    let size: CGSize = msg![env; this size];
    if context == nil || size.width <= 0.0 || size.height <= 0.0 {
        return;
    }
    let image = env.objc.borrow::<UIImageHostObject>(this).cg_image;
    CGContextSaveGState(env, context);
    CGContextClipToRect(env, context, rect);
    let right = rect.origin.x + rect.size.width;
    let bottom = rect.origin.y + rect.size.height;
    let mut y = (rect.origin.y / size.height).floor() * size.height;
    while y < bottom {
        let mut x = (rect.origin.x / size.width).floor() * size.width;
        while x < right {
            let tile = CGRect {
                origin: CGPoint { x, y },
                size,
            };
            draw_upright(env, context, tile, image);
            x += size.width;
        }
        y += size.height;
    }
    CGContextRestoreGState(env, context);
}

@end

// Undocumented class used in NIBs
// TODO: It's not clear _why_ placeholder is needed?
@implementation UIImageNibPlaceholder: UIImage

// NSCoding implementation
- (id)initWithCoder:(id)coder {
    release(env, this);

    // TODO: decode other attributes
    let key_ns_string = get_static_str(env, "UIResourceName");
    let resource_name: id = msg![env; coder decodeObjectForKey:key_ns_string];

    let res = msg_class![env; UIImage imageNamed:resource_name];
    // TODO: It is not clear if we need to additionally retain here?
    retain(env, res)
}

@end

};

fn UIImageWriteToSavedPhotosAlbum(
    env: &mut Environment,
    image: id,
    completionTarget: id,
    completionSelector: SEL,
    contextInfo: MutVoidPtr,
) {
    log_dbg!(
        "UIImageWriteToSavedPhotosAlbum image:{:?} completionTarget:{:?} completionSelector:{:?}",
        image,
        completionTarget,
        completionSelector,
    );

    let cg_image = if image != nil {
        msg![env; image CGImage]
    } else {
        nil
    };

    if cg_image != nil {
        write_to_saved_photos_album_inner(env, cg_image);
    } else {
        log!("UIImageWriteToSavedPhotosAlbum: image has no CGImage, skipping save");
    }

    // Call completion handler
    if completionTarget != nil && !completionSelector.is_null() {
        let _: () = msg_send(
            env,
            (
                completionTarget,
                completionSelector,
                image,
                nil,
                contextInfo,
            ),
        );
    }
}

/// Helper function to simplify UIImageWriteToSavedPhotosAlbum
/// Allows several failure points to do an early return
fn write_to_saved_photos_album_inner(env: &mut Environment, cg_image: CGImageRef) {
    cg_image::refresh(env, cg_image);
    let img = cg_image::borrow_image(&env.objc, cg_image);
    let (w, h) = img.dimensions();
    // Straight alpha, as image files have it.
    let png_data = img.to_png_straight();

    if png_data.is_empty() {
        log!("Warning: UIImageWriteToSavedPhotosAlbum: stb_image_write failed to encode PNG");
        return;
    }
    let base = crate::paths::user_data_base_path();
    let album_dir = base.join(crate::paths::PHOTO_ALBUM_DIR);

    if let Err(e) = std::fs::create_dir_all(&album_dir) {
        log!(
            "Warning: UIImageWriteToSavedPhotosAlbum failed to create {:?}: {:?}",
            album_dir,
            e
        );
        return;
    }
    // Find next IMG_####.PNG
    let mut max_index: u32 = 0;
    if let Ok(entries) = std::fs::read_dir(&album_dir) {
        for entry_res in entries {
            let Ok(entry) = entry_res else { continue };
            let name_os = entry.file_name();
            let Some(name) = name_os.to_str() else {
                continue;
            };

            // Accept IMG_0001.PNG / IMG_0001.png etc
            if name.starts_with("IMG_") {
                if let Some(dot_idx) = name.rfind('.') {
                    let num_str = &name[4..dot_idx];
                    if let Ok(n) = num_str.parse::<u32>() {
                        max_index = max_index.max(n);
                    }
                }
            }
        }
    }

    let next_index = max_index + 1;
    let file_name = format!("IMG_{:04}.PNG", next_index);
    let file_path = album_dir.join(file_name);

    if let Err(e) = std::fs::write(&file_path, &png_data) {
        log!(
            "Warning: UIImageWriteToSavedPhotosAlbum failed to write {:?}: {:?}",
            file_path,
            e
        );
        return;
    }
    log_dbg!(
        "UIImageWriteToSavedPhotosAlbum: wrote {:?} ({}×{})",
        file_path,
        w,
        h
    );
}

/// The image encoded by `encode`, as an autoreleased `NSData`; nil for no
/// image, or if encoding failed.
fn representation(env: &mut Environment, image: id, encode: impl FnOnce(&Image) -> Vec<u8>) -> id {
    if image == nil {
        return nil;
    }
    let cg_image: CGImageRef = msg![env; image CGImage];
    if cg_image == nil {
        return nil;
    }
    cg_image::refresh(env, cg_image);
    let bytes = encode(cg_image::borrow_image(&env.objc, cg_image));
    if bytes.is_empty() {
        return nil;
    }
    let length: GuestUSize = bytes.len().try_into().unwrap();
    let ptr = env.mem.alloc(length);
    env.mem
        .bytes_at_mut(ptr.cast(), length)
        .copy_from_slice(&bytes);
    msg_class![env; NSData dataWithBytesNoCopy:ptr length:length]
}

fn UIImagePNGRepresentation(env: &mut Environment, image: id) -> id {
    representation(env, image, Image::to_png_straight)
}

fn UIImageJPEGRepresentation(env: &mut Environment, image: id, quality: CGFloat) -> id {
    // 0.0 is the most compression, 1.0 the least.
    let quality = (quality.clamp(0.0, 1.0) * 100.0).round().max(1.0) as i32;
    representation(env, image, |image| image.to_jpeg(quality))
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(UIImageWriteToSavedPhotosAlbum(_, _, _, _)),
    export_c_func!(UIImagePNGRepresentation(_)),
    export_c_func!(UIImageJPEGRepresentation(_, _)),
];
