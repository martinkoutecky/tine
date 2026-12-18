//! Query timestamp bounds (`now`, `-2h`, `+90n`) and wrappers over
//! [`tine_config::date`]'s single date-token reader (`RelativeDate` +
//! `JournalFormat::resolve_token`).

use tine_config::date::{JournalDate, JournalFormat, RelativeDate, MAX_DATE_OFFSET_YEARS};

/// Resolve a date-literal token against `today` under default formats.
pub fn resolve_date_token(tok: &str, today: JournalDate) -> Option<i64> {
    JournalFormat::shared_default()
        .resolve_token(tok, today)
        .map(|d| d.ordinal_key())
}

/// Whether a `Value::Date` literal resolves against the execution day (card hB3Lv8).
pub(crate) fn date_literal_reads_today(tok: &str) -> bool {
    let tok = tok.trim();
    clock_offset_ms(tok).is_some()
        || RelativeDate::parse(tok).is_some_and(RelativeDate::reads_today)
}

const MS_PER_DAY: i64 = 86_400_000;
const MAX_CLOCK_OFFSET: i64 = MAX_DATE_OFFSET_YEARS * 366 * 24 * 60;

fn midnight_ms(date: JournalDate) -> i64 {
    date.to_days() * MS_PER_DAY
}

fn clock_offset_ms(token: &str) -> Option<Option<i64>> {
    let (sign, rest) = match token.as_bytes().first()? {
        b'+' => (1i64, &token[1..]),
        b'-' => (-1i64, &token[1..]),
        _ => (1i64, token),
    };
    let per_unit = match rest.as_bytes().last()? {
        b'h' => 3_600_000,
        b'n' => 60_000,
        _ => return None,
    };
    let digits = &rest[..rest.len() - 1];
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(match digits.parse::<i64>() {
        Ok(n) if n <= MAX_CLOCK_OFFSET => Some(sign * n * per_unit),
        _ => None,
    })
}

/// Whether `tok` is a relative or default-format calendar date token.
pub(crate) fn is_date_token(tok: &str) -> bool {
    RelativeDate::parse(tok).is_some()
        || JournalFormat::shared_default().parse_written(tok).is_some()
}

/// Whether `tok` is a bound of a `created_at` / `last_modified_at` range.
pub(crate) fn is_timestamp_token(tok: &str) -> bool {
    let tok = tok.trim();
    match clock_offset_ms(tok) {
        Some(offset) => offset.is_some(),
        None => RelativeDate::parse(tok).map_or_else(
            || JournalFormat::shared_default().parse_written(tok).is_some(),
            RelativeDate::reads_today,
        ),
    }
}

/// Resolve a `created_at` / `last_modified_at` bound under `format` to epoch ms.
pub fn resolve_timestamp_token_in(
    tok: &str,
    today: JournalDate,
    now_ms: i64,
    format: &JournalFormat,
) -> Option<i64> {
    let tok = tok.trim();
    if tok.eq_ignore_ascii_case("now") {
        return Some(now_ms);
    }
    if let Some(offset) = clock_offset_ms(tok) {
        return offset.map(|offset| midnight_ms(today) + offset);
    }
    Some(midnight_ms(format.resolve_token(tok, today)?))
}

/// Resolve a `created_at` / `last_modified_at` bound under default formats.
pub fn resolve_timestamp_token(tok: &str, today: JournalDate, now_ms: i64) -> Option<i64> {
    resolve_timestamp_token_in(tok, today, now_ms, JournalFormat::shared_default())
}

#[cfg(test)]
mod date_token_tests {
    use super::*;

    #[test]
    fn an_out_of_range_offset_resolves_to_nothing_and_never_panics() {
        let today = JournalDate::from_ordinal(20260904);
        for token in [
            "+9223372036854775807d",
            "-9223372036854775807w",
            "1537228672809129302m",
            "-768614336404564651y",
            "+99999999999999999999999d",
            "-99999y",
        ] {
            assert_eq!(
                RelativeDate::parse(token),
                Some(RelativeDate::OutOfRange),
                "{token}"
            );
            assert_eq!(resolve_date_token(token, today), None, "{token}");
        }
        assert!(
            resolve_date_token("-10000y", today).is_some(),
            "the admitted limit resolves"
        );
        assert_eq!(resolve_date_token("+2w", today), Some(20260918));
        assert_eq!(
            resolve_date_token("-7D", today),
            None,
            "units are lowercase"
        );
        assert_eq!(resolve_date_token("2026_01_05", today), Some(20260105));
    }

    #[test]
    fn the_shared_date_token_golden_resolves_as_recorded() {
        let golden: serde_json::Value = serde_json::from_str(include_str!(
            "../../../tests/fixtures/i12-date-token-golden.json"
        ))
        .expect("golden parses");
        let mut mismatches = Vec::new();
        for case in golden["cases"].as_array().expect("cases") {
            let today = JournalDate::from_ordinal(case["today"].as_i64().expect("today"));
            let token = case["token"].as_str().expect("token");
            let expected = case["ordinal"].as_i64();
            let actual = resolve_date_token(token, today);
            if actual != expected {
                mismatches.push(format!(
                    "today {} token {token:?}: golden {expected:?}, resolver {actual:?}",
                    case["today"]
                ));
            }
        }
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}
