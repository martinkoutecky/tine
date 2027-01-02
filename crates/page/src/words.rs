use crate::name_key;
use std::ops::Range;
use unicode_normalization::char::is_combining_mark;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Letter,
    /// Of a script that puts no blanks between words: each stands for itself.
    Alone,
    Blank,
    Sign,
}

/// The words of a text (P8), and between them each stretch of blanks and each other sign.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut last = None;
    for (at, c) in text.char_indices() {
        let end = at + c.len_utf8();
        let sort = if is_mark(c) && at > 0 { None } else { Some(sort_of(c)) };
        match (sort, words.last_mut()) {
            (None, Some(word)) => word.end = end, // a mark belongs to what it stands on
            (Some(s @ (Sort::Letter | Sort::Blank)), Some(word)) if last == Some(s) => word.end = end,
            _ => words.push(at..end),
        }
        last = sort.or(last);
    }
    words
}

/// What nobody takes apart who compares two texts (T7): a word, a link or reference with its brackets, a key with its `::`,
/// equal signs in a row (`**`). Each blank stands by itself.
pub fn parts(text: &str) -> Vec<Range<usize>> {
    let mut parts = Vec::new();
    let mut at = 0;
    for word in words(text) {
        while at < word.end {
            let end = at + length_of_part(&text[at..], word.end - at);
            parts.push(at..end);
            at = end;
        }
    }
    parts
}

/// Of the first part. `word`: how long the word or sign is with which the text begins.
fn length_of_part(text: &str, word: usize) -> usize {
    let first = text.chars().next().expect("not at the end");
    if first.is_whitespace() {
        first.len_utf8()
    } else if first.is_alphanumeric() {
        word + if text[word..].starts_with("::") { 2 } else { 0 }
    } else if "()[]{}".contains(first) {
        word.max(link(text))
    } else {
        word.max(text.len() - text.trim_start_matches(first).len())
    }
}

/// How long the link or reference is with which this text begins.
fn link(text: &str) -> usize {
    let Some((open, close)) = [("[[", "]]"), ("((", "))")].into_iter().find(|(open, _)| text.starts_with(open)) else {
        return 0;
    };
    let line = text.lines().next().unwrap_or("");
    let (mut depth, mut at) = (0, 0);
    while let Some(c) = line[at..].chars().next() {
        if line[at..].starts_with(open) {
            (depth, at) = (depth + 1, at + 2);
        } else if line[at..].starts_with(close) {
            (depth, at) = (depth - 1, at + 2);
            if depth == 0 {
                return at;
            }
        } else {
            at += c.len_utf8();
        }
    }
    0
}

/// Is this piece of `words` a word?
pub fn is_word(piece: &str) -> bool {
    piece.chars().next().is_some_and(|c| matches!(sort_of(c), Sort::Letter | Sort::Alone))
}

/// Does `new`, written behind `before`, begin another word there? Blanks belong to the word behind them, signs to the one
/// before.
pub fn begins_word(before: &str, new: &str) -> bool {
    let last = before.char_indices().rev().find(|(_, c)| !is_mark(*c)).map_or(0, |(at, _)| at);
    let (old, first) = (&before[last..], new.chars().take(1).collect::<String>());
    let is_one = words(&[old, &first].concat()).iter().all(|piece| piece.start != old.len());
    let is_blank = |text: &str| text.starts_with(char::is_whitespace);
    !is_one && !is_blank(old) && (is_blank(&first) || is_word(old) && is_word(&first))
}

fn sort_of(c: char) -> Sort {
    match c {
        _ if c.is_whitespace() => Sort::Blank,
        '\u{0e00}'..='\u{0fff}' // Thai, Lao, Tibetan
        | '\u{1000}'..='\u{109f}' // Burmese
        | '\u{1780}'..='\u{17ff}' // Khmer
        | '\u{3040}'..='\u{30ff}' // kana
        | '\u{31f0}'..='\u{31ff}'
        | '\u{3400}'..='\u{9fff}' // Chinese characters
        | '\u{f900}'..='\u{faff}'
        | '\u{20000}'..='\u{3ffff}'
            if c.is_alphanumeric() =>
        {
            Sort::Alone
        }
        _ if c.is_alphanumeric() => Sort::Letter,
        _ => Sort::Sign,
    }
}

/// Signs that are put on the character before them, and the two that join letters or keep them apart within a word.
fn is_mark(c: char) -> bool {
    matches!(c, '\u{200c}' | '\u{200d}') || is_combining_mark(c)
}

/// The words of this text, each letter with its marks, and nothing else: to ask whether one text says what another says. Of a
/// script without blanks a whole row is one.
pub fn words_in(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let from = at + text[at..].find(char::is_alphanumeric)?;
        let is_behind = |c: char| !c.is_alphanumeric() && !is_mark(c);
        at = text[from..].find(is_behind).map_or(text.len(), |end| from + end);
        Some(from..at)
    })
}

/// As names are compared, so in small letters.
pub fn key_words_in(text: &str) -> Vec<String> {
    let key = name_key(text);
    words_in(&key).map(|word| key[word].to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(text: &str) -> Vec<&str> {
        words(text).into_iter().map(|r| &text[r]).collect()
    }

    #[test]
    fn words_blanks_and_signs() {
        assert_eq!(pieces("call  Vera, v2!"), ["call", "  ", "Vera", ",", " ", "v2", "!"]);
        assert_eq!(pieces(""), [""; 0]);
    }

    #[test]
    fn a_mark_stays_on_its_letter() {
        assert_eq!(pieces("cafe\u{301} x"), ["cafe\u{301}", " ", "x"]);
        for word in ["বিশ্ব", "தமிழ்", "తెలుగు", "ಕನ್ನಡ", "മലയാളം", "हिन्दी", "می\u{200c}خواهم", "❤\u{fe0f}"]
        {
            assert_eq!(pieces(&format!("{word} x")), [word, " ", "x"]);
        }
    }

    #[test]
    fn scripts_without_blanks() {
        assert_eq!(pieces("私は犬 in 日本"), ["私", "は", "犬", " ", "in", " ", "日", "本"]);
        assert_eq!(pieces("ที่นี่"), ["ที่", "นี่"]);
    }

    #[test]
    fn where_a_word_begins_as_one_writes() {
        let steps = |text: &str| {
            let mut steps = String::new();
            for (at, c) in text.char_indices() {
                let begins = at > 0 && begins_word(&text[..at], &text[at..]);
                steps.extend(begins.then_some('|').into_iter().chain([c]));
            }
            steps
        };
        assert_eq!(steps("don't call  Vera, (now)"), "don't| call|  Vera,| (now)");
        assert_eq!(steps("cafe\u{301}s au\nlait"), "cafe\u{301}s| au|\nlait");
        assert_eq!(steps("日本。 語 ok"), "日|本。| 語| ok");
        assert_eq!(steps("ที่นี่"), "ที่|นี่");
    }

    #[test]
    fn links_keys_and_signs_in_a_row_are_one_part() {
        let pieces = |text: &'static str| parts(text).into_iter().map(|r| &text[r]).collect::<Vec<_>>();
        assert_eq!(pieces("**a** [[b [[c]] d]], x"), ["**", "a", "**", " ", "[[b [[c]] d]]", ",", " ", "x"]);
        assert_eq!(pieces("key:: 日本"), ["key::", " ", "日", "本"]);
        assert_eq!(pieces("a  [[b"), ["a", " ", " ", "[", "[", "b"]);
    }
}
