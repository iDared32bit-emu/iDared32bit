/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIDatePicker`.
//!
//! A `UIPickerView` whose data source and delegate is the date picker. The
//! wheels show US English names and order, whatever the locale. Years run
//! from 1970 to 2037 (our calendar helpers are 32-bit), or the minimum and
//! maximum dates' years.

use super::{send_actions, UIControlEventValueChanged};
use crate::environment::Environment;
use crate::frameworks::core_graphics::{CGFloat, CGRect};
use crate::frameworks::foundation::ns_string;
use crate::frameworks::foundation::{NSInteger, NSTimeInterval};
use crate::frameworks::uikit::ui_font::{
    UITextAlignment, UITextAlignmentCenter, UITextAlignmentLeft, UITextAlignmentRight,
};
use crate::frameworks::uikit::ui_view::ui_picker_view::PICKER_SIZE;
use crate::libc::time::{calendar_date_to_timestamp, timestamp_to_calendar_date, tm};
use crate::objc::{
    autorelease, id, impl_HostObject_with_superclass, msg, msg_class, msg_super, nil, objc_classes,
    release, retain, ClassExports, NSZonePtr,
};
use std::time::SystemTime;

type UIDatePickerMode = NSInteger;
const UIDatePickerModeTime: UIDatePickerMode = 0;
const UIDatePickerModeDate: UIDatePickerMode = 1;
const UIDatePickerModeDateAndTime: UIDatePickerMode = 2;
const UIDatePickerModeCountDownTimer: UIDatePickerMode = 3;

const FIRST_YEAR: i32 = 1970;
const LAST_YEAR: i32 = 2037;
/// Days either side of the date in date and time mode.
const DAYS_AROUND: i64 = 365;
const DAY: i64 = 86400;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

pub struct UIDatePickerHostObject {
    superclass: super::UIControlHostObject,
    mode: UIDatePickerMode,
    /// Seconds since 1970.
    date: f64,
    minimum: Option<f64>,
    maximum: Option<f64>,
    /// `NSTimeZone*`, retained; nil is the default time zone.
    time_zone: id,
    minute_interval: NSInteger,
    count_down: NSTimeInterval,
    /// `UIPickerView*`, retained.
    picker: id,
    /// Date and time mode: the local day (days since 1970) of row 0.
    first_day: i64,
}
impl_HostObject_with_superclass!(UIDatePickerHostObject);
impl Default for UIDatePickerHostObject {
    fn default() -> Self {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        UIDatePickerHostObject {
            superclass: Default::default(),
            mode: UIDatePickerModeDateAndTime,
            date: now,
            minimum: None,
            maximum: None,
            time_zone: nil,
            minute_interval: 1,
            count_down: 0.0,
            picker: nil,
            first_day: 0,
        }
    }
}

/// A date's local parts, as the wheels show them.
#[derive(Clone, Copy, PartialEq)]
struct Fields {
    year: i32,
    /// From 0.
    month: i32,
    /// From 1.
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
}

fn days_in_month(year: i32, month: i32) -> i32 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ][month as usize]
}

fn host(env: &Environment, this: id) -> &UIDatePickerHostObject {
    env.objc.borrow(this)
}

fn offset_at(env: &mut Environment, this: id, unix: f64) -> f64 {
    let zone = host(env, this).time_zone;
    let zone = if zone == nil {
        msg_class![env; NSTimeZone defaultTimeZone]
    } else {
        zone
    };
    let date: id = msg_class![env; NSDate dateWithTimeIntervalSince1970:unix];
    let offset: NSInteger = msg![env; zone secondsFromGMTForDate:date];
    offset as f64
}

fn clamp_unix(unix: f64) -> i32 {
    unix.floor().clamp(i32::MIN as f64, i32::MAX as f64) as i32
}

fn to_fields(env: &mut Environment, this: id, unix: f64) -> Fields {
    let local = unix + offset_at(env, this, unix);
    let tm {
        tm_year,
        tm_mon,
        tm_mday,
        tm_hour,
        tm_min,
        tm_sec,
        ..
    } = timestamp_to_calendar_date(clamp_unix(local));
    Fields {
        year: tm_year + 1900,
        month: tm_mon,
        day: tm_mday,
        hour: tm_hour,
        minute: tm_min,
        second: tm_sec,
    }
}

fn from_fields(env: &mut Environment, this: id, f: Fields) -> f64 {
    let year = f.year.clamp(FIRST_YEAR, LAST_YEAR);
    let date = tm::from(
        year as u16,
        (f.month + 1) as u8,
        f.day as u8,
        f.hour as u8,
        f.minute as u8,
        f.second as u8,
    );
    let local = calendar_date_to_timestamp(date) as f64;
    let offset = offset_at(env, this, local);
    let offset = offset_at(env, this, local - offset);
    local - offset
}

fn local_day(env: &mut Environment, this: id, unix: f64) -> i64 {
    let local = unix + offset_at(env, this, unix);
    (local.floor() as i64).div_euclid(DAY)
}

fn year_range(env: &mut Environment, this: id) -> (i32, i32) {
    let (minimum, maximum) = (host(env, this).minimum, host(env, this).maximum);
    let first = minimum.map_or(FIRST_YEAR, |d| to_fields(env, this, d).year);
    let last = maximum.map_or(LAST_YEAR, |d| to_fields(env, this, d).year);
    let first = first.clamp(FIRST_YEAR, LAST_YEAR);
    (first, last.clamp(first, LAST_YEAR))
}

fn interval(env: &Environment, this: id) -> i32 {
    host(env, this).minute_interval.clamp(1, 30)
}

fn row_counts(env: &mut Environment, this: id) -> Vec<NSInteger> {
    let minutes = (60 / interval(env, this)) as NSInteger;
    match host(env, this).mode {
        UIDatePickerModeTime => vec![12, minutes, 2],
        UIDatePickerModeDate => {
            let (first, last) = year_range(env, this);
            vec![12, 31, (last - first + 1) as NSInteger]
        }
        UIDatePickerModeCountDownTimer => vec![24, minutes],
        _ => vec![2 * DAYS_AROUND as NSInteger + 1, 12, minutes, 2],
    }
}

/// The wheels' rows for these fields.
fn rows_for(env: &mut Environment, this: id, f: Fields) -> Vec<NSInteger> {
    let interval = interval(env, this);
    let hour = ((f.hour + 11) % 12) as NSInteger;
    let minute = (f.minute / interval) as NSInteger;
    let pm = (f.hour >= 12) as NSInteger;
    match host(env, this).mode {
        UIDatePickerModeTime => vec![hour, minute, pm],
        UIDatePickerModeDate => {
            let first = year_range(env, this).0;
            vec![
                f.month as NSInteger,
                (f.day - 1) as NSInteger,
                (f.year - first) as NSInteger,
            ]
        }
        UIDatePickerModeCountDownTimer => {
            let count_down = host(env, this).count_down.max(0.0) as i32;
            let hours = (count_down / 3600).min(23) as NSInteger;
            let minutes = (count_down % 3600 / 60 / interval) as NSInteger;
            vec![hours, minutes]
        }
        _ => {
            let unix = from_fields(env, this, f);
            let day = local_day(env, this, unix) - host(env, this).first_day;
            vec![day as NSInteger, hour, minute, pm]
        }
    }
}

/// The fields for these rows, from `base` for what the wheels don't show.
/// The day may be past the end of its month.
fn fields_for(env: &mut Environment, this: id, rows: &[NSInteger], base: Fields) -> Fields {
    let interval = interval(env, this);
    let time = |hour: NSInteger, minute: NSInteger, pm: NSInteger| {
        let hour = ((hour + 1) % 12) + if pm == 1 { 12 } else { 0 };
        (hour, minute * interval)
    };
    match host(env, this).mode {
        UIDatePickerModeTime => {
            let (hour, minute) = time(rows[0], rows[1], rows[2]);
            Fields {
                hour,
                minute,
                ..base
            }
        }
        UIDatePickerModeDate => {
            let first = year_range(env, this).0;
            Fields {
                month: rows[0],
                day: rows[1] + 1,
                year: first + rows[2],
                ..base
            }
        }
        UIDatePickerModeCountDownTimer => base,
        _ => {
            let day = host(env, this).first_day + rows[0] as i64;
            let date = timestamp_to_calendar_date((day * DAY) as i32);
            let (hour, minute) = time(rows[1], rows[2], rows[3]);
            Fields {
                year: date.tm_year + 1900,
                month: date.tm_mon,
                day: date.tm_mday,
                hour,
                minute,
                ..base
            }
        }
    }
}

/// Whether these fields are a real date within the minimum and maximum.
fn allowed(env: &mut Environment, this: id, f: Fields) -> Option<f64> {
    if f.day > days_in_month(f.year, f.month) {
        return None;
    }
    let unix = from_fields(env, this, f);
    let &UIDatePickerHostObject {
        minimum, maximum, ..
    } = host(env, this);
    if minimum.is_some_and(|m| unix < m.floor()) || maximum.is_some_and(|m| unix > m) {
        return None;
    }
    Some(unix)
}

fn picker_rows(env: &mut Environment, this: id) -> Vec<NSInteger> {
    let picker = host(env, this).picker;
    let count: NSInteger = msg![env; picker numberOfComponents];
    (0..count)
        .map(|i| msg![env; picker selectedRowInComponent:i])
        .collect()
}

/// Puts the wheels on the date (or count-down duration).
fn show_value(env: &mut Environment, this: id, animated: bool) {
    let date = host(env, this).date;
    let fields = to_fields(env, this, date);
    let rows = rows_for(env, this, fields);
    let current = picker_rows(env, this);
    let picker = host(env, this).picker;
    for (i, row) in rows.into_iter().enumerate() {
        if current.get(i) != Some(&row) {
            let i = i as NSInteger;
            () = msg![env; picker selectRow:row inComponent:i animated:animated];
        }
    }
}

/// Starts the wheels again, for a new mode, range or date.
fn reload(env: &mut Environment, this: id) {
    let date = host(env, this).date;
    let today = local_day(env, this, date);
    env.objc
        .borrow_mut::<UIDatePickerHostObject>(this)
        .first_day = today - DAYS_AROUND;
    let picker = host(env, this).picker;
    () = msg![env; picker reloadAllComponents];
    show_value(env, this, false);
}

fn init_common(env: &mut Environment, this: id) {
    let bounds: CGRect = msg![env; this bounds];
    let picker: id = msg_class![env; UIPickerView alloc];
    let picker: id = msg![env; picker initWithFrame:bounds];
    () = msg![env; picker setShowsSelectionIndicator:true];
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).picker = picker;
    () = msg![env; picker setDataSource:this];
    () = msg![env; picker setDelegate:this];
    () = msg![env; this addSubview:picker];
    () = msg![env; this setOpaque:false];
    reload(env, this);
}

fn new_date(env: &mut Environment, unix: Option<f64>) -> id {
    let Some(unix) = unix else {
        return nil;
    };
    msg_class![env; NSDate dateWithTimeIntervalSince1970:unix]
}

fn unix_time(env: &mut Environment, date: id) -> Option<f64> {
    (date != nil).then(|| msg![env; date timeIntervalSince1970])
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIDatePicker: UIControl

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UIDatePickerHostObject>::default();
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
    init_common(env, this);
    this
}

- (id)initWithCoder:(id)coder {
    let this: id = msg_super![env; this initWithCoder:coder];
    log!("TODO: [(UIDatePicker*){:?} initWithCoder:] doesn't read the picker's own settings", this);
    init_common(env, this);
    this
}

- (())dealloc {
    let &UIDatePickerHostObject { picker, time_zone, .. } = host(env, this);
    release(env, picker);
    release(env, time_zone);
    msg_super![env; this dealloc]
}

- (())layoutSubviews {
    let bounds: CGRect = msg![env; this bounds];
    let picker = host(env, this).picker;
    () = msg![env; picker setFrame:bounds];
}

- (UIDatePickerMode)datePickerMode {
    host(env, this).mode
}
- (())setDatePickerMode:(UIDatePickerMode)mode {
    let mode = if (UIDatePickerModeTime..=UIDatePickerModeCountDownTimer).contains(&mode) {
        mode
    } else {
        UIDatePickerModeDateAndTime
    };
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).mode = mode;
    reload(env, this);
}

- (id)date {
    let date = host(env, this).date;
    new_date(env, Some(date))
}
- (())setDate:(id)date { // NSDate*
    msg![env; this setDate:date animated:false]
}
- (())setDate:(id)date // NSDate*
     animated:(bool)animated {
    let Some(unix) = unix_time(env, date) else {
        return;
    };
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).date = unix;
    // Outside the days shown in date and time mode: shown around it.
    let day = local_day(env, this, unix) - host(env, this).first_day;
    let mode = host(env, this).mode;
    if mode == UIDatePickerModeDateAndTime && !(0..=2 * DAYS_AROUND).contains(&day) {
        reload(env, this);
    } else {
        show_value(env, this, animated);
    }
}

- (id)minimumDate {
    let minimum = host(env, this).minimum;
    new_date(env, minimum)
}
- (())setMinimumDate:(id)date { // NSDate*
    let minimum = unix_time(env, date);
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).minimum = minimum;
    reload(env, this);
}
- (id)maximumDate {
    let maximum = host(env, this).maximum;
    new_date(env, maximum)
}
- (())setMaximumDate:(id)date { // NSDate*
    let maximum = unix_time(env, date);
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).maximum = maximum;
    reload(env, this);
}

- (id)timeZone {
    host(env, this).time_zone
}
- (())setTimeZone:(id)time_zone { // NSTimeZone*
    retain(env, time_zone);
    let old = std::mem::replace(
        &mut env.objc.borrow_mut::<UIDatePickerHostObject>(this).time_zone,
        time_zone,
    );
    release(env, old);
    reload(env, this);
}

- (id)locale {
    nil
}
- (())setLocale:(id)locale { // NSLocale*
    log!("TODO: [(UIDatePicker*){:?} setLocale:{:?}] (always US English)", this, locale);
}

- (NSInteger)minuteInterval {
    host(env, this).minute_interval
}
- (())setMinuteInterval:(NSInteger)minute_interval {
    // iOS only takes divisors of 60.
    if !(1..=30).contains(&minute_interval) || 60 % minute_interval != 0 {
        return;
    }
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).minute_interval = minute_interval;
    reload(env, this);
}

- (NSTimeInterval)countDownDuration {
    host(env, this).count_down
}
- (())setCountDownDuration:(NSTimeInterval)duration {
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).count_down = duration.clamp(0.0, 86399.0);
    show_value(env, this, false);
}

// UIPickerViewDataSource and UIPickerViewDelegate, for our picker.

- (NSInteger)numberOfComponentsInPickerView:(id)_picker {
    row_counts(env, this).len() as NSInteger
}
- (NSInteger)pickerView:(id)_picker numberOfRowsInComponent:(NSInteger)component {
    let counts = row_counts(env, this);
    usize::try_from(component).ok().and_then(|i| counts.get(i).copied()).unwrap_or(0)
}

- (CGFloat)pickerView:(id)picker widthForComponent:(NSInteger)component {
    // Shares of the room, like iPhone OS's.
    let shares: &[CGFloat] = match host(env, this).mode {
        UIDatePickerModeTime => &[1.0, 1.0, 1.0],
        UIDatePickerModeDate => &[150.0, 56.0, 88.0],
        UIDatePickerModeCountDownTimer => &[1.0, 1.0],
        _ => &[130.0, 54.0, 54.0, 54.0],
    };
    let bounds: CGRect = msg![env; picker bounds];
    let count = shares.len() as CGFloat;
    let room = bounds.size.width - 18.0 - 4.0 * (count - 1.0);
    let total: CGFloat = shares.iter().sum();
    let share = usize::try_from(component).ok().and_then(|i| shares.get(i)).copied();
    share.unwrap_or(0.0) * room / total
}

- (id)pickerView:(id)_picker titleForRow:(NSInteger)row forComponent:(NSInteger)component {
    let mode = host(env, this).mode;
    let interval = interval(env, this) as NSInteger;
    let title = match (mode, component) {
        (UIDatePickerModeDate, 0) => MONTHS[row as usize % 12].to_string(),
        (UIDatePickerModeDate, 1) => format!("{}", row + 1),
        (UIDatePickerModeDate, _) => format!("{}", year_range(env, this).0 as NSInteger + row),
        (UIDatePickerModeCountDownTimer, 0) => {
            format!("{} {}", row, if row == 1 { "hour" } else { "hours" })
        }
        (UIDatePickerModeCountDownTimer, _) => {
            let minutes = row * interval;
            format!("{} {}", minutes, if minutes == 1 { "min" } else { "mins" })
        }
        (UIDatePickerModeDateAndTime, 0) => {
            let day = host(env, this).first_day + row as i64;
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0.0, |d| d.as_secs_f64());
            if day == local_day(env, this, now) {
                "Today".to_string()
            } else {
                let date = timestamp_to_calendar_date((day * DAY) as i32);
                format!(
                    "{} {} {}",
                    WEEKDAYS[date.tm_wday as usize],
                    &MONTHS[date.tm_mon as usize][..3],
                    { date.tm_mday },
                )
            }
        }
        // The time wheels, last in both time modes.
        (_, c) => match c - (mode == UIDatePickerModeDateAndTime) as NSInteger {
            0 => format!("{}", row + 1),
            1 => format!("{:02}", row * interval),
            _ => if row == 0 { "AM" } else { "PM" }.to_string(),
        },
    };
    let title = ns_string::from_rust_string(env, title);
    autorelease(env, title)
}

- (bool)_touchHLE_pickerView:(id)_picker
                  rowEnabled:(NSInteger)row
                forComponent:(NSInteger)component {
    if host(env, this).mode == UIDatePickerModeCountDownTimer {
        return true;
    }
    let mut rows = picker_rows(env, this);
    let Some(slot) = usize::try_from(component).ok().and_then(|i| rows.get_mut(i)) else {
        return true;
    };
    *slot = row;
    let date = host(env, this).date;
    let base = to_fields(env, this, date);
    let fields = fields_for(env, this, &rows, base);
    allowed(env, this, fields).is_some()
}

- (UITextAlignment)_touchHLE_pickerView:(id)_picker
                  alignmentForComponent:(NSInteger)component {
    match (host(env, this).mode, component) {
        (UIDatePickerModeDate, 0) => UITextAlignmentLeft,
        (UIDatePickerModeDateAndTime, 0) => UITextAlignmentRight,
        _ => UITextAlignmentCenter,
    }
}

- (())pickerView:(id)_picker didSelectRow:(NSInteger)_row inComponent:(NSInteger)_component {
    let rows = picker_rows(env, this);
    if host(env, this).mode == UIDatePickerModeCountDownTimer {
        let interval = interval(env, this) as f64;
        let duration = rows[0] as f64 * 3600.0 + rows[1] as f64 * interval * 60.0;
        let host = env.objc.borrow_mut::<UIDatePickerHostObject>(this);
        let changed = host.count_down != duration;
        host.count_down = duration;
        if changed {
            send_actions(env, this, nil, UIControlEventValueChanged);
        }
        return;
    }
    let old = host(env, this).date;
    let base = to_fields(env, this, old);
    let mut fields = fields_for(env, this, &rows, base);
    // Past the end of the month: the month's last day, as on iOS.
    fields.day = fields.day.min(days_in_month(fields.year, fields.month));
    let mut date = from_fields(env, this, fields);
    let &UIDatePickerHostObject { minimum, maximum, .. } = host(env, this);
    if let Some(minimum) = minimum {
        date = date.max(minimum);
    }
    if let Some(maximum) = maximum {
        date = date.min(maximum);
    }
    env.objc.borrow_mut::<UIDatePickerHostObject>(this).date = date;
    // The wheels go back to an allowed date.
    show_value(env, this, true);
    if date != old {
        send_actions(env, this, nil, UIControlEventValueChanged);
    }
}

@end

};
