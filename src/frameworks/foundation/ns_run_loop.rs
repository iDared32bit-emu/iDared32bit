/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSRunLoop`.
//!
//! Resources:
//! - Apple's [Threading Programming Guide](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/Multithreading/Introduction/Introduction.html)

use super::{ns_string, ns_timer, NSTimeInterval, NSUInteger};
use crate::dyld::{ConstantExports, HostConstant};
use crate::environment::ThreadId;
use crate::frameworks::audio_toolbox::audio_queue::{handle_audio_queue, AudioQueueRef};
use crate::frameworks::audio_toolbox::audio_services;
use crate::frameworks::audio_toolbox::audio_unit::{render_audio_unit, AudioUnit};
use crate::frameworks::core_animation::ca_transaction;
use crate::frameworks::core_foundation::cf_run_loop::{
    kCFRunLoopCommonModes, kCFRunLoopDefaultMode, CFRunLoopRef,
};
use crate::frameworks::{core_animation, media_player, uikit};
use crate::libc::semaphore::{host_create_semaphore, sem_post, sem_t};
use crate::mem::MutPtr;
use crate::objc::{
    autorelease, id, msg, msg_class, msg_send, msg_send_no_type_checking, nil, objc_classes,
    release, retain, Class, ClassExports, HostObject, SEL,
};
use crate::Environment;
use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// `NSString*`
pub type NSRunLoopMode = id;
// FIXME: Maybe this shouldn't be the same value? See: https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/Multithreading/RunLoopManagement/RunLoopManagement.html
pub const NSRunLoopCommonModes: &str = kCFRunLoopCommonModes;
pub const NSDefaultRunLoopMode: &str = kCFRunLoopDefaultMode;

pub const CONSTANTS: ConstantExports = &[
    (
        "_NSRunLoopCommonModes",
        HostConstant::NSString(NSRunLoopCommonModes),
    ),
    (
        "_NSDefaultRunLoopMode",
        HostConstant::NSString(NSDefaultRunLoopMode),
    ),
];

#[derive(Default)]
pub struct ThreadLocalState {
    run_loop: id,
}

struct NSRunLoopHostObject {
    audio_units: Vec<AudioUnit>,
    /// Weak reference. Audio queue must remove itself when destroyed (TODO).
    /// They are in no particular order.
    audio_queues: Vec<AudioQueueRef>,
    /// Objects to run for performSelector:onThread:(afterDelay:/waitUntilDone:)
    selector_objects: VecDeque<ObjectSelectorSource>,
    /// Strong references to `NSTimer*` in no particular order. Timers are owned
    /// by the run loop. The timer must remove itself when invalidated.
    timers: Vec<id>,
    /// Strong references to `NSPort*`, in the order they were added.
    ports: Vec<id>,
    /// Strong references to `CFRunLoopSourceRef`s. Nothing can signal them
    /// (no `CFRunLoopSourceSignal`), so like ports they only keep it running.
    sources: Vec<id>,
    /// Set by `CFRunLoopStop`, cleared when the run loop stops.
    stopped: bool,
}
impl HostObject for NSRunLoopHostObject {}

#[derive(Clone, Debug)]
struct ObjectSelectorSource {
    target: id,
    selector: SEL,
    argument: id,
    due_by: Option<Instant>,
    // Used for waitUntilDone:, (uses NULL if not waiting)
    semaphore: MutPtr<sem_t>,
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSRunLoop: NSObject

+ (id)mainRunLoop {
    run_loop_for_thread(env, this, 0)
}

+ (id)currentRunLoop {
    run_loop_for_thread(env, this, env.current_thread)
}

// TODO: more accessors

- (id) retain { this }
- (()) release {}
- (id) autorelease { this }

- (CFRunLoopRef)getCFRunLoop {
    // In our implementation these are the same type (they aren't in Apple's).
    this
}

- (())addTimer:(id)timer // NSTimer*
       forMode:(NSRunLoopMode)mode {
    let default_mode = ns_string::get_static_str(env, NSDefaultRunLoopMode);
    let common_modes = ns_string::get_static_str(env, NSRunLoopCommonModes);
    // TODO: handle other modes
    assert!(msg![env; mode isEqualToString:default_mode] || msg![env; mode isEqualToString:common_modes]);

    log_dbg!(
        "Adding timer {:?} to run loop {:?} with mode {:?}",
        timer,
        this,
        ns_string::to_rust_string(env, mode),
    );

    // Already added: nothing to do, as on iOS. (Modes aren't kept apart.)
    if env.objc.borrow::<NSRunLoopHostObject>(this).timers.contains(&timer) {
        return;
    }
    retain(env, timer);

    let host_object = env.objc.borrow_mut::<NSRunLoopHostObject>(this);
    host_object.timers.push(timer);
    ns_timer::set_run_loop(env, timer, this);
}

- (())addPort:(id)port // NSPort*
       forMode:(NSRunLoopMode)mode {
    let default_mode = ns_string::get_static_str(env, NSDefaultRunLoopMode);
    let common_modes = ns_string::get_static_str(env, NSRunLoopCommonModes);
    // TODO: handle other modes
    assert!(msg![env; mode isEqualToString:default_mode] || msg![env; mode isEqualToString:common_modes]);

    let ports = &env.objc.borrow::<NSRunLoopHostObject>(this).ports;
    if !ports.contains(&port) {
        retain(env, port);
        env.objc.borrow_mut::<NSRunLoopHostObject>(this).ports.push(port);
    }
}

- (())removePort:(id)port // NSPort*
          forMode:(NSRunLoopMode)_mode {
    let ports = &mut env.objc.borrow_mut::<NSRunLoopHostObject>(this).ports;
    if let Some(i) = ports.iter().position(|&p| p == port) {
        ports.remove(i);
        release(env, port);
    }
}

// TODO: order (requests run in the order they're made) and modes (there's
// only one).
- (())performSelector:(SEL)sel
                target:(id)target
              argument:(id)arg
                 order:(NSUInteger)_order
                 modes:(id)_modes { // NSArray*
    add_perform_request(env, this, target, sel, arg, None, false);
}

- (())run {
    // Like Apple's, CFRunLoopStop doesn't end this, it just runs again.
    loop {
        run_run_loop(env, this, /* single_iteration: */ false, None);
    }
}

- (())runUntilDate:(id)date {
    let time_limit: NSTimeInterval = msg![env; date timeIntervalSince1970];
    run_run_loop(env, this, /* single_iteration: */ false, Some(time_limit));
}

- (bool)runMode:(NSRunLoopMode)mode beforeDate:(id)date {
    let default_mode = ns_string::get_static_str(env, NSDefaultRunLoopMode);
    let common_modes = ns_string::get_static_str(env, NSRunLoopCommonModes);
    // TODO: handle other modes
    assert!(msg![env; mode isEqualToString:default_mode] || msg![env; mode isEqualToString:common_modes]);

    // With nothing attached, it can't run. The main run loop always has
    // UIKit's event handling.
    let host_object = env.objc.borrow::<NSRunLoopHostObject>(this);
    let has_sources = env.current_thread == 0
        || !host_object.timers.is_empty()
        || !host_object.ports.is_empty()
        || !host_object.sources.is_empty()
        || !host_object.selector_objects.is_empty()
        || !host_object.audio_queues.is_empty()
        || !host_object.audio_units.is_empty();
    if !has_sources {
        return false;
    }

    let time_limit: NSTimeInterval = msg![env; date timeIntervalSince1970];
    run_run_loop_inner(env, this, false, Some(time_limit), true);
    true
}

// TODO: other run methods

@end

};

/// For use by Audio Toolbox.
pub fn add_audio_unit(env: &mut Environment, run_loop: id, unit: AudioUnit) {
    env.objc
        .borrow_mut::<NSRunLoopHostObject>(run_loop)
        .audio_units
        .push(unit);
}

/// For use by Audio Toolbox.
pub fn remove_audio_unit(env: &mut Environment, run_loop: id, unit: AudioUnit) -> Result<(), ()> {
    let units = &mut env
        .objc
        .borrow_mut::<NSRunLoopHostObject>(run_loop)
        .audio_units;
    if let Some(unit_idx) = units.iter().position(|&item| item == unit) {
        units.remove(unit_idx);
        Ok(())
    } else {
        Err(())
    }
}

/// For use by Audio Toolbox.
/// TODO: Maybe replace this with a `CFRunLoopObserver` or some other generic
/// mechanism?
/// TODO: Handle run loop modes. Currently assumes the common modes.
pub fn add_audio_queue(env: &mut Environment, run_loop: id, queue: AudioQueueRef) {
    env.objc
        .borrow_mut::<NSRunLoopHostObject>(run_loop)
        .audio_queues
        .push(queue);
}

/// For use by Audio Toolbox.
pub fn remove_audio_queue(env: &mut Environment, run_loop: id, queue: AudioQueueRef) {
    let queues = &mut env
        .objc
        .borrow_mut::<NSRunLoopHostObject>(run_loop)
        .audio_queues;
    let queue_idx = queues.iter().position(|&item| item == queue).unwrap();
    queues.remove(queue_idx);
}

/// For use by NSTimer so it can remove itself once it's invalidated.
/// Whether a timer is in a run loop (`CFRunLoopContainsTimer`).
pub fn contains_timer(env: &mut Environment, run_loop: id, timer: id) -> bool {
    let NSRunLoopHostObject { timers, .. } = env.objc.borrow(run_loop);
    timers.contains(&timer)
}

/// Takes a timer out of a run loop without invalidating it
/// (`CFRunLoopRemoveTimer`). Does nothing if it isn't there.
pub fn take_out_timer(env: &mut Environment, run_loop: id, timer: id) {
    if contains_timer(env, run_loop, timer) {
        ns_timer::clear_run_loop(env, timer);
        remove_timer(env, run_loop, timer);
    }
}

pub(super) fn remove_timer(env: &mut Environment, run_loop: id, timer: id) {
    log_dbg!("Removing timer {:?} from run loop {:?}", timer, run_loop,);
    let NSRunLoopHostObject { timers, .. } = env.objc.borrow_mut(run_loop);

    let mut i = 0;
    let mut release_count = 0;
    while i < timers.len() {
        if timers[i] == timer {
            timers.swap_remove(i);
            release_count += 1;
        } else {
            i += 1;
        }
    }
    assert!(release_count == 1); // TODO?

    // Autoreleased, as on iOS: games often invalidate a timer they don't
    // retain twice in a row (e.g. [timer invalidate]; self.timer = nil).
    for _ in 0..release_count {
        autorelease(env, timer);
    }
}

/// Adds a selector to perform on the target run loop from
/// performSelector:withObject:onThread:(afterDelay:/waitUntilDone:). The delay
/// arg corrseponds to the afterDelay: arg and should_sync corresponds to
/// waitUntilDone: arg.
///
/// If should_sync is set to true, a semaphore that should
/// be waited on by the calling thread is returned. Otherwise, a null value is
/// returned.
pub(super) fn add_perform_request(
    env: &mut Environment,
    run_loop: id,
    target: id,
    selector: SEL,
    argument: id,
    delay: Option<f64>,
    should_sync: bool,
) -> MutPtr<sem_t> {
    log_dbg!(
        "Adding object selector request {target:?} {:?} {argument:?} on run loop {run_loop:?}",
        selector.as_str(env.mem.as_mut())
    );
    let semaphore = if should_sync {
        host_create_semaphore(env, 0)
    } else {
        MutPtr::null()
    };
    retain(env, target);
    retain(env, argument);

    let NSRunLoopHostObject {
        selector_objects, ..
    } = &mut env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop);
    let due_by = delay.map(|dur| {
        Instant::now()
            .checked_add(Duration::from_secs_f64(dur))
            .unwrap()
    });
    selector_objects.push_back(ObjectSelectorSource {
        target,
        selector,
        argument,
        due_by,
        semaphore,
    });
    semaphore
}

/// Cancels a selector that was previously requested by [add_perform_request].
/// The argument arg is compared via isEqual, [as documented by Apple]
/// (<https://developer.apple.com/documentation/objectivec/nsobject/1410849-cancelpreviousperformrequestswit?language=objc>)
pub(super) fn cancel_perform_requests(
    env: &mut Environment,
    run_loop: id,
    target: id,
    // None cancels all of the target's requests, whatever their argument.
    selector: Option<SEL>,
    argument: id,
) {
    log_dbg!(
        "Removing object selector request {target:?} {:?} {argument:?} on run loop {run_loop:?}",
        selector.map(|selector| selector.as_str(env.mem.as_mut()))
    );
    let mut new_selector_objects = VecDeque::new();
    let host_object = env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop);
    let mut selector_objects = std::mem::take(&mut host_object.selector_objects);
    while let Some(obj) = selector_objects.pop_front() {
        if obj.target != target || selector.is_some_and(|selector| obj.selector != selector) {
            new_selector_objects.push_back(obj);
            continue;
        }
        let curr_arg = obj.argument;
        let arg_equal = if selector.is_none() {
            true
        } else if curr_arg.is_null() {
            argument.is_null()
        } else {
            msg![env; curr_arg isEqual:argument]
        };
        if arg_equal {
            let ObjectSelectorSource {
                target,
                argument,
                semaphore,
                ..
            } = obj;
            release(env, target);
            release(env, argument);
            if !semaphore.is_null() {
                sem_post(env, semaphore);
            }
        } else {
            new_selector_objects.push_back(obj);
        }
    }
    env.objc
        .borrow_mut::<NSRunLoopHostObject>(run_loop)
        .selector_objects = new_selector_objects;
}

/// For use by `CFRunLoopStop`.
pub fn stop_run_loop(env: &mut Environment, run_loop: id) {
    env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop).stopped = true;
}

/// Run the run loop for just a single iteration. This is a special mode just
/// for the app picker, since we don't have `runMode:beforeDate:` yet.
/// (TODO: implement those to replace this.)
pub fn run_run_loop_single_iteration(env: &mut Environment, run_loop: id) {
    run_run_loop(env, run_loop, /* single_iteration: */ true, None)
}

pub fn run_run_loop(
    env: &mut Environment,
    run_loop: id,
    single_iteration: bool,
    unix_time_limit: Option<f64>,
) {
    run_run_loop_inner(env, run_loop, single_iteration, unix_time_limit, false);
}

/// Like [run_run_loop], but can also stop once an input source (not a timer)
/// has been handled, as `runMode:beforeDate:` does.
fn run_run_loop_inner(
    env: &mut Environment,
    run_loop: id,
    single_iteration: bool,
    unix_time_limit: Option<f64>,
    stop_after_source: bool,
) {
    let mut handled_source = false;
    if single_iteration {
        log_dbg!(
            "Entering run loop {:?} (single iteration), limit {:?}",
            run_loop,
            unix_time_limit
        );
    } else {
        log_dbg!(
            "Entering run loop {:?} (indefinitely), limit {:?}",
            run_loop,
            unix_time_limit
        );
    }

    // Temporary vectors used to track things without needing a reference to the
    // environment or to lock the object. Re-used each iteration for efficiency.
    let mut timers_tmp = Vec::new();
    let mut audio_queues_tmp = Vec::new();
    let mut audio_units_tmp = Vec::new();

    fn limit_sleep_time(current: &mut Option<Instant>, new: Option<Instant>) {
        if let Some(new) = new {
            *current = Some(current.map_or(new, |i| i.min(new)));
        }
    }

    let is_main_run_loop = env.current_thread == 0;

    loop {
        let mut sleep_until = None;

        // Commit implicit CATransactions
        // From the CATransaction docs:
        //  "Implicit transactions are created automatically when the layer
        //  tree is modified by a thread without an active transaction and are
        //  committed automatically when the thread’s runloop next iterates."
        ca_transaction::ThreadLocalState::commit_implicit_transaction(env);

        // Like UIKit's main run loop, drain a pool each iteration, so objects
        // autoreleased by, for example, animation delegates, timers or movie
        // notifications don't pile up in the app's outermost pool.
        let pool: id = if is_main_run_loop {
            msg_class![env; NSAutoreleasePool new]
        } else {
            nil
        };

        // We want to process those only on the main run loop
        if is_main_run_loop {
            let next_due = uikit::handle_events(env);
            limit_sleep_time(&mut sleep_until, next_due);
            let next_due = audio_services::handle_system_sound_completions(env);
            limit_sleep_time(&mut sleep_until, next_due);

            uikit::ui_view::layout_if_needed(env);
            let next_due = core_animation::recomposite_if_necessary(env, false);
            limit_sleep_time(&mut sleep_until, next_due);
        }

        assert!(timers_tmp.is_empty());
        timers_tmp.extend_from_slice(&env.objc.borrow::<NSRunLoopHostObject>(run_loop).timers);
        // Retain the timers in case a timer cancels another timer
        // (which releases it)
        for timer in timers_tmp.iter() {
            retain(env, *timer);
        }

        for timer in timers_tmp.drain(..) {
            let next_due = ns_timer::handle_timer(env, timer);
            limit_sleep_time(&mut sleep_until, next_due);
            release(env, timer);
        }

        // TODO: We currently don't properly handle if an audio queue or audio
        // unit gets deleted while inside another queue's handler. Fixing this
        // would be best done by implementing a more general run loop source
        // system that can handle invalidation.
        assert!(audio_queues_tmp.is_empty());
        audio_queues_tmp.extend_from_slice(
            &env.objc
                .borrow::<NSRunLoopHostObject>(run_loop)
                .audio_queues,
        );

        for audio_queue in audio_queues_tmp.drain(..) {
            handle_audio_queue(env, audio_queue);
        }

        // TODO: not clear if audio units should be processed in the run loop
        assert!(audio_units_tmp.is_empty());
        audio_units_tmp
            .extend_from_slice(&env.objc.borrow::<NSRunLoopHostObject>(run_loop).audio_units);

        for audio_unit in audio_units_tmp.drain(..) {
            render_audio_unit(env, audio_unit);
        }

        loop {
            let selector_objects = &mut env
                .objc
                .borrow_mut::<NSRunLoopHostObject>(run_loop)
                .selector_objects;
            let to_run = selector_objects
                .iter()
                .enumerate()
                .find(|(_, oss)| oss.due_by.is_none_or(|due_by| Instant::now() >= due_by))
                .map(|(index, _)| index);

            match to_run {
                Some(index) => {
                    // TODO: remove() is linear here
                    let ObjectSelectorSource {
                        target,
                        selector,
                        argument,
                        due_by: _,
                        semaphore,
                    } = selector_objects.remove(index).unwrap();
                    log_dbg!("Running object selector request {target:?} {:?} {argument:?} on run loop {run_loop:?}", selector.as_str(env.mem.as_mut()));

                    if selector.as_str(&env.mem).ends_with(':') {
                        // The method may take a non-object argument.
                        () = msg_send_no_type_checking(env, (target, selector, argument));
                    } else {
                        // As on a device, a method without one ignores it.
                        () = msg_send(env, (target, selector));
                    }

                    release(env, target);
                    release(env, argument);

                    if !semaphore.is_null() {
                        sem_post(env, semaphore);
                    }
                    handled_source = true;
                }
                None => {
                    for oss in selector_objects {
                        limit_sleep_time(&mut sleep_until, oss.due_by);
                    }
                    break;
                }
            }
        }

        if is_main_run_loop {
            media_player::handle_players(env);
            release(env, pool);
        }

        if stop_after_source && handled_source {
            break;
        }

        // Unfortunately, touchHLE has to poll for certain things repeatedly;
        // it can't just wait until the next event appears.
        //
        // For optimal responsiveness we could poll as often as possible, but
        // this results in 100% usage of a CPU core and excessive energy use.
        // On the other hand, for optimal energy use we could always sleep until
        // the next scheduled event (e.g. the next timer), but this would lead
        // to late handling of unscheduled events (e.g. a finger movement) and
        // events that are scheduled but we can't get the time for currently
        // (audio queue buffer exhaustion).
        //
        // The compromise used here is that we will wait for a 60th of a second,
        // or until the next scheduled event, whichever is sooner. iPhone OS
        // apps can't do more than 60fps so this should be fine.
        let limit = Duration::from_millis(1000 / 60);
        env.sleep(sleep_until.map_or(limit, |i| i.duration_since(Instant::now()).min(limit)));

        let stopped = &mut env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop).stopped;
        if single_iteration || std::mem::take(stopped) {
            break;
        }

        if let Some(limit) = unix_time_limit {
            // We use Unix epoch as a convenience reference date.
            // (Apple's epoch is less convenient in Rust. And "pure"
            // Rust approach with Duration/Instant is just too troublesome
            // and not worthy to convert back and forth)
            if SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs_f64()
                >= limit
            {
                break;
            }
        }
    }
}

/// The run loop of a thread, made if it doesn't have one yet.
pub(super) fn run_loop_for_thread_id(env: &mut Environment, thread_id: ThreadId) -> id {
    let class = env.objc.get_known_class("NSRunLoop", &mut env.mem);
    run_loop_for_thread(env, class, thread_id)
}

/// For `CFRunLoopAddSource`.
pub fn add_source(env: &mut Environment, run_loop: id, source: id) {
    let sources = &env.objc.borrow::<NSRunLoopHostObject>(run_loop).sources;
    if !sources.contains(&source) {
        retain(env, source);
        let host_object = env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop);
        host_object.sources.push(source);
    }
}

/// For `CFRunLoopRemoveSource`.
pub fn remove_source(env: &mut Environment, run_loop: id, source: id) {
    let sources = &mut env.objc.borrow_mut::<NSRunLoopHostObject>(run_loop).sources;
    if let Some(i) = sources.iter().position(|&s| s == source) {
        sources.remove(i);
        release(env, source);
    }
}

/// Helper method for `mainRunLoop` and `currentRunLoop` NSThread class methods
fn run_loop_for_thread(env: &mut Environment, this: Class, thread_id: ThreadId) -> id {
    if env.threads[thread_id]
        .framework_state
        .foundation
        .ns_run_loop
        .run_loop
        == nil
    {
        let host_object = Box::new(NSRunLoopHostObject {
            audio_units: Vec::new(),
            audio_queues: Vec::new(),
            selector_objects: VecDeque::new(),
            timers: Vec::new(),
            ports: Vec::new(),
            sources: Vec::new(),
            stopped: false,
        });
        // TODO: is it OK to allocate static object for all threads,
        // not only main one?
        let new = env
            .objc
            .alloc_static_object(this, host_object, &mut env.mem);
        env.threads[thread_id]
            .framework_state
            .foundation
            .ns_run_loop
            .run_loop = new;
    }
    env.threads[thread_id]
        .framework_state
        .foundation
        .ns_run_loop
        .run_loop
}
