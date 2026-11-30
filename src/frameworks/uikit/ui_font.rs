/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIFont`.

use super::ui_graphics::UIGraphicsGetCurrentContext;
use crate::font::{Font, TextAlignment, WrapMode};
use crate::frameworks::core_graphics::cg_bitmap_context::CGBitmapContextDrawer;
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::ns_string::{get_static_str, to_rust_string};
use crate::frameworks::foundation::NSInteger;
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, retain, Class, ClassExports, HostObject,
    NSZonePtr,
};
use crate::Environment;
use std::collections::HashMap;
use std::ops::Range;

#[derive(Default)]
pub(super) struct State {
    fonts: HashMap<FontKind, Font>,
    sans_regular_ja: Option<Font>,
    sans_bold_ja: Option<Font>,
    marker_felt: Option<Font>,
    /// The names of the fonts the app bundles, in `fonts` as
    /// [FontKind::App], or [None] if they're not loaded yet.
    app_font_names: Option<Vec<Vec<String>>>,
    /// Fonts made so far, kept for good, as UIKit does: games keep fonts
    /// from `fontWithName:size:` and the like without retaining them.
    cache: HashMap<(Class, FontKind, u32), id>,
}
impl State {
    fn get_font_by_kind(&mut self, font_kind: FontKind) -> &Font {
        self.fonts
            .entry(font_kind)
            .or_insert_with(|| match font_kind {
                FontKind::MonoRegular => Font::mono_regular(),
                FontKind::MonoBold => Font::mono_bold(),
                FontKind::MonoBoldItalic => Font::mono_bold_italic(),
                FontKind::MonoItalic => Font::mono_italic(),
                FontKind::SansRegular => Font::sans_regular(),
                FontKind::SansBold => Font::sans_bold(),
                FontKind::SansBoldItalic => Font::sans_bold_italic(),
                FontKind::SansItalic => Font::sans_italic(),
                FontKind::SerifRegular => Font::serif_regular(),
                FontKind::SerifBold => Font::serif_bold(),
                FontKind::SerifBoldItalic => Font::serif_bold_italic(),
                FontKind::SerifItalic => Font::serif_italic(),
                FontKind::MarkerFelt => Font::marker_felt(),
                FontKind::VerdanaRegular => Font::verdana_regular(),
                FontKind::VerdanaBold => Font::verdana_bold(),
                FontKind::VerdanaBoldItalic => Font::verdana_bold_italic(),
                FontKind::VerdanaItalic => Font::verdana_italic(),
                FontKind::App(_) => unreachable!(),
            })
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Hash)]
enum FontKind {
    MonoRegular,
    MonoBold,
    MonoBoldItalic,
    MonoItalic,
    SansRegular,
    SansBold,
    SansBoldItalic,
    SansItalic,
    SerifRegular,
    SerifBold,
    SerifBoldItalic,
    SerifItalic,
    MarkerFelt,
    VerdanaRegular,
    VerdanaBold,
    VerdanaBoldItalic,
    VerdanaItalic,
    /// A font the app bundles, by its index in `UIAppFonts`.
    App(usize),
}

struct UIFontHostObject {
    size: CGFloat,
    kind: FontKind,
}
impl HostObject for UIFontHostObject {}

/// Line break mode.
///
/// This is put here for convenience since it's font-related.
/// Apple puts it in its own header, also in UIKit.
pub type UILineBreakMode = NSInteger;
pub const UILineBreakModeWordWrap: UILineBreakMode = 0;
pub const UILineBreakModeCharacterWrap: UILineBreakMode = 1;
pub const UILineBreakModeClip: UILineBreakMode = 2;
#[allow(dead_code)]
pub const UILineBreakModeHeadTruncation: UILineBreakMode = 3;
pub const UILineBreakModeTailTruncation: UILineBreakMode = 4;
#[allow(dead_code)]
pub const UILineBreakModeMiddleTruncation: UILineBreakMode = 5;

/// Text alignment.
///
/// This is put here for convenience since it's font-related.
/// Apple puts it in its own header, also in UIKit.
pub type UITextAlignment = NSInteger;
pub const UITextAlignmentLeft: UITextAlignment = 0;
pub const UITextAlignmentCenter: UITextAlignment = 1;
pub const UITextAlignmentRight: UITextAlignment = 2;

/// The one font object for this font and size, made the first time.
fn cached_font(env: &mut Environment, class: Class, kind: FontKind, size: CGFloat) -> id {
    let key = (class, kind, size.to_bits());
    let font = match env.framework_state.uikit.ui_font.cache.get(&key) {
        Some(&font) => font,
        None => {
            let host_object = Box::new(UIFontHostObject { size, kind });
            let font = env.objc.alloc_object(class, host_object, &mut env.mem);
            env.framework_state.uikit.ui_font.cache.insert(key, font);
            font
        }
    };
    retain(env, font);
    autorelease(env, font)
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIFont: NSObject

// Values are checked against iPhone 3GS, iOS 4.0.1
+ (CGFloat)labelFontSize {
    17.0
}
+ (CGFloat)buttonFontSize {
    18.0
}
+ (CGFloat)smallSystemFontSize {
    12.0
}
+ (CGFloat)systemFontSize {
    14.0
}

+ (id)systemFontOfSize:(CGFloat)size {
    cached_font(env, this, FontKind::SansRegular, size)
}
+ (id)boldSystemFontOfSize:(CGFloat)size {
    cached_font(env, this, FontKind::SansBold, size)
}
+ (id)italicSystemFontOfSize:(CGFloat)size {
    cached_font(env, this, FontKind::SansItalic, size)
}
+ (id)fontWithName:(id)fontName // NSString*
            size:(CGFloat)fontSize {
    let kind = font_kind(env, fontName);
    cached_font(env, this, kind, fontSize)
}

// For nibs, which have fonts as objects.
+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = UIFontHostObject {
        kind: FontKind::SansRegular,
        size: 17.0,
    };
    env.objc.alloc_object(this, Box::new(host_object), &mut env.mem)
}
- (id)initWithCoder:(id)coder {
    let key = get_static_str(env, "UIFontName");
    let name: id = msg![env; coder decodeObjectForKey:key];
    let key = get_static_str(env, "UIFontPointSize");
    let size: f32 = msg![env; coder decodeFloatForKey:key];
    let kind = font_kind(env, name);
    *env.objc.borrow_mut::<UIFontHostObject>(this) = UIFontHostObject { kind, size };
    this
}

- (id)fontWithSize:(CGFloat)size {
    let kind = env.objc.borrow::<UIFontHostObject>(this).kind;
    let class = msg![env; this class];
    cached_font(env, class, kind, size)
}

- (CGFloat)pointSize {
    let host_object = env.objc.borrow::<UIFontHostObject>(this);
    host_object.size
}

- (CGFloat)ascender {
    let host_object = env.objc.borrow::<UIFontHostObject>(this);
    let font = env.framework_state.uikit.ui_font.get_font_by_kind(host_object.kind);
    font.ascent(host_object.size)
}
- (CGFloat)descender {
    let host_object = env.objc.borrow::<UIFontHostObject>(this);
    let font = env.framework_state.uikit.ui_font.get_font_by_kind(host_object.kind);
    font.descent(host_object.size)
}
- (CGFloat)leading {
    let host_object = env.objc.borrow::<UIFontHostObject>(this);
    let font = env.framework_state.uikit.ui_font.get_font_by_kind(host_object.kind);
    font.ascent(host_object.size).ceil() + (-font.descent(host_object.size)).ceil()
}

- (CGFloat)lineHeight {
    // This is calculated based on the documentation:
    // https://developer.apple.com/library/archive/documentation/TextFonts/Conceptual/CocoaTextArchitecture/FontHandling/FontHandling.html
    let ascender: CGFloat = msg![env; this ascender];
    let descender: CGFloat = msg![env; this descender];
    let leading: CGFloat = msg![env; this leading];
    assert!(descender <= 0.0);
    ascender + leading - descender
}

@end

};

/// A font family, for fonts picked by style rather than by name.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub enum FontFamily {
    Sans,
    Serif,
    Mono,
    Verdana,
}

/// A `UIFont` of a family and style, as `UIWebView`'s pages use.
pub fn font_with_style(
    env: &mut Environment,
    family: FontFamily,
    bold: bool,
    italic: bool,
    size: CGFloat,
) -> id {
    use FontFamily::*;
    let kind = match (family, bold, italic) {
        (Sans, false, false) => FontKind::SansRegular,
        (Sans, true, false) => FontKind::SansBold,
        (Sans, false, true) => FontKind::SansItalic,
        (Sans, true, true) => FontKind::SansBoldItalic,
        (Serif, false, false) => FontKind::SerifRegular,
        (Serif, true, false) => FontKind::SerifBold,
        (Serif, false, true) => FontKind::SerifItalic,
        (Serif, true, true) => FontKind::SerifBoldItalic,
        (Mono, false, false) => FontKind::MonoRegular,
        (Mono, true, false) => FontKind::MonoBold,
        (Mono, false, true) => FontKind::MonoItalic,
        (Mono, true, true) => FontKind::MonoBoldItalic,
        (Verdana, false, false) => FontKind::VerdanaRegular,
        (Verdana, true, false) => FontKind::VerdanaBold,
        (Verdana, false, true) => FontKind::VerdanaItalic,
        (Verdana, true, true) => FontKind::VerdanaBoldItalic,
    };
    let font: id = msg_class![env; UIFont alloc];
    *env.objc.borrow_mut::<UIFontHostObject>(font) = UIFontHostObject { size, kind };
    autorelease(env, font)
}

/// The font for a name, as `fontWithName:size:` finds it, for `CGFont`.
pub fn font_for_name(env: &mut Environment, name: id) -> Font {
    let kind = font_kind(env, name);
    get_font(&mut env.framework_state.uikit.ui_font, kind, "").clone()
}

/// The font for a name, as for `fontWithName:size:`.
fn font_kind(env: &mut Environment, name: id) -> FontKind {
    let font_name = to_rust_string(env, name).to_string();
    get_app_font(env, &font_name)
        .or_else(|| get_equivalent_font(&font_name))
        .unwrap_or_else(|| {
            log!(
                "No replacement found for font {}. Using system font instead.",
                font_name
            );
            FontKind::SansRegular
        })
}

/// Find a font the app bundles by name, loading them if needed.
fn get_app_font(env: &mut Environment, name: &str) -> Option<FontKind> {
    if env.framework_state.uikit.ui_font.app_font_names.is_none() {
        let mut all_names = Vec::new();
        for (i, file) in env.bundle.app_fonts().into_iter().enumerate() {
            let path = env.bundle.bundle_path().join(file);
            let loaded = env.fs.read(&path).ok().and_then(Font::from_app_file);
            let Some((font, names)) = loaded else {
                log!("Warning: couldn't load app font {:?}", file);
                all_names.push(Vec::new());
                continue;
            };
            log_dbg!("Loaded app font {:?}, names {:?}", file, names);
            let state = &mut env.framework_state.uikit.ui_font;
            state.fonts.insert(FontKind::App(i), font);
            all_names.push(names);
        }
        env.framework_state.uikit.ui_font.app_font_names = Some(all_names);
    }
    let all_names = env.framework_state.uikit.ui_font.app_font_names.as_ref();
    all_names
        .unwrap()
        .iter()
        .position(|names| names.iter().any(|n| n == name))
        .map(FontKind::App)
}

fn convert_line_break_mode(ui_mode: UILineBreakMode) -> WrapMode {
    match ui_mode {
        UILineBreakModeWordWrap => WrapMode::Word,
        UILineBreakModeCharacterWrap => WrapMode::Char,
        // Wraps like word wrap; drawing clips what's past the rect's edge.
        UILineBreakModeClip => WrapMode::Word,
        // TODO: support this properly; fake support is so that UILabel works,
        // which has this as its default line break mode
        UILineBreakModeTailTruncation => WrapMode::Word,
        _ => unimplemented!("TODO: line break mode {}", ui_mode),
    }
}

#[rustfmt::skip]
fn get_font<'a>(state: &'a mut State, kind: FontKind, text: &str) -> &'a Font {
    // The default fonts (see font.rs) are the Liberation family, which are a
    // good substitute for Helvetica, the iPhone OS system font. Unfortunately,
    // there is no CJK support in these fonts. To support Super Monkey Ball in
    // Japanese, let's fall back to Noto Sans JP when necessary.
    // FIXME: This heuristic is incomplete and a proper font fallback system
    // should be used instead.
    for c in text.chars() {
        let c = c as u32;
        if (0x3000..=0x30FF).contains(&c) || // JA punctuation, kana
           (0xFF00..=0xFFEF).contains(&c) || // full-width/half-width chars
           (0x4e00..=0x9FA0).contains(&c) || // various kanji
           (0x3400..=0x4DBF).contains(&c) { // more kanji
            match kind {
                // CJK has no italic equivalent
                FontKind::MonoRegular | FontKind::MonoItalic | FontKind::SansRegular | FontKind::SansItalic | FontKind::SerifRegular | FontKind::SerifItalic | FontKind::VerdanaRegular | FontKind::VerdanaItalic | FontKind::App(_) => {
                    if state.sans_regular_ja.is_none() {
                        state.sans_regular_ja = Some(Font::sans_regular_ja());
                    }
                    return state.sans_regular_ja.as_ref().unwrap();
                },
                FontKind::MonoBold | FontKind::MonoBoldItalic | FontKind::SansBold | FontKind::SansBoldItalic | FontKind::SerifBold | FontKind::SerifBoldItalic | FontKind::VerdanaBold | FontKind::VerdanaBoldItalic => {
                    if state.sans_bold_ja.is_none() {
                        state.sans_bold_ja = Some(Font::sans_bold_ja());
                    }
                    return state.sans_bold_ja.as_ref().unwrap();
                },
                FontKind::MarkerFelt => {
                    if state.marker_felt.is_none() {
                        state.marker_felt = Some(Font::marker_felt());
                    }
                    return state.marker_felt.as_ref().unwrap();
                }
            }
        }
    }

    state.get_font_by_kind(kind)
}

/// Called by the `sizeWithFont:` method family on `NSString`.
pub fn size_with_font(
    env: &mut Environment,
    font: id,
    text: &str,
    constrained: Option<(CGSize, UILineBreakMode)>,
) -> CGSize {
    // As on iOS, a nil font's metrics are all zero, so nothing has a size.
    if font == nil {
        return CGSize {
            width: 0.0,
            height: 0.0,
        };
    }
    let host_object = env.objc.borrow::<UIFontHostObject>(font);

    let font = get_font(
        &mut env.framework_state.uikit.ui_font,
        host_object.kind,
        text,
    );

    let wrap = constrained.map(|(size, ui_mode)| (size.width, convert_line_break_mode(ui_mode)));

    let (width, height) = font.calculate_text_size(host_object.size, text, wrap);

    CGSize { width, height }
}

/// Determine how the text lines will be rendered given a constraint
pub fn break_lines_with_font<'a>(
    env: &mut Environment,
    font: id,
    text: &'a str,
    constrained: Option<(CGSize, UILineBreakMode)>,
) -> Vec<(f32, &'a str)> {
    let host_object = env.objc.borrow::<UIFontHostObject>(font);

    let font = get_font(
        &mut env.framework_state.uikit.ui_font,
        host_object.kind,
        text,
    );

    let wrap = constrained.map(|(size, ui_mode)| (size.width, convert_line_break_mode(ui_mode)));

    font.break_lines(host_object.size, text, wrap)
}

#[inline(always)]
pub fn draw_font_glyph(
    drawer: &mut CGBitmapContextDrawer,
    raster_glyph: crate::font::RasterGlyph,
    fill_color: (f32, f32, f32, f32),
    clip_x: Option<Range<f32>>,
    clip_y: Option<Range<f32>>,
) {
    let scale = raster_glyph.scale();
    let mut glyph_rect = {
        let (x, y) = raster_glyph.origin();
        let (width, height) = raster_glyph.size();
        CGRect {
            origin: CGPoint { x, y },
            size: CGSize { width, height },
        }
    };
    // The code in font.rs won't and can't clip glyphs hanging over the right
    // and bottom sides of the rect, so it has to be done here. Bear in mind
    // that this must not incorrectly affect the texture co-ordinates, otherwise
    // the glyphs become squashed instead.
    // Note that there isn't clipping for the other sides currently because it
    // doesn't seem to be needed.
    if let Some(clip_x) = clip_x {
        if glyph_rect.origin.x >= clip_x.end {
            return;
        }
        if glyph_rect.origin.x + glyph_rect.size.width > clip_x.end {
            glyph_rect.size.width = clip_x.end - glyph_rect.origin.x;
        }
    }
    if let Some(clip_y) = clip_y {
        if glyph_rect.origin.y >= clip_y.end {
            return;
        }
        if glyph_rect.origin.y + glyph_rect.size.height > clip_y.end {
            glyph_rect.size.height = clip_y.end - glyph_rect.origin.y;
        }
    }

    for ((x, y), (tex_x, tex_y)) in drawer.iter_transformed_pixels(glyph_rect) {
        // TODO: bilinear sampling
        let coverage = raster_glyph.pixel_at((
            (tex_x * glyph_rect.size.width * scale - 0.5).round() as i32,
            (tex_y * glyph_rect.size.height * scale - 0.5).round() as i32,
        ));
        let (r, g, b, a) = fill_color;
        let (r, g, b, a) = (r * coverage, g * coverage, b * coverage, a * coverage);
        drawer.put_pixel((x, y), (r, g, b, a), /* blend: */ true);
    }
}

/// Called by the `drawAtPoint:` method family on `NSString`.
pub fn draw_at_point(
    env: &mut Environment,
    font: id,
    text: &str,
    point: CGPoint,
    width_and_line_break_mode: Option<(CGFloat, UILineBreakMode)>,
) -> CGSize {
    let context = UIGraphicsGetCurrentContext(env);

    let host_object = env.objc.borrow::<UIFontHostObject>(font);

    let font = get_font(
        &mut env.framework_state.uikit.ui_font,
        host_object.kind,
        text,
    );

    let width_and_line_break_mode =
        width_and_line_break_mode.map(|(width, ui_mode)| (width, convert_line_break_mode(ui_mode)));
    let clip_x = width_and_line_break_mode.map(|(width, _)| point.x..(point.x + width));
    let (width, height) =
        font.calculate_text_size(host_object.size, text, width_and_line_break_mode);

    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let fill_color = drawer.rgb_fill_color();
    let oversample = drawer.transform_scale();

    font.draw(
        host_object.size,
        text,
        (point.x, point.y),
        width_and_line_break_mode,
        TextAlignment::Left,
        oversample,
        |raster_glyph| {
            draw_font_glyph(
                &mut drawer,
                raster_glyph,
                fill_color,
                clip_x.clone(),
                /* clip_y: */ None,
            )
        },
    );

    CGSize { width, height }
}

/// Called by the `drawInRect:` method family on `NSString`.
pub fn draw_in_rect(
    env: &mut Environment,
    font: id,
    text: &str,
    rect: CGRect,
    line_break_mode: UILineBreakMode,
    alignment: UITextAlignment,
) -> CGSize {
    let context = UIGraphicsGetCurrentContext(env);

    let text_size = size_with_font(env, font, text, Some((rect.size, line_break_mode)));

    let host_object = env.objc.borrow::<UIFontHostObject>(font);

    let font = get_font(
        &mut env.framework_state.uikit.ui_font,
        host_object.kind,
        text,
    );

    let mut drawer = CGBitmapContextDrawer::new(&env.objc, &mut env.mem, context);
    let fill_color = drawer.rgb_fill_color();
    let oversample = drawer.transform_scale();

    let (origin_x_offset, alignment) = match alignment {
        UITextAlignmentLeft => (0.0, TextAlignment::Left),
        UITextAlignmentCenter => (rect.size.width / 2.0, TextAlignment::Center),
        UITextAlignmentRight => (rect.size.width, TextAlignment::Right),
        _ => unimplemented!(),
    };

    font.draw(
        host_object.size,
        text,
        (rect.origin.x + origin_x_offset, rect.origin.y),
        Some((rect.size.width, convert_line_break_mode(line_break_mode))),
        alignment,
        oversample,
        |raster_glyph| {
            draw_font_glyph(
                &mut drawer,
                raster_glyph,
                fill_color,
                /* clip_x: */ Some(rect.origin.x..(rect.origin.x + rect.size.width)),
                /* clip_y: */ Some(rect.origin.y..(rect.origin.y + rect.size.height)),
            )
        },
    );

    text_size
}

fn get_equivalent_font(system_font: &str) -> Option<FontKind> {
    // Maps every font found in every font family in an iOS 2 Simulator,
    // and some that iPhone OS 3 added
    match system_font {
        // Font Family: Courier
        "Courier" => Some(FontKind::MonoRegular),
        "Courier-BoldOblique" => Some(FontKind::MonoBoldItalic),
        "Courier-Oblique" => Some(FontKind::MonoItalic),
        "Courier-Bold" => Some(FontKind::MonoBold),
        // Font Family: AppleGothic
        "AppleGothic" => None,
        // Font Family: Arial (iOS also takes the family name)
        "Arial" | "ArialMT" => Some(FontKind::SansRegular),
        "Arial-BoldMT" => Some(FontKind::SansBold),
        "Arial-BoldItalicMT" => Some(FontKind::SansBoldItalic),
        "Arial-ItalicMT" => Some(FontKind::SansItalic),
        // Font Family: STHeiti TC
        "STHeitiTC-Light" => None,
        "STHeitiTC-Medium" => None,
        // Font Family: Hiragino Kaku Gothic ProN
        "HiraKakuProN-W6" => None,
        "HiraKakuProN-W3" => None,
        // Font Family: Courier New
        "CourierNewPS-BoldMT" => Some(FontKind::MonoBold),
        "CourierNewPS-ItalicMT" => Some(FontKind::MonoItalic),
        "CourierNewPS-BoldItalicMT" => Some(FontKind::MonoBoldItalic),
        "CourierNewPSMT" => Some(FontKind::MonoRegular),
        // Font Family: Zapfino
        "Zapfino" => None,
        // Font Family: Arial Unicode MS
        "ArialUnicodeMS" => None,
        // Font Family: STHeiti SC
        "STHeitiSC-Medium" => None,
        "STHeitiSC-Light" => None,
        // Font Family: American Typewriter
        "AmericanTypewriter" => Some(FontKind::MonoRegular),
        "AmericanTypewriter-Bold" => Some(FontKind::MonoBold),
        // Font Family: Helvetica
        "Helvetica-Oblique" => Some(FontKind::SansItalic),
        "Helvetica-BoldOblique" => Some(FontKind::SansBoldItalic),
        "Helvetica" => Some(FontKind::SansRegular),
        "Helvetica-Bold" => Some(FontKind::SansBold),
        // Font Family: Marker Felt
        "Marker Felt" => Some(FontKind::MarkerFelt),
        "MarkerFelt-Thin" => Some(FontKind::MarkerFelt),
        "MarkerFelt-Wide" => Some(FontKind::MarkerFelt),
        // Font Family: Helvetica Neue
        "HelveticaNeue" => Some(FontKind::SansRegular),
        "HelveticaNeue-Bold" => Some(FontKind::SansBold),
        // Font Family: DB LCD Temp
        "DBLCDTempBlack" => None,
        // Font Family: Verdana
        "Verdana-Bold" => Some(FontKind::VerdanaBold),
        "Verdana-BoldItalic" => Some(FontKind::VerdanaBoldItalic),
        "Verdana" => Some(FontKind::VerdanaRegular),
        "Verdana-Italic" => Some(FontKind::VerdanaItalic),
        // Font Family: Times New Roman
        "TimesNewRomanPSMT" => Some(FontKind::SerifRegular),
        "TimesNewRomanPS-BoldMT" => Some(FontKind::SerifBold),
        "TimesNewRomanPS-BoldItalicMT" => Some(FontKind::SerifBoldItalic),
        "TimesNewRomanPS-ItalicMT" => Some(FontKind::SerifItalic),
        // Font Family: Georgia
        "Georgia-Bold" => Some(FontKind::SerifBold),
        "Georgia" => Some(FontKind::SerifRegular),
        "Georgia-BoldItalic" => Some(FontKind::SerifBoldItalic),
        "Georgia-Italic" => Some(FontKind::SerifItalic),
        // Added in iPhone OS 3.0, with no free equivalent: the right style
        // of our sans serif, so bold and italic stay so.
        // Font Family: Trebuchet MS
        "TrebuchetMS" => Some(FontKind::SansRegular),
        "TrebuchetMS-Bold" => Some(FontKind::SansBold),
        "TrebuchetMS-Italic" => Some(FontKind::SansItalic),
        "Trebuchet-BoldItalic" => Some(FontKind::SansBoldItalic),
        // Font Family: Arial Rounded MT Bold
        "ArialRoundedMTBold" => Some(FontKind::SansBold),
        _ => None,
    }
}
