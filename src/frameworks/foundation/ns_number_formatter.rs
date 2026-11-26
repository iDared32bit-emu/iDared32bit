/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSNumberFormatter`. Only parsing with no style, in English, for now.

use crate::frameworks::foundation::{ns_string, NSUInteger};
use crate::objc::{id, msg_class, nil, objc_classes, ClassExports, HostObject, NSZonePtr};

type NSNumberFormatterStyle = NSUInteger;
const NSNumberFormatterNoStyle: NSNumberFormatterStyle = 0;

#[derive(Default)]
struct NSNumberFormatterHostObject {
    number_style: NSNumberFormatterStyle,
}
impl HostObject for NSNumberFormatterHostObject {}

/// A whole string in the no-style format: an optional minus sign, digits
/// and an optional fraction. Whole numbers fit in a `long long`.
fn parse_no_style(s: &str) -> Option<Result<i64, f64>> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    let (int, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let all_digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    if int.len() + frac.len() == 0 || !all_digits(int) || !all_digits(frac) {
        return None;
    }
    let value: f64 = format!("{}0{}.{}0", &s[..s.len() - digits.len()], int, frac)
        .parse()
        .ok()?;
    if value.fract() == 0.0 && value.abs() < i64::MAX as f64 {
        Some(Ok(value as i64))
    } else {
        Some(Err(value))
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSNumberFormatter: NSObject

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<NSNumberFormatterHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (NSNumberFormatterStyle)numberStyle {
    env.objc.borrow::<NSNumberFormatterHostObject>(this).number_style
}
- (())setNumberStyle:(NSNumberFormatterStyle)style {
    env.objc.borrow_mut::<NSNumberFormatterHostObject>(this).number_style = style;
}

// The whole string must be a number, else nil.
- (id)numberFromString:(id)string { // NSString*
    let style = env.objc.borrow::<NSNumberFormatterHostObject>(this).number_style;
    if style != NSNumberFormatterNoStyle {
        log!("TODO: NSNumberFormatter style {}, parsed with no style", style);
    }
    if string == nil {
        return nil;
    }
    let string = ns_string::to_rust_string(env, string);
    match parse_no_style(&string) {
        Some(Ok(value)) => msg_class![env; NSNumber numberWithLongLong:value],
        Some(Err(value)) => msg_class![env; NSNumber numberWithDouble:value],
        None => nil,
    }
}

@end

};

#[cfg(test)]
mod tests {
    use super::parse_no_style;

    #[test]
    fn no_style() {
        assert_eq!(parse_no_style("42"), Some(Ok(42)));
        assert_eq!(parse_no_style("-007"), Some(Ok(-7)));
        assert_eq!(parse_no_style("3.0"), Some(Ok(3)));
        assert_eq!(parse_no_style("-.5"), Some(Err(-0.5)));
        assert_eq!(parse_no_style("2."), Some(Ok(2)));
        for s in ["", "-", ".", "1.2.3", " 1", "1e5", "+1", "12abc"] {
            assert_eq!(parse_no_style(s), None, "{s:?}");
        }
    }
}
