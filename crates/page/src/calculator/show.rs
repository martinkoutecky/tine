//! How a number looks, and the lines beginning with `:` that change it.

use super::NoResult;
use super::decimal::{Decimal, Store, rounded, ten, words};
use num_bigint::{BigUint, Sign};

/// The digits a result has at most, unless `norm` says otherwise.
const SHOWN: u32 = 21;

enum Form {
    Norm,
    Fix(u32),
    Sci(Option<u32>),
    /// The nearest fraction with a denominator up to here; `mixed`: the whole number first.
    Fraction {
        up_to: u64,
        mixed: bool,
    },
}

pub(super) struct Look {
    /// 10, or another base, which goes before the form.
    radix: u32,
    form: Form,
    /// The digits of `norm`. They stay under `frac`, for what is no fraction.
    precision: u32,
}

/// The letters with which the text begins, and what follows them.
fn word(text: &str) -> (&str, &str) {
    text.split_at(text.len() - text.trim_start_matches(|c: char| c.is_ascii_alphabetic()).len())
}

impl Look {
    pub(super) fn new() -> Self {
        Look { radix: 10, form: Form::Norm, precision: SHOWN }
    }

    /// Does what a line says that begins with `:`. `text` follows the colon and begins at the byte `at` of the line.
    pub(super) fn change(&mut self, text: &str, at: usize) -> Result<(), NoResult> {
        let end = at + text.len();
        let unread = |rest: &str| NoResult::NotRead(end - rest.len()..end);
        let (command, rest) = word(text);
        if command != "format" && command != "fmt" {
            let radix = match command.to_ascii_lowercase().as_str() {
                "bin" | "binary" => 2,
                "oct" | "octal" => 8,
                "dec" | "decimal" => 10,
                "hex" | "hexadecimal" => 16,
                _ => return Err(unread(text)),
            };
            if !rest.trim_start().is_empty() {
                return Err(unread(rest.trim_start()));
            }
            self.radix = radix;
            return Ok(());
        }
        let named = rest.trim_start();
        if named.len() == rest.len() {
            return Err(unread(rest));
        }
        let (name, rest) = word(named);
        let number = rest.trim_start();
        let tail = number.trim_start_matches(|c: char| c.is_ascii_digit());
        if !tail.trim_start().is_empty() {
            return Err(unread(tail.trim_start()));
        }
        let digits = &number[..number.len() - tail.len()];
        let n: Option<u64> = match digits {
            "" => None,
            _ => Some(digits.parse().map_err(|_| NoResult::TooLarge)?),
        };
        // a count of digits: 100 at most
        let count = |least: u64| match n {
            Some(n) if n > 100 => Err(NoResult::TooLarge),
            Some(n) if n < least => Err(unread(number)),
            _ => Ok(n.map(|n| n as u32)),
        };
        let nearest = |mixed| match n {
            Some(0) => Err(unread(number)),
            _ => Ok(Form::Fraction { up_to: n.unwrap_or(4095), mixed }),
        };
        self.form = match name.to_ascii_lowercase().as_str() {
            "fix" | "fixed" => Form::Fix(count(0)?.ok_or_else(|| unread(number))?),
            "sci" | "scientific" => Form::Sci(count(0)?),
            "norm" | "normal" => {
                self.precision = count(1)?.unwrap_or(SHOWN);
                Form::Norm
            }
            "frac" | "fraction" | "fractions" => nearest(true)?,
            "imp" | "improper" => nearest(false)?,
            _ => return Err(unread(named)),
        };
        Ok(())
    }

    pub(super) fn show(&self, x: &Decimal, store: &mut Store) -> Result<String, NoResult> {
        let text = if self.radix != 10 {
            in_base(x, self.radix, store)?
        } else {
            match self.form {
                Form::Norm => Digits::of(x, store)?.norm(self.precision),
                Form::Fix(places) => Digits::of(x, store)?.fix(places),
                Form::Sci(places) => Digits::of(x, store)?.sci(places),
                Form::Fraction { up_to, mixed } => fraction(x, up_to, mixed, self.precision, store)?,
            }
        };
        // the results are kept, all of them
        store.pay(64 + 32 * text.len() as u64)?;
        Ok(text)
    }
}

/// A number as `0.DIGITS * 10^point`, to round and to write.
struct Digits {
    negative: bool,
    digits: String,
    point: i64,
}

impl Digits {
    fn of(x: &Decimal, store: &mut Store) -> Result<Self, NoResult> {
        Digits::new(x.whole.sign() == Sign::Minus, x.whole.magnitude(), x.places, store)
    }

    fn new(negative: bool, whole: &BigUint, places: u32, store: &mut Store) -> Result<Self, NoResult> {
        let size = words(whole.bits());
        store.pay(size * size)?;
        let digits = whole.to_str_radix(10);
        let point = digits.len() as i64 - i64::from(places);
        Ok(Digits { negative, digits, point })
    }

    /// Keeps `keep` digits, rounded half away from zero.
    fn round(&mut self, keep: usize) {
        let Some(&next) = self.digits.as_bytes().get(keep) else {
            return;
        };
        self.digits.truncate(keep);
        if next >= b'5' {
            self.digits.truncate(self.digits.trim_end_matches('9').len());
            match self.digits.pop() {
                Some(last) => self.digits.push(char::from(last as u8 + 1)),
                None => {
                    self.digits.push('1');
                    self.point += 1;
                }
            }
        }
    }

    fn pad(&mut self, length: usize) {
        self.digits.extend(std::iter::repeat_n('0', length.saturating_sub(self.digits.len())));
    }

    fn drop_zeros(&mut self) {
        let length = self.digits.trim_end_matches('0').len().max(1);
        self.digits.truncate(length);
    }

    fn sign(&self) -> &'static str {
        if self.negative { "-" } else { "" }
    }

    /// Without an exponent.
    fn written(&self) -> String {
        let (sign, digits) = (self.sign(), &self.digits);
        let zeros = |n: i64| "0".repeat(usize::try_from(n).unwrap_or(0));
        match usize::try_from(self.point) {
            Ok(0) | Err(_) => format!("{sign}0.{}{digits}", zeros(-self.point)),
            Ok(point) if point >= digits.len() => format!("{sign}{digits}{}", zeros((point - digits.len()) as i64)),
            Ok(point) => format!("{sign}{}.{}", &digits[..point], &digits[point..]),
        }
    }

    /// `1.5e+30`.
    fn exponential(&self) -> String {
        let (first, rest) = self.digits.split_at(self.digits.len().min(1));
        let point = if rest.is_empty() { "" } else { "." };
        format!("{}{first}{point}{rest}e{:+}", self.sign(), self.point - 1)
    }

    /// At most `n` digits; written out if below `10^n` and with at most `n + 1` places.
    fn norm(mut self, n: u32) -> String {
        self.round(n as usize);
        self.drop_zeros();
        let places = self.digits.len() as i64 - self.point;
        let fits = self.point <= i64::from(n) && places <= i64::from(n) + 1;
        if fits { self.written() } else { self.exponential() }
    }

    fn fix(mut self, places: u32) -> String {
        let n = i64::from(places);
        // from 1e21 on, and below half of the last place
        let half = self.point < -n || self.point == -n && self.digits.as_str() < "5";
        if self.digits != "0" && (self.point > i64::from(SHOWN) || half) {
            return self.sci(Some(places));
        }
        self.round(usize::try_from(self.point + n).unwrap_or(0));
        self.pad(usize::try_from(self.point + n).unwrap_or(0));
        self.written()
    }

    fn sci(mut self, places: Option<u32>) -> String {
        match places {
            Some(places) => {
                self.round(places as usize + 1);
                self.pad(places as usize + 1);
            }
            // all the digits it has
            None => self.drop_zeros(),
        }
        self.exponential()
    }
}

/// In base 2, 8 or 16: all of the whole number, and at most 20 places behind the point.
fn in_base(x: &Decimal, radix: u32, store: &mut Store) -> Result<String, NoResult> {
    let one = ten(x.places, store)?;
    let magnitude = x.whole.magnitude();
    let size = words(magnitude.bits());
    store.pay(size * size)?;
    let mut whole = magnitude / &one;
    let scale = BigUint::from(radix).pow(20);
    store.pay(2 * words(one.bits()))?;
    let mut part = rounded(magnitude % &one * &scale, &one, store)?;
    if part == scale {
        whole += 1u32;
        part = BigUint::ZERO;
    }
    let prefix = match radix {
        2 => "0b",
        8 => "0o",
        _ => "0x",
    };
    let nothing = whole == BigUint::ZERO && part == BigUint::ZERO;
    let sign = if x.whole.sign() == Sign::Minus && !nothing { "-" } else { "" };
    let mut text = format!("{sign}{prefix}{}", whole.to_str_radix(radix));
    if part != BigUint::ZERO {
        let part = part.to_str_radix(radix);
        text = format!("{text}.{part:0>20}");
        text.truncate(text.trim_end_matches('0').len());
    }
    Ok(text)
}

/// The nearest fraction with a denominator up to `up_to`, if it is less than `10^-16` off; else the number.
fn fraction(x: &Decimal, up_to: u64, mixed: bool, precision: u32, store: &mut Store) -> Result<String, NoResult> {
    let one = ten(x.places, store)?;
    let magnitude = x.whole.magnitude();
    let up_to = BigUint::from(up_to);
    // how far p/q is from the number, times q * one
    let off = |p: &BigUint, q: &BigUint| {
        let (a, b) = (p * &one, magnitude * q);
        if a > b { a - b } else { b - a }
    };
    // continued fractions: (p0/q0) and (p1/q1) are the last two that came near
    let [mut p0, mut q0, mut p1, mut q1] = [0u32, 1, 1, 0].map(BigUint::from);
    let (mut n, mut d) = (magnitude.clone(), one.clone());
    while d != BigUint::ZERO {
        let a = &n / &d;
        let q = &q0 + &a * &q1;
        store.pay(words(n.bits()) * words(a.bits()) + 2 * words(n.bits()) + 2 * words(d.bits()))?;
        if q > up_to {
            // the last one in between may be nearer
            let k = (&up_to - &q0) / &q1;
            let (p, q) = (&p0 + &k * &p1, &q0 + &k * &q1);
            store.pay(4 * words(one.bits()) * words(magnitude.bits().max(p.bits())))?;
            if off(&p, &q) * &q1 < off(&p1, &q1) * &q {
                (p1, q1) = (p, q);
            }
            break;
        }
        let p = &p0 + &a * &p1;
        (p0, q0, p1, q1) = (p1, q1, p, q);
        let rest = &n - &a * &d;
        (n, d) = (d, rest);
    }
    store.pay(4 * words(one.bits()) * words(magnitude.bits().max(p1.bits())))?;
    if off(&p1, &q1) * BigUint::from(10u32).pow(16) >= &q1 * &one {
        return Ok(Digits::of(x, store)?.norm(precision));
    }
    // a number very near zero is shown as `0`, which has no sign
    let negative = x.whole.sign() == Sign::Minus && p1 != BigUint::ZERO;
    let sign = if negative { "-" } else { "" };
    if q1 == BigUint::from(1u32) {
        return Ok(format!("{sign}{}", Digits::new(false, &p1, 0, store)?.norm(precision)));
    }
    let mut shown = |n: &BigUint| Digits::new(false, n, 0, store).map(|digits| digits.norm(SHOWN));
    let whole = &p1 / &q1;
    if mixed && whole != BigUint::ZERO {
        let above = shown(&(&p1 % &q1))?;
        Ok(format!("{sign}{} {above}/{}", shown(&whole)?, shown(&q1)?))
    } else {
        Ok(format!("{sign}{}/{}", shown(&p1)?, shown(&q1)?))
    }
}
