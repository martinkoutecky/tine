//! Formulas as texts (chapter 09): what is refused and where, the stored line, a name changed. What they come to: `facts`.
#![allow(clippy::disallowed_types)]

use page::formula::{Mistake, Named, from_stored, read, renamed, to_stored};
use serde_json::Value;

#[test]
fn stored_lines() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/formulas/stored-lines.json");
    let cases: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 5);
    let text = |case: &Value, key: &str| case[key].as_str().unwrap().to_owned();
    let mut cases: Vec<_> = cases.iter().map(|c| (text(c, "expression"), text(c, "stored"))).collect();
    let more = [
        ("(((((a)))))", "( ( ( ( (a)))))"),
        ("'((' + b", "'( (' + b"),
        ("\"it's #1\"", "\"it's \\#1\""),
        ("'\\\\' + '#'", "'\\\\' + '\\#'"),
        ("'\\'#'", "'\\'\\#'"),
        // a mistake is kept as it was typed
        ("1 + ", "1 + "),
        ("'open #", "'open \\#"),
        ("€ (( #", "€ ( ( #"),
    ];
    cases.extend(more.map(|(a, b)| (a.to_owned(), b.to_owned())));
    for (text, stored) in cases {
        assert_eq!(to_stored(&text), stored);
        assert_eq!(from_stored(&stored), text);
    }
    assert_eq!(to_stored("if(a,\n1, 2)"), "if(a, 1, 2)"); // a property has one line
}

#[test]
fn mistakes_and_their_places() {
    let place = |text: &str| match read(text) {
        Err(Mistake::Unexpected(at)) => (text[at.clone()].to_owned(), at.start),
        Err(Mistake::NotClosed(at)) => (format!("open {}", &text[at.clone()]), at.start),
        other => (format!("{other:?}"), 0),
    };
    for (text, what, at) in [
        ("", "Err(Empty)", 0),
        (" \n", "Err(Empty)", 0),
        ("(1 + (2", "open (", 5),
        ("today(", "", 6),
        ("if(a, 'é", "open '", 6),
        ("'a \\q'", "\\q", 3),
        ("a = 1", "=", 2),
        ("a & b", "&", 2),
        ("1 €", "€", 2),
        ("1 2", "2", 2),
        ("1 +", "", 3),
        ("a..b", ".", 2),
        ("formula. 2", "2", 9),
        ("formula.", "", 8),
        ("1)", ")", 1),
        ("if(a b)", "b", 5),
        ("if(a,)", ")", 5),
    ] {
        assert_eq!(place(text), (what.to_owned(), at), "{text}");
    }
    assert_eq!(read(&"9".repeat(400)), Err(Mistake::TooLarge));
    let before = std::time::Instant::now();
    for text in ["(".repeat(100_000), "a".repeat(1_000_000), "!".repeat(15_000), "1+".repeat(7_000)] {
        assert!(matches!(read(&text), Err(Mistake::TooLong)));
    }
    assert!(before.elapsed().as_millis() < 500);
}

#[test]
fn a_column_or_a_formula_renamed() {
    let name = "čas";
    for (text, old, new, expected) in [
        (
            "cost  *cost + formula.cost+ 'cost' + cost-x + a.cost + cost.cost()",
            "cost",
            "price",
            "price  *price + formula.cost+ 'cost' + cost-x + a.cost + price.cost()",
        ),
        ("Due_Date - due-date", "Due Date", "end day", "end-day - end-day"),
        ("( (cost)) + '\\#cost'", "cost", "cena", "( (cena)) + '\\#cost'"), // as it stands in the file
        ("c\u{30c}as + 1", name, "doba", "doba + 1"),
        ("cost + قیمت\u{200c}ها", "قیمت\u{200c}ها", "قیمت", "cost + قیمت"),
        ("if(if > 1, if, 2)", "if", "x", "if(x > 1, x, 2)"),
        ("today() + today", "today", "x", "today() + x"),
        ("a", "b", "no name at all (!)", "a"),
        ("cost * (", "cost", "price", "price * ("), // with a mistake too
        ("cost + 'open cost", "cost", "price", "price + 'open cost"),
        ("state + 1", "state", "x", "state + 1"), // is the task's
    ] {
        assert_eq!(renamed(text, Named::Column, old, new).as_deref(), Some(expected), "{text}");
    }
    let formula = |new| renamed("formula.a + a + formula . a.length", Named::Formula, "A", new);
    assert_eq!(formula("b").as_deref(), Some("formula.b + a + formula . b.length"));
    assert_eq!(formula("state").as_deref(), Some("formula.state + a + formula . state.length"));
    assert_eq!(formula("a b(c)"), None);
    // It would mean something else afterwards.
    for new in ["2nd", "a.b", "true", "null", "cena (Kč)", "", " ", "-x", "state", "Tags", "x'", "formula", "x + x"] {
        assert_eq!(renamed("cost.round() + cost", Named::Column, "cost", new), None, "{new}");
    }
}

#[test]
fn rename_after_bad_token_skips_literal() {
    let source = "€ cost + 'cost' + cost + 'cost";
    assert_eq!(renamed(source, Named::Column, "cost", "fee").unwrap(), "€ fee + 'cost' + fee + 'cost");
}

#[test]
fn quoted_hash_and_double_open_round_trip() {
    let source = "((cost + '#tag')) + 'unfinished #";
    assert_eq!(from_stored(&to_stored(source)), source);
    assert!(read("formula.1-a").is_ok());
}
