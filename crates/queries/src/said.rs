//! What a query says of somebody's own, beside the words of its language: that is asked before a query is shown to others.
use page::{State, key_words_in, words_in};

/// Of the languages in which one asks.
const ASKING: &str = "and or not task todo doing done later waiting wait canceled cancelled progress tags tag property page \
    between priority sort by sample group aggregate journal any search content regex ref namespace all \
    created at last modified asc desc today yesterday tomorrow now current blocks pages where is has under \
    state status table board list view columns limit find in b p t m d block marker contains clojure \
    properties name string result transform inputs query title true false nil a";

/// What a query says beside the words of its language: each name, whole, and each other word with those beside it.
pub fn said(query: &str) -> Vec<String> {
    let is_small = |word: &str| {
        let number = word.strip_suffix(['d', 'w', 'm', 'y', 'h']).unwrap_or(word);
        !number.is_empty() && number.len() <= 2 && number.bytes().all(|b| b.is_ascii_digit())
    };
    // as they are written there: a name mostly has a large letter
    let is_asking = |word: &str| {
        ASKING.split_ascii_whitespace().any(|one| one == word) || State::of_word(word).is_some() || is_small(word)
    };
    let mut all = vec![];
    let mut rest = query;
    while let Some(from) = rest.find(|c| "()[]{}\"'#,;".contains(c)).or((!rest.is_empty()).then_some(rest.len())) {
        let mut together = vec![];
        for word in words_in(&rest[..from]).map(|word| &rest[word]) {
            if is_asking(word) {
                all.push(together.join(" "));
                together.clear();
            } else {
                together.extend(key_words_in(word));
            }
        }
        all.push(together.join(" "));
        rest = &rest[from..];
        let (open, close) = match rest {
            _ if rest.starts_with("[[") => ("[[", "]]"),
            _ if rest.starts_with('"') => ("\"", "\""),
            _ if rest.starts_with('\'') => ("'", "'"),
            _ => {
                rest = rest.get(1..).unwrap_or_default();
                continue;
            }
        };
        let inside = &rest[open.len()..];
        let (name, behind) = inside.split_once(close).unwrap_or((inside, ""));
        if open == "[[" || State::of_word(name).is_none() {
            all.push(key_words_in(name).join(" "));
        }
        rest = behind;
    }
    all.retain(|said| !said.is_empty());
    all
}
