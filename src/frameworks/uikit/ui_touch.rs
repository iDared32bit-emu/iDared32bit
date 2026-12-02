/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UITouch`.

use super::{ui_event, ui_gesture_recognizer};
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::{NSInteger, NSTimeInterval, NSUInteger};
use crate::mem::GuestUSize;
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, retain, ClassExports, HostObject,
    NSZonePtr,
};
use crate::window::{Coords, Event, FingerId};
use crate::Environment;
use std::collections::hash_map::{Entry, HashMap};
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub type UITouchPhase = NSInteger;
pub const UITouchPhaseBegan: UITouchPhase = 0;
pub const UITouchPhaseMoved: UITouchPhase = 1;
pub const UITouchPhaseStationary: UITouchPhase = 2;
pub const UITouchPhaseEnded: UITouchPhase = 3;

/// iPhone OS 2's UITouch ivars, which some games copy byte for byte:
/// isa, `_timestamp` (8), `_phase` (16), `_savedPhase`, `_tapCount` (24),
/// `_window` (28), `_view` (32), `_locationInWindow` (36),
/// `_previousLocationInWindow` (44) and `_touchFlags`: 56 bytes.
const GUEST_SIZE: GuestUSize = 56;

/// Copies the touch's state into its guest ivars, for games that copy it.
pub fn write_ivars(env: &mut Environment, touch: id) {
    let &UITouchHostObject {
        view,
        window,
        location,
        previous_location,
        timestamp,
        phase,
        ..
    } = env.objc.borrow(touch);
    let base = touch.cast::<u8>();
    let mem = &mut env.mem;
    mem.write((base + 8).cast(), timestamp);
    mem.write((base + 16).cast(), phase);
    mem.write((base + 24).cast(), 1 as NSUInteger); // tap count
    mem.write((base + 28).cast(), window);
    mem.write((base + 32).cast(), view);
    mem.write((base + 36).cast(), location);
    mem.write((base + 44).cast(), previous_location);
}

/// The touch's view, window, location and previous location (relative to the
/// screen), from its host object, or from the ivars of a game's copy.
fn touch_state(env: &Environment, touch: id) -> (id, id, CGPoint, CGPoint) {
    if env.objc.get_host_object(touch).is_some() {
        let host = env.objc.borrow::<UITouchHostObject>(touch);
        return (
            host.view,
            host.window,
            host.location,
            host.previous_location,
        );
    }
    let base = touch.cast::<u8>().cast_const();
    let mem = &env.mem;
    (
        mem.read((base + 32).cast()),
        mem.read((base + 28).cast()),
        mem.read((base + 36).cast()),
        mem.read((base + 44).cast()),
    )
}

#[derive(Default)]
pub struct State {
    current_touches: HashMap<FingerId, id>,
}

pub(super) struct UITouchHostObject {
    /// Strong reference to the `UIView`
    pub(super) view: id,
    /// Strong reference to the `UIWindow`, used as a reference for co-ordinate
    /// space conversion
    pub(super) window: id,
    /// Relative to the screen
    location: CGPoint,
    /// Relative to the screen
    previous_location: CGPoint,
    timestamp: NSTimeInterval,
    /// Where and when it began, relative to the screen.
    began: (CGPoint, NSTimeInterval),
    phase: UITouchPhase,
    /// The gesture recognizers tracking it. Retained.
    recognizers: Vec<id>,
    /// A recognizer cancelled it in its view, which gets no more of it.
    view_cancelled: bool,
    /// Held back from its view, a scroll view's content, for now.
    delayed: bool,
}
impl HostObject for UITouchHostObject {}

pub fn touch_recognizers(env: &Environment, touch: id) -> Vec<id> {
    env.objc
        .borrow::<UITouchHostObject>(touch)
        .recognizers
        .clone()
}
pub fn touch_view_cancelled(env: &Environment, touch: id) -> bool {
    env.objc.borrow::<UITouchHostObject>(touch).view_cancelled
}
pub fn touch_delayed(env: &Environment, touch: id) -> bool {
    env.objc.borrow::<UITouchHostObject>(touch).delayed
}
pub fn set_touch_view_cancelled(env: &mut Environment, touch: id) {
    env.objc
        .borrow_mut::<UITouchHostObject>(touch)
        .view_cancelled = true;
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UITouch: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(UITouchHostObject {
        view: nil,
        window: nil,
        location: CGPoint { x: 0.0, y: 0.0 },
        previous_location: CGPoint { x: 0.0, y: 0.0 },
        timestamp: 0.0,
        began: (CGPoint { x: 0.0, y: 0.0 }, 0.0),
        phase: UITouchPhaseBegan,
        recognizers: Vec::new(),
        view_cancelled: false,
        delayed: false,
    });
    env.objc.alloc_object_with_size(this, GUEST_SIZE, host_object, &mut env.mem)
}

- (())dealloc {
    let host = env.objc.borrow_mut::<UITouchHostObject>(this);
    let (view, window) = (host.view, host.window);
    let recognizers = std::mem::take(&mut host.recognizers);
    release(env, view);
    release(env, window);
    for recognizer in recognizers {
        release(env, recognizer);
    }
    env.objc.dealloc_object(this, &mut env.mem)
}

- (CGPoint)locationInView:(id)that_view { // UIView*
    let (_, window, location, _) = touch_state(env, this);
    let location_in_window: CGPoint = msg![env; window convertPoint:location fromWindow:nil];
    if that_view == nil {
        location_in_window
    } else {
        msg![env; that_view convertPoint:location_in_window fromView:window]
    }
}
- (CGPoint)previousLocationInView:(id)that_view { // UIView*
    let (_, window, _, previous_location) = touch_state(env, this);
    let location_in_window: CGPoint = msg![env; window convertPoint:previous_location fromWindow:nil];
    if that_view == nil {
        location_in_window
    } else {
        msg![env; that_view convertPoint:location_in_window fromView:window]
    }
}

- (id)view {
    touch_state(env, this).0
}

- (NSTimeInterval)timestamp {
    env.objc.borrow::<UITouchHostObject>(this).timestamp
}

- (NSUInteger)tapCount {
    1 // TODO: support double-taps etc
}

- (UITouchPhase)phase {
    env.objc.borrow::<UITouchHostObject>(this).phase
}

@end

};

/// [super::handle_events] will forward touch events to this function.
pub fn handle_event(env: &mut Environment, event: Event) {
    // before processing anything, we mark all current touches as stationary
    let current_touches = &env.framework_state.uikit.ui_touch.current_touches;
    for &touch in (*current_touches).values() {
        env.objc.borrow_mut::<UITouchHostObject>(touch).phase = UITouchPhaseStationary;
    }
    match event {
        Event::TouchesDown(map) => handle_touches_down(env, map),
        Event::TouchesMove(map) => handle_touches_move(env, map),
        Event::TouchesUp(map) => handle_touches_up(env, map),
        _ => unreachable!(),
    }
}

fn handle_touches_down(env: &mut Environment, map: HashMap<FingerId, Coords>) {
    // UIKit creates and drains autorelease pools when handling events.
    let pool: id = msg_class![env; NSAutoreleasePool new];

    // Note: if the emulator is heavily lagging, this timestamp is going
    // to be far off from the truth, since it should represent the
    // time when the event actually happened, not the time when the
    // event was dispatched. Maybe we'll need to fix this eventually.
    let timestamp: NSTimeInterval = {
        let process_info = msg_class![env; NSProcessInfo processInfo];
        msg![env; process_info systemUptime]
    };

    let touches: id = msg_class![env; NSMutableSet set];

    for (finger_id, coords) in map {
        let current_touches = &mut env.framework_state.uikit.ui_touch.current_touches;

        if current_touches.contains_key(&finger_id) {
            // this seems to happen only on the desktop with a single touch
            assert_eq!(current_touches.len(), 1);
            log!(
                "Warning: New touch {:?} initiated but current touch did not end yet, treating as movement.",
                finger_id
            );
            return handle_touches_move(env, HashMap::from([(finger_id, coords)]));
        }

        log_dbg!("Finger {:?} touch down: {:?}", finger_id, coords);

        let location = CGPoint {
            x: coords.0,
            y: coords.1,
        };

        // TODO: is this the correct state of the UITouch and UIEvent during
        //       hit testing?

        let new_touch: id = msg_class![env; UITouch alloc];
        *env.objc.borrow_mut(new_touch) = UITouchHostObject {
            view: nil,
            window: nil,
            location,
            previous_location: location,
            timestamp,
            began: (location, timestamp),
            phase: UITouchPhaseBegan,
            recognizers: Vec::new(),
            view_cancelled: false,
            delayed: false,
        };
        autorelease(env, new_touch);

        let _: () = msg![env; touches addObject:new_touch];

        let _ = &env
            .framework_state
            .uikit
            .ui_touch
            .current_touches
            .insert(finger_id, new_touch);
        retain(env, new_touch);
    }

    let all_touches: id = msg_class![env; NSMutableSet set];
    for &touch in env
        .framework_state
        .uikit
        .ui_touch
        .current_touches
        .clone()
        .values()
    {
        let _: () = msg![env; all_touches addObject:touch];
    }

    let event = ui_event::new_event(env, all_touches);
    autorelease(env, event);

    // views with existing touches (see isMultipleTouchEnabled check below)
    let views_with_existing_touches: HashSet<id> = env
        .framework_state
        .uikit
        .ui_touch
        .current_touches
        .values()
        .map(|&touch| env.objc.borrow::<UITouchHostObject>(touch).view)
        .collect();

    // view to set of touches for this view
    let mut view_touches: HashMap<id, id> = HashMap::new();

    let touches_arr: id = msg![env; touches allObjects];
    let touches_count: NSUInteger = msg![env; touches_arr count];
    for i in 0..touches_count {
        let touch: id = msg![env; touches_arr objectAtIndex:i];
        let &UITouchHostObject { location, .. } = env.objc.borrow(touch);

        // Assumes the windows in the list are ordered back-to-front.
        // TODO: this may not be correct once we support windowLevel.
        let windows = env.framework_state.uikit.ui_view.ui_window.windows.clone();
        let Some((window, location_in_window)) = windows.into_iter().rev().find_map(|window| {
            // Hidden windows don't get touches.
            if msg![env; window isHidden] {
                return None;
            }
            let location_in_window: CGPoint =
                msg![env; window convertPoint:location fromWindow:nil];
            if msg![env; window pointInside:location_in_window withEvent:event] {
                Some((window, location_in_window))
            } else {
                None
            }
        }) else {
            log!(
                "Couldn't find a window for touch at {:?}, discarding",
                location,
            );
            continue;
        };

        let view: id = msg![env; window hitTest:location_in_window withEvent:event];
        if view == nil {
            log!(
                "Couldn't find a view for touch at {:?} in window {:?}, discarding",
                location_in_window,
                window,
            );
            continue;
        } else {
            log_dbg!(
                "Found view {:?} ({}) with frame {:?} for touch at {:?} in window {:?}",
                view,
                {
                    let class: crate::objc::Class = msg![env; view class];
                    env.objc.get_class_name(class).to_owned()
                },
                {
                    let f: CGRect = msg![env; view frame];
                    f
                },
                location_in_window,
                window,
            );
        }

        // Gesture recognizers get every touch, whatever the view takes.
        let mut recognizers = Vec::new();
        for recognizer in ui_gesture_recognizer::recognizers_for_view(env, view) {
            if ui_gesture_recognizer::begin_tracking(env, recognizer, touch) {
                retain(env, recognizer);
                recognizers.push(recognizer);
            }
        }
        env.objc.borrow_mut::<UITouchHostObject>(touch).recognizers = recognizers;

        let is_multi_touch_enabled: bool = msg![env; view isMultipleTouchEnabled];
        if !is_multi_touch_enabled {
            // When a view has multi-touch disabled, it can only have one active
            // touch at once. So, we can only report a new touch to the view if
            // there are no other touches currently associated with it, and if
            // there are multiple new touches for this view, we can only report
            // one of them.
            let view_has_other_new_touches = view_touches.contains_key(&view);
            let view_has_existing_touches = views_with_existing_touches.contains(&view);
            if view_has_other_new_touches || view_has_existing_touches {
                log!(
                    "Ignoring new touch {:?} for view {:?}, !isMultipleTouchEnabled",
                    touch,
                    view
                );
                // The touch will continue to be tracked until it ends, but the
                // view will be nil, so messages sent to it will be ignored.
                // TODO: Figure out if/how these should be delivered elsewhere
                //       in the responder chain.
                // FIXME: The fact the view is nil might be observed via
                //        touchesForView:nil or allTouches on UIEvent.
                //        This might cause problems. What does the real OS do?
                //        Does this need to be prevented?
                // Its recognizers still get it, as nil's touches, and need
                // its window for its location.
                retain(env, window);
                env.objc.borrow_mut::<UITouchHostObject>(touch).window = window;
                if let Entry::Vacant(e) = view_touches.entry(nil) {
                    let touches: id = msg_class![env; NSMutableSet set];
                    e.insert(touches);
                }
                let touches: id = view_touches[&nil];
                let _: () = msg![env; touches addObject:touch];
                continue;
            }
        }

        // Only create the set after the isMultipleTouchEnabled checks so we
        // won't end up with an empty set.
        if let Entry::Vacant(e) = view_touches.entry(view) {
            let touches: id = msg_class![env; NSMutableSet set];
            e.insert(touches);
        }
        let touches: id = *view_touches.get(&view).unwrap();
        let _: () = msg![env; touches addObject:touch];

        retain(env, view);
        retain(env, window);
        let delayed = {
            let scroll_view = enclosing_scroll_view(env, view);
            scroll_view != nil && msg![env; scroll_view delaysContentTouches]
        };
        {
            let new_touch = env.objc.borrow_mut::<UITouchHostObject>(touch);
            new_touch.view = view;
            new_touch.window = window;
            new_touch.delayed = delayed;
        }
    }

    let view_touches: Vec<(id, id)> = view_touches.into_iter().collect();
    for &(view, touches) in &view_touches {
        log_dbg!(
            "Sending [{:?} touchesBegan:{:?} withEvent:{:?}]",
            view,
            touches,
            event
        );
    }
    ui_gesture_recognizer::deliver(env, UITouchPhaseBegan, &view_touches, event);

    release(env, pool);
}

fn handle_touches_move(env: &mut Environment, map: HashMap<FingerId, Coords>) {
    let pool: id = msg_class![env; NSAutoreleasePool new];

    let timestamp: NSTimeInterval = {
        let process_info = msg_class![env; NSProcessInfo processInfo];
        msg![env; process_info systemUptime]
    };

    let touches: id = msg_class![env; NSMutableSet set];

    // view to set of touches for this view
    let mut view_touches: HashMap<id, id> = HashMap::new();
    // Touches a scroll view took from its content: (touch, from, to).
    let mut taken = Vec::new();
    let mut released = Vec::new();

    for (finger_id, coords) in map {
        let Some(&touch) = env
            .framework_state
            .uikit
            .ui_touch
            .current_touches
            .get(&finger_id)
        else {
            log!(
                "Warning: Finger {:?} touch move event received but no current touch, ignoring.",
                finger_id
            );
            continue;
        };

        let location = CGPoint {
            x: coords.0,
            y: coords.1,
        };

        let view = env.objc.borrow::<UITouchHostObject>(touch).view;
        let host_object = env.objc.borrow_mut::<UITouchHostObject>(touch);

        if host_object.location == location {
            continue;
        }

        log_dbg!("Finger {:?} touch move: {:?}", finger_id, coords);

        host_object.previous_location = host_object.location;
        host_object.location = location;
        host_object.timestamp = timestamp;
        assert_eq!(host_object.phase, UITouchPhaseStationary);
        host_object.phase = UITouchPhaseMoved;

        let _: () = msg![env; touches addObject:touch];

        let view = match scroll_view_taking(env, touch, view) {
            Some(scroll_view) => {
                taken.push((touch, view, scroll_view));
                scroll_view
            }
            None => {
                // The scroll view won't drag: the content gets it now.
                if touch_delayed(env, touch) && moved_far(env, touch) {
                    released.push(touch);
                }
                view
            }
        };
        if let Entry::Vacant(e) = view_touches.entry(view) {
            let touches: id = msg_class![env; NSMutableSet set];
            e.insert(touches);
        }
        let touches: id = *view_touches.get(&view).unwrap();
        let _: () = msg![env; touches addObject:touch];
    }

    let all_touches: id = msg_class![env; NSMutableSet set];
    for &touch in env
        .framework_state
        .uikit
        .ui_touch
        .current_touches
        .clone()
        .values()
    {
        let _: () = msg![env; all_touches addObject:touch];
    }

    let event = ui_event::new_event(env, all_touches);
    autorelease(env, event);

    for touch in released {
        begin_delayed(env, touch, event);
    }
    for (touch, from, to) in taken {
        let set: id = msg_class![env; NSSet setWithObject:touch];
        if !touch_delayed(env, touch) {
            () = msg![env; from touchesCancelled:set withEvent:event];
        }
        retain(env, to);
        let host = env.objc.borrow_mut::<UITouchHostObject>(touch);
        host.view = to;
        host.delayed = false;
        release(env, from);
        write_ivars(env, touch);
        () = msg![env; to touchesBegan:set withEvent:event];
    }

    let view_touches: Vec<(id, id)> = view_touches.into_iter().collect();
    for &(view, touches) in &view_touches {
        log_dbg!(
            "Sending [{:?} touchesMoved:{:?} withEvent:{:?}]",
            view,
            touches,
            event
        );
    }
    ui_gesture_recognizer::deliver(env, UITouchPhaseMoved, &view_touches, event);

    release(env, pool);
}

fn handle_touches_up(env: &mut Environment, map: HashMap<FingerId, Coords>) {
    let pool: id = msg_class![env; NSAutoreleasePool new];

    let timestamp: NSTimeInterval = {
        let process_info = msg_class![env; NSProcessInfo processInfo];
        msg![env; process_info systemUptime]
    };

    let touches: id = msg_class![env; NSMutableSet set];

    // We need to construct all touches set _BEFORE_ removing touches!
    // (as removed one are reported as the part of the event)
    let all_touches: id = msg_class![env; NSMutableSet set];
    for &touch in env
        .framework_state
        .uikit
        .ui_touch
        .current_touches
        .clone()
        .values()
    {
        let _: () = msg![env; all_touches addObject:touch];
    }

    // view to set of touches for this view
    let mut view_touches: HashMap<id, id> = HashMap::new();

    for (finger_id, coords) in map {
        let Some(&touch) = env
            .framework_state
            .uikit
            .ui_touch
            .current_touches
            .get(&finger_id)
        else {
            log!(
                "Warning: Finger {:?} touch up event received but no current touch, ignoring.",
                finger_id
            );
            continue;
        };

        log_dbg!("Finger {:?} touch up: {:?}", finger_id, coords);

        let location = CGPoint {
            x: coords.0,
            y: coords.1,
        };

        let view = env.objc.borrow::<UITouchHostObject>(touch).view;
        let host_object = env.objc.borrow_mut::<UITouchHostObject>(touch);
        host_object.previous_location = host_object.location;
        host_object.location = location;
        host_object.timestamp = timestamp;
        assert_eq!(host_object.phase, UITouchPhaseStationary);
        host_object.phase = UITouchPhaseEnded;

        let _: () = msg![env; touches addObject:touch];

        if let Entry::Vacant(e) = view_touches.entry(view) {
            let touches: id = msg_class![env; NSMutableSet set];
            e.insert(touches);
        }
        let touches: id = *view_touches.get(&view).unwrap();
        let _: () = msg![env; touches addObject:touch];

        let _ = &env
            .framework_state
            .uikit
            .ui_touch
            .current_touches
            .remove(&finger_id);
        release(env, touch); // only owner now should be the NSSet
    }

    let event = ui_event::new_event(env, all_touches);
    autorelease(env, event);

    // A tap ends before its delay does: its view gets all of it now.
    for &touches in view_touches.values() {
        let all: id = msg![env; touches allObjects];
        let count: NSUInteger = msg![env; all count];
        for i in 0..count {
            let touch: id = msg![env; all objectAtIndex:i];
            begin_delayed(env, touch, event);
        }
    }

    let view_touches: Vec<(id, id)> = view_touches.into_iter().collect();
    for &(view, touches) in &view_touches {
        log_dbg!(
            "Sending [{:?} touchesEnded:{:?} withEvent:{:?}]",
            view,
            touches,
            event
        );
    }
    ui_gesture_recognizer::deliver(env, UITouchPhaseEnded, &view_touches, event);

    release(env, pool);
}

/// How far (in points) a touch moves before a scroll view drags.
const SCROLL_HYSTERESIS: CGFloat = 10.0;
/// How long a scroll view holds back touches on its content.
const CONTENT_TOUCH_DELAY: NSTimeInterval = 0.15;

/// The nearest scroll view `view` is inside, if it can scroll now.
fn enclosing_scroll_view(env: &mut Environment, view: id) -> id {
    let scroll_view_class = env.objc.get_known_class("UIScrollView", &mut env.mem);
    let mut scroll_view: id = if view == nil {
        nil
    } else {
        msg![env; view superview]
    };
    while scroll_view != nil {
        let class = msg![env; scroll_view class];
        if env.objc.class_is_subclass_of(class, scroll_view_class) {
            break;
        }
        scroll_view = msg![env; scroll_view superview];
    }
    if scroll_view != nil && msg![env; scroll_view scrollEnabled] {
        scroll_view
    } else {
        nil
    }
}

/// Gives a held-back touch to its view.
fn begin_delayed(env: &mut Environment, touch: id, event: id) {
    let host = env.objc.borrow_mut::<UITouchHostObject>(touch);
    if !std::mem::take(&mut host.delayed) || host.view_cancelled {
        return;
    }
    let view = host.view;
    let set: id = msg_class![env; NSSet setWithObject:touch];
    write_ivars(env, touch);
    () = msg![env; view touchesBegan:set withEvent:event];
}

/// For use by [super::handle_events]: gives held-back touches to their
/// views once the delay has passed. Returns when the next one is due.
pub fn handle_delayed_touches(env: &mut Environment) -> Option<Instant> {
    let touches: Vec<id> = env
        .framework_state
        .uikit
        .ui_touch
        .current_touches
        .values()
        .copied()
        .filter(|&touch| touch_delayed(env, touch))
        .collect();
    if touches.is_empty() {
        return None;
    }
    let pool: id = msg_class![env; NSAutoreleasePool new];
    let now: NSTimeInterval = {
        let process_info = msg_class![env; NSProcessInfo processInfo];
        msg![env; process_info systemUptime]
    };
    let mut next_due: Option<NSTimeInterval> = None;
    for touch in touches {
        let due = env.objc.borrow::<UITouchHostObject>(touch).began.1 + CONTENT_TOUCH_DELAY;
        if due > now {
            next_due = Some(next_due.map_or(due, |next: f64| next.min(due)));
            continue;
        }
        let all_touches: id = msg_class![env; NSMutableSet set];
        for &touch in env
            .framework_state
            .uikit
            .ui_touch
            .current_touches
            .clone()
            .values()
        {
            let _: () = msg![env; all_touches addObject:touch];
        }
        let event = ui_event::new_event(env, all_touches);
        autorelease(env, event);
        begin_delayed(env, touch, event);
    }
    release(env, pool);
    next_due.map(|due| Instant::now() + Duration::from_secs_f64(due - now))
}

/// The touch has moved far enough for a scroll view to decide on it.
fn moved_far(env: &Environment, touch: id) -> bool {
    let host = env.objc.borrow::<UITouchHostObject>(touch);
    let (location, began_location) = (host.location, host.began.0);
    (location.x - began_location.x).abs() >= SCROLL_HYSTERESIS
        || (location.y - began_location.y).abs() >= SCROLL_HYSTERESIS
}

/// The scroll view that takes a moving touch from `view`, its content, as
/// on iOS: once it moves far enough along a direction the scroll view can
/// scroll, while the touch is held back from the content, or else if the
/// scroll view may cancel the content's touches.
fn scroll_view_taking(env: &mut Environment, touch: id, view: id) -> Option<id> {
    if !moved_far(env, touch) {
        return None;
    }
    let scroll_view = enclosing_scroll_view(env, view);
    if scroll_view == nil {
        return None;
    }
    // In the scroll view's own space, as the window may be rotated.
    let &UITouchHostObject {
        location,
        began: (began_location, _),
        delayed,
        window,
        ..
    } = env.objc.borrow(touch);
    let [location, began_location] = [location, began_location].map(|point| {
        let point: CGPoint = msg![env; window convertPoint:point fromWindow:nil];
        let point: CGPoint = msg![env; scroll_view convertPoint:point fromView:window];
        point
    });
    let (dx, dy) = (
        (location.x - began_location.x).abs(),
        (location.y - began_location.y).abs(),
    );
    let bounds: CGRect = msg![env; scroll_view bounds];
    let content_size: CGSize = msg![env; scroll_view contentSize];
    let scrolls = (dy >= SCROLL_HYSTERESIS && content_size.height > bounds.size.height)
        || (dx >= SCROLL_HYSTERESIS && content_size.width > bounds.size.width);
    if !scrolls {
        return None;
    }
    let takes = delayed || {
        msg![env; scroll_view canCancelContentTouches]
            && msg![env; scroll_view touchesShouldCancelInContentView:view]
    };
    takes.then_some(scroll_view)
}
