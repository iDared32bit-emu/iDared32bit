/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSTimeZone`.

use crate::frameworks::foundation::{ns_string, NSInteger, NSTimeInterval};
use crate::libc::time::{host_local_time, host_time_zone_name};
use crate::objc::{autorelease, id, nil, release, retain, ClassExports, HostObject, NSZonePtr};
use crate::Environment;
use crate::{msg, msg_class, objc_classes};

#[derive(Default)]
pub struct State {
    system_time_zone: Option<id>,
}

struct NSTimeZoneHostObject {
    // NSString*
    time_zone: id,
    /// TODO: only `timeZoneForSecondsFromGMT:` sets this; named zones are GMT.
    seconds_from_gmt: NSInteger,
    /// The device's own time zone, whose offset depends on the date.
    device: bool,
}
impl HostObject for NSTimeZoneHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSTimeZone: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(NSTimeZoneHostObject {
        time_zone: nil,
        seconds_from_gmt: 0,
        device: false,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

+ (id)timeZoneWithName:(id)tz_name {
    let system: id = msg![env; this systemTimeZone];
    let system_name: id = msg![env; system name];
    if msg![env; tz_name isEqualToString:system_name] {
        return system;
    }
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithName:tz_name];
    autorelease(env, new)
}

+ (id)timeZoneForSecondsFromGMT:(NSInteger)seconds {
    // Named like iOS's, e.g. "GMT+0130".
    let minutes = seconds.abs() / 60;
    let name = if minutes == 0 {
        "GMT".to_string()
    } else {
        let sign = if seconds < 0 { '-' } else { '+' };
        format!("GMT{}{:02}{:02}", sign, minutes / 60, minutes % 60)
    };
    let name = ns_string::from_rust_string(env, name);
    let new: id = msg![env; this alloc];
    let new: id = msg![env; new initWithName:name];
    release(env, name);
    env.objc.borrow_mut::<NSTimeZoneHostObject>(new).seconds_from_gmt = seconds;
    autorelease(env, new)
}

// TODO: a real localTimeZone, which follows the default time zone.
+ (id)localTimeZone {
    msg![env; this systemTimeZone]
}

// The device's time zone.
+ (id)systemTimeZone {
    if let Some(system_time_zone) = env.framework_state.foundation.ns_time_zone.system_time_zone {
        system_time_zone
    } else {
        let new: id = msg![env; this alloc];
        let name = host_time_zone_name().unwrap_or_else(|| "GMT".to_string());
        let name = ns_string::from_rust_string(env, name);
        let new: id = msg![env; new initWithName:name];
        release(env, name);
        env.objc.borrow_mut::<NSTimeZoneHostObject>(new).device = true;
        env.framework_state.foundation.ns_time_zone.system_time_zone = Some(new);
        new
    }
}

+ (id)defaultTimeZone {
    // TODO: implement setting a default time zone
    msg![env; this systemTimeZone]
}

- (())dealloc {
    let tz_name = env.objc.borrow_mut::<NSTimeZoneHostObject>(this).time_zone;
    release(env, tz_name);
    env.objc.dealloc_object(this, &mut env.mem)
}

- (id)initWithName:(id)tz_name { // NSString *
    assert_ne!(tz_name, nil);
    retain(env, tz_name);
    env.objc.borrow_mut::<NSTimeZoneHostObject>(this).time_zone = tz_name;
    this
}

- (id)name {
    env.objc.borrow_mut::<NSTimeZoneHostObject>(this).time_zone
}

- (id)abbreviation {
    let now: id = msg_class![env; NSDate date];
    msg![env; this abbreviationForDate:now]
}
- (id)abbreviationForDate:(id)date { // NSDate*
    if !env.objc.borrow::<NSTimeZoneHostObject>(this).device {
        // TODO: support zone abbreviations
        return ns_string::get_static_str(env, "GMT");
    }
    let name = host_local_time(unix_time(env, date)).2;
    let name = ns_string::from_rust_string(env, name);
    autorelease(env, name)
}

- (NSInteger)secondsFromGMT {
    let now: id = msg_class![env; NSDate date];
    msg![env; this secondsFromGMTForDate:now]
}
- (NSInteger)secondsFromGMTForDate:(id)date { // NSDate*
    let host_object = env.objc.borrow::<NSTimeZoneHostObject>(this);
    if !host_object.device {
        return host_object.seconds_from_gmt;
    }
    host_local_time(unix_time(env, date)).0.into()
}

- (bool)isDaylightSavingTime {
    let now: id = msg_class![env; NSDate date];
    msg![env; this isDaylightSavingTimeForDate:now]
}
- (bool)isDaylightSavingTimeForDate:(id)date { // NSDate*
    env.objc.borrow::<NSTimeZoneHostObject>(this).device && host_local_time(unix_time(env, date)).1
}

// NSCopying implementation
- (id)copyWithZone:(NSZonePtr)_zone {
    retain(env, this)
}

@end

};

/// An `NSDate`'s whole seconds since 1970.
fn unix_time(env: &mut Environment, date: id) -> i64 {
    let interval: NSTimeInterval = msg![env; date timeIntervalSince1970];
    interval.floor() as i64
}
