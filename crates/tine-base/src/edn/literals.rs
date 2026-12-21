//! EDN character, numeric, and `#inst` timestamp literal decoders.

use super::Edn;

pub(super) fn character(token: &str) -> Option<char> {
    Some(match token {
        "newline" => '\n',
        "return" => '\r',
        "space" => ' ',
        "tab" => '\t',
        "backspace" => '\u{8}',
        "formfeed" => '\u{c}',
        _ if token.encode_utf16().count() == 1 => token.chars().next()?,
        _ if token.starts_with('u')
            && token.len() == 5
            && token.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit) =>
        {
            char::from_u32(u32::from_str_radix(&token[1..], 16).ok()?)?
        }
        _ if token.starts_with('o')
            && token.len() <= 4
            && token.as_bytes()[1..]
                .iter()
                .all(|digit| matches!(digit, b'0'..=b'7')) =>
        {
            char::from_u32(u32::from_str_radix(&token[1..], 8).ok()?)?
        }
        _ => return None,
    })
}

// tools.reader tries int-pattern first, then float-pattern, then ratio-pattern.
// ClojureScript decodes all three into JS Numbers, including N/M suffixes.
pub(super) fn number(token: &str) -> Option<Edn> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let signed = token.strip_suffix('N').unwrap_or(token);
    let plain = signed.strip_prefix(['+', '-']).unwrap_or(signed);
    let sign = if signed.starts_with('-') { -1.0 } else { 1.0 };
    let integer = if digits(plain) {
        if plain.len() > 1 && plain.starts_with('0') {
            radix_number(plain, 8, true)
        } else {
            plain.parse().ok()
        }
    } else if let Some(hex) = plain
        .strip_prefix("0x")
        .or_else(|| plain.strip_prefix("0X"))
    {
        radix_number(hex, 16, true)
    } else if let Some((base, value)) = token
        .strip_prefix(['+', '-'])
        .unwrap_or(token)
        .split_once(['r', 'R'])
    {
        if base.len() > 2
            || base.starts_with('0')
            || !digits(base)
            || value.is_empty()
            || !value.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        let base = base.parse::<u32>().ok()?;
        if !(2..=36).contains(&base) {
            return None;
        }
        let value = if base == 16 {
            value
                .strip_prefix("0x")
                .or_else(|| value.strip_prefix("0X"))
                .unwrap_or(value)
        } else {
            value
        };
        radix_number(value, base, false)
    } else {
        if signed.len() != token.len() {
            return None;
        }
        if let Some((numerator, denominator)) = plain.split_once('/') {
            return (digits(numerator) && digits(denominator)).then(|| {
                Edn::Float(
                    sign * numerator.parse::<f64>().unwrap() / denominator.parse::<f64>().unwrap(),
                )
            });
        }
        let decimal = signed.strip_suffix('M').unwrap_or(signed);
        return decimal.parse::<f64>().ok().map(Edn::Float);
    }? * sign;
    if integer == 0.0 && plain != "0" && integer.is_sign_negative() {
        Some(Edn::Float(integer))
    } else if integer.abs() < 9_007_199_254_740_992.0 {
        Some(Edn::Int(integer as i64))
    } else {
        Some(Edn::Float(integer))
    }
}

fn radix_number(source: &str, base: u32, exact: bool) -> Option<f64> {
    let end = source
        .bytes()
        .take_while(|b| char::from(*b).is_digit(base))
        .count();
    if end == 0 || (exact && end != source.len()) {
        return None;
    }
    let digits = &source[..end];
    if base == 10 {
        return digits.parse().ok();
    }
    let value = |byte| char::from(byte).to_digit(base).unwrap();
    if base.is_power_of_two() {
        // Retain enough leading bits for f64 to round once. A nonzero
        // discarded tail breaks an exact tie in the low bits of the prefix.
        let mut prefix = 0u64;
        for (index, byte) in digits.bytes().enumerate() {
            let digit = u64::from(value(byte));
            if let Some(next) = prefix.checked_mul(u64::from(base)) {
                prefix = next + digit;
            } else {
                let tail = &digits[index..];
                let sticky = u64::from(tail.bytes().any(|byte| byte != b'0'));
                let shift = tail.len() as i32 * base.trailing_zeros() as i32;
                return Some((prefix | sticky) as f64 * 2f64.powi(shift));
            }
        }
        return Some(prefix as f64);
    }
    // V8's parseInt approximates other radices using exact u32 chunks.
    let (mut total, mut part, mut scale) = (0.0, 0, 1);
    for byte in digits.trim_start_matches('0').bytes() {
        if scale * base > u32::MAX / 36 {
            total = total * f64::from(scale) + f64::from(part);
            (part, scale) = (0, 1);
        }
        part = part * base + value(byte);
        scale *= base;
    }
    Some(total * f64::from(scale) + f64::from(part))
}

pub(super) fn instant(text: &str) -> Option<i64> {
    use chrono::Datelike as _;
    let decimal = |digits: &[u8]| {
        digits.iter().try_fold(0u32, |n, &byte| {
            byte.is_ascii_digit()
                .then(|| n * 10 + u32::from(byte - b'0'))
        })
    };
    let text = text.as_bytes();
    let (mut stamp, offset) = match text.split_last_chunk() {
        Some((stamp, [sign, h1, h2, b':', m1, m2])) if matches!(sign, b'+' | b'-') => {
            let minutes = decimal(&[*h1, *h2])? * 60 + decimal(&[*m1, *m2])?;
            (
                stamp,
                i64::from(minutes) * if *sign == b'-' { -1 } else { 1 },
            )
        }
        _ => (text.strip_suffix(b"Z").unwrap_or(text), 0),
    };
    let year = decimal(stamp.get(..4)?)? as i32;
    stamp = &stamp[4..];
    let mut fields = [1, 1, 0, 0, 0];
    let mut precision = 0;
    for (separator, field) in [b'-', b'-', b'T', b':', b':'].into_iter().zip(&mut fields) {
        let Some(rest) = stamp.strip_prefix(&[separator]) else {
            break;
        };
        *field = decimal(rest.get(..2)?)?;
        stamp = &rest[2..];
        precision += 1;
    }
    let [month, day, hour, minute, second] = fields;
    let date = chrono::NaiveDate::from_ymd_opt(year, month, day)?;
    if hour > 23 || minute > 59 || second > if minute == 59 { 60 } else { 59 } {
        return None;
    }
    let millis = if stamp.is_empty() {
        0
    } else {
        let fraction = stamp.strip_prefix(b".")?;
        if precision != fields.len()
            || fraction.is_empty()
            || !fraction.iter().all(u8::is_ascii_digit)
        {
            return None;
        }
        fraction
            .iter()
            .zip([100, 10, 1])
            .map(|(&digit, place)| u32::from(digit - b'0') * place)
            .sum()
    };
    // Date.UTC interprets years 0–99 as 1900–1999 after the reader validates
    // the authored date. It also rolls a leap second into the next minute.
    let days = if year < 100 {
        chrono::NaiveDate::from_ymd_opt(year + 1900, month, 1)?.num_days_from_ce() + day as i32 - 1
    } else {
        date.num_days_from_ce()
    };
    let minutes = (i64::from(days) * 24 + i64::from(hour)) * 60 + i64::from(minute) - offset;
    Some(minutes * 60_000 + i64::from(second * 1000 + millis))
}
