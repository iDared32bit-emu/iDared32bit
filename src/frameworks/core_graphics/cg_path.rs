/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `CGPath`
use super::cg_affine_transform::CGAffineTransform;
use super::{CGFloat, CGPoint};
use crate::dyld::{export_c_func, FunctionExports};
use crate::frameworks::core_foundation::{CFRelease, CFRetain, CFTypeRef};
use crate::mem::{ConstPtr, GuestUSize};
use crate::objc::{objc_classes, ClassExports, HostObject};
use crate::Environment;

// Note: on iOS SDK side this type is defined as a pointer to an opaque struct
pub type CGMutablePathRef = CFTypeRef;

#[derive(Clone)]
pub struct CGMutablePathHostObject {
    pub path_elements: Vec<CGPathElement>,
}
impl HostObject for CGMutablePathHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation _touchHLE_CGMutablePath: NSObject
@end

};

pub type CGPathElementType = i32;
pub const kCGPathElementMoveToPoint: CGPathElementType = 0;
pub const kCGPathElementAddLineToPoint: CGPathElementType = 1;
pub const kCGPathElementAddCurveToPoint: CGPathElementType = 3;

pub type CGLineCap = i32;
pub const kCGLineCapButt: CGLineCap = 0; // Default
pub const kCGLineCapRound: CGLineCap = 1;
pub const kCGLineCapSquare: CGLineCap = 2;

#[derive(Clone)]
pub struct CGPathElement {
    pub points: Vec<CGPoint>,
    pub r#type: CGPathElementType,
}

pub fn CGPathCreateMutable(env: &mut Environment) -> CGMutablePathRef {
    let path_elements: Vec<CGPathElement> = Vec::new();
    let host_obj = Box::new(CGMutablePathHostObject { path_elements });
    let class = env
        .objc
        .get_known_class("_touchHLE_CGMutablePath", &mut env.mem);
    env.objc.alloc_object(class, host_obj, &mut env.mem)
}

pub fn CGPathRetain(env: &mut Environment, path: CGMutablePathRef) -> CGMutablePathRef {
    if !path.is_null() {
        CFRetain(env, path)
    } else {
        path
    }
}
pub fn CGPathRelease(env: &mut Environment, path: CGMutablePathRef) {
    if !path.is_null() {
        CFRelease(env, path);
    }
}

/// Apply the optional transform that CGPath's adding functions take.
fn transformed(env: &Environment, m: ConstPtr<CGAffineTransform>, point: CGPoint) -> CGPoint {
    if m.is_null() {
        point
    } else {
        env.mem.read(m).apply_to_point(point)
    }
}

fn add_element(
    env: &mut Environment,
    path: CGMutablePathRef,
    type_: CGPathElementType,
    point: CGPoint,
) {
    env.objc
        .borrow_mut::<CGMutablePathHostObject>(path)
        .path_elements
        .push(CGPathElement {
            points: vec![point],
            r#type: type_,
        });
}

pub fn CGPathMoveToPoint(
    env: &mut Environment,
    path: CGMutablePathRef,
    m: ConstPtr<CGAffineTransform>,
    x: f32,
    y: f32,
) {
    let point = transformed(env, m, CGPoint { x, y });
    add_element(env, path, kCGPathElementMoveToPoint, point);
}

pub fn CGPathAddLineToPoint(
    env: &mut Environment,
    path: CGMutablePathRef,
    m: ConstPtr<CGAffineTransform>,
    x: f32,
    y: f32,
) {
    let point = transformed(env, m, CGPoint { x, y });
    add_element(env, path, kCGPathElementAddLineToPoint, point);
}

/// Like Apple's: a move to the first point, then lines to the others.
pub fn CGPathAddLines(
    env: &mut Environment,
    path: CGMutablePathRef,
    m: ConstPtr<CGAffineTransform>,
    points: ConstPtr<CGPoint>,
    count: GuestUSize,
) {
    for i in 0..count {
        let point = transformed(env, m, env.mem.read(points + i));
        let type_ = if i == 0 {
            kCGPathElementMoveToPoint
        } else {
            kCGPathElementAddLineToPoint
        };
        add_element(env, path, type_, point);
    }
}

/// An arc as cubic Béziers of at most 90° each: its start point, then each
/// one's control points and end. Angles are in radians from the x axis;
/// `clockwise` means they decrease, as in Core Graphics' unflipped space.
pub fn arc_curves(
    center: CGPoint,
    radius: CGFloat,
    start_angle: CGFloat,
    end_angle: CGFloat,
    clockwise: bool,
) -> (CGPoint, Vec<[CGPoint; 3]>) {
    use std::f32::consts::{FRAC_PI_2, TAU};
    // Going round at most once, and the whole way for 2π or more.
    let d = if clockwise {
        start_angle - end_angle
    } else {
        end_angle - start_angle
    };
    let d = if d >= TAU { TAU } else { d.rem_euclid(TAU) };
    let sweep = if clockwise { -d } else { d };
    let point = |a: CGFloat| CGPoint {
        x: center.x + radius * a.cos(),
        y: center.y + radius * a.sin(),
    };
    let count = (sweep.abs() / FRAC_PI_2).ceil();
    let step = if count > 0.0 { sweep / count } else { 0.0 };
    let k = 4.0 / 3.0 * (step / 4.0).tan() * radius;
    let curves = (0..count as u32)
        .map(|i| {
            let a = start_angle + step * i as f32;
            let b = a + step;
            let (p_a, p_b) = (point(a), point(b));
            [
                CGPoint {
                    x: p_a.x - k * a.sin(),
                    y: p_a.y + k * a.cos(),
                },
                CGPoint {
                    x: p_b.x + k * b.sin(),
                    y: p_b.y - k * b.cos(),
                },
                p_b,
            ]
        })
        .collect();
    (point(start_angle), curves)
}

/// A line from the path's current point to the arc's start (a move in an
/// empty path), then the arc.
#[allow(clippy::too_many_arguments)]
fn CGPathAddArc(
    env: &mut Environment,
    path: CGMutablePathRef,
    m: ConstPtr<CGAffineTransform>,
    x: CGFloat,
    y: CGFloat,
    radius: CGFloat,
    start_angle: CGFloat,
    end_angle: CGFloat,
    clockwise: bool,
) {
    let center = CGPoint { x, y };
    let (start, curves) = arc_curves(center, radius, start_angle, end_angle, clockwise);
    let host_obj = env.objc.borrow::<CGMutablePathHostObject>(path);
    let type_ = if host_obj.path_elements.is_empty() {
        kCGPathElementMoveToPoint
    } else {
        kCGPathElementAddLineToPoint
    };
    let start = transformed(env, m, start);
    add_element(env, path, type_, start);
    for points in curves {
        let points = points.map(|p| transformed(env, m, p)).to_vec();
        env.objc
            .borrow_mut::<CGMutablePathHostObject>(path)
            .path_elements
            .push(CGPathElement {
                points,
                r#type: kCGPathElementAddCurveToPoint,
            });
    }
}

/// The points of a path of moves, lines and curves, for keyframe
/// animations, each with its vertex number: curves are split into lines,
/// whose points come between whole numbers. Panics on other elements,
/// which aren't supported yet.
pub fn path_points(env: &Environment, path: CGMutablePathRef) -> Vec<(CGPoint, f32)> {
    const CURVE_STEPS: u32 = 16;
    let host_obj = env.objc.borrow::<CGMutablePathHostObject>(path);
    let mut points = Vec::new();
    for (i, elem) in host_obj.path_elements.iter().enumerate() {
        match elem.r#type {
            kCGPathElementMoveToPoint | kCGPathElementAddLineToPoint => {
                points.push((elem.points[0], i as f32));
            }
            kCGPathElementAddCurveToPoint => {
                let Some(&(p0, _)) = points.last() else {
                    continue;
                };
                let [p1, p2, p3] = elem.points[..] else {
                    unreachable!();
                };
                for step in 1..=CURVE_STEPS {
                    let t = step as f32 / CURVE_STEPS as f32;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    let point = CGPoint {
                        x: a * p0.x + b * p1.x + c * p2.x + d * p3.x,
                        y: a * p0.y + b * p1.y + c * p2.y + d * p3.y,
                    };
                    points.push((point, i as f32 - 1.0 + t));
                }
            }
            other => panic!("Path element type {other} in a keyframe path"),
        }
    }
    points
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CGPathCreateMutable()),
    export_c_func!(CGPathRetain(_)),
    export_c_func!(CGPathRelease(_)),
    export_c_func!(CGPathMoveToPoint(_, _, _, _)),
    export_c_func!(CGPathAddLineToPoint(_, _, _, _)),
    export_c_func!(CGPathAddLines(_, _, _, _)),
    export_c_func!(CGPathAddArc(_, _, _, _, _, _, _, _)),
];
