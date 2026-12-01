/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIPickerView`.
//!
//! Drawn in `drawRect:`: a frame and the wheels' shading from tiny-skia
//! images (our own look, not Apple's artwork), the rows' titles (or views)
//! from the delegate. A wheel follows the finger, keeps going a little after
//! a flick, then eases onto the nearest row.

use crate::environment::Environment;
use crate::frameworks::core_graphics::cg_context::{
    CGContextClipToRect, CGContextRestoreGState, CGContextSaveGState, CGContextSetRGBFillColor,
    CGContextTranslateCTM,
};
use crate::frameworks::core_graphics::cg_image::{self, CGImageRelease};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::NSInteger;
use crate::frameworks::uikit::ui_font::{
    UILineBreakModeTailTruncation, UITextAlignment, UITextAlignmentCenter,
};
use crate::frameworks::uikit::ui_graphics::UIGraphicsGetCurrentContext;
use crate::image::Image;
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_class, msg_super, nil, objc_classes, release,
    retain, ClassExports, NSZonePtr, SEL,
};
use std::time::Instant;

/// iPhone OS's size for pickers.
pub const PICKER_SIZE: CGSize = CGSize {
    width: 320.0,
    height: 216.0,
};
const DEFAULT_ROW_HEIGHT: CGFloat = 44.0;
/// Around the wheels, and between them.
const MARGIN: CGFloat = 9.0;
const GAP: CGFloat = 4.0;
const FONT_SIZE: CGFloat = 20.0;

struct Animation {
    from: f64,
    to: f64,
    start: Instant,
    duration: f64,
    /// Whether the delegate hears of it (the user scrolled).
    by_user: bool,
}

#[derive(Default)]
struct Component {
    rows: NSInteger,
    selected: NSInteger,
    /// The row at the selection bar, fractional while moving.
    offset: f64,
    animation: Option<Animation>,
}

struct Drag {
    touch: id,
    component: usize,
    start_y: CGFloat,
    start_offset: f64,
    moved: bool,
    last: (Instant, f64),
    /// Rows per second.
    velocity: f64,
}

pub struct UIPickerViewHostObject {
    superclass: super::UIViewHostObject,
    /// Not retained, as on iOS.
    data_source: id,
    /// Not retained, as on iOS.
    delegate: id,
    shows_selection_indicator: bool,
    components: Vec<Component>,
    loaded: bool,
    drag: Option<Drag>,
    /// Components whose user scrolls ended, for the delegate.
    settled: Vec<usize>,
    /// The frame and shading images (`UIImage*`, retained) and what they
    /// were drawn for: the bounds and the wheels' rects.
    images: Option<(Vec<[CGFloat; 4]>, id, id)>,
}
impl_HostObject_with_superclass!(UIPickerViewHostObject);
impl Default for UIPickerViewHostObject {
    fn default() -> Self {
        UIPickerViewHostObject {
            superclass: Default::default(),
            data_source: nil,
            delegate: nil,
            shows_selection_indicator: false,
            components: Vec::new(),
            loaded: false,
            drag: None,
            settled: Vec::new(),
            images: None,
        }
    }
}

fn responds(env: &mut Environment, object: id, selector: &str) -> Option<SEL> {
    if object == nil {
        return None;
    }
    let sel = env.objc.lookup_selector(selector)?;
    env.objc
        .object_has_method(&env.mem, object, sel)
        .then_some(sel)
}

/// Asks the data source for the components and rows, if not done yet.
fn ensure_loaded(env: &mut Environment, this: id) {
    let host = env.objc.borrow::<UIPickerViewHostObject>(this);
    if host.loaded || host.data_source == nil {
        return;
    }
    let data_source = host.data_source;
    let count: NSInteger = msg![env; data_source numberOfComponentsInPickerView:this];
    let mut rows = Vec::new();
    for i in 0..count.max(0) {
        let n: NSInteger = msg![env; data_source pickerView:this numberOfRowsInComponent:i];
        rows.push(n.max(0));
    }
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    host.components.resize_with(rows.len(), Default::default);
    for (component, rows) in host.components.iter_mut().zip(rows) {
        set_rows(component, rows);
    }
    host.loaded = true;
}

fn set_rows(component: &mut Component, rows: NSInteger) {
    component.rows = rows;
    component.selected = component.selected.clamp(0, (rows - 1).max(0));
    component.offset = component.selected as f64;
    component.animation = None;
}

fn row_height(env: &mut Environment, this: id, component: usize) -> CGFloat {
    let delegate = env.objc.borrow::<UIPickerViewHostObject>(this).delegate;
    if responds(env, delegate, "pickerView:rowHeightForComponent:").is_some() {
        let component = component as NSInteger;
        let height: CGFloat = msg![env; delegate pickerView:this rowHeightForComponent:component];
        if height > 0.0 {
            return height;
        }
    }
    DEFAULT_ROW_HEIGHT
}

/// The wheels' rects, side by side and centred, in the view's bounds.
fn wheel_rects(env: &mut Environment, this: id) -> Vec<CGRect> {
    let bounds: CGRect = msg![env; this bounds];
    let count = env
        .objc
        .borrow::<UIPickerViewHostObject>(this)
        .components
        .len();
    if count == 0 {
        return Vec::new();
    }
    let available = bounds.size.width - 2.0 * MARGIN - GAP * (count - 1) as CGFloat;
    let delegate = env.objc.borrow::<UIPickerViewHostObject>(this).delegate;
    let mut widths = vec![available / count as CGFloat; count];
    if responds(env, delegate, "pickerView:widthForComponent:").is_some() {
        for (i, width) in widths.iter_mut().enumerate() {
            let i = i as NSInteger;
            *width = msg![env; delegate pickerView:this widthForComponent:i];
        }
        // Too wide: shrunk to fit, as their sizes compare.
        let total: CGFloat = widths.iter().sum();
        if total > available {
            for width in widths.iter_mut() {
                *width *= available / total;
            }
        }
    }
    let total: CGFloat = widths.iter().sum::<CGFloat>() + GAP * (count - 1) as CGFloat;
    let mut x = bounds.origin.x + (bounds.size.width - total) / 2.0;
    widths
        .into_iter()
        .map(|width| {
            let rect = CGRect {
                origin: CGPoint {
                    x,
                    y: bounds.origin.y + MARGIN,
                },
                size: CGSize {
                    width,
                    height: bounds.size.height - 2.0 * MARGIN,
                },
            };
            x += width + GAP;
            rect
        })
        .collect()
}

/// Moves animations on to now. Ended user scrolls go on `settled`.
fn step_animations(env: &mut Environment, this: id) -> bool {
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let mut moving = false;
    for (i, component) in host.components.iter_mut().enumerate() {
        let Some(animation) = &component.animation else {
            continue;
        };
        let t = animation.start.elapsed().as_secs_f64() / animation.duration;
        if t >= 1.0 {
            component.offset = animation.to;
            let row = animation.to.round() as NSInteger;
            if animation.by_user && row != component.selected {
                host.settled.push(i);
            }
            component.selected = row;
            component.animation = None;
        } else {
            // Ease out (cubic).
            let eased = 1.0 - (1.0 - t).powi(3);
            component.offset = animation.from + (animation.to - animation.from) * eased;
            moving = true;
        }
    }
    moving
}

fn animate_to(component: &mut Component, row: NSInteger, by_user: bool) {
    let distance = (row as f64 - component.offset).abs();
    component.animation = Some(Animation {
        from: component.offset,
        to: row as f64,
        start: Instant::now(),
        duration: (0.15 + 0.06 * distance).min(0.8),
        by_user,
    });
}

/// Ends a drag: the wheel keeps going a little, then snaps to a row. A tap
/// that didn't move brings the tapped row to the bar.
fn end_drag(env: &mut Environment, this: id, point: Option<CGPoint>) {
    let Some(drag) = env
        .objc
        .borrow_mut::<UIPickerViewHostObject>(this)
        .drag
        .take()
    else {
        return;
    };
    let height = row_height(env, this, drag.component);
    let bounds: CGRect = msg![env; this bounds];
    let mid = bounds.origin.y + bounds.size.height / 2.0;
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let Some(component) = host.components.get_mut(drag.component) else {
        return;
    };
    let target = match point {
        Some(point) if !drag.moved => component.offset + ((point.y - mid) / height) as f64,
        _ => {
            // A flick slows to a stop over about a third of a second.
            let recent = drag.last.0.elapsed().as_secs_f64() < 0.1;
            let velocity = if recent { drag.velocity } else { 0.0 };
            component.offset + velocity * 0.3
        }
    };
    let row = (target.round() as NSInteger).clamp(0, (component.rows - 1).max(0));
    animate_to(component, row, true);
    () = msg![env; this setNeedsDisplay];
}

/// The frame behind the wheels, and the shading and selection bar over
/// them, at 2x.
fn draw_images(bounds: CGRect, wheels: &[CGRect], indicator: bool) -> (Image, Image) {
    use tiny_skia::{
        Color, GradientStop, LinearGradient, Paint, Pixmap, Point, Rect, SpreadMode, Transform,
    };
    const SCALE: f32 = 2.0;
    let width = (bounds.size.width * SCALE).ceil().max(1.0) as u32;
    let height = (bounds.size.height * SCALE).ceil().max(1.0) as u32;
    let to_px =
        Transform::from_scale(SCALE, SCALE).pre_translate(-bounds.origin.x, -bounds.origin.y);
    let rect = |r: CGRect| Rect::from_xywh(r.origin.x, r.origin.y, r.size.width, r.size.height);
    let gradient = |y0: f32, y1: f32, stops: Vec<GradientStop>| Paint {
        shader: LinearGradient::new(
            Point::from_xy(0.0, y0),
            Point::from_xy(0.0, y1),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    };
    let (top, bottom) = (bounds.origin.y, bounds.origin.y + bounds.size.height);

    let mut back = Pixmap::new(width, height).unwrap();
    // A dark blue-grey frame, lighter at the top.
    let frame = gradient(
        top,
        bottom,
        vec![
            GradientStop::new(0.0, Color::from_rgba8(0x8a, 0x8e, 0x9c, 0xff)),
            GradientStop::new(0.5, Color::from_rgba8(0x40, 0x44, 0x52, 0xff)),
            GradientStop::new(1.0, Color::from_rgba8(0x24, 0x27, 0x30, 0xff)),
        ],
    );
    back.fill_rect(rect(bounds).unwrap(), &frame, to_px, None);
    let mut white = Paint::default();
    white.set_color(Color::WHITE);
    for &wheel in wheels {
        if let Some(r) = rect(wheel) {
            back.fill_rect(r, &white, to_px, None);
        }
    }

    let mut front = Pixmap::new(width, height).unwrap();
    for &wheel in wheels {
        let (y0, y1) = (wheel.origin.y, wheel.origin.y + wheel.size.height);
        let shade = |alpha: u8| Color::from_rgba8(0x10, 0x12, 0x18, alpha);
        // The wheel turning away at its top and bottom.
        let shading = gradient(
            y0,
            y1,
            vec![
                GradientStop::new(0.0, shade(0xd0)),
                GradientStop::new(0.3, shade(0x18)),
                GradientStop::new(0.5, shade(0x00)),
                GradientStop::new(0.7, shade(0x18)),
                GradientStop::new(1.0, shade(0xd0)),
            ],
        );
        if let Some(r) = rect(wheel) {
            front.fill_rect(r, &shading, to_px, None);
        }
    }
    if indicator {
        let mid = top + bounds.size.height / 2.0;
        let bar = CGRect {
            origin: CGPoint {
                x: bounds.origin.x,
                y: mid - DEFAULT_ROW_HEIGHT / 2.0,
            },
            size: CGSize {
                width: bounds.size.width,
                height: DEFAULT_ROW_HEIGHT,
            },
        };
        let glass = gradient(
            bar.origin.y,
            bar.origin.y + bar.size.height,
            vec![
                GradientStop::new(0.0, Color::from_rgba8(0xd8, 0xdc, 0xf0, 0x38)),
                GradientStop::new(0.5, Color::from_rgba8(0x98, 0xa0, 0xc8, 0x28)),
                GradientStop::new(1.0, Color::from_rgba8(0x80, 0x88, 0xb8, 0x30)),
            ],
        );
        front.fill_rect(rect(bar).unwrap(), &glass, to_px, None);
        let mut line = Paint::default();
        for (y, color) in [
            (bar.origin.y, Color::from_rgba8(0xff, 0xff, 0xff, 0x90)),
            (
                bar.origin.y + bar.size.height - 1.0,
                Color::from_rgba8(0x30, 0x34, 0x50, 0x90),
            ),
        ] {
            line.set_color(color);
            let r = Rect::from_xywh(bar.origin.x, y, bar.size.width, 1.0).unwrap();
            front.fill_rect(r, &line, to_px, None);
        }
    }
    (
        Image::from_pixel_vec(back.take(), (width, height)),
        Image::from_pixel_vec(front.take(), (width, height)),
    )
}

fn ui_image(env: &mut Environment, image: Image) -> id {
    let cg_image = cg_image::from_image(env, image);
    let res: id = msg_class![env; UIImage imageWithCGImage:cg_image scale:2.0f32 orientation:0];
    CGImageRelease(env, cg_image);
    res
}

/// The frame and shading images for these wheels, made when they change.
fn images(env: &mut Environment, this: id, bounds: CGRect, wheels: &[CGRect]) -> (id, id) {
    let key: Vec<[CGFloat; 4]> = std::iter::once(bounds)
        .chain(wheels.iter().copied())
        .map(|r| [r.origin.x, r.origin.y, r.size.width, r.size.height])
        .collect();
    let host = env.objc.borrow::<UIPickerViewHostObject>(this);
    if let Some((old_key, back, front)) = &host.images {
        if *old_key == key {
            return (*back, *front);
        }
    }
    let indicator = host.shows_selection_indicator;
    let (back, front) = draw_images(bounds, wheels, indicator);
    let back = ui_image(env, back);
    let front = ui_image(env, front);
    retain(env, back);
    retain(env, front);
    let old = env
        .objc
        .borrow_mut::<UIPickerViewHostObject>(this)
        .images
        .replace((key, back, front));
    if let Some((_, old_back, old_front)) = old {
        release(env, old_back);
        release(env, old_front);
    }
    (back, front)
}

fn draw_row(
    env: &mut Environment,
    this: id,
    (component, row): (usize, NSInteger),
    rect: CGRect,
    font: id,
) {
    let delegate = env.objc.borrow::<UIPickerViewHostObject>(this).delegate;
    let (c, r) = (component as NSInteger, row);
    let context = UIGraphicsGetCurrentContext(env);
    if responds(env, delegate, "pickerView:titleForRow:forComponent:").is_some() {
        let title: id = msg![env; delegate pickerView:this titleForRow:r forComponent:c];
        if title == nil {
            return;
        }
        // Our date picker greys out rows it won't settle on, as iOS does.
        let enabled = if responds(
            env,
            delegate,
            "_touchHLE_pickerView:rowEnabled:forComponent:",
        )
        .is_some()
        {
            msg![env; delegate _touchHLE_pickerView:this rowEnabled:r forComponent:c]
        } else {
            true
        };
        let align: UITextAlignment =
            if responds(env, delegate, "_touchHLE_pickerView:alignmentForComponent:").is_some() {
                msg![env; delegate _touchHLE_pickerView:this alignmentForComponent:c]
            } else {
                UITextAlignmentCenter
            };
        let shade = if enabled { 0.0 } else { 0.6 };
        CGContextSetRGBFillColor(env, context, shade, shade, shade, 1.0);
        let size: CGSize = msg![env; title sizeWithFont:font];
        let padding = 10.0;
        let text_rect = CGRect {
            origin: CGPoint {
                x: rect.origin.x + padding,
                y: rect.origin.y + (rect.size.height - size.height) / 2.0,
            },
            size: CGSize {
                width: (rect.size.width - 2.0 * padding).max(0.0),
                height: size.height,
            },
        };
        let _: CGSize = msg![env; title drawInRect:text_rect
                                          withFont:font
                                     lineBreakMode:UILineBreakModeTailTruncation
                                         alignment:align];
    } else if responds(
        env,
        delegate,
        "pickerView:viewForRow:forComponent:reusingView:",
    )
    .is_some()
    {
        let view: id = msg![env; delegate pickerView:this
                                          viewForRow:r
                                        forComponent:c
                                         reusingView:nil];
        if view == nil {
            return;
        }
        let frame = CGRect {
            origin: CGPoint { x: 0.0, y: 0.0 },
            size: rect.size,
        };
        () = msg![env; view setFrame:frame];
        let layer: id = msg![env; view layer];
        CGContextSaveGState(env, context);
        CGContextTranslateCTM(env, context, rect.origin.x, rect.origin.y);
        () = msg![env; layer renderInContext:context];
        CGContextRestoreGState(env, context);
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIPickerView: UIView

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UIPickerViewHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithFrame:(CGRect)frame {
    // iPhone OS gives pickers their own size when none is given.
    let frame = if frame.size.width == 0.0 && frame.size.height == 0.0 {
        CGRect { origin: frame.origin, size: PICKER_SIZE }
    } else {
        frame
    };
    let this: id = msg_super![env; this initWithFrame:frame];
    () = msg![env; this setOpaque:false];
    this
}

- (id)initWithCoder:(id)coder {
    let this: id = msg_super![env; this initWithCoder:coder];
    () = msg![env; this setOpaque:false];
    log!("TODO: [(UIPickerView*){:?} initWithCoder:] doesn't read the picker's own settings", this);
    this
}

- (CGSize)sizeThatFits:(CGSize)_size {
    PICKER_SIZE
}

- (id)dataSource {
    env.objc.borrow::<UIPickerViewHostObject>(this).data_source
}
- (())setDataSource:(id)data_source {
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    host.data_source = data_source;
    host.loaded = false;
    () = msg![env; this setNeedsDisplay];
}
- (id)delegate {
    env.objc.borrow::<UIPickerViewHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<UIPickerViewHostObject>(this).delegate = delegate;
    () = msg![env; this setNeedsDisplay];
}

- (bool)showsSelectionIndicator {
    env.objc.borrow::<UIPickerViewHostObject>(this).shows_selection_indicator
}
- (())setShowsSelectionIndicator:(bool)shows {
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    host.shows_selection_indicator = shows;
    // Drawn again with or without the bar.
    host.images = host.images.take().map(|(_, back, front)| (Vec::new(), back, front));
    () = msg![env; this setNeedsDisplay];
}

- (NSInteger)numberOfComponents {
    ensure_loaded(env, this);
    env.objc.borrow::<UIPickerViewHostObject>(this).components.len() as NSInteger
}
- (NSInteger)numberOfRowsInComponent:(NSInteger)component {
    ensure_loaded(env, this);
    let host = env.objc.borrow::<UIPickerViewHostObject>(this);
    usize::try_from(component)
        .ok()
        .and_then(|i| host.components.get(i))
        .map_or(0, |c| c.rows)
}
- (CGSize)rowSizeForComponent:(NSInteger)component {
    ensure_loaded(env, this);
    let wheels = wheel_rects(env, this);
    let Some(wheel) = usize::try_from(component).ok().and_then(|i| wheels.get(i)) else {
        return CGSize { width: 0.0, height: 0.0 };
    };
    let width = wheel.size.width;
    CGSize { width, height: row_height(env, this, component as usize) }
}
- (id)viewForRow:(NSInteger)_row forComponent:(NSInteger)_component {
    // Row views aren't kept: they're drawn as they're needed.
    nil
}

- (())reloadAllComponents {
    env.objc.borrow_mut::<UIPickerViewHostObject>(this).loaded = false;
    ensure_loaded(env, this);
    () = msg![env; this setNeedsDisplay];
}
- (())reloadComponent:(NSInteger)component {
    ensure_loaded(env, this);
    let data_source = env.objc.borrow::<UIPickerViewHostObject>(this).data_source;
    let count = env.objc.borrow::<UIPickerViewHostObject>(this).components.len();
    let Some(i) = usize::try_from(component).ok().filter(|&i| i < count) else {
        return;
    };
    let rows: NSInteger = msg![env; data_source pickerView:this numberOfRowsInComponent:component];
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    set_rows(&mut host.components[i], rows.max(0));
    () = msg![env; this setNeedsDisplay];
}

- (NSInteger)selectedRowInComponent:(NSInteger)component {
    ensure_loaded(env, this);
    let host = env.objc.borrow::<UIPickerViewHostObject>(this);
    usize::try_from(component)
        .ok()
        .and_then(|i| host.components.get(i))
        .filter(|c| c.rows > 0)
        .map_or(-1, |c| c.selected)
}
- (())selectRow:(NSInteger)row
    inComponent:(NSInteger)component
       animated:(bool)animated {
    ensure_loaded(env, this);
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let Some(c) = usize::try_from(component)
        .ok()
        .and_then(|i| host.components.get_mut(i)) else {
        return;
    };
    if c.rows == 0 {
        return;
    }
    let row = row.clamp(0, c.rows - 1);
    c.selected = row;
    if animated {
        animate_to(c, row, false);
    } else {
        c.offset = row as f64;
        c.animation = None;
    }
    () = msg![env; this setNeedsDisplay];
}

- (())touchesBegan:(id)touches // NSSet* of UITouch*
         withEvent:(id)_event { // UIEvent*
    ensure_loaded(env, this);
    let touch: id = msg![env; touches anyObject];
    let point: CGPoint = msg![env; touch locationInView:this];
    let wheels = wheel_rects(env, this);
    let Some(i) = wheels.iter().position(|w| {
        point.x >= w.origin.x && point.x < w.origin.x + w.size.width
    }) else {
        return;
    };
    step_animations(env, this);
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let component = &mut host.components[i];
    if component.rows == 0 {
        return;
    }
    // Catching a moving wheel stops it where it is.
    component.animation = None;
    let offset = component.offset;
    host.drag = Some(Drag {
        touch,
        component: i,
        start_y: point.y,
        start_offset: offset,
        moved: false,
        last: (Instant::now(), offset),
        velocity: 0.0,
    });
}
- (())touchesMoved:(id)touches // NSSet* of UITouch*
         withEvent:(id)_event { // UIEvent*
    let Some(drag) = &env.objc.borrow::<UIPickerViewHostObject>(this).drag else {
        return;
    };
    let (tracked, i) = (drag.touch, drag.component);
    if !msg![env; touches containsObject:tracked] {
        return;
    }
    let point: CGPoint = msg![env; tracked locationInView:this];
    let height = row_height(env, this, i);
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let drag = host.drag.as_mut().unwrap();
    let component = &mut host.components[i];
    if (point.y - drag.start_y).abs() >= 5.0 {
        drag.moved = true;
    }
    if !drag.moved {
        return;
    }
    // A little way past either end, no further.
    let max = (component.rows - 1) as f64;
    let offset = (drag.start_offset - ((point.y - drag.start_y) / height) as f64)
        .clamp(-0.5, max + 0.5);
    let now = Instant::now();
    let dt = now.duration_since(drag.last.0).as_secs_f64();
    if dt > 0.0 {
        let velocity = (offset - drag.last.1) / dt;
        drag.velocity = drag.velocity * 0.3 + velocity * 0.7;
    }
    drag.last = (now, offset);
    component.offset = offset;
    () = msg![env; this setNeedsDisplay];
}
- (())touchesEnded:(id)touches // NSSet* of UITouch*
         withEvent:(id)_event { // UIEvent*
    let Some(drag) = &env.objc.borrow::<UIPickerViewHostObject>(this).drag else {
        return;
    };
    let tracked = drag.touch;
    if !msg![env; touches containsObject:tracked] {
        return;
    }
    let point: CGPoint = msg![env; tracked locationInView:this];
    end_drag(env, this, Some(point));
}
- (())touchesCancelled:(id)touches // NSSet* of UITouch*
             withEvent:(id)_event { // UIEvent*
    let Some(drag) = &env.objc.borrow::<UIPickerViewHostObject>(this).drag else {
        return;
    };
    if msg![env; touches containsObject:(drag.touch)] {
        end_drag(env, this, None);
    }
}

- (())_touchHLE_notifySettled {
    let host = env.objc.borrow_mut::<UIPickerViewHostObject>(this);
    let settled = std::mem::take(&mut host.settled);
    let delegate = host.delegate;
    if responds(env, delegate, "pickerView:didSelectRow:inComponent:").is_none() {
        return;
    }
    for i in settled {
        let row = env.objc.borrow::<UIPickerViewHostObject>(this).components[i].selected;
        let i = i as NSInteger;
        () = msg![env; delegate pickerView:this didSelectRow:row inComponent:i];
    }
}

- (())drawRect:(CGRect)_rect {
    ensure_loaded(env, this);
    let moving = step_animations(env, this);
    if !env.objc.borrow::<UIPickerViewHostObject>(this).settled.is_empty() {
        // Not while drawing: the delegate may change views.
        let sel = env.objc.lookup_selector("_touchHLE_notifySettled").unwrap();
        () = msg![env; this performSelector:sel withObject:nil afterDelay:0.0f64];
    }
    let bounds: CGRect = msg![env; this bounds];
    let wheels = wheel_rects(env, this);
    let (back, front) = images(env, this, bounds, &wheels);
    () = msg![env; back drawInRect:bounds];

    let context = UIGraphicsGetCurrentContext(env);
    let font: id = msg_class![env; UIFont boldSystemFontOfSize:FONT_SIZE];
    let mid = bounds.origin.y + bounds.size.height / 2.0;
    for (i, &wheel) in wheels.iter().enumerate() {
        let height = row_height(env, this, i);
        let host = env.objc.borrow::<UIPickerViewHostObject>(this);
        let (rows, offset) = (host.components[i].rows, host.components[i].offset);
        // Rows from just above the wheel to just below it.
        let reach = (wheel.size.height / 2.0 / height).ceil() as f64 + 1.0;
        let first = ((offset - reach).floor() as NSInteger).max(0);
        let last = ((offset + reach).ceil() as NSInteger).min(rows - 1);
        CGContextSaveGState(env, context);
        CGContextClipToRect(env, context, wheel);
        for row in first..=last {
            let y = mid + ((row as f64 - offset) as CGFloat) * height - height / 2.0;
            let rect = CGRect {
                origin: CGPoint { x: wheel.origin.x, y },
                size: CGSize { width: wheel.size.width, height },
            };
            draw_row(env, this, (i, row), rect, font);
        }
        CGContextRestoreGState(env, context);
    }

    () = msg![env; front drawInRect:bounds];
    if moving || env.objc.borrow::<UIPickerViewHostObject>(this).drag.is_some() {
        () = msg![env; this setNeedsDisplay];
    }
}

- (())dealloc {
    if let Some((_, back, front)) = env.objc.borrow_mut::<UIPickerViewHostObject>(this).images.take() {
        release(env, back);
        release(env, front);
    }
    msg_super![env; this dealloc]
}

@end

};
