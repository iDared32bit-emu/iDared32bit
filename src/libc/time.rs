/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `time.h` (C) and `sys/time.h` (POSIX)

use crate::dyld::{export_c_func, FunctionExports};
use crate::libc::clocale::{is_single_byte_locale, setlocale, LC_CTYPE};
use crate::libc::errno::{set_errno, EOVERFLOW};
use crate::libc::pthread::thread::testcancel;
use crate::libc::stdio::printf::{isspace, isspace_inner};
use crate::mem::{guest_size_of, ConstPtr, GuestUSize, MutPtr, Ptr, SafeRead};
use crate::Environment;
use std::ops::Range;
use std::time::{Duration, Instant, SystemTime};

#[derive(Default)]
pub struct State {
    /// Temporary static storage for the return value of `gmtime` or
    /// `localtime`. The standard allows calls to either to overwrite it.
    gmtime_tmp: Option<MutPtr<tm>>,
    /// Static storage for `asctime` and `ctime`'s string.
    asctime_tmp: Option<MutPtr<u8>>,
    /// Time zone abbreviations for `tm_zone`, which must stay valid.
    zone_names: std::collections::HashMap<String, ConstPtr<u8>>,
}

/// The device's local time at a moment (seconds since the epoch): its offset
/// from UTC in seconds, whether it's daylight saving time, and the zone's
/// abbreviation, from the time zone set on the device.
#[cfg(unix)]
pub fn host_local_time(timestamp: i64) -> (i32, bool, String) {
    extern "C" {
        fn tzset();
    }
    static TZSET: std::sync::Once = std::sync::Once::new();
    TZSET.call_once(|| unsafe { tzset() });
    let timestamp = timestamp as libc::time_t;
    let mut host_tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&timestamp, &mut host_tm) }.is_null() {
        return (0, false, "GMT".to_string());
    }
    let name = if host_tm.tm_zone.is_null() {
        "GMT".to_string()
    } else {
        let name = unsafe { std::ffi::CStr::from_ptr(host_tm.tm_zone) };
        name.to_string_lossy().into_owned()
    };
    (host_tm.tm_gmtoff as i32, host_tm.tm_isdst > 0, name)
}
/// The device's time zone's name (e.g. "America/Denver"), if known: from
/// `TZ`, else from the zoneinfo file `/etc/localtime` links to.
pub fn host_time_zone_name() -> Option<String> {
    if let Ok(name) = std::env::var("TZ") {
        let name = name.trim_start_matches(':');
        if !name.is_empty() && !name.starts_with('/') {
            return Some(name.to_string());
        }
    }
    let mut path = std::path::PathBuf::from("/etc/localtime");
    for _ in 0..8 {
        let target = std::fs::read_link(&path).ok()?;
        let target = path.parent().unwrap().join(target);
        let target_str = target.to_string_lossy();
        if let Some((_, name)) = target_str.split_once("zoneinfo/") {
            return Some(name.to_string());
        }
        path = target;
    }
    None
}

/// TODO: Windows' local time zone.
#[cfg(not(unix))]
pub fn host_local_time(_timestamp: i64) -> (i32, bool, String) {
    (0, false, "GMT".to_string())
}

// time.h (C)

#[allow(non_camel_case_types)]
/// Time in seconds since UNIX epoch (1970-01-01 00:00:00)
pub type time_t = i32;

#[allow(non_camel_case_types)]
type clock_t = u64;

const CLOCKS_PER_SEC: clock_t = 1000000;

fn clock(env: &mut Environment) -> clock_t {
    Instant::now()
        .duration_since(env.startup_time)
        .as_secs()
        .wrapping_mul(CLOCKS_PER_SEC)
}

fn time(env: &mut Environment, out: MutPtr<time_t>) -> time_t {
    // TODO: handle errno properly
    set_errno(env, 0);

    let time64 = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let time = time64 as time_t;
    if time64 != time as u64 {
        log_once!("Warning: [time] system clock is beyond Y2K38 and might confuse the app");
    }
    if !out.is_null() {
        env.mem.write(out, time);
    }
    time
}

// The device's time zone is read when it's first needed.
fn tzset(_env: &mut Environment) {}

#[allow(non_camel_case_types)]
#[repr(C, packed)]
#[derive(Copy, Clone, Debug)]
/// `struct tm`, fields count from 0 unless marked otherwise
pub struct tm {
    /// second of the minute
    pub tm_sec: i32,
    /// minute of the hour
    pub tm_min: i32,
    /// hour of the day (24-hour)
    pub tm_hour: i32,
    /// day of the month (**from 1**)
    pub tm_mday: i32,
    /// month of the year
    pub tm_mon: i32,
    /// year with 1900 subtracted from it
    pub tm_year: i32,
    /// day of the week (where Sunday is the first day)
    pub tm_wday: i32,
    /// day of the year
    pub tm_yday: i32,
    /// 1 if daylight saving time is in effect
    tm_isdst: i32,
    /// timezone offset from UTC in seconds
    tm_gmtoff: i32,
    /// abbreviated timezone name (not `const` in C but why not?)
    tm_zone: ConstPtr<u8>,
}
unsafe impl SafeRead for tm {}

impl tm {
    /// A helper function to create a `struct tm` from components.
    /// Right now is used to convert from `DateTime` of `zip` crate.
    ///
    /// Note: Months input is counted from 1.
    pub fn from(year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Self {
        tm {
            tm_year: (year - 1900).into(),
            tm_mon: (month - 1).into(),
            tm_mday: day.into(),
            tm_hour: hour.into(),
            tm_min: minute.into(),
            tm_sec: second.into(),
            tm_wday: 0,
            tm_yday: 0,
            tm_isdst: 0,
            tm_gmtoff: 0,
            tm_zone: Ptr::null(),
        }
    }
}

// Helpers for timestamp to calendar date conversion, all of these are our own
// original implementation details.
const fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}
/// Number of years in a Gregorian calendar cycle (leap year function cycle)
const CYCLE_YEARS: i32 = 400;
/// Lookup table where the index is the number of years since the first year in
/// a Gregorian calendar cycle (400 years), and the value is the number of days
/// between the first day in that year and the first day in the first year.
/// Intended for binary search.
const YEAR_TO_DAY: [i32; CYCLE_YEARS as usize] = calc_year_to_day().0;
/// Number of days in a Gregorian calendar cycle
const CYCLE_DAYS: i32 = calc_year_to_day().1;
const fn calc_year_to_day() -> ([i32; CYCLE_YEARS as usize], i32) {
    let mut table = [0i32; CYCLE_YEARS as usize];
    let mut day = 0;
    let mut year = 0;
    while year < CYCLE_YEARS {
        table[year as usize] = day;
        day += if is_leap_year(year) { 366 } else { 365 };
        year += 1;
    }
    (table, day)
}
/// Lookup table where the index is the number of months since the first month
/// of the year, and the value is the number of days in that month in a non-leap
/// year.
const DAYS_IN_MONTH: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
/// Lookup table where the index is the number of months since the first month
/// in a non-leap year, and the value is the number of days between that month's
/// first day and the first day of the year. Intended for binary search.
const MONTH_TO_DAY_NONLEAP: [i32; 12] = calc_month_to_day(false);
/// [MONTH_TO_DAY_NONLEAP] but for leap years.
const MONTH_TO_DAY_LEAP: [i32; 12] = calc_month_to_day(true);
const fn calc_month_to_day(leap_year: bool) -> [i32; 12] {
    let mut table = [0i32; 12];
    let mut day = 0;
    let mut month = 0;
    while month < 12 {
        table[month] = day;
        day += DAYS_IN_MONTH[month] + ((leap_year && month == 1) as i32);
        month += 1;
    }
    table
}
/// UTC. 64-bit, so dates past 2038 work; years are capped to `tm`'s.
pub fn timestamp_to_calendar_date(timestamp: i64) -> tm {
    let seconds_since_unix_epoch = timestamp;

    // The easy bit: seconds, minutes, hours and days don't vary in length in
    // UNIX time.

    let days_since_unix_epoch = seconds_since_unix_epoch.div_euclid(DAY_SECONDS);
    let second_in_day = seconds_since_unix_epoch.rem_euclid(DAY_SECONDS);

    const MINUTE_SECONDS: i64 = 60;
    const HOUR_SECONDS: i64 = MINUTE_SECONDS * 60;
    const DAY_SECONDS: i64 = HOUR_SECONDS * 24;
    let second_in_day = second_in_day as i32;
    let tm_sec = second_in_day % MINUTE_SECONDS as i32;
    let tm_min = (second_in_day % HOUR_SECONDS as i32) / MINUTE_SECONDS as i32;
    let tm_hour = second_in_day / HOUR_SECONDS as i32;

    // The hard bit: months and hence years vary in length.

    // UNIX time starts on 1970-01-01. The pattern of leap and non-leap years
    // in the Gregorian calendar resets when the year is a multiple of 400, e.g.
    // the year 2000, so let's adjust the epoch to make things easier.
    let days_since_y2k = days_since_unix_epoch - 10957;
    let cycles_since_y2k = days_since_y2k.div_euclid(CYCLE_DAYS.into());
    let day_in_cycle = days_since_y2k.rem_euclid(CYCLE_DAYS.into()) as i32;

    let year_in_cycle: i32 = (YEAR_TO_DAY.partition_point(|&day| day <= day_in_cycle) - 1) as _;
    let year = 2000 + cycles_since_y2k * i64::from(CYCLE_YEARS) + i64::from(year_in_cycle);
    let year = year.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
    let day_in_year = day_in_cycle - YEAR_TO_DAY[usize::try_from(year_in_cycle).unwrap()];
    let is_leap_year = is_leap_year(year_in_cycle);
    assert!(day_in_year < (365 + is_leap_year as i32));

    let month_to_day = if is_leap_year {
        &MONTH_TO_DAY_LEAP
    } else {
        &MONTH_TO_DAY_NONLEAP
    };
    let month_in_year: i32 = (month_to_day.partition_point(|&day| day <= day_in_year) - 1) as _;
    let day_in_month = day_in_year - month_to_day[usize::try_from(month_in_year).unwrap()];
    assert!(day_in_month < DAYS_IN_MONTH[month_in_year as usize] + is_leap_year as i32);

    // 0 = Sunday, 1970-01-01 was a Thursday
    let day_of_the_week = (4 + days_since_unix_epoch).rem_euclid(7) as i32;

    tm {
        tm_sec,
        tm_min,
        tm_hour,
        tm_mday: day_in_month + 1,
        tm_mon: month_in_year,
        tm_year: year.saturating_sub(1900),
        tm_wday: day_of_the_week,
        tm_yday: day_in_year,
        // This function always returns UTC
        tm_isdst: 0,
        tm_gmtoff: 0,
        // TODO: this probably shouldn't be NULL?
        tm_zone: Ptr::null(),
    }
}
#[cfg(test)]
#[test]
fn test_timestamp_to_calendar_date() {
    fn do_test(expected: &str, timestamp: i64) {
        let tm {
            tm_year,
            tm_mon,
            tm_mday,
            tm_hour,
            tm_min,
            tm_sec,
            tm_wday,
            ..
        } = timestamp_to_calendar_date(timestamp);
        let wday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][tm_wday as usize];
        assert_eq!(
            expected,
            &format!(
                "{}, {:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
                wday,
                tm_year + 1900,
                tm_mon + 1,
                tm_mday,
                tm_hour,
                tm_min,
                tm_sec
            )
        );
    }
    // Random tests generated with this JavaScript:
    //
    //   for (i = 0; i < 12; i++) {
    //     let timestamp = (Math.random() * 2 ** 32) | 0;
    //     console.log(
    //       "do_test(\"" +
    //       (new Date(timestamp * 1000)).toUTCString().substr(0, 5) +
    //       (new Date(timestamp * 1000)).toISOString().substr(0, 19) +
    //       "\", " + timestamp + ");"
    //     );
    //   }
    // Past 32 bits, and the ends of four-digit years.
    do_test("Tue, 2038-01-19T03:14:08", 2147483648);
    do_test("Fri, 2100-01-01T00:00:00", 4102444800);
    do_test("Fri, 9999-12-31T23:59:59", 253402300799);
    do_test("Mon, 0001-01-01T00:00:00", -62135596800);
    do_test("Mon, 2006-02-20T01:27:52", 1140398872);
    do_test("Tue, 2036-12-16T06:40:54", 2113022454);
    do_test("Thu, 1922-03-02T06:22:31", -1509557849);
    do_test("Wed, 1990-07-25T13:02:43", 648910963);
    do_test("Wed, 1912-12-18T20:42:53", -1799896627);
    do_test("Wed, 1990-03-28T04:47:24", 638599644);
    do_test("Thu, 2034-03-30T18:44:51", 2027357091);
    do_test("Sun, 2022-01-09T21:41:51", 1641764511);
    do_test("Fri, 2018-04-13T17:03:50", 1523639030);
    do_test("Thu, 1973-08-30T10:11:33", 115553493);
    do_test("Fri, 2005-05-27T19:45:47", 1117223147);
    do_test("Sat, 1955-03-26T20:47:45", -466053135);
}

/// Days since 1970-01-01 of a Gregorian date, for any year. The month is
/// from 1 to 12; the day may be past either end of it.
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Counts from March, so the leap day is at the end of the year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468
}

/// The inverse of [timestamp_to_calendar_date], 64-bit. As for `mktime`,
/// fields past their ends carry over (month 12 is next January).
pub fn calendar_date_to_timestamp(tm: tm) -> i64 {
    let month = i64::from(tm.tm_mon);
    let year = i64::from(tm.tm_year) + 1900 + month.div_euclid(12);
    let days = days_from_civil(year, month.rem_euclid(12) + 1, tm.tm_mday.into());
    days * 86400 + i64::from(tm.tm_hour) * 3600 + i64::from(tm.tm_min) * 60 + i64::from(tm.tm_sec)
}

#[cfg(test)]
#[test]
fn test_calendar_date_to_timestamp() {
    fn do_roundtrip_test(timestamp: i64) {
        let tm_struct = timestamp_to_calendar_date(timestamp);
        let roundtripped = calendar_date_to_timestamp(tm_struct);
        assert_eq!(
            roundtripped, timestamp,
            "Roundtrip failed: original={timestamp}, after converting to tm and back={roundtripped}"
        );
    }

    let test_timestamps = [
        1140398872,   // Mon, 2006-02-20T01:27:52
        2113022454,   // Tue, 2036-12-16T06:40:54
        -1509557849,  // Thu, 1922-03-02T06:22:31
        648910963,    // Wed, 1990-07-25T13:02:43
        -1799896627,  // Wed, 1912-12-18T20:42:53
        638599644,    // Wed, 1990-03-28T04:47:24
        2027357091,   // Thu, 2034-03-30T18:44:51
        1641764511,   // Sun, 2022-01-09T21:41:51
        1523639030,   // Fri, 2018-04-13T17:03:50
        115553493,    // Thu, 1973-08-30T10:11:33
        1117223147,   // Fri, 2005-05-27T19:45:47
        -466053135,   // Sat, 1955-03-26T20:47:45
        2147483648,   // Tue, 2038-01-19T03:14:08, past 32 bits
        4102444800,   // Fri, 2100-01-01T00:00:00
        253402300799, // Fri, 9999-12-31T23:59:59
        -62135596800, // Mon, 0001-01-01T00:00:00
    ];

    for &timestamp in &test_timestamps {
        do_roundtrip_test(timestamp);
    }
}

#[cfg(test)]
#[test]
fn test_calendar_date_to_timestamp_known_dates() {
    // 1970-01-01T00:00:00 UTC
    let tm_epoch = tm {
        tm_year: 1970 - 1900,
        tm_mon: 0, // January
        tm_mday: 1,
        tm_hour: 0,
        tm_min: 0,
        tm_sec: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: Ptr::null(),
    };
    assert_eq!(calendar_date_to_timestamp(tm_epoch), 0);

    // 1970-01-02T00:00:00 UTC
    let tm_next_day = tm {
        tm_year: 1970 - 1900,
        tm_mon: 0, // January
        tm_mday: 2,
        tm_hour: 0,
        tm_min: 0,
        tm_sec: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: Ptr::null(),
    };
    assert_eq!(calendar_date_to_timestamp(tm_next_day), 86400);

    // 1972-03-01T00:00:00 UTC (a leap year)
    let tm_leap = tm {
        tm_year: 1972 - 1900,
        tm_mon: 2, // March
        tm_mday: 1,
        tm_hour: 0,
        tm_min: 0,
        tm_sec: 0,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: Ptr::null(),
    };
    assert_eq!(calendar_date_to_timestamp(tm_leap), 68256000);

    // 1955-03-26T20:47:45
    let tm_before_epoch = tm {
        tm_year: 1955 - 1900,
        tm_mon: 2, // March
        tm_mday: 26,
        tm_hour: 20,
        tm_min: 47,
        tm_sec: 45,
        tm_wday: 0,
        tm_yday: 0,
        tm_isdst: 0,
        tm_gmtoff: 0,
        tm_zone: Ptr::null(),
    };
    assert_eq!(calendar_date_to_timestamp(tm_before_epoch), -466053135);
}

fn gmtime_r(env: &mut Environment, timestamp: ConstPtr<time_t>, res: MutPtr<tm>) -> MutPtr<tm> {
    let timestamp = env.mem.read(timestamp);
    let calendar_date = timestamp_to_calendar_date(timestamp.into());
    env.mem.write(res, calendar_date);
    res
}
fn gmtime(env: &mut Environment, timestamp: ConstPtr<time_t>) -> MutPtr<tm> {
    let tmp = *env
        .libc_state
        .time
        .gmtime_tmp
        .get_or_insert_with(|| env.mem.alloc(guest_size_of::<tm>()).cast());
    gmtime_r(env, timestamp, tmp)
}

fn localtime_r(env: &mut Environment, timestamp: ConstPtr<time_t>, res: MutPtr<tm>) -> MutPtr<tm> {
    let timestamp = env.mem.read(timestamp);
    let calendar_date = local_calendar_date(env, timestamp);
    env.mem.write(res, calendar_date);
    res
}
fn local_calendar_date(env: &mut Environment, timestamp: time_t) -> tm {
    let (offset, is_dst, name) = host_local_time(timestamp.into());
    let local = i64::from(timestamp) + i64::from(offset);
    let mut calendar_date = timestamp_to_calendar_date(local);
    calendar_date.tm_isdst = is_dst.into();
    calendar_date.tm_gmtoff = offset;
    calendar_date.tm_zone = zone_name(env, name);
    calendar_date
}
/// C's fixed format, e.g. "Thu Nov 26 16:53:00 2026\n".
fn asctime(env: &mut Environment, time: ConstPtr<tm>) -> MutPtr<u8> {
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let t = env.mem.read(time);
    let text = format!(
        "{} {}{:3} {:02}:{:02}:{:02} {}\n",
        DAYS.get(t.tm_wday as usize).unwrap_or(&"???"),
        MONTHS.get(t.tm_mon as usize).unwrap_or(&"???"),
        { t.tm_mday },
        { t.tm_hour },
        { t.tm_min },
        { t.tm_sec },
        1900 + t.tm_year,
    );
    // 26 bytes is enough for any year up to 9999, as the standard assumes.
    let tmp = *env
        .libc_state
        .time
        .asctime_tmp
        .get_or_insert_with(|| env.mem.alloc(64).cast());
    let bytes = &text.as_bytes()[..text.len().min(63)];
    env.mem
        .bytes_at_mut(tmp, bytes.len() as GuestUSize)
        .copy_from_slice(bytes);
    env.mem.write(tmp + bytes.len() as GuestUSize, b'\0');
    tmp
}
fn ctime(env: &mut Environment, timestamp: ConstPtr<time_t>) -> MutPtr<u8> {
    let time = localtime(env, timestamp);
    asctime(env, time.cast_const())
}

fn localtime(env: &mut Environment, timestamp: ConstPtr<time_t>) -> MutPtr<tm> {
    // This doesn't have to be a unique temporary, gmtime and localtime are
    // allowed to share it.
    let tmp = *env
        .libc_state
        .time
        .gmtime_tmp
        .get_or_insert_with(|| env.mem.alloc(guest_size_of::<tm>()).cast());
    localtime_r(env, timestamp, tmp)
}

/// A guest copy of a time zone abbreviation, made once.
fn zone_name(env: &mut Environment, name: String) -> ConstPtr<u8> {
    if let Some(&ptr) = env.libc_state.time.zone_names.get(&name) {
        return ptr;
    }
    let ptr = env.mem.alloc_and_write_cstr(name.as_bytes()).cast_const();
    env.libc_state.time.zone_names.insert(name, ptr);
    ptr
}

fn mktime(env: &mut Environment, tm: MutPtr<tm>) -> time_t {
    let tm_value = env.mem.read(tm);
    let res = local_to_timestamp(calendar_date_to_timestamp(tm_value));
    // Past 2038 (or before 1901), as on iOS.
    let res = res.try_into().unwrap_or_else(|_| {
        set_errno(env, EOVERFLOW);
        -1
    });
    // Normalized, with the weekday, day of the year and offset filled in.
    if res != -1 {
        let calendar_date = local_calendar_date(env, res);
        env.mem.write(tm, calendar_date);
    }
    log_dbg!("mktime({:?}) => {}", tm_value, res);
    res
}

/// A local time on the device, counted like a timestamp, as a timestamp:
/// the offset at that moment, checked again in case the guess crossed a
/// daylight saving change.
pub fn local_to_timestamp(local: i64) -> i64 {
    let guess = local - i64::from(host_local_time(local).0);
    local - i64::from(host_local_time(guess).0)
}

// sys/time.h (POSIX)

#[allow(non_camel_case_types)]
type suseconds_t = i32;

#[allow(non_camel_case_types)]
#[derive(Debug)]
#[repr(C, packed)]
pub(super) struct timeval {
    pub(super) tv_sec: time_t,
    pub(super) tv_usec: suseconds_t,
}
unsafe impl SafeRead for timeval {}

#[allow(non_camel_case_types)]
#[derive(Copy, Clone, Debug, Default)]
#[repr(C, packed)]
pub struct timespec {
    pub tv_sec: time_t,
    pub tv_nsec: i32,
}
unsafe impl SafeRead for timespec {}

#[allow(non_camel_case_types)]
#[repr(C, packed)]
struct timezone {
    tz_minuteswest: i32,
    tz_dsttime: i32,
}
unsafe impl SafeRead for timezone {}

fn gettimeofday(
    env: &mut Environment,
    timeval_ptr: MutPtr<timeval>,
    timezone_ptr: MutPtr<timezone>,
) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    if !timezone_ptr.is_null() {
        let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let (offset, is_dst, _) = host_local_time(now.unwrap().as_secs() as i64);
        env.mem.write(
            timezone_ptr,
            timezone {
                tz_minuteswest: -offset / 60,
                tz_dsttime: is_dst.into(),
            },
        );
    }

    if timeval_ptr.is_null() {
        return 0; // success
    }

    let time = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap();

    let time_s_64: u64 = time.as_secs();
    let tv_sec = time_s_64 as time_t;
    if time_s_64 != tv_sec as u64 {
        log_once!("Warning: [gettimeofday] system clock is beyond Y2K38 and might confuse the app");
    }
    let tv_usec: suseconds_t = time.subsec_micros().try_into().unwrap();

    env.mem.write(timeval_ptr, timeval { tv_sec, tv_usec });

    0 // success
}

fn nanosleep(env: &mut Environment, rqtp: ConstPtr<timespec>, _rmtp: MutPtr<timespec>) -> i32 {
    // TODO: handle errno properly
    set_errno(env, 0);

    let t = env.mem.read(rqtp);
    let tv_sec = t.tv_sec;
    let tv_nsec = t.tv_nsec;
    log_dbg!("nanosleep {} {}", tv_sec, tv_nsec);
    let total_sleep = Duration::from_secs(tv_sec.try_into().unwrap())
        + Duration::from_nanos(tv_nsec.try_into().unwrap());
    testcancel(env);
    env.sleep(total_sleep);
    testcancel(env);
    0 // success
}

fn strptime(
    env: &mut Environment,
    buffer: ConstPtr<u8>,
    format: ConstPtr<u8>,
    time_ptr: MutPtr<tm>,
) -> MutPtr<u8> {
    log_dbg!(
        "strptime({:?}, {:?})",
        env.mem.cstr_at_utf8(buffer),
        env.mem.cstr_at_utf8(format)
    );

    let mut time_val = env.mem.read(time_ptr);

    let mut conversation_failed = false;
    let mut buffer_char_idx = 0;
    let mut format_char_idx = 0;
    loop {
        let c = env.mem.read(format + format_char_idx);
        format_char_idx += 1;

        if c == b'\0' {
            break;
        }
        if c != b'%' {
            let mut cc = env.mem.read(buffer + buffer_char_idx);
            if isspace(env, format + format_char_idx - 1) {
                // "All ordinary characters are matched exactly with the buffer
                // , where white space in the format string will match any
                // amount of white space in the buffer."
                while isspace_inner(cc) {
                    buffer_char_idx += 1;
                    cc = env.mem.read(buffer + buffer_char_idx);
                }
                continue;
            }
            if c != cc {
                conversation_failed = true;
                break;
            }
            buffer_char_idx += 1;
            continue;
        }

        let specifier = env.mem.read(format + format_char_idx);
        format_char_idx += 1;

        let mut parse_2_digits = |range: Range<i32>| -> Result<i32, ()> {
            let mut num: i32 = 0;
            let mut chars_count = 0;
            while let c @ b'0'..=b'9' = env.mem.read(buffer + buffer_char_idx) {
                if chars_count >= 2 {
                    break;
                }
                num = num * 10 + (c - b'0') as i32;
                buffer_char_idx += 1;
                chars_count += 1;
            }
            if chars_count != 2 {
                Err(())
            } else {
                assert!(range.contains(&num));
                Ok(num)
            }
        };

        match specifier {
            b'H' => match parse_2_digits(0..24) {
                Ok(hour) => {
                    time_val.tm_hour = hour;
                }
                Err(_) => {
                    conversation_failed = true;
                    break;
                }
            },
            b'M' => match parse_2_digits(0..60) {
                Ok(minute) => {
                    time_val.tm_min = minute;
                }
                Err(_) => {
                    conversation_failed = true;
                    break;
                }
            },
            b'S' => match parse_2_digits(0..61) {
                Ok(second) => {
                    time_val.tm_sec = second;
                }
                Err(_) => {
                    conversation_failed = true;
                    break;
                }
            },
            _ => unimplemented!(
                "Format character '{}'. Formatted up to index {}",
                specifier as char,
                format_char_idx
            ),
        }
    }

    env.mem.write(time_ptr, time_val);

    if conversation_failed {
        Ptr::null()
    } else {
        (buffer + buffer_char_idx).cast_mut()
    }
}

pub fn strftime(
    env: &mut Environment,
    s: MutPtr<u8>,
    max_size: GuestUSize,
    format: ConstPtr<u8>,
    time_ptr: ConstPtr<tm>,
) -> GuestUSize {
    log_dbg!(
        "strftime({:?}, {}, {:?}, {:?})",
        s,
        max_size,
        env.mem.cstr_at_utf8(format),
        time_ptr
    );

    // TODO: support other locales
    let ctype_locale = setlocale(env, LC_CTYPE, Ptr::null());
    assert!(is_single_byte_locale(env, ctype_locale));

    let time_val = env.mem.read(time_ptr);

    let mut res = Vec::<u8>::new();

    let mut format_char_idx = 0;
    loop {
        let c = env.mem.read(format + format_char_idx);
        format_char_idx += 1;

        if c == b'\0' {
            break;
        }
        if c != b'%' {
            res.push(c);
            continue;
        }

        let specifier = env.mem.read(format + format_char_idx);
        format_char_idx += 1;

        match specifier {
            b'm' => {
                let month = time_val.tm_mon + 1;
                assert!((1..=12).contains(&month));
                let formatted_month = format!("{:02}", month);
                res.extend_from_slice(formatted_month.as_bytes());
            }
            b'd' => {
                let day = time_val.tm_mday; // from 1
                assert!((1..=31).contains(&day));
                let formatted_day = format!("{:02}", day);
                res.extend_from_slice(formatted_day.as_bytes());
            }
            b'H' => {
                let hour = time_val.tm_hour;
                assert!((0..24).contains(&hour));
                let formatted_hour = format!("{:02}", hour);
                res.extend_from_slice(formatted_hour.as_bytes());
            }
            b'M' => {
                let minute = time_val.tm_min;
                assert!((0..60).contains(&minute));
                let formatted_minute = format!("{:02}", minute);
                res.extend_from_slice(formatted_minute.as_bytes());
            }
            b'I' => {
                let hour12 = time_val.tm_hour % 12;
                let hour = if hour12 == 0 { 12 } else { hour12 };
                assert!((1..=12).contains(&hour));
                let formatted_hour = format!("{:02}", hour);
                res.extend_from_slice(formatted_hour.as_bytes());
            }
            b'p' => {
                let hour = time_val.tm_hour;
                let formatted = if hour < 12 { "AM" } else { "PM" };
                res.extend_from_slice(formatted.as_bytes());
            }
            b'a' => {
                let wday = time_val.tm_wday;
                assert!((0..7).contains(&wday));
                let wday_str = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][wday as usize];
                res.extend_from_slice(wday_str.as_bytes());
            }
            b'b' => {
                let mon = time_val.tm_mon;
                assert!((0..12).contains(&mon));
                let mon_str = [
                    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov",
                    "Dec",
                ][mon as usize];
                res.extend_from_slice(mon_str.as_bytes());
            }
            b'Y' => {
                let year = time_val.tm_year + 1900;
                assert!((0..=9999).contains(&year)); // TODO
                let formatted_year = format!("{}", year);
                res.extend_from_slice(formatted_year.as_bytes());
            }
            b'S' => {
                let seconds = time_val.tm_sec;
                assert!((0..=60).contains(&seconds));
                let formatted_seconds = format!("{:02}", seconds);
                res.extend_from_slice(formatted_seconds.as_bytes());
            }
            b'Z' => {
                // From localtime, else the zone now.
                if !time_val.tm_zone.is_null() {
                    res.extend_from_slice(env.mem.cstr_at(time_val.tm_zone));
                } else {
                    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
                    let name = host_local_time(now.unwrap().as_secs() as i64).2;
                    res.extend_from_slice(name.as_bytes());
                }
            }
            b'#' => {
                // macOS seems to skip that completly
                res.extend_from_slice(b"#");
            }
            _ => unimplemented!(
                "Format character '{}'. Formatted up to index {}",
                specifier as char,
                format_char_idx
            ),
        }
    }

    if res.len() >= max_size as usize {
        return 0;
    }

    let middle = if ((max_size - 1) as usize) < res.len() {
        &res[..(max_size - 1) as usize]
    } else {
        &res[..]
    };

    let dest_slice = env.mem.bytes_at_mut(s, max_size);
    for (i, &byte) in middle.iter().chain(b"\0".iter()).enumerate() {
        dest_slice[i] = byte;
    }

    res.len().try_into().unwrap()
}

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(clock()),
    export_c_func!(time(_)),
    export_c_func!(tzset()),
    export_c_func!(gmtime_r(_, _)),
    export_c_func!(gmtime(_)),
    export_c_func!(mktime(_)),
    export_c_func!(localtime_r(_, _)),
    export_c_func!(localtime(_)),
    export_c_func!(asctime(_)),
    export_c_func!(ctime(_)),
    export_c_func!(gettimeofday(_, _)),
    export_c_func!(nanosleep(_, _)),
    export_c_func!(strptime(_, _, _)),
    export_c_func!(strftime(_, _, _, _)),
];
