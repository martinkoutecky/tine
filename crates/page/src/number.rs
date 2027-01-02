//! What number a text means: asked by what sorts, compares, adds and calculates (chapter 09).

/// `12`, `-3.5`, `+3`, `.5`; not what else Rust takes for a number, such as `inf` or `1e3`.
pub fn number(text: &str) -> Option<f64> {
    let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
    let is_plain = digits.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    text.parse::<f64>().ok().filter(|n| is_plain && n.is_finite()).map(|n| n + 0.0)
}

/// The number a text begins with, and what stands behind it: `4 h` is 4. One that goes on in another way (`1,000`, `1 200`, `5-7`,
/// `12. 10.`) would be taken wrongly without anybody seeing it, so it is none.
pub fn number_before(text: &str) -> Option<(f64, &str)> {
    let text = text.trim();
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let sign = usize::from(text.starts_with(['+', '-']));
    let whole = sign + digits(&text[sign..]);
    let part = text[whole..].strip_prefix('.').map_or(0, digits);
    let len = if part > 0 { whole + 1 + part } else { whole };
    let rest = text[len..].trim_start_matches([',', '.', '-', '–', '/', ':', ' ', '\u{a0}', '\u{202f}', '\'']);
    let goes_on = rest.len() < text.len() - len && digits(rest) > 0;
    number(&text[..len]).filter(|_| !goes_on).map(|n| (n, &text[len..]))
}
