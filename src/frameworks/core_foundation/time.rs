/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! Time things including `CFAbsoluteTime`.

use crate::abi::GuestArg;
use crate::dyld::{export_c_func, ConstantExports, FunctionExports, HostConstant};
use crate::frameworks::core_foundation::{CFOptionFlags, CFTypeRef};
use crate::frameworks::foundation::{NSInteger, NSTimeInterval};
use crate::libc::time::timestamp_to_calendar_date;
use crate::mem::SafeRead;
use crate::objc::{id, msg, msg_class, retain};
use crate::{impl_GuestRet_for_large_struct, Environment};
use std::ops::Add;
use std::time::{Duration, SystemTime};

/// Seconds between Unix and Apple's epochs
pub const SECS_FROM_UNIX_TO_APPLE_EPOCHS: u64 = 978_307_200;

/// The absolute reference date is 1 Jan 2001 00:00:00 GMT
pub fn apple_epoch() -> SystemTime {
    SystemTime::UNIX_EPOCH.add(Duration::from_secs(SECS_FROM_UNIX_TO_APPLE_EPOCHS))
}

pub type CFTimeInterval = NSTimeInterval;
pub type CFAbsoluteTime = CFTimeInterval;

#[derive(Copy, Clone, Debug, PartialEq)]
#[repr(C, packed)]
pub struct CFGregorianDate {
    pub year: i32,    // SInt32
    pub month: i8,    // SInt8
    pub day: i8,      // SInt8
    pub hours: i8,    // SInt8
    pub minutes: i8,  // SInt8
    pub seconds: f64, // double
}
unsafe impl SafeRead for CFGregorianDate {}
impl_GuestRet_for_large_struct!(CFGregorianDate);
impl GuestArg for CFGregorianDate {
    // The year, then month, day, hours and minutes in one word, then seconds.
    const REG_COUNT: usize = 4;

    fn from_regs(regs: &[u32]) -> Self {
        let [month, day, hours, minutes] = regs[1].to_le_bytes().map(|b| b as i8);
        CFGregorianDate {
            year: GuestArg::from_regs(&regs[0..1]),
            month,
            day,
            hours,
            minutes,
            seconds: GuestArg::from_regs(&regs[2..4]),
        }
    }
    fn to_regs(self, regs: &mut [u32]) {
        self.year.to_regs(&mut regs[0..1]);
        regs[1] =
            u32::from_le_bytes([self.month, self.day, self.hours, self.minutes].map(|b| b as u8));
        self.seconds.to_regs(&mut regs[2..4]);
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
#[repr(C, packed)]
pub struct CFGregorianUnits {
    pub years: i32,   // SInt32
    pub months: i32,  // SInt32
    pub days: i32,    // SInt32
    pub hours: i32,   // SInt32
    pub minutes: i32, // SInt32
    pub seconds: f64, // double
}
unsafe impl SafeRead for CFGregorianUnits {}
impl_GuestRet_for_large_struct!(CFGregorianUnits);
impl GuestArg for CFGregorianUnits {
    const REG_COUNT: usize = 7;

    fn from_regs(regs: &[u32]) -> Self {
        CFGregorianUnits {
            years: GuestArg::from_regs(&regs[0..1]),
            months: GuestArg::from_regs(&regs[1..2]),
            days: GuestArg::from_regs(&regs[2..3]),
            hours: GuestArg::from_regs(&regs[3..4]),
            minutes: GuestArg::from_regs(&regs[4..5]),
            seconds: GuestArg::from_regs(&regs[5..7]),
        }
    }
    fn to_regs(self, regs: &mut [u32]) {
        self.years.to_regs(&mut regs[0..1]);
        self.months.to_regs(&mut regs[1..2]);
        self.days.to_regs(&mut regs[2..3]);
        self.hours.to_regs(&mut regs[3..4]);
        self.minutes.to_regs(&mut regs[4..5]);
        self.seconds.to_regs(&mut regs[5..7]);
    }
}

/// Absolute time is measured in seconds relative to the absolute reference date
/// of Jan 1 2001 00:00:00 GMT.
fn CFAbsoluteTimeGetCurrent(_env: &mut Environment) -> CFAbsoluteTime {
    SystemTime::now()
        .duration_since(apple_epoch())
        .unwrap()
        .as_secs_f64()
}

type CFTimeZoneRef = CFTypeRef;

/// Toll-free bridged to `NSTimeZone`'s.
fn CFTimeZoneCopySystem(env: &mut Environment) -> CFTimeZoneRef {
    let time_zone: id = msg_class![env; NSTimeZone systemTimeZone];
    retain(env, time_zone)
}

/// A time zone's offset at an absolute time. A NULL time zone is GMT.
fn offset_at(env: &mut Environment, tz: CFTimeZoneRef, at: CFAbsoluteTime) -> CFAbsoluteTime {
    if tz.is_null() {
        return 0.0;
    }
    let date: id = msg_class![env; NSDate dateWithTimeIntervalSinceReferenceDate:at];
    let offset: NSInteger = msg![env; tz secondsFromGMTForDate:date];
    offset as CFAbsoluteTime
}
/// An absolute time as local time in a time zone, counted the same way.
fn local_time(env: &mut Environment, tz: CFTimeZoneRef, at: CFAbsoluteTime) -> CFAbsoluteTime {
    at + offset_at(env, tz, at)
}
/// The inverse of [local_time]: the offset is checked again in case the
/// guess crossed a daylight saving change, as for `mktime()`.
fn absolute_time(
    env: &mut Environment,
    tz: CFTimeZoneRef,
    local: CFAbsoluteTime,
) -> CFAbsoluteTime {
    let guess = local - offset_at(env, tz, local);
    local - offset_at(env, tz, guess)
}

pub fn CFAbsoluteTimeGetGregorianDate(
    env: &mut Environment,
    at: CFAbsoluteTime,
    tz: CFTimeZoneRef,
) -> CFGregorianDate {
    // Any date, before 2001 or past 2038.
    let at = local_time(env, tz, at);
    let whole = at.floor();
    let tm = timestamp_to_calendar_date(whole as i64 + SECS_FROM_UNIX_TO_APPLE_EPOCHS as i64);
    CFGregorianDate {
        year: 1900 + tm.tm_year,
        month: (tm.tm_mon + 1) as i8,
        day: tm.tm_mday as i8,
        hours: tm.tm_hour as i8,
        minutes: tm.tm_min as i8,
        seconds: f64::from(tm.tm_sec) + (at - whole),
    }
}

/// 1 for Monday to 7 for Sunday. The reference date was a Monday.
fn CFAbsoluteTimeGetDayOfWeek(env: &mut Environment, at: CFAbsoluteTime, tz: CFTimeZoneRef) -> i32 {
    let days = (local_time(env, tz, at) / DAY_SECONDS).floor() as i64;
    days.rem_euclid(7) as i32 + 1
}

const DAY_SECONDS: f64 = 86400.0;
/// Days from 1970-01-01 to the absolute reference date.
const DAYS_FROM_UNIX_TO_APPLE_EPOCHS: i64 = 11323;

/// Days since the absolute reference date of a Gregorian date. A month of 13
/// is January of the next year.
fn days_from_date(year: i64, month: i64, day: i64) -> i64 {
    // Counts from March, so the leap day is at the end of the year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era - 719468 - DAYS_FROM_UNIX_TO_APPLE_EPOCHS
}

/// The Gregorian (year, month, day) of a day since the absolute reference
/// date. The inverse of [days_from_date].
fn date_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + DAYS_FROM_UNIX_TO_APPLE_EPOCHS + 719468;
    let era = days.div_euclid(146097);
    let day_of_era = days - era * 146097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = (month_from_march + 2) % 12 + 1;
    let year = year_of_era + era * 400 + (month <= 2) as i64;
    (year, month, day)
}

fn CFGregorianDateGetAbsoluteTime(
    env: &mut Environment,
    date: CFGregorianDate,
    tz: CFTimeZoneRef,
) -> CFAbsoluteTime {
    let local = gregorian_date_to_absolute_time(date);
    absolute_time(env, tz, local)
}

pub fn gregorian_date_to_absolute_time(date: CFGregorianDate) -> CFAbsoluteTime {
    let CFGregorianDate {
        year,
        month,
        day,
        hours,
        minutes,
        seconds,
    } = date;
    let days = days_from_date(year.into(), month.into(), day.into());
    days as f64 * DAY_SECONDS + f64::from(hours) * 3600.0 + f64::from(minutes) * 60.0 + seconds
}

// Worked out in the time zone's local time.
fn CFAbsoluteTimeAddGregorianUnits(
    env: &mut Environment,
    at: CFAbsoluteTime,
    tz: CFTimeZoneRef,
    units: CFGregorianUnits,
) -> CFAbsoluteTime {
    let local = add_gregorian_units(local_time(env, tz, at), units);
    absolute_time(env, tz, local)
}

/// Like Apple's: years and months move the date, keeping the time of day and
/// clamping the day to the new month's length. The rest are added as seconds.
fn add_gregorian_units(at: CFAbsoluteTime, units: CFGregorianUnits) -> CFAbsoluteTime {
    let days = (at / DAY_SECONDS).floor();
    let time_of_day = at - days * DAY_SECONDS;
    let (year, month, day) = date_from_days(days as i64);
    let months = year * 12 + month - 1 + i64::from(units.years) * 12 + i64::from(units.months);
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    let month_days = days_from_date(year, month + 1, 1) - days_from_date(year, month, 1);
    let days = days_from_date(year, month, day.min(month_days));
    days as f64 * DAY_SECONDS
        + time_of_day
        + f64::from(units.days) * DAY_SECONDS
        + f64::from(units.hours) * 3600.0
        + f64::from(units.minutes) * 60.0
        + units.seconds
}

const kCFGregorianUnitsYears: CFOptionFlags = 1 << 0;
const kCFGregorianUnitsMonths: CFOptionFlags = 1 << 1;
const kCFGregorianUnitsDays: CFOptionFlags = 1 << 2;
const kCFGregorianUnitsHours: CFOptionFlags = 1 << 3;
const kCFGregorianUnitsMinutes: CFOptionFlags = 1 << 4;
const kCFGregorianUnitsSeconds: CFOptionFlags = 1 << 5;

// Worked out in the time zone's local time.
fn CFAbsoluteTimeGetDifferenceAsGregorianUnits(
    env: &mut Environment,
    at1: CFAbsoluteTime,
    at2: CFAbsoluteTime,
    tz: CFTimeZoneRef,
    unit_flags: CFOptionFlags,
) -> CFGregorianUnits {
    let (at1, at2) = (local_time(env, tz, at1), local_time(env, tz, at2));
    difference_as_gregorian_units(at1, at2, unit_flags)
}

/// The units that, added to `at2`, give `at1`, using only the units asked
/// for. Each is counted whole, largest first; seconds take what's left.
fn difference_as_gregorian_units(
    at1: CFAbsoluteTime,
    at2: CFAbsoluteTime,
    unit_flags: CFOptionFlags,
) -> CFGregorianUnits {
    let mut units = CFGregorianUnits {
        years: 0,
        months: 0,
        days: 0,
        hours: 0,
        minutes: 0,
        seconds: 0.0,
    };
    let sign = if at1 < at2 { -1 } else { 1 };
    let fits = |units: CFGregorianUnits| {
        let at = add_gregorian_units(at2, units);
        if sign > 0 {
            at <= at1
        } else {
            at >= at1
        }
    };
    // Years and months vary in length, so count them by adding.
    if unit_flags & kCFGregorianUnitsYears != 0 {
        while fits(CFGregorianUnits {
            years: units.years + sign,
            ..units
        }) {
            units.years += sign;
        }
    }
    if unit_flags & kCFGregorianUnitsMonths != 0 {
        while fits(CFGregorianUnits {
            months: units.months + sign,
            ..units
        }) {
            units.months += sign;
        }
    }
    let mut rest = at1 - add_gregorian_units(at2, units);
    let mut count = |flag, unit_seconds: f64| {
        if unit_flags & flag == 0 {
            return 0;
        }
        let count = (rest / unit_seconds).trunc();
        rest -= count * unit_seconds;
        count as i32
    };
    units.days = count(kCFGregorianUnitsDays, DAY_SECONDS);
    units.hours = count(kCFGregorianUnitsHours, 3600.0);
    units.minutes = count(kCFGregorianUnitsMinutes, 60.0);
    if unit_flags & kCFGregorianUnitsSeconds != 0 {
        units.seconds = rest;
    }
    units
}

pub const CONSTANTS: ConstantExports = &[(
    "_kCFAbsoluteTimeIntervalSince1970",
    HostConstant::Custom(|env| {
        env.mem
            .alloc_and_write(SECS_FROM_UNIX_TO_APPLE_EPOCHS as CFTimeInterval)
            .cast_void()
            .cast_const()
    }),
)];

pub const FUNCTIONS: FunctionExports = &[
    export_c_func!(CFAbsoluteTimeGetCurrent()),
    export_c_func!(CFTimeZoneCopySystem()),
    export_c_func!(CFAbsoluteTimeGetGregorianDate(_, _)),
    export_c_func!(CFAbsoluteTimeGetDayOfWeek(_, _)),
    export_c_func!(CFAbsoluteTimeAddGregorianUnits(_, _, _)),
    export_c_func!(CFGregorianDateGetAbsoluteTime(_, _)),
    export_c_func!(CFAbsoluteTimeGetDifferenceAsGregorianUnits(_, _, _, _)),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: i64, month: i64, day: i64) -> CFAbsoluteTime {
        days_from_date(year, month, day) as f64 * DAY_SECONDS
    }

    #[test]
    fn test_days_from_date() {
        assert_eq!(days_from_date(2001, 1, 1), 0);
        assert_eq!(days_from_date(2000, 12, 31), -1);
        assert_eq!(days_from_date(2001, 13, 1), 365);
        assert_eq!(days_from_date(2004, 3, 1) - days_from_date(2004, 2, 1), 29);
        for days in -800_000..800_000 {
            let (year, month, day) = date_from_days(days);
            assert_eq!(days_from_date(year, month, day), days);
        }
    }

    #[test]
    fn test_gregorian_date_to_absolute_time() {
        let date = |year, month, day, hours, minutes, seconds| CFGregorianDate {
            year,
            month,
            day,
            hours,
            minutes,
            seconds,
        };
        assert_eq!(
            gregorian_date_to_absolute_time(date(2001, 1, 1, 0, 0, 0.0)),
            0.0
        );
        assert_eq!(
            gregorian_date_to_absolute_time(date(2026, 10, 25, 13, 5, 9.5)),
            at(2026, 10, 25) + 13.0 * 3600.0 + 5.0 * 60.0 + 9.5
        );
        // Past 2038, where a 32-bit time_t would overflow.
        assert_eq!(
            gregorian_date_to_absolute_time(date(2057, 10, 13, 0, 0, 0.0)),
            at(2057, 10, 13)
        );
        // Passed in four registers, as the game did.
        let regs = [0x7ea, 0x190a, 0, 0];
        assert_eq!(
            CFGregorianDate::from_regs(&regs),
            date(2026, 10, 25, 0, 0, 0.0)
        );
        let mut out = [0; 4];
        CFGregorianDate::from_regs(&regs).to_regs(&mut out);
        assert_eq!(out, regs);
    }

    #[test]
    fn test_add_gregorian_units() {
        let add = |at, years, months, days, seconds| {
            let units = CFGregorianUnits {
                years,
                months,
                days,
                hours: 0,
                minutes: 0,
                seconds,
            };
            add_gregorian_units(at, units)
        };
        assert_eq!(add(at(2026, 10, 13), 31, 0, 0, 0.0), at(2057, 10, 13));
        assert_eq!(add(at(2001, 1, 31), 0, 1, 0, 0.0), at(2001, 2, 28));
        assert_eq!(add(at(2004, 2, 29), 1, 0, 0, 0.0), at(2005, 2, 28));
        assert_eq!(add(at(2001, 3, 1), 0, -14, 0, 0.0), at(2000, 1, 1));
        assert_eq!(add(at(2001, 12, 31), 0, 0, 1, 0.0), at(2002, 1, 1));
        assert_eq!(
            add(at(2001, 1, 1) + 5.5, 0, 1, 0, 1.0),
            at(2001, 2, 1) + 6.5
        );
    }

    #[test]
    fn test_difference_as_gregorian_units() {
        let units = |years, months, days, hours, minutes, seconds| CFGregorianUnits {
            years,
            months,
            days,
            hours,
            minutes,
            seconds,
        };
        let all = 0x3f;
        let diff = difference_as_gregorian_units;
        assert_eq!(
            diff(at(2026, 10, 29) + 3725.5, at(1995, 10, 30), all),
            units(30, 11, 29, 1, 2, 5.5)
        );
        assert_eq!(
            diff(at(1995, 10, 30), at(2026, 10, 29) + 3725.5, all),
            units(-30, -11, -30, -1, -2, -5.5)
        );
        // Only days: the whole difference is counted in days.
        assert_eq!(
            diff(at(2002, 1, 1) + 60.0, at(2001, 1, 1), 1 << 2),
            units(0, 0, 365, 0, 0, 0.0)
        );
        // Months clamp the day, as when adding them.
        assert_eq!(
            diff(at(2001, 2, 28), at(2001, 1, 31), all),
            units(0, 1, 0, 0, 0, 0.0)
        );
        // Each result added back gives the first time.
        let (at1, at2) = (at(2057, 3, 1) + 0.25, at(2004, 2, 29));
        assert_eq!(add_gregorian_units(at2, diff(at1, at2, all)), at1);
    }
}
