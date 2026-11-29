//! The favorites save's decision, at `edit::set_favorites`: every input the
//! favorites reviews named, and a generated property for the rest.

use super::{set_favorites, Favorites, FavoritesEdit};
use std::io;

#[path = "../tests/fixtures/favorites_table.rs"]
mod table;
use table::{table, Want};

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

fn decide(
    source: &str,
    sent: (&[&str], Option<&str>),
    expected: Option<(&[&str], Option<&str>)>,
) -> io::Result<FavoritesEdit> {
    let sent_names = strings(sent.0);
    let expected_names = expected.map(|(names, _)| strings(names));
    let expected = expected.map(|(_, page)| Favorites {
        names: expected_names.as_deref().unwrap(),
        page,
    });
    let sent = Favorites {
        names: &sent_names,
        page: sent.1,
    };
    set_favorites(source, sent, expected)
}

#[test]
fn every_named_input_has_its_disposition() {
    for (label, file, sent, expected, want) in table() {
        let got = decide(file, sent, expected);
        match (&want, &got) {
            // A flat save leaves the pointer untouched, whatever it holds.
            (Want::Write(""), Ok(FavoritesEdit::Write(text))) => {
                assert!(text.contains(":favorites [\"A\" \"B\"]"), "{label}: {text}");
                let pointer = file.split(":tine/favorites-page").nth(1).unwrap();
                assert!(
                    text.ends_with(pointer),
                    "{label}: the pointer moved\n{text}"
                );
            }
            (Want::Write(text), Ok(FavoritesEdit::Write(got))) => assert_eq!(got, text, "{label}"),
            (Want::Unchanged, Ok(FavoritesEdit::Unchanged)) => {}
            (
                Want::Changed(names, page),
                Ok(FavoritesEdit::Changed {
                    names: got,
                    page: got_page,
                }),
            ) => {
                assert_eq!(got, names, "{label}");
                assert_eq!(got_page.as_deref(), *page, "{label}");
            }
            (Want::Invalid, Err(error)) => {
                assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{label}")
            }
            _ => panic!("{label}: wanted {want:?}, got {got:?}"),
        }
    }
}

/// Pieces of a `:favorites` value: elements, the gaps between them and the
/// wrappers around them.
const ELEMENTS: &[&str] = &[
    r#""A""#,
    r#""B b""#,
    r#""C\"q""#,
    r#""tab\t""#,
    r#""x\\y""#,
    r#""Caf\u00e9""#,
    r#""\u0041""#,
    r#""\uD800""#,
    r"\C",
    r"C",
    "42",
    ":k",
    "sym",
    "nil",
    "true",
    r#"["C"]"#,
    r#"{"C" 1}"#,
    r#"#{"C"}"#,
    r#"("C")"#,
    r#"^:m "A""#,
    r#""""#,
    r#"" ""#,
];
const GAPS: &[&str] = &[
    " ",
    ",",
    "\n",
    " ,\n\t",
    "\r\n",
    " ; c\n",
    " #_\"D\" ",
    " #_ 1 ",
    "\u{a0}",
];
const POINTERS: &[&str] = &[
    "",
    "nil",
    r#""P""#,
    r#""Favorites""#,
    r#""""#,
    r#"" ""#,
    r#""F\u0061vs""#,
    r"\F",
    ":P",
    r#"^:m "P""#,
    "42",
];

/// The value's text with each gap that is only whitespace and commas collapsed
/// to one space (none at the ends): what the old text must equal for a write.
fn collapsed(open: &str, close: &str, parts: &[(&str, &str)], tail: &str) -> String {
    let squash = |gap: &str, inner: bool| {
        if gap
            .chars()
            .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | ','))
        {
            if inner {
                " ".to_string()
            } else {
                String::new()
            }
        } else {
            gap.to_string()
        }
    };
    let mut text = open.to_string();
    for (i, (gap, element)) in parts.iter().enumerate() {
        text += &squash(gap, i > 0);
        text += element;
    }
    text += &squash(tail, false);
    text + close
}

#[test]
fn a_write_replaces_only_text_that_reads_back_as_expected() {
    let mut seed: u64 = 0x5eed_f00d;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let (mut writes, mut cases) = (0, 0);
    for _ in 0..4000 {
        let parts: Vec<(&str, &str)> = (0..next(4))
            .map(|_| (GAPS[next(GAPS.len())], ELEMENTS[next(ELEMENTS.len())]))
            .collect();
        let tail = GAPS[next(GAPS.len())];
        let (open, close) = [
            ("[", "]"),
            ("^:m [", "]"),
            ("#queue [", "]"),
            ("(", ")"),
            ("#{", "}"),
        ][next(5)];
        let shape = next(8);
        let value = match shape {
            0 => None,
            1 => Some("nil".to_string()),
            _ => Some(format!(
                "{open}{}{tail}{close}",
                parts
                    .iter()
                    .map(|(g, e)| format!("{g}{e}"))
                    .collect::<String>()
            )),
        };
        let pointer = POINTERS[next(POINTERS.len())];
        let mut source = String::from("{:x 1");
        if let Some(value) = &value {
            source += &format!(" :favorites {value}");
        }
        if !pointer.is_empty() {
            source += &format!(" :tine/favorites-page {pointer}");
        }
        source += "}";
        // The window read exactly what the file publishes.
        let read = crate::Config::parse(&source);
        let mut sent = read.favorites.clone();
        sent.push("Z".into());
        let page = next(2) == 0;
        let expected = Favorites {
            names: &read.favorites,
            page: read.favorites_page.as_deref(),
        };
        let sent_values = Favorites {
            names: &sent,
            page: page.then_some("New"),
        };
        cases += 1;
        let Ok(FavoritesEdit::Write(text)) = set_favorites(&source, sent_values, Some(expected))
        else {
            continue;
        };
        writes += 1;
        let expected_text = format!(
            "[{}]",
            read.favorites
                .iter()
                .map(|name| tine_base::edn::quote(name))
                .collect::<Vec<_>>()
                .join(" ")
        );
        let old = match (shape, value) {
            (0 | 1, _) => "[]".to_string(),
            _ => collapsed(open, close, &parts, tail),
        };
        assert_eq!(old, expected_text, "{source}");
        if page {
            let pointer_read = match pointer {
                "" | "nil" => None,
                text => Some(text.to_string()),
            };
            assert_eq!(
                pointer_read,
                read.favorites_page.as_deref().map(tine_base::edn::quote),
                "{source}"
            );
        }
        let back = crate::Config::parse(&text);
        assert_eq!(back.favorites, sent, "{source}\n{text}");
        if page {
            assert_eq!(back.favorites_page.as_deref(), Some("New"), "{text}");
        } else {
            assert_eq!(back.favorites_page, read.favorites_page, "{text}");
        }
    }
    // The generator reaches both outcomes.
    assert!(
        writes > 200 && writes < cases - 200,
        "{writes} writes of {cases}"
    );
}
