/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSDateFormatter`.
//!
//! Resources:
//! - Apple's [Introduction to Data Formatting Programming Guide For Cocoa](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/DataFormatting/DataFormatting.html)
//! - [Unicode Technical Standard #35](https://unicode.org/reports/tr35/tr35-10.html#Date_Format_Patterns)

use crate::frameworks::core_foundation::time::{
    gregorian_date_to_absolute_time, CFAbsoluteTimeGetGregorianDate, CFGregorianDate,
};
use crate::frameworks::foundation::{ns_string, NSInteger, NSTimeInterval, NSUInteger};
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, retain, ClassExports, HostObject,
    NSZonePtr,
};
use crate::Environment;

type NSDateFormatterStyle = NSUInteger;

struct NSDateFormatterHostObject {
    date_format: Option<id>,
    date_style: NSDateFormatterStyle,
    time_style: NSDateFormatterStyle,
    /// `NSTimeZone*`, or nil for the default time zone.
    time_zone: id,
}
impl HostObject for NSDateFormatterHostObject {}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSDateFormatter: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::new(NSDateFormatterHostObject {
        date_format: None,
        date_style: 0,
        time_style: 0,
        time_zone: nil,
    });
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (())setDateFormat:(id)format { // NSString *
    let date_format: id = msg![env; format copy];
    env.objc.borrow_mut::<NSDateFormatterHostObject>(this).date_format = Some(date_format);
}

// iPhone OS only has the 10.4 behavior (Unicode patterns), which is ours.
- (())setFormatterBehavior:(NSUInteger)_behavior {
}

- (())setLocale:(id)locale {
    let identifier: id = msg![env; locale localeIdentifier];
    let identifier = ns_string::to_rust_string(env, identifier);
    if !identifier.starts_with("en") {
        log!("TODO: dates are formatted in English, not for {:?}", identifier);
    }
}

- (id)timeZone {
    let time_zone = env.objc.borrow::<NSDateFormatterHostObject>(this).time_zone;
    if time_zone != nil {
        return time_zone;
    }
    msg_class![env; NSTimeZone defaultTimeZone]
}
- (())setTimeZone:(id)time_zone {
    retain(env, time_zone);
    let host_object = env.objc.borrow_mut::<NSDateFormatterHostObject>(this);
    let old = std::mem::replace(&mut host_object.time_zone, time_zone);
    release(env, old);
}

- (())dealloc {
    let &NSDateFormatterHostObject {
        date_format, time_zone, ..
    } = env.objc.borrow(this);
    if let Some(date_format) = date_format {
        release(env, date_format);
    }
    release(env, time_zone);
    env.objc.dealloc_object(this, &mut env.mem)
}

// Setting a style replaces the format, as in Cocoa.
- (())setDateStyle:(NSDateFormatterStyle)style {
    env.objc.borrow_mut::<NSDateFormatterHostObject>(this).date_style = style;
    set_format_from_styles(env, this);
}
- (())setTimeStyle:(NSDateFormatterStyle)style {
    env.objc.borrow_mut::<NSDateFormatterHostObject>(this).time_style = style;
    set_format_from_styles(env, this);
}

- (id)stringFromDate:(id)date {
    let &NSDateFormatterHostObject {
        date_format, ..
    } = env.objc.borrow(this);
    let format = ns_string::to_rust_string(env, date_format.unwrap()).to_string();
    log_dbg!("date_format before: {:?}", format);

    // Worked out in UTC, shifted to the time zone's local time.
    let time_zone: id = msg![env; this timeZone];
    let offset: NSInteger = msg![env; time_zone secondsFromGMTForDate:date];
    let abbreviation: id = msg![env; time_zone abbreviationForDate:date];
    let abbreviation = ns_string::to_rust_string(env, abbreviation).to_string();
    let ti: NSTimeInterval = msg![env; date timeIntervalSinceReferenceDate];
    let ti = ti + offset as NSTimeInterval;
    let greg_date = CFAbsoluteTimeGetGregorianDate(env, ti, nil);
    // The reference date (2001-01-01) was a Monday.
    let weekday = ((ti / 86400.0).floor() as i64 + 1).rem_euclid(7) as usize;
    let zone = (abbreviation.as_str(), long_zone_name(offset));
    let res = format_date(&format, &greg_date, weekday, zone);
    log_dbg!("date_format after: {:?}", res);

    let res = ns_string::from_rust_string(env, res);
    autorelease(env, res)
}

- (id)dateFromString:(id)string {
    let &NSDateFormatterHostObject {
        date_format, ..
    } = env.objc.borrow(this);
    let format = ns_string::to_rust_string(env, date_format.unwrap()).to_string();
    let string = ns_string::to_rust_string(env, string).to_string();
    let Some(date) = parse_date(&format, &string) else {
        return nil;
    };
    // A local time: the offset at that time, checked again in case the
    // guess crossed a daylight saving change, as for mktime().
    let local = gregorian_date_to_absolute_time(date);
    let time_zone: id = msg![env; this timeZone];
    let mut ti = local;
    for _ in 0..2 {
        let guess: id = msg_class![env; NSDate dateWithTimeIntervalSinceReferenceDate:ti];
        let offset: NSInteger = msg![env; time_zone secondsFromGMTForDate:guess];
        ti = local - offset as NSTimeInterval;
    }
    msg_class![env; NSDate dateWithTimeIntervalSinceReferenceDate:ti]
}

@end

};

/// The en_US patterns for each style (none, short, medium, long, full).
fn set_format_from_styles(env: &mut Environment, this: id) {
    const DATE: [&str; 5] = [
        "",
        "M/d/yy",
        "MMM d, yyyy",
        "MMMM d, yyyy",
        "EEEE, MMMM d, yyyy",
    ];
    const TIME: [&str; 5] = ["", "h:mm a", "h:mm:ss a", "h:mm:ss a z", "h:mm:ss a zzzz"];
    let host_object = env.objc.borrow::<NSDateFormatterHostObject>(this);
    let date = DATE[host_object.date_style as usize];
    let time = TIME[host_object.time_style as usize];
    let format = [date, time]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let format = ns_string::from_rust_string(env, format);
    let old = env
        .objc
        .borrow_mut::<NSDateFormatterHostObject>(this)
        .date_format
        .replace(format);
    if let Some(old) = old {
        release(env, old);
    }
}

/// A zone's long name. We have no names, so it's the standard fallback,
/// e.g. "GMT-07:00".
fn long_zone_name(offset: NSInteger) -> String {
    if offset == 0 {
        return "Greenwich Mean Time".to_string();
    }
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = offset.abs() / 60;
    format!("GMT{}{:02}:{:02}", sign, minutes / 60, minutes % 60)
}

/// Formats a local date with a Unicode date pattern (en_US), given its time
/// zone's short and long names.
fn format_date(
    format: &str,
    date: &CFGregorianDate,
    weekday: usize,
    (zone_short, zone_long): (&str, String),
) -> String {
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
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let month = MONTHS[date.month as usize - 1];
    let hour12 = (date.hours as i32 + 11) % 12 + 1;
    let mut out = String::new();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            if c == '\'' {
                // Quoted text, where '' is a quote.
                while let Some(c) = chars.next() {
                    if c == '\'' && chars.next_if_eq(&'\'').is_none() {
                        break;
                    }
                    out.push(c);
                }
            } else {
                out.push(c);
            }
            continue;
        }
        let mut n = 1;
        while chars.next_if_eq(&c).is_some() {
            n += 1;
        }
        let num = |v: i32| format!("{v:0n$}");
        out += &match c {
            'y' | 'Y' if n == 2 => format!("{:02}", date.year % 100),
            'y' | 'Y' => num(date.year),
            // Stand-alone forms (L, c) are the same in English.
            'M' | 'L' if n >= 4 => month.to_string(),
            'M' | 'L' if n == 3 => month[..3].to_string(),
            'M' | 'L' => num(date.month.into()),
            'd' => num(date.day.into()),
            'H' => num(date.hours.into()),
            'h' => num(hour12),
            'm' => num(date.minutes.into()),
            's' => num(date.seconds as i32),
            'a' => (if date.hours < 12 { "AM" } else { "PM" }).to_string(),
            'E' | 'c' if n >= 4 => DAYS[weekday].to_string(),
            'E' if n <= 3 => DAYS[weekday][..3].to_string(),
            'c' if n == 3 => DAYS[weekday][..3].to_string(),
            // Sunday is 1 in en_US.
            'c' => num(weekday as i32 + 1),
            'z' if n >= 4 => zone_long.clone(),
            'z' => zone_short.to_string(),
            _ => unimplemented!("date format pattern {}", c.to_string().repeat(n)),
        };
    }
    out
}

/// Parses a local date with a Unicode date pattern (en_US), as
/// [format_date] writes it. Fields not in the pattern are from 1970-01-01
/// 00:00:00, as in ICU.
fn parse_date(format: &str, string: &str) -> Option<CFGregorianDate> {
    const MONTHS: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    let mut date = CFGregorianDate {
        year: 1970,
        month: 1,
        day: 1,
        hours: 0,
        minutes: 0,
        seconds: 0.0,
    };
    let (mut hour12, mut pm) = (None, None);
    let mut input = string;
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if !c.is_ascii_alphabetic() {
            let literal = if c == '\'' {
                // Quoted text, where '' is a quote.
                let mut text = String::new();
                while let Some(c) = chars.next() {
                    if c == '\'' && chars.next_if_eq(&'\'').is_none() {
                        break;
                    }
                    text.push(c);
                }
                text
            } else {
                c.to_string()
            };
            input = input.strip_prefix(literal.as_str())?;
            continue;
        }
        let mut n = 1;
        while chars.next_if_eq(&c).is_some() {
            n += 1;
        }
        // Next to another field, a number has exactly the pattern's width.
        let next_is_field = chars.peek().is_some_and(char::is_ascii_alphabetic);
        let mut number = || -> Option<i32> {
            let digits = input.bytes().take_while(u8::is_ascii_digit).count();
            let len = if next_is_field { n } else { digits };
            if len == 0 || len > digits {
                return None;
            }
            let (num, rest) = input.split_at(len);
            input = rest;
            num.parse().ok()
        };
        match c {
            // Two-digit years are 1950-2049.
            'y' | 'Y' if n == 2 => {
                let year = number()?;
                date.year = if year < 50 { 2000 + year } else { 1900 + year };
            }
            'y' | 'Y' => date.year = number()?,
            'M' if n >= 3 => {
                let lower = input.to_ascii_lowercase();
                let month = MONTHS.iter().position(|m| lower.starts_with(m))?;
                // The full name, else its first three letters.
                let len = input.bytes().take_while(u8::is_ascii_alphabetic).count();
                input = &input[if n >= 4 { len } else { 3 }..];
                date.month = month as i8 + 1;
            }
            'M' => date.month = number()?.try_into().ok()?,
            'd' => date.day = number()?.try_into().ok()?,
            'H' => date.hours = number()?.try_into().ok()?,
            'h' => hour12 = Some(number()?),
            'm' => date.minutes = number()?.try_into().ok()?,
            's' => date.seconds = number()?.into(),
            'a' => {
                let upper = input.get(..2)?.to_ascii_uppercase();
                pm = Some(match upper.as_str() {
                    "AM" => false,
                    "PM" => true,
                    _ => return None,
                });
                input = &input[2..];
            }
            // The weekday doesn't change the date.
            'E' => {
                let len = input.bytes().take_while(u8::is_ascii_alphabetic).count();
                input = &input[len..];
            }
            _ => unimplemented!("parsing date format pattern {}", c.to_string().repeat(n)),
        }
    }
    if let Some(hour) = hour12 {
        date.hours = (hour % 12 + if pm == Some(true) { 12 } else { 0 })
            .try_into()
            .ok()?;
    }
    if !input.is_empty()
        || !(1..=12).contains(&date.month)
        || !(1..=31).contains(&date.day)
        || date.hours > 23
        || date.minutes > 59
        || date.seconds >= 60.0
    {
        return None;
    }
    Some(date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_date() {
        // 2009-07-04 15:05:09, a Saturday.
        let date = CFGregorianDate {
            year: 2009,
            month: 7,
            day: 4,
            hours: 15,
            minutes: 5,
            seconds: 9.0,
        };
        let gmt = || ("GMT", long_zone_name(0));
        let f = |format| format_date(format, &date, 6, gmt());
        assert_eq!(f("yyyy-MM-dd HH:mm:ss"), "2009-07-04 15:05:09");
        assert_eq!(f("M/d/yy h:mm a"), "7/4/09 3:05 PM");
        assert_eq!(f("MMM d, yyyy h:mm:ss a"), "Jul 4, 2009 3:05:09 PM");
        assert_eq!(f("EEEE, MMMM d, yyyy"), "Saturday, July 4, 2009");
        assert_eq!(f("'at' HH 'o''clock'"), "at 15 o'clock");
    }

    #[test]
    fn test_parse_date() {
        let p = |format, string| {
            parse_date(format, string)
                .map(|d| (d.year, d.month, d.day, d.hours, d.minutes, d.seconds as i32))
        };
        assert_eq!(
            p("MM dd yyyy HH mm ss", "07 04 2009 15 05 09"),
            Some((2009, 7, 4, 15, 5, 9)),
        );
        assert_eq!(
            p("yyyyMMddHHmmss", "20090704150509"),
            Some((2009, 7, 4, 15, 5, 9)),
        );
        assert_eq!(
            p("M/d/yy h:mm a", "7/4/09 3:05 PM"),
            Some((2009, 7, 4, 15, 5, 0)),
        );
        assert_eq!(
            p("EEEE, MMMM d, yyyy", "Saturday, July 4, 2009"),
            Some((2009, 7, 4, 0, 0, 0)),
        );
        assert_eq!(p("h a", "12 AM"), Some((1970, 1, 1, 0, 0, 0)));
        assert_eq!(p("MM dd yyyy", "07 04"), None);
        assert_eq!(p("MM dd yyyy", "13 04 2009"), None);
        assert_eq!(p("yyyy", "2009 extra"), None);
    }
}
