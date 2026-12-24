//! Unicode comparison forms for search, with optional maps to source UTF-16 spans.

use std::ops::Range;
use std::sync::OnceLock;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// Whitespace recognized as search token boundaries.
pub fn is_search_whitespace(ch: char) -> bool {
    matches!(ch, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}'
        | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

fn is_nonspacing_mark(ch: char) -> bool {
    if ch.is_ascii() {
        return false;
    }
    static MN: OnceLock<regex::Regex> = OnceLock::new();
    MN.get_or_init(|| regex::Regex::new(r"\A\p{Mn}\z").unwrap())
        .is_match(ch.encode_utf8(&mut [0; 4]))
}

fn is_ignorable_mark(ch: char) -> bool {
    matches!(ch, '\u{034f}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180d}'
        | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

fn is_cyrillic(ch: char) -> bool {
    matches!(ch, '\u{0400}'..='\u{052f}' | '\u{1c80}'..='\u{1c8f}'
        | '\u{2de0}'..='\u{2dff}' | '\u{a640}'..='\u{a69f}')
}

fn unstroke(ch: char) -> char {
    match ch {
        'ł' => 'l',
        'ø' => 'o',
        'đ' => 'd',
        'ħ' => 'h',
        'ŧ' => 't',
        other => other,
    }
}

fn fold_lowered(lowered: &str) -> String {
    let mut out = String::with_capacity(lowered.len());
    let mut base = None;
    for ch in lowered.nfkd().map(unstroke) {
        let mn = is_nonspacing_mark(ch);
        let class = canonical_combining_class(ch);
        let retained = !mn
            || (!is_ignorable_mark(ch)
                && (class == 0
                    || matches!(class, 8 | 9 | 84 | 91 | 103 | 118 | 129 | 130 | 132)
                    || base.is_some_and(|b| is_cyrillic(b) && !(b == 'е' && ch == '\u{0308}'))));
        if retained {
            out.push(ch);
        }
        if class == 0 && !mn {
            base = Some(ch);
        }
    }
    out.nfc().collect()
}

/// The one comparison form for non-regex search, and the one place that decides
/// whether accents count. With `remove_accents` it matches master's accent,
/// compatibility and letter-making-mark policy; without it (OG's
/// `:feature/enable-search-remove-accents? false`) compatibility forms still
/// fold but accents remain significant. Stored text is never changed.
pub fn fold(value: &str, remove_accents: bool) -> String {
    if value.is_ascii() {
        return value.to_ascii_lowercase();
    }
    if remove_accents {
        fold_lowered(&value.to_lowercase())
    } else {
        value.to_lowercase().nfkc().collect()
    }
}

/// Content for [`Matcher::parse_exact`]: NFC only, borrowed when already NFC.
pub fn exact_text(value: &str) -> std::borrow::Cow<'_, str> {
    if unicode_normalization::is_nfc(value) {
        std::borrow::Cow::Borrowed(value)
    } else {
        std::borrow::Cow::Owned(value.nfc().collect())
    }
}

#[cfg(test)]
thread_local! {
    static MAPPED_UNICODE_GRAPHEMES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// [`fold`] with original UTF-16 spans for search evidence. Each output scalar
/// points to its whole source grapheme, including discarded combining marks.
pub fn fold_with_map(value: &str, remove_accents: bool) -> (String, Vec<Range<usize>>) {
    if value.is_ascii() {
        // Each byte is its own source grapheme, except CRLF: both scalars keep its whole span.
        let bytes = value.as_bytes();
        let spans = (0..bytes.len())
            .map(|at| {
                let cr = bytes[at] == b'\r' && bytes.get(at + 1) == Some(&b'\n');
                let lf = bytes[at] == b'\n' && at > 0 && bytes[at - 1] == b'\r';
                at - usize::from(lf)..at + 1 + usize::from(cr)
            })
            .collect();
        return (value.to_ascii_lowercase(), spans);
    }
    let lowered = value.to_lowercase();
    let mut sources = Vec::new();
    let mut at = 0;
    for ch in value.chars() {
        let start = at;
        at += ch.len_utf16();
        for _ in ch.to_lowercase() {
            sources.push(start..at);
        }
    }
    let mut output = String::new();
    let mut spans = Vec::new();
    let mut source_at = 0;
    for grapheme in lowered.graphemes(true) {
        #[cfg(test)]
        MAPPED_UNICODE_GRAPHEMES.with(|count| count.set(count.get() + 1));
        let count = grapheme.chars().count();
        let contributors = &sources[source_at..source_at + count];
        source_at += count;
        let span =
            contributors.first().map_or(0, |s| s.start)..contributors.last().map_or(0, |s| s.end);
        let folded = if remove_accents {
            fold_lowered(grapheme)
        } else {
            grapheme.nfkc().collect()
        };
        for ch in folded.chars() {
            output.push(ch);
            spans.push(span.clone());
        }
    }
    // Compatibility decomposition can make adjacent raw graphemes compose:
    // `ㄱㅏ` becomes the Hangul L+V pair and then one syllable. Compose the
    // complete output and union the contributing original spans.
    let mut composed = String::new();
    let mut composed_spans = Vec::new();
    let mut at = 0;
    for grapheme in output.graphemes(true) {
        let count = grapheme.chars().count();
        let contributors = &spans[at..at + count];
        at += count;
        let span =
            contributors.first().map_or(0, |s| s.start)..contributors.last().map_or(0, |s| s.end);
        for ch in grapheme.nfc() {
            composed.push(ch);
            composed_spans.push(span.clone());
        }
    }
    let output = composed;
    let spans = composed_spans;
    debug_assert_eq!(
        output,
        if remove_accents {
            fold(value, true)
        } else {
            fold(value, false)
        }
    );
    (output, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_search_evidence_skips_unicode_normalization_and_keeps_crlf_spans() {
        for remove_accents in [true, false] {
            MAPPED_UNICODE_GRAPHEMES.with(|count| count.set(0));
            let (folded, spans) = fold_with_map("AB\r\nCd", remove_accents);
            assert_eq!(folded, "ab\r\ncd");
            assert_eq!(spans, vec![0..1, 1..2, 2..4, 2..4, 4..5, 5..6]);
            assert_eq!(
                MAPPED_UNICODE_GRAPHEMES.with(|count| count.get()),
                0,
                "I-25: ASCII search evidence must skip per-grapheme Unicode normalization; see fold_with_map"
            );
        }
    }

    /// Search asks the plain fold whether a text holds the word before it asks
    /// for the map (`substring_spans`), so the two must give the same string.
    #[test]
    fn the_mapped_fold_is_the_plain_fold() {
        let chars = "aA Σς.İßﬁǅ½é\u{301}\u{345}Å\u{200d}ㄱㅏ\u{1100}\u{1161}\u{11a8}ｶﾞ\r\n🧠Ω";
        for a in chars.chars() {
            for b in chars.chars() {
                for c in chars.chars() {
                    let text = String::from_iter([a, b, c]);
                    assert_eq!(fold_with_map(&text, true).0, fold(&text, true), "{text:?}");
                    assert_eq!(
                        fold_with_map(&text, false).0,
                        fold(&text, false),
                        "{text:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn every_ascii_byte_but_crlf_is_its_own_grapheme() {
        let bytes: Vec<u8> = (0..128).collect();
        for a in &bytes {
            for b in &bytes {
                for c in b"\r\na" {
                    let text = String::from_utf8(vec![*a, *b, *c]).unwrap();
                    let spans: Vec<_> = text
                        .grapheme_indices(true)
                        .flat_map(|(at, g)| std::iter::repeat_n(at..at + g.len(), g.len()))
                        .collect();
                    assert_eq!(fold_with_map(&text, true).1, spans, "{text:?}");
                }
            }
        }
    }

    #[test]
    fn master_accent_fold_policy_keeps_letter_making_marks() {
        // a3e7bfda9: Latin/Greek/RTL accents, strokes, ignorable marks,
        // Cyrillic ё, and compatibility width fold; letter-making marks stay.
        for (raw, plain) in [
            ("café", "cafe"),
            ("Příliš žluťoučký kůň", "prilis zlutoucky kun"),
            ("γειά", "γεια"),
            ("שָׁלוֹם", "שלום"),
            ("مَرْحَبًا", "مرحبا"),
            ("ёлка", "елка"),
            ("Łódź", "lodz"),
            ("Øresund", "oresund"),
            ("Đà Nẵng", "da nang"),
            ("Ħal", "hal"),
            ("Ŧ", "t"),
            ("Ｔｉｎｅ", "tine"),
            ("a\u{034f}b", "ab"),
        ] {
            assert_eq!(fold(raw, true), fold(plain, true), "{raw:?}");
        }
        for (raw, plain) in [
            ("が", "か"),
            ("ぱ", "は"),
            ("क्", "क"),
            ("कु", "क"),
            ("กุ", "ก"),
            ("ກຸ", "ກ"),
            ("ཀི", "ཀ"),
            ("й", "и"),
            ("ї", "і"),
            ("ў", "у"),
            ("ѐ", "е"),
        ] {
            assert_ne!(fold(raw, true), fold(plain, true), "{raw:?}");
        }
        let (folded, spans) = fold_with_map("🧠 cafe\u{301} café", true);
        assert_eq!(folded, "🧠 cafe cafe");
        assert_eq!(spans[5], 6..8);
        assert_eq!(spans[6], 8..9);
    }

    #[test]
    fn master_a6_compatibility_fixtures_keep_source_ranges() {
        // 48321626a/6370058fa fold.rs accepted_a6_fixtures: ligatures,
        // width, Jamo composition, dotted I and contextual sigma.
        for (raw, folded, span_at) in [
            ("ofﬁce", "office", (2, 2..3)),
            ("😀Ｔｉｎｅ", "😀tine", (1, 2..3)),
            ("ㄱㅏ", "가", (0, 0..2)),
            ("İstanbul", "istanbul", (0, 0..1)),
            ("ΟΣ Σ", "ος σ", (1, 1..2)),
        ] {
            let (mapped, spans) = fold_with_map(raw, true);
            assert_eq!(fold(raw, true), folded, "{raw:?}");
            assert_eq!(mapped, folded, "{raw:?}");
            assert_eq!(spans[span_at.0], span_at.1, "{raw:?}");
        }
        assert_ne!(fold("Straße", true), fold("STRASSE", true));
    }

    #[test]
    fn master_a6_reordering_and_hangul_fixtures_match_mapped_text() {
        for (raw, expected) in [
            ("prefix ㄱ\u{301}ㅏ suffix", "prefix 가 suffix"),
            ("한글", "한글"),
            ("Kelvin", "kelvin"),
            ("Ｐｒｏｊｅｃｔ ｶﾞｲﾄﾞ 豈", "project ガイド 豈"),
            ("a\u{301}", "a"),
            ("ΟΣ Σ", "ος σ"),
        ] {
            let (mapped, spans) = fold_with_map(raw, true);
            assert_eq!(fold(raw, true), expected, "{raw:?}");
            assert_eq!(mapped, expected, "{raw:?}");
            assert_eq!(spans.len(), mapped.chars().count(), "{raw:?}");
        }
    }

    /// Composed and decomposed accents and other scripts, with accent removal
    /// on and off.
    #[test]
    fn the_accent_choice_folds_each_script_and_form() {
        for (raw, removed, kept) in [
            ("Caf\u{e9}", "cafe", "caf\u{e9}"),
            ("Cafe\u{301}", "cafe", "caf\u{e9}"),
            ("\u{401}\u{43b}\u{43a}\u{430}", "елка", "ёлка"),
            ("\u{435}\u{308}", "е", "ё"),
            ("γειά", "γεια", "γειά"),
            ("שָׁלוֹם", "שלום", "שָׁלוֹם"),
            ("한글", "한글", "한글"),
            ("Ｔｉｎｅ", "tine", "tine"),
            ("Łódź", "lodz", "łódź"),
        ] {
            for (remove_accents, expected) in [(true, removed), (false, kept)] {
                let plain = fold(raw, remove_accents);
                let (mapped, spans) = fold_with_map(raw, remove_accents);
                assert_eq!(plain, expected, "{raw:?} {remove_accents}");
                assert_eq!(mapped, expected, "{raw:?} {remove_accents}");
                assert_eq!(spans.len(), mapped.chars().count(), "{raw:?}");
            }
        }
    }
}
