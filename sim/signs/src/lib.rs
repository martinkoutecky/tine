//! Words for tests by chance. Give each writer its own prefix and each word a number.
//! tests/app/thread/tinekit.py reads the same lines in the same order.
use std::sync::LazyLock;

pub static SAMPLES: LazyLock<Vec<&str>> =
    LazyLock::new(|| include_str!("../words.txt").lines().collect());

pub fn sample(n: usize) -> &'static str {
    SAMPLES[n % SAMPLES.len()]
}

pub fn word(n: usize) -> String {
    format!("{n}{}", sample(n))
}

/// Of one or two signs, where each letter is typed by itself and a longer word only makes the search longer.
pub fn brief(n: usize) -> &'static str {
    static BRIEF: LazyLock<Vec<&str>> = LazyLock::new(|| {
        SAMPLES
            .iter()
            .copied()
            .filter(|s| s.chars().count() < 3)
            .collect()
    });
    BRIEF[n % BRIEF.len()]
}

/// Where a word must stay one for who takes a text apart into words, also with a number on both sides: 字 stands alone there,
/// and a sign that is no letter parts two numbers. None of `short`, so that no new word is an old one with more behind it.
pub fn token(n: usize) -> &'static str {
    static TOKENS: LazyLock<Vec<&str>> = LazyLock::new(|| {
        let is_one = |s: &&str| page::words(&format!("t1{s}1")).len() == 1;
        SAMPLES
            .iter()
            .copied()
            .filter(|s| s.len() > 1 && !SHORT.contains(s))
            .filter(is_one)
            .collect()
    });
    TOKENS[n % TOKENS.len()]
}

const SHORT: [&str; 3] = ["ß", "ř", "x"];
/// Three words of one letter, for texts that say the same again and again; of two bytes and of one. Which three it is moves
/// the known faults of foreign (`promised.rs`: "stamps", "mine") by one or two runs, and some are at their limit.
pub fn short(n: usize) -> &'static str {
    SHORT[n % SHORT.len()]
}

#[test]
fn the_number_has_an_end_and_the_sample_stays_whole() {
    for (n, s) in SAMPLES.iter().enumerate() {
        assert!(!s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()));
        assert!(!s.contains(|c: char| c.is_ascii_whitespace()) && s.trim() == *s);
        assert_eq!(word(n).trim_start_matches(|c: char| c.is_ascii_digit()), *s);
        assert_eq!(page::words(&format!("t{n}{}{n}", token(n))).len(), 1);
        assert!(page::words(short(n)).len() == 1 && SAMPLES.contains(&short(n)));
    }
}
