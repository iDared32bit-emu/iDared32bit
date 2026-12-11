/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIGestureRecognizer` (iPhone OS 3.2) and its pinch, rotation, pan and
//! tap subclasses.
//!
//! Touches reach a view's recognizers (and its superviews') before the view
//! itself, through [deliver], called by `ui_touch`.

use super::ui_touch::{touch_delayed, touch_recognizers, touch_view_cancelled, UITouchPhase};
use super::ui_touch::{UITouchPhaseBegan, UITouchPhaseEnded};
use crate::frameworks::core_graphics::{CGFloat, CGPoint};
use crate::frameworks::foundation::{NSInteger, NSTimeInterval, NSUInteger};
use crate::objc::{
    id, msg, msg_class, msg_send, nil, objc_classes, release, retain, ClassExports, HostObject,
    NSZonePtr, SEL,
};
use crate::Environment;

pub type UIGestureRecognizerState = NSInteger;
pub const UIGestureRecognizerStatePossible: UIGestureRecognizerState = 0;
pub const UIGestureRecognizerStateBegan: UIGestureRecognizerState = 1;
pub const UIGestureRecognizerStateChanged: UIGestureRecognizerState = 2;
pub const UIGestureRecognizerStateEnded: UIGestureRecognizerState = 3;
pub const UIGestureRecognizerStateCancelled: UIGestureRecognizerState = 4;
pub const UIGestureRecognizerStateFailed: UIGestureRecognizerState = 5;

/// How far the two fingers must move apart or together before a pinch
/// begins, in points.
const PINCH_THRESHOLD: CGFloat = 4.0;
/// How far the two fingers must turn before a rotation begins, in radians.
const ROTATION_THRESHOLD: CGFloat = 0.05;
/// How far fingers must move before a pan begins, or a tap fails, in points.
const MOVE_THRESHOLD: CGFloat = 10.0;
/// The longest wait for the next tap of a multiple tap, in seconds.
const TAP_INTERVAL: NSTimeInterval = 0.35;

struct UIGestureRecognizerHostObject {
    /// Not retained, as on iOS.
    targets: Vec<(id, SEL)>,
    /// The view it's attached to. Weak.
    view: id,
    state: UIGestureRecognizerState,
    enabled: bool,
    cancels_touches_in_view: bool,
    delays_touches_began: bool,
    delays_touches_ended: bool,
    /// Weak.
    delegate: id,
    /// The touches it's tracking. Retained.
    touches: Vec<id>,
    /// The state changed in a way that sends the actions.
    action_pending: bool,
    // UIPinchGestureRecognizer
    scale: CGFloat,
    velocity: CGFloat,
    /// The distance and scale `scale` is measured from.
    pinch_start: Option<(CGFloat, CGFloat)>,
    pinch_time: NSTimeInterval,
    // UIRotationGestureRecognizer (`velocity` and `pinch_time` too)
    rotation: CGFloat,
    /// The angle between the two fingers last seen, and the rotation the
    /// gesture began from.
    rotation_start: Option<(CGFloat, CGFloat)>,
    // UIPanGestureRecognizer (`pinch_time` too) and UITapGestureRecognizer
    minimum_touches: NSUInteger,
    maximum_touches: NSUInteger,
    /// Where the touches' centroid started, in window space.
    pan_start: Option<CGPoint>,
    /// The centroid and touch count last seen.
    pan_last: (CGPoint, usize),
    pan_velocity: CGPoint,
    taps_required: NSUInteger,
    touches_required: NSUInteger,
    /// Taps so far, and when the last one ended.
    taps: NSUInteger,
    tap_time: NSTimeInterval,
    /// The most touches down at once in this tap.
    tap_touches: usize,
}
impl HostObject for UIGestureRecognizerHostObject {}

fn state(env: &Environment, recognizer: id) -> UIGestureRecognizerState {
    env.objc
        .borrow::<UIGestureRecognizerHostObject>(recognizer)
        .state
}

fn is_active(state: UIGestureRecognizerState) -> bool {
    state == UIGestureRecognizerStateBegan || state == UIGestureRecognizerStateChanged
}

fn is_finished(state: UIGestureRecognizerState) -> bool {
    state >= UIGestureRecognizerStateEnded
}

fn responds(env: &mut Environment, object: id, selector: &str) -> bool {
    if object == nil {
        return false;
    }
    let sel = env
        .objc
        .register_host_selector(selector.to_string(), &mut env.mem);
    msg![env; object respondsToSelector:sel]
}

/// The distance between the first two tracked touches, in window points.
fn pinch_distance(env: &mut Environment, this: id) -> Option<CGFloat> {
    let touches = &env
        .objc
        .borrow::<UIGestureRecognizerHostObject>(this)
        .touches;
    let (&a, &b) = (touches.first()?, touches.get(1)?);
    let a: CGPoint = msg![env; a locationInView:nil];
    let b: CGPoint = msg![env; b locationInView:nil];
    Some((a.x - b.x).hypot(a.y - b.y))
}

/// The angle from the first tracked touch to the second, in window space.
fn rotation_angle(env: &mut Environment, this: id) -> Option<CGFloat> {
    let touches = &env
        .objc
        .borrow::<UIGestureRecognizerHostObject>(this)
        .touches;
    let (&a, &b) = (touches.first()?, touches.get(1)?);
    let a: CGPoint = msg![env; a locationInView:nil];
    let b: CGPoint = msg![env; b locationInView:nil];
    Some((b.y - a.y).atan2(b.x - a.x))
}

/// Ends or fails a two-finger gesture once fewer than two fingers are left,
/// or forgets where it started so it can start again.
fn two_touches_ended(env: &mut Environment, this: id, touches: id) -> bool {
    let ended: NSUInteger = msg![env; touches count];
    let tracked: NSUInteger = msg![env; this numberOfTouches];
    let left = tracked.saturating_sub(ended);
    let state = state(env, this);
    if is_active(state) && left < 2 {
        () = msg![env; this setState:UIGestureRecognizerStateEnded];
    } else if state == UIGestureRecognizerStatePossible && left == 0 {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
    } else if state == UIGestureRecognizerStatePossible && left < 2 {
        return true;
    }
    false
}

fn cancel_or_fail(env: &mut Environment, this: id) {
    let new_state = if is_active(state(env, this)) {
        UIGestureRecognizerStateCancelled
    } else {
        UIGestureRecognizerStateFailed
    };
    () = msg![env; this setState:new_state];
}

/// A point in window space, in `view`'s (the window's if nil).
fn window_to_view(env: &mut Environment, view: id, point: CGPoint) -> CGPoint {
    if view == nil {
        return point;
    }
    msg![env; view convertPoint:point fromView:nil]
}

fn now(env: &mut Environment) -> NSTimeInterval {
    let process_info = msg_class![env; NSProcessInfo processInfo];
    msg![env; process_info systemUptime]
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIGestureRecognizer: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UIGestureRecognizerHostObject {
        targets: Vec::new(),
        view: nil,
        state: UIGestureRecognizerStatePossible,
        enabled: true,
        cancels_touches_in_view: true,
        delays_touches_began: false,
        delays_touches_ended: true,
        delegate: nil,
        touches: Vec::new(),
        action_pending: false,
        scale: 1.0,
        velocity: 0.0,
        pinch_start: None,
        pinch_time: 0.0,
        rotation: 0.0,
        rotation_start: None,
        minimum_touches: 1,
        maximum_touches: NSUInteger::MAX,
        pan_start: None,
        pan_last: (CGPoint { x: 0.0, y: 0.0 }, 0),
        pan_velocity: CGPoint { x: 0.0, y: 0.0 },
        taps_required: 1,
        touches_required: 1,
        taps: 0,
        tap_time: 0.0,
        tap_touches: 0,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithTarget:(id)target action:(SEL)action {
    let this: id = msg![env; this init];
    () = msg![env; this addTarget:target action:action];
    this
}

- (())dealloc {
    let touches = std::mem::take(
        &mut env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).touches,
    );
    for touch in touches {
        release(env, touch);
    }
    env.objc.dealloc_object(this, &mut env.mem)
}

- (())addTarget:(id)target action:(SEL)action {
    if action.is_null() {
        return;
    }
    let targets = &mut env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).targets;
    if !targets.contains(&(target, action)) {
        targets.push((target, action));
    }
}
// A nil target or NULL action matches any.
- (())removeTarget:(id)target action:(SEL)action {
    let targets = &mut env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).targets;
    targets.retain(|&(t, a)| {
        !((target == nil || t == target) && (action.is_null() || a == action))
    });
}

- (id)view {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).view
}
- (())_touchHLE_setView:(id)view {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).view = view;
}

- (UIGestureRecognizerState)state {
    state(env, this)
}
// Subclasses set the state as they recognize their gesture.
- (())setState:(UIGestureRecognizerState)new_state {
    let old_state = state(env, this);
    let mut new_state = new_state;
    if old_state == UIGestureRecognizerStatePossible
        && (new_state == UIGestureRecognizerStateBegan
            || new_state == UIGestureRecognizerStateEnded)
    {
        let delegate = env.objc.borrow::<UIGestureRecognizerHostObject>(this).delegate;
        if responds(env, delegate, "gestureRecognizerShouldBegin:")
            && !msg![env; delegate gestureRecognizerShouldBegin:this]
        {
            new_state = UIGestureRecognizerStateFailed;
        }
    }
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.state = new_state;
    if (UIGestureRecognizerStateBegan..=UIGestureRecognizerStateCancelled)
        .contains(&new_state)
        && !(old_state == UIGestureRecognizerStatePossible
            && new_state == UIGestureRecognizerStateCancelled)
    {
        host.action_pending = true;
    }
}

- (bool)isEnabled {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).enabled
}
// Turning off a recognizer in the middle of its gesture cancels it.
- (())setEnabled:(bool)enabled {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).enabled = enabled;
    if !enabled && is_active(state(env, this)) {
        () = msg![env; this setState:UIGestureRecognizerStateCancelled];
    }
}

- (bool)cancelsTouchesInView {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).cancels_touches_in_view
}
- (())setCancelsTouchesInView:(bool)cancels {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).cancels_touches_in_view = cancels;
}
// Touches always reach the view as they happen.
- (bool)delaysTouchesBegan {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).delays_touches_began
}
- (())setDelaysTouchesBegan:(bool)delays {
    if delays {
        log!("TODO: delaysTouchesBegan is ignored");
    }
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).delays_touches_began = delays;
}
- (bool)delaysTouchesEnded {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).delays_touches_ended
}
- (())setDelaysTouchesEnded:(bool)delays {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).delays_touches_ended = delays;
}

- (id)delegate {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).delegate = delegate;
}

- (())requireGestureRecognizerToFail:(id)other {
    log!("TODO: [{:?} requireGestureRecognizerToFail:{:?}] is ignored", this, other);
}

- (NSUInteger)numberOfTouches {
    let touches = &env.objc.borrow::<UIGestureRecognizerHostObject>(this).touches;
    touches.len().try_into().unwrap()
}
// The centroid of its touches.
- (CGPoint)locationInView:(id)view {
    let touches = env.objc.borrow::<UIGestureRecognizerHostObject>(this).touches.clone();
    if touches.is_empty() {
        return CGPoint { x: 0.0, y: 0.0 };
    }
    let (mut x, mut y) = (0.0, 0.0);
    for &touch in &touches {
        let point: CGPoint = msg![env; touch locationInView:view];
        x += point.x;
        y += point.y;
    }
    let n = touches.len() as CGFloat;
    CGPoint { x: x / n, y: y / n }
}
- (CGPoint)locationOfTouch:(NSUInteger)index inView:(id)view {
    let touches = &env.objc.borrow::<UIGestureRecognizerHostObject>(this).touches;
    // iOS raises an exception for an index out of range.
    let touch = touches[index as usize];
    msg![env; touch locationInView:view]
}

- (())ignoreTouch:(id)touch forEvent:(id)_event {
    let touches = &mut env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).touches;
    if let Some(i) = touches.iter().position(|&t| t == touch) {
        touches.remove(i);
        release(env, touch);
    }
}

// Overridden by subclasses, which call these.
- (())reset {}
- (())touchesBegan:(id)_touches withEvent:(id)_event {}
- (())touchesMoved:(id)_touches withEvent:(id)_event {}
- (())touchesEnded:(id)_touches withEvent:(id)_event {}
- (())touchesCancelled:(id)_touches withEvent:(id)_event {}

@end

@implementation UIPinchGestureRecognizer: UIGestureRecognizer

- (CGFloat)scale {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).scale
}
// Measures from here on, so the gesture continues from the new scale.
- (())setScale:(CGFloat)scale {
    let distance = pinch_distance(env, this);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.scale = scale;
    if host.pinch_start.is_some() {
        host.pinch_start = distance.map(|d| (d, scale));
    }
}
// Scale per second.
- (CGFloat)velocity {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).velocity
}

- (())touchesBegan:(id)_touches withEvent:(id)_event {
    let distance = pinch_distance(env, this);
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    if host.pinch_start.is_none() {
        host.pinch_start = distance.map(|d| (d, host.scale));
        host.pinch_time = time;
    }
}

- (())touchesMoved:(id)_touches withEvent:(id)_event {
    let Some(distance) = pinch_distance(env, this) else {
        return;
    };
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    let Some((start_distance, start_scale)) = host.pinch_start else {
        return;
    };
    let state = host.state;
    if state == UIGestureRecognizerStatePossible
        && (distance - start_distance).abs() < PINCH_THRESHOLD
    {
        return;
    }
    if start_distance <= 0.0 {
        return;
    }
    let scale = start_scale * distance / start_distance;
    let elapsed = time - host.pinch_time;
    if elapsed > 0.0 {
        host.velocity = ((scale - host.scale) as NSTimeInterval / elapsed) as CGFloat;
    }
    host.scale = scale;
    host.pinch_time = time;
    let new_state = match state {
        UIGestureRecognizerStatePossible => UIGestureRecognizerStateBegan,
        s if is_active(s) => UIGestureRecognizerStateChanged,
        _ => return,
    };
    () = msg![env; this setState:new_state];
}

- (())touchesEnded:(id)touches withEvent:(id)_event {
    if two_touches_ended(env, this, touches) {
        env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).pinch_start = None;
    }
}

- (())touchesCancelled:(id)_touches withEvent:(id)_event {
    cancel_or_fail(env, this);
}

- (())reset {
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.scale = 1.0;
    host.velocity = 0.0;
    host.pinch_start = None;
}

@end

@implementation UIRotationGestureRecognizer: UIGestureRecognizer

// In radians, clockwise on screen.
- (CGFloat)rotation {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).rotation
}
// Measures from here on, so the gesture continues from the new rotation.
- (())setRotation:(CGFloat)rotation {
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.rotation = rotation;
    if let Some((angle, _)) = host.rotation_start {
        host.rotation_start = Some((angle, rotation));
    }
}
// Radians per second.
- (CGFloat)velocity {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).velocity
}

- (())touchesBegan:(id)_touches withEvent:(id)_event {
    let angle = rotation_angle(env, this);
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    if host.rotation_start.is_none() {
        host.rotation_start = angle.map(|a| (a, host.rotation));
        host.pinch_time = time;
    }
}

- (())touchesMoved:(id)_touches withEvent:(id)_event {
    let Some(angle) = rotation_angle(env, this) else {
        return;
    };
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    let Some((last_angle, start_rotation)) = host.rotation_start else {
        return;
    };
    // The turn since the last move, the short way round.
    let pi: CGFloat = std::f32::consts::PI;
    let mut turn = angle - last_angle;
    if turn > pi {
        turn -= 2.0 * pi;
    } else if turn < -pi {
        turn += 2.0 * pi;
    }
    let rotation = host.rotation + turn;
    host.rotation_start = Some((angle, start_rotation));
    let state = host.state;
    if state == UIGestureRecognizerStatePossible
        && (rotation - start_rotation).abs() < ROTATION_THRESHOLD
    {
        // Not a rotation yet: keep measuring from where it started.
        host.rotation_start = Some((last_angle, start_rotation));
        return;
    }
    let elapsed = time - host.pinch_time;
    if elapsed > 0.0 {
        host.velocity = ((rotation - host.rotation) as NSTimeInterval / elapsed) as CGFloat;
    }
    host.rotation = rotation;
    host.pinch_time = time;
    let new_state = match state {
        UIGestureRecognizerStatePossible => UIGestureRecognizerStateBegan,
        s if is_active(s) => UIGestureRecognizerStateChanged,
        _ => return,
    };
    () = msg![env; this setState:new_state];
}

- (())touchesEnded:(id)touches withEvent:(id)_event {
    if two_touches_ended(env, this, touches) {
        env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).rotation_start = None;
    }
}

- (())touchesCancelled:(id)_touches withEvent:(id)_event {
    cancel_or_fail(env, this);
}

- (())reset {
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.rotation = 0.0;
    host.velocity = 0.0;
    host.rotation_start = None;
}

@end

@implementation UIPanGestureRecognizer: UIGestureRecognizer

- (NSUInteger)minimumNumberOfTouches {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).minimum_touches
}
- (())setMinimumNumberOfTouches:(NSUInteger)count {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).minimum_touches = count;
}
- (NSUInteger)maximumNumberOfTouches {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).maximum_touches
}
- (())setMaximumNumberOfTouches:(NSUInteger)count {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).maximum_touches = count;
}

- (CGPoint)translationInView:(id)view {
    let host = env.objc.borrow::<UIGestureRecognizerHostObject>(this);
    let (Some(start), (last, _)) = (host.pan_start, host.pan_last) else {
        return CGPoint { x: 0.0, y: 0.0 };
    };
    let start = window_to_view(env, view, start);
    let last = window_to_view(env, view, last);
    CGPoint { x: last.x - start.x, y: last.y - start.y }
}
// Measures from here on, so the gesture continues from the new translation.
- (())setTranslation:(CGPoint)translation inView:(id)view {
    let (last, _) = env.objc.borrow::<UIGestureRecognizerHostObject>(this).pan_last;
    let last_in_view = window_to_view(env, view, last);
    let start = CGPoint {
        x: last_in_view.x - translation.x,
        y: last_in_view.y - translation.y,
    };
    let start = if view == nil {
        start
    } else {
        msg![env; view convertPoint:start toView:nil]
    };
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).pan_start = Some(start);
}
// Points per second.
- (CGPoint)velocityInView:(id)view {
    let host = env.objc.borrow::<UIGestureRecognizerHostObject>(this);
    let ((last, _), velocity) = (host.pan_last, host.pan_velocity);
    let a = window_to_view(env, view, last);
    let b = CGPoint { x: last.x + velocity.x, y: last.y + velocity.y };
    let b = window_to_view(env, view, b);
    CGPoint { x: b.x - a.x, y: b.y - a.y }
}

- (())touchesBegan:(id)_touches withEvent:(id)_event {
    let centroid: CGPoint = msg![env; this locationInView:nil];
    let count: NSUInteger = msg![env; this numberOfTouches];
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    if host.state == UIGestureRecognizerStatePossible && count > host.maximum_touches {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
        return;
    }
    if host.pan_start.is_none() {
        host.pan_start = Some(centroid);
        host.pan_last = (centroid, count as usize);
        host.pinch_time = time;
    }
}

- (())touchesMoved:(id)_touches withEvent:(id)_event {
    let centroid: CGPoint = msg![env; this locationInView:nil];
    let count: NSUInteger = msg![env; this numberOfTouches];
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    let Some(mut start) = host.pan_start else {
        return;
    };
    let (last, last_count) = host.pan_last;
    if last_count != count as usize {
        // A finger came or went: the centroid jumps, the translation doesn't.
        start.x += centroid.x - last.x;
        start.y += centroid.y - last.y;
        host.pan_start = Some(start);
        host.pan_last = (centroid, count as usize);
        return;
    }
    let state = host.state;
    let (dx, dy) = (centroid.x - start.x, centroid.y - start.y);
    if state == UIGestureRecognizerStatePossible
        && (dx.hypot(dy) < MOVE_THRESHOLD || count < host.minimum_touches)
    {
        host.pan_last = (centroid, count as usize);
        return;
    }
    let elapsed = time - host.pinch_time;
    if elapsed > 0.0 {
        host.pan_velocity = CGPoint {
            x: ((centroid.x - last.x) as NSTimeInterval / elapsed) as CGFloat,
            y: ((centroid.y - last.y) as NSTimeInterval / elapsed) as CGFloat,
        };
    }
    host.pan_last = (centroid, count as usize);
    host.pinch_time = time;
    let new_state = match state {
        UIGestureRecognizerStatePossible => UIGestureRecognizerStateBegan,
        s if is_active(s) => UIGestureRecognizerStateChanged,
        _ => return,
    };
    () = msg![env; this setState:new_state];
}

- (())touchesEnded:(id)touches withEvent:(id)_event {
    let ended: NSUInteger = msg![env; touches count];
    let tracked: NSUInteger = msg![env; this numberOfTouches];
    let left = tracked.saturating_sub(ended);
    let host = env.objc.borrow::<UIGestureRecognizerHostObject>(this);
    let (state, minimum) = (host.state, host.minimum_touches);
    if is_active(state) && left < minimum.max(1) {
        () = msg![env; this setState:UIGestureRecognizerStateEnded];
    } else if state == UIGestureRecognizerStatePossible && left == 0 {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
    }
}

- (())touchesCancelled:(id)_touches withEvent:(id)_event {
    cancel_or_fail(env, this);
}

- (())reset {
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.pan_start = None;
    host.pan_velocity = CGPoint { x: 0.0, y: 0.0 };
}

@end

@implementation UITapGestureRecognizer: UIGestureRecognizer

- (NSUInteger)numberOfTapsRequired {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).taps_required
}
- (())setNumberOfTapsRequired:(NSUInteger)count {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).taps_required = count;
}
- (NSUInteger)numberOfTouchesRequired {
    env.objc.borrow::<UIGestureRecognizerHostObject>(this).touches_required
}
- (())setNumberOfTouchesRequired:(NSUInteger)count {
    env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this).touches_required = count;
}

- (())touchesBegan:(id)_touches withEvent:(id)_event {
    let centroid: CGPoint = msg![env; this locationInView:nil];
    let count: NSUInteger = msg![env; this numberOfTouches];
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    if host.pan_start.is_none() {
        // The first finger of a tap: too late, or too far from the last
        // tap, for a multiple tap.
        let far = |p: CGPoint| (p.x - centroid.x).hypot(p.y - centroid.y) > MOVE_THRESHOLD * 4.0;
        if host.taps > 0 && (time - host.tap_time > TAP_INTERVAL || far(host.pan_last.0)) {
            host.taps = 0;
        }
        host.pan_start = Some(centroid);
        host.tap_touches = 0;
    }
    host.tap_touches = host.tap_touches.max(count as usize);
    if host.tap_touches > host.touches_required as usize {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
    }
}

- (())touchesMoved:(id)_touches withEvent:(id)_event {
    let centroid: CGPoint = msg![env; this locationInView:nil];
    let host = env.objc.borrow::<UIGestureRecognizerHostObject>(this);
    let Some(start) = host.pan_start else {
        return;
    };
    if (centroid.x - start.x).hypot(centroid.y - start.y) > MOVE_THRESHOLD {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
    }
}

- (())touchesEnded:(id)touches withEvent:(id)_event {
    let ended: NSUInteger = msg![env; touches count];
    let tracked: NSUInteger = msg![env; this numberOfTouches];
    if tracked > ended || state(env, this) != UIGestureRecognizerStatePossible {
        return;
    }
    // The last finger of a tap.
    let centroid: CGPoint = msg![env; this locationInView:nil];
    let time = now(env);
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.pan_start = None;
    if host.tap_touches != host.touches_required as usize {
        () = msg![env; this setState:UIGestureRecognizerStateFailed];
        return;
    }
    host.taps += 1;
    host.tap_time = time;
    host.pan_last = (centroid, 0);
    if host.taps >= host.taps_required {
        () = msg![env; this setState:UIGestureRecognizerStateEnded];
    }
}

- (())touchesCancelled:(id)_touches withEvent:(id)_event {
    () = msg![env; this setState:UIGestureRecognizerStateFailed];
}

- (())reset {
    let host = env.objc.borrow_mut::<UIGestureRecognizerHostObject>(this);
    host.pan_start = None;
    host.taps = 0;
}

@end

};

/// The enabled recognizers of `view` and its superviews, nearest first.
pub fn recognizers_for_view(env: &mut Environment, view: id) -> Vec<id> {
    let mut recognizers = Vec::new();
    let mut current = view;
    while current != nil {
        for recognizer in super::ui_view::gesture_recognizers(env, current) {
            if env
                .objc
                .borrow::<UIGestureRecognizerHostObject>(recognizer)
                .enabled
            {
                recognizers.push(recognizer);
            }
        }
        current = msg![env; current superview];
    }
    recognizers
}

/// Starts tracking a new touch: a recognizer takes it unless it has finished
/// its gesture or its delegate says no.
pub fn begin_tracking(env: &mut Environment, recognizer: id, touch: id) -> bool {
    if is_finished(state(env, recognizer)) {
        return false;
    }
    let delegate = env
        .objc
        .borrow::<UIGestureRecognizerHostObject>(recognizer)
        .delegate;
    if responds(env, delegate, "gestureRecognizer:shouldReceiveTouch:")
        && !msg![env; delegate gestureRecognizer:recognizer shouldReceiveTouch:touch]
    {
        return false;
    }
    retain(env, touch);
    env.objc
        .borrow_mut::<UIGestureRecognizerHostObject>(recognizer)
        .touches
        .push(touch);
    true
}

/// Sends one event's touches (all in one phase), grouped by view, to the
/// recognizers tracking them, handles what they recognized, then sends to each
/// view those touches no recognizer has cancelled for it.
pub fn deliver(env: &mut Environment, phase: UITouchPhase, by_view: &[(id, id)], event: id) {
    let mut touch_list: Vec<id> = Vec::new();
    for &(_, touches) in by_view {
        let all: id = msg![env; touches allObjects];
        let count: NSUInteger = msg![env; all count];
        touch_list.extend((0..count).map(|i| -> id { msg![env; all objectAtIndex:i] }));
    }
    for &touch in &touch_list {
        super::ui_touch::write_ivars(env, touch);
    }

    // The recognizers, each with its share of the touches.
    let mut recognizers: Vec<(id, id)> = Vec::new();
    for &touch in &touch_list {
        for recognizer in touch_recognizers(env, touch) {
            let tracked = env
                .objc
                .borrow::<UIGestureRecognizerHostObject>(recognizer)
                .touches
                .contains(&touch);
            if !tracked {
                continue;
            }
            let set = match recognizers.iter().find(|&&(r, _)| r == recognizer) {
                Some(&(_, set)) => set,
                None => {
                    let set: id = msg_class![env; NSMutableSet set];
                    recognizers.push((recognizer, set));
                    set
                }
            };
            () = msg![env; set addObject:touch];
        }
    }

    let selector = match phase {
        UITouchPhaseBegan => "touchesBegan:withEvent:",
        UITouchPhaseEnded => "touchesEnded:withEvent:",
        _ => "touchesMoved:withEvent:",
    };
    let sel = env
        .objc
        .register_host_selector(selector.to_string(), &mut env.mem);
    for &(recognizer, set) in &recognizers {
        () = msg_send(env, (recognizer, sel, set, event));
    }
    for &(recognizer, _) in &recognizers {
        send_actions(env, recognizer, event);
        if phase == UITouchPhaseEnded {
            for &touch in &touch_list {
                () = msg![env; recognizer ignoreTouch:touch forEvent:event];
            }
        }
        reset_if_done(env, recognizer);
    }

    // What the views still get.
    for &(view, touches) in by_view {
        let view_touches: id = msg_class![env; NSMutableSet set];
        let all: id = msg![env; touches allObjects];
        let count: NSUInteger = msg![env; all count];
        for i in 0..count {
            let touch: id = msg![env; all objectAtIndex:i];
            if !touch_view_cancelled(env, touch) && !touch_delayed(env, touch) {
                () = msg![env; view_touches addObject:touch];
            }
        }
        let left: NSUInteger = msg![env; view_touches count];
        if view == nil || left == 0 {
            continue;
        }
        match phase {
            UITouchPhaseBegan => msg![env; view touchesBegan:view_touches withEvent:event],
            UITouchPhaseEnded => msg![env; view touchesEnded:view_touches withEvent:event],
            _ => msg![env; view touchesMoved:view_touches withEvent:event],
        }
    }
}

/// Sends a recognizer's actions if its state changed, and cancels its touches
/// in their views once it recognizes.
fn send_actions(env: &mut Environment, recognizer: id, event: id) {
    let host = env
        .objc
        .borrow_mut::<UIGestureRecognizerHostObject>(recognizer);
    if !std::mem::take(&mut host.action_pending) {
        return;
    }
    let state = host.state;
    let cancels = host.cancels_touches_in_view;
    let touches = host.touches.clone();
    let targets = host.targets.clone();

    if state == UIGestureRecognizerStateBegan || state == UIGestureRecognizerStateEnded {
        fail_others(env, recognizer, &touches);
    }
    if cancels && state != UIGestureRecognizerStateCancelled {
        cancel_in_view(env, &touches, event);
    }
    retain(env, recognizer);
    for (target, action) in targets {
        () = msg_send(env, (target, action, recognizer));
    }
    release(env, recognizer);
}

/// A recognizer that's done and has no touches left starts over.
fn reset_if_done(env: &mut Environment, recognizer: id) {
    let host = env.objc.borrow::<UIGestureRecognizerHostObject>(recognizer);
    if is_finished(host.state) && host.touches.is_empty() {
        env.objc
            .borrow_mut::<UIGestureRecognizerHostObject>(recognizer)
            .state = UIGestureRecognizerStatePossible;
        () = msg![env; recognizer reset];
    }
}

/// Only one recognizer recognizes a touch, unless delegates allow both.
fn fail_others(env: &mut Environment, recognizer: id, touches: &[id]) {
    for &touch in touches {
        for other in touch_recognizers(env, touch) {
            if other == recognizer || state(env, other) != UIGestureRecognizerStatePossible {
                continue;
            }
            let together = [(recognizer, other), (other, recognizer)]
                .iter()
                .any(|&(a, b)| {
                    let delegate = env.objc.borrow::<UIGestureRecognizerHostObject>(a).delegate;
                    responds(
                        env,
                        delegate,
                        "gestureRecognizer:shouldRecognizeSimultaneouslyWithGestureRecognizer:",
                    ) && msg![env; delegate gestureRecognizer:a
                    shouldRecognizeSimultaneouslyWithGestureRecognizer:b]
                });
            if !together {
                env.objc
                    .borrow_mut::<UIGestureRecognizerHostObject>(other)
                    .state = UIGestureRecognizerStateFailed;
            }
        }
    }
}

/// Sends `touchesCancelled:withEvent:` to the views of touches that haven't
/// been cancelled there yet; they get no more touch messages.
fn cancel_in_view(env: &mut Environment, touches: &[id], event: id) {
    let mut by_view: Vec<(id, id)> = Vec::new();
    for &touch in touches {
        if touch_view_cancelled(env, touch) {
            continue;
        }
        super::ui_touch::set_touch_view_cancelled(env, touch);
        let view: id = msg![env; touch view];
        // A held-back touch never began there.
        if view == nil || touch_delayed(env, touch) {
            continue;
        }
        let set = match by_view.iter().find(|&&(v, _)| v == view) {
            Some(&(_, set)) => set,
            None => {
                let set: id = msg_class![env; NSMutableSet set];
                by_view.push((view, set));
                set
            }
        };
        () = msg![env; set addObject:touch];
    }
    for (view, set) in by_view {
        () = msg![env; view touchesCancelled:set withEvent:event];
    }
}
