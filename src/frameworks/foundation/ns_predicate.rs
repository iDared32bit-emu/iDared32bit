/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `NSPredicate`.
//!
//! Formats with comparisons (`==`, `!=`, `<`, `<=`, `>`, `>=`, `CONTAINS`,
//! `BEGINSWITH`, `ENDSWITH`, `MATCHES`, `IN`, with `[c]`), `AND`, `OR`, `NOT`,
//! brackets, `TRUEPREDICATE` and `FALSEPREDICATE`. Values are key paths,
//! `SELF`, numbers, quoted strings, `YES`/`NO`, `nil` and the arguments
//! `%@`, `%K`, `%d`/`%i` and `%f`. No `LIKE`, aggregates or
//! functions yet.

use super::ns_string::{from_rust_string, to_rust_string};
use super::NSComparisonResult;
use crate::abi::VaList;
use crate::objc::{
    autorelease, id, msg, msg_class, nil, objc_classes, release, retain, Class, ClassExports,
    HostObject,
};
use crate::Environment;

#[derive(Debug)]
enum Expr {
    SelfObject,
    KeyPath(String),
    /// Retained by the predicate. Can be nil.
    Constant(id),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Contains,
    BeginsWith,
    EndsWith,
    Matches,
    In,
}

#[derive(Debug)]
enum Predicate {
    Value(bool),
    Compare(Expr, Op, Expr, bool),
    And(Box<Predicate>, Box<Predicate>),
    Or(Box<Predicate>, Box<Predicate>),
    Not(Box<Predicate>),
}

struct NSPredicateHostObject {
    predicate: Predicate,
    /// Constants the predicate holds, released with it.
    constants: Vec<id>,
}
impl HostObject for NSPredicateHostObject {}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    args: VaList,
    constants: Vec<id>,
    format: &'a str,
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
            self.pos += 1;
        }
    }
    fn fail(&self, what: &str) -> ! {
        panic!("NSPredicate: {} at {} in {:?}", what, self.pos, self.format);
    }
    /// Takes `s` (a symbol, or a keyword in any case) if it comes next.
    fn take(&mut self, s: &str) -> bool {
        self.skip_space();
        let n = s.chars().count();
        let Some(next) = self.chars.get(self.pos..self.pos + n) else {
            return false;
        };
        let next: String = next.iter().collect();
        if !next.eq_ignore_ascii_case(s) {
            return false;
        }
        // Keywords must not run into a longer word.
        let is_word = s.chars().all(|c| c.is_ascii_alphabetic());
        let after = self.chars.get(self.pos + n);
        if is_word && after.is_some_and(|&c| c.is_alphanumeric() || c == '_') {
            return false;
        }
        self.pos += n;
        true
    }
    fn constant(&mut self, object: id) -> Expr {
        self.constants.push(object);
        Expr::Constant(object)
    }

    fn or(&mut self, env: &mut Environment) -> Predicate {
        let mut left = self.and(env);
        while self.take("OR") || self.take("||") {
            let right = self.and(env);
            left = Predicate::Or(Box::new(left), Box::new(right));
        }
        left
    }
    fn and(&mut self, env: &mut Environment) -> Predicate {
        let mut left = self.not(env);
        while self.take("AND") || self.take("&&") {
            let right = self.not(env);
            left = Predicate::And(Box::new(left), Box::new(right));
        }
        left
    }
    fn not(&mut self, env: &mut Environment) -> Predicate {
        // "!" alone, not the start of "!=".
        self.skip_space();
        let bang =
            self.chars.get(self.pos) == Some(&'!') && self.chars.get(self.pos + 1) != Some(&'=');
        if self.take("NOT") || (bang && self.take("!")) {
            return Predicate::Not(Box::new(self.not(env)));
        }
        self.primary(env)
    }
    fn primary(&mut self, env: &mut Environment) -> Predicate {
        if self.take("(") {
            let inner = self.or(env);
            if !self.take(")") {
                self.fail("expected )");
            }
            return inner;
        }
        if self.take("TRUEPREDICATE") {
            return Predicate::Value(true);
        }
        if self.take("FALSEPREDICATE") {
            return Predicate::Value(false);
        }
        let left = self.expr(env);
        let op = self.op();
        let mut case_insensitive = false;
        if self.take("[") {
            while let Some(&c) = self.chars.get(self.pos) {
                self.pos += 1;
                match c {
                    'c' => case_insensitive = true,
                    'd' => {
                        log!("TODO: NSPredicate [d] (diacritics) ignored");
                    }
                    'n' => (),
                    ']' => break,
                    _ => self.fail("unknown option"),
                }
            }
        }
        let right = self.expr(env);
        Predicate::Compare(left, op, right, case_insensitive)
    }
    fn op(&mut self) -> Op {
        // Longer symbols first.
        for (s, op) in [
            ("==", Op::Eq),
            ("!=", Op::Ne),
            ("<>", Op::Ne),
            ("<=", Op::Le),
            ("=<", Op::Le),
            (">=", Op::Ge),
            ("=>", Op::Ge),
            ("=", Op::Eq),
            ("<", Op::Lt),
            (">", Op::Gt),
            ("CONTAINS", Op::Contains),
            ("BEGINSWITH", Op::BeginsWith),
            ("ENDSWITH", Op::EndsWith),
            ("MATCHES", Op::Matches),
            ("IN", Op::In),
        ] {
            if self.take(s) {
                return op;
            }
        }
        self.fail("unsupported operator");
    }
    fn expr(&mut self, env: &mut Environment) -> Expr {
        self.skip_space();
        let Some(&c) = self.chars.get(self.pos) else {
            self.fail("expected a value");
        };
        if c == '%' {
            let spec = self.chars.get(self.pos + 1).copied();
            self.pos += 2;
            return match spec {
                Some('@') => {
                    let object: id = self.args.next(env);
                    retain(env, object);
                    self.constant(object)
                }
                Some('K') => {
                    let key: id = self.args.next(env);
                    Expr::KeyPath(to_rust_string(env, key).into_owned())
                }
                Some('d' | 'i') => {
                    let value: i32 = self.args.next(env);
                    let number = msg_class![env; NSNumber numberWithInt:value];
                    retain(env, number);
                    self.constant(number)
                }
                Some('f') => {
                    let value: f64 = self.args.next(env);
                    let number = msg_class![env; NSNumber numberWithDouble:value];
                    retain(env, number);
                    self.constant(number)
                }
                _ => self.fail("unsupported format specifier"),
            };
        }
        if c == '"' || c == '\'' {
            self.pos += 1;
            let mut s = String::new();
            loop {
                match self.chars.get(self.pos) {
                    None => self.fail("unterminated string"),
                    Some(&end) if end == c => break,
                    Some('\\') => {
                        self.pos += 1;
                        s.extend(self.chars.get(self.pos));
                    }
                    Some(&other) => s.push(other),
                }
                self.pos += 1;
            }
            self.pos += 1;
            let string = from_rust_string(env, s);
            return self.constant(string);
        }
        if c.is_ascii_digit() || c == '-' || c == '.' {
            let start = self.pos;
            self.pos += 1;
            while self
                .chars
                .get(self.pos)
                .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '.')
            {
                self.pos += 1;
            }
            let text: String = self.chars[start..self.pos].iter().collect();
            let number = if let Ok(value) = text.parse::<i64>() {
                msg_class![env; NSNumber numberWithLongLong:value]
            } else if let Ok(value) = text.parse::<f64>() {
                msg_class![env; NSNumber numberWithDouble:value]
            } else {
                self.fail("bad number");
            };
            retain(env, number);
            return self.constant(number);
        }
        for (word, value) in [
            ("YES", true),
            ("TRUE", true),
            ("NO", false),
            ("FALSE", false),
        ] {
            if self.take(word) {
                let number = msg_class![env; NSNumber numberWithBool:value];
                retain(env, number);
                return self.constant(number);
            }
        }
        if self.take("NIL") || self.take("NULL") {
            return Expr::Constant(nil);
        }
        if self.take("SELF") {
            return Expr::SelfObject;
        }
        let start = self.pos;
        while self
            .chars
            .get(self.pos)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        {
            self.pos += 1;
        }
        if start == self.pos {
            self.fail("expected a value");
        }
        Expr::KeyPath(self.chars[start..self.pos].iter().collect())
    }
}

fn parse(env: &mut Environment, format: id, args: VaList) -> NSPredicateHostObject {
    let format = to_rust_string(env, format).into_owned();
    let mut parser = Parser {
        chars: format.chars().collect(),
        pos: 0,
        args,
        constants: Vec::new(),
        format: &format,
    };
    let predicate = parser.or(env);
    parser.skip_space();
    if parser.pos != parser.chars.len() {
        parser.fail("unexpected text");
    }
    NSPredicateHostObject {
        predicate,
        constants: parser.constants,
    }
}

fn value(env: &mut Environment, expr: &Expr, object: id) -> id {
    match expr {
        Expr::SelfObject => object,
        Expr::Constant(c) => *c,
        Expr::KeyPath(path) => {
            let mut value = object;
            for key in path.split('.') {
                if value == nil {
                    break;
                }
                let key = from_rust_string(env, key.to_string());
                value = msg![env; value valueForKey:key];
                release(env, key);
            }
            value
        }
    }
}

fn string(env: &mut Environment, object: id, case_insensitive: bool) -> Option<String> {
    let class: Class = msg_class![env; NSString class];
    if object == nil || !msg![env; object isKindOfClass:class] {
        return None;
    }
    let s = to_rust_string(env, object).into_owned();
    Some(if case_insensitive {
        s.to_lowercase()
    } else {
        s
    })
}

fn compare(env: &mut Environment, left: id, op: Op, right: id, ci: bool) -> bool {
    match op {
        Op::Eq | Op::Ne => {
            let equal = if left == right {
                true
            } else if left == nil || right == nil {
                false
            } else if let (true, Some(l), Some(r)) =
                (ci, string(env, left, ci), string(env, right, ci))
            {
                l == r
            } else {
                msg![env; left isEqual:right]
            };
            equal == (op == Op::Eq)
        }
        Op::Lt | Op::Le | Op::Gt | Op::Ge => {
            if left == nil || right == nil {
                return false;
            }
            let order: NSComparisonResult = msg![env; left compare:right];
            match op {
                Op::Lt => order < 0,
                Op::Le => order <= 0,
                Op::Gt => order > 0,
                _ => order >= 0,
            }
        }
        Op::Contains | Op::BeginsWith | Op::EndsWith => {
            let (Some(l), Some(r)) = (string(env, left, ci), string(env, right, ci)) else {
                return false;
            };
            match op {
                Op::Contains => l.contains(&r),
                Op::BeginsWith => l.starts_with(&r),
                _ => l.ends_with(&r),
            }
        }
        Op::Matches => {
            let (Some(l), Some(r)) = (string(env, left, false), string(env, right, false)) else {
                return false;
            };
            // ICU syntax, mostly the same. The whole string must match.
            let flags = if ci { "(?i)" } else { "" };
            match regex_lite::Regex::new(&format!("{flags}^(?:{r})$")) {
                Ok(regex) => regex.is_match(&l),
                Err(e) => {
                    log!("NSPredicate: bad MATCHES pattern {r:?}: {e}");
                    false
                }
            }
        }
        Op::In => {
            if right == nil {
                return false;
            }
            if ci {
                log!("TODO: NSPredicate IN[c] compares case-sensitively");
            }
            msg![env; right containsObject:left]
        }
    }
}

fn evaluate(env: &mut Environment, predicate: &Predicate, object: id) -> bool {
    match predicate {
        Predicate::Value(v) => *v,
        Predicate::Compare(left, op, right, ci) => {
            let left = value(env, left, object);
            let right = value(env, right, object);
            compare(env, left, *op, right, *ci)
        }
        Predicate::And(a, b) => evaluate(env, a, object) && evaluate(env, b, object),
        Predicate::Or(a, b) => evaluate(env, a, object) || evaluate(env, b, object),
        Predicate::Not(a) => !evaluate(env, a, object),
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation NSPredicate: NSObject

+ (id)predicateWithFormat:(id)format, // NSString*
                          ...args {
    let host_object = Box::new(parse(env, format, args.start()));
    let new = env.objc.alloc_object(this, host_object, &mut env.mem);
    autorelease(env, new)
}

+ (id)predicateWithValue:(bool)value {
    let host_object = Box::new(NSPredicateHostObject {
        predicate: Predicate::Value(value),
        constants: Vec::new(),
    });
    let new = env.objc.alloc_object(this, host_object, &mut env.mem);
    autorelease(env, new)
}

- (())dealloc {
    let constants = std::mem::take(
        &mut env.objc.borrow_mut::<NSPredicateHostObject>(this).constants,
    );
    for constant in constants {
        release(env, constant);
    }
    env.objc.dealloc_object(this, &mut env.mem)
}

- (bool)evaluateWithObject:(id)object {
    // Taken out while evaluating, as that sends messages.
    let predicate = std::mem::replace(
        &mut env.objc.borrow_mut::<NSPredicateHostObject>(this).predicate,
        Predicate::Value(false),
    );
    let result = evaluate(env, &predicate, object);
    env.objc.borrow_mut::<NSPredicateHostObject>(this).predicate = predicate;
    result
}

@end

};
