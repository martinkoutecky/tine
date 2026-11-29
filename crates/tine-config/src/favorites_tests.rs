//! The favorites save's decision, at `edit::set_favorites`: every input the
//! favorites reviews named, and a generated property for the rest.

use super::{set_favorites, Favorites, FavoritesEdit};
use std::io;

#[derive(Debug)]
enum Want {
    Write(&'static str),
    Unchanged,
    Changed(&'static [&'static str], Option<&'static str>),
    Invalid,
}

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

const AB: &[&str] = &["A", "B"];

/// (label, file, sent, expected, disposition). A non-write returns no text,
/// so the file keeps every byte.
#[allow(clippy::type_complexity)]
fn table() -> Vec<(
    &'static str,
    &'static str,
    (&'static [&'static str], Option<&'static str>),
    Option<(&'static [&'static str], Option<&'static str>)>,
    Want,
)> {
    use Want::*;
    let add: (&[&str], _) = (&["A", "B", "X"], None);
    let base = Some((AB, None));
    let arranged = Some((AB, Some("Favorites")));
    let page_edit: (&[&str], _) = (AB, Some("Favorites"));
    let mut rows = vec![
        // The race: the window computed from A, B; something else wrote meanwhile.
        (
            "add, nothing delivered",
            r#"{:favorites ["A" "B"]}"#,
            add,
            base,
            Write(r#"{:favorites ["A" "B" "X"]}"#),
        ),
        (
            "add over a delivered C",
            r#"{:favorites ["A" "B" "C"]}"#,
            add,
            base,
            Changed(&["A", "B", "C"], None),
        ),
        (
            "add over a delivered removal",
            r#"{:favorites ["A"]}"#,
            add,
            base,
            Changed(&["A"], None),
        ),
        (
            "add over a delivered reorder",
            r#"{:favorites ["B" "A"]}"#,
            add,
            base,
            Changed(&["B", "A"], None),
        ),
        (
            "add over a delivered missing key",
            "{:x 1}",
            add,
            base,
            Changed(&[], None),
        ),
        (
            "add over a delivered case variant",
            r#"{:favorites ["a" "B"]}"#,
            add,
            base,
            Changed(&["a", "B"], None),
        ),
        (
            "a flat add leaves a switched pointer",
            r#"{:favorites ["A" "B"] :tine/favorites-page "Other"}"#,
            add,
            base,
            Write(r#"{:favorites ["A" "B" "X"] :tine/favorites-page "Other"}"#),
        ),
        (
            "add over a commented vector",
            "{:favorites [\"A\" ; note\n \"B\"]}",
            add,
            base,
            Invalid,
        ),
        (
            "remove A, nothing delivered",
            r#"{:favorites ["A" "B"]}"#,
            (&["B"], None),
            base,
            Write(r#"{:favorites ["B"]}"#),
        ),
        (
            "move over the same reorder",
            r#"{:favorites ["B" "A"]}"#,
            (&["B", "A"], None),
            base,
            Unchanged,
        ),
        (
            "label edit, nothing delivered",
            r#"{:favorites ["A" "B"] :tine/favorites-page "Favorites"}"#,
            page_edit,
            arranged,
            Unchanged,
        ),
        (
            "label edit over a delivered C",
            r#"{:favorites ["A" "B" "C"] :tine/favorites-page "Favorites"}"#,
            page_edit,
            arranged,
            Changed(&["A", "B", "C"], Some("Favorites")),
        ),
        (
            "label edit over a pointer switch",
            r#"{:favorites ["A" "B"] :tine/favorites-page "Other"}"#,
            page_edit,
            arranged,
            Changed(&["A", "B"], Some("Other")),
        ),
        (
            "page adopt adds P",
            r#"{:favorites ["A" "B"] :tine/favorites-page "Favorites"}"#,
            (&["A", "B", "P"], Some("Favorites")),
            arranged,
            Write(r#"{:favorites ["A" "B" "P"] :tine/favorites-page "Favorites"}"#),
        ),
        (
            "first arrangement sets the pointer",
            r#"{:favorites ["A" "B"]}"#,
            (&["A", "B"], Some("Favorites")),
            base,
            Write("{\n :tine/favorites-page \"Favorites\"\n:favorites [\"A\" \"B\"]}"),
        ),
        (
            "no expected and a difference",
            r#"{:favorites ["A"]}"#,
            add,
            None,
            Changed(&["A"], None),
        ),
        (
            "no expected, already held",
            r#"{:favorites ["A" "B" "X"]}"#,
            add,
            None,
            Unchanged,
        ),
        // A removal the file already holds writes nothing, whatever spells empty.
        (
            "unstar over []",
            "{:favorites []}",
            (&[], None),
            Some((&["A"], None)),
            Unchanged,
        ),
        (
            "unstar over nil",
            "{:favorites nil}",
            (&[], None),
            Some((&["A"], None)),
            Unchanged,
        ),
        (
            "unstar over a missing key",
            "{:x 1}",
            (&[], None),
            Some((&["A"], None)),
            Unchanged,
        ),
        (
            "unstar over a missing file",
            "{}\n",
            (&[], None),
            Some((&["A"], None)),
            Unchanged,
        ),
        (
            "unstar over an empty split vector",
            "{:favorites [\n]}",
            (&[], None),
            Some((&["A"], None)),
            Unchanged,
        ),
        (
            "unstar A over a commented C",
            "{:favorites [\"C\" ; note\n]}",
            (&["B"], None),
            base,
            Invalid,
        ),
        (
            "unstar A over a split-gap C",
            "{:favorites [\n \"C\"\n]}",
            (&["B"], None),
            base,
            Changed(&["C"], None),
        ),
        // Allowances: the empty spelling and whitespace between elements.
        (
            "nil over []",
            "{:favorites nil}",
            (&["X"], None),
            Some((&[], None)),
            Write(r#"{:favorites ["X"]}"#),
        ),
        (
            "a newline-comma gap",
            "{:favorites [\"A\",\n \"B\"]}",
            add,
            base,
            Write(r#"{:favorites ["A" "B" "X"]}"#),
        ),
        (
            "tabs and CRs",
            "{:favorites [\t\"A\"\r\n,\"B\" ]}",
            add,
            base,
            Write(r#"{:favorites ["A" "B" "X"]}"#),
        ),
        (
            "a key with no value",
            "{:x 1 :favorites}",
            add,
            Some((&[], None)),
            Write(r#"{:x 1 :favorites ["A" "B" "X"]}"#),
        ),
        // The edit's strict read comes first.
        (
            "a malformed root",
            "{:favorites [\"A\" \"B\"]",
            (AB, None),
            base,
            Invalid,
        ),
        (
            "duplicate keys",
            r#"{:favorites ["A" "B"] :favorites ["A" "B"]}"#,
            (AB, None),
            base,
            Invalid,
        ),
        ("not a map", r#"["A" "B"]"#, (AB, None), base, Invalid),
    ];
    // A value whose text is not what Tine writes for what it denotes.
    for (label, file) in [
        ("element 42", r#"{:favorites ["A" 42]}"#),
        ("element true", r#"{:favorites ["A" true]}"#),
        ("element nil", r#"{:favorites ["A" nil]}"#),
        ("element :C", r#"{:favorites ["A" :C]}"#),
        ("element C", r#"{:favorites ["A" C]}"#),
        ("element [\"C\"]", r#"{:favorites ["A" ["C"]]}"#),
        ("element {\"C\" 1}", r#"{:favorites ["A" {"C" 1}]}"#),
        ("element #{\"C\"}", r#"{:favorites ["A" #{"C"}]}"#),
        ("element (\"C\")", r#"{:favorites ["A" ("C")]}"#),
        ("element \\uD800", r#"{:favorites ["A" "\uD800"]}"#),
        ("element \\C", r#"{:favorites ["A" \C]}"#),
        ("element \\u0043", r#"{:favorites ["A" \u0043]}"#),
        ("element \\o103", r#"{:favorites ["A" \o103]}"#),
        ("escaped string", r#"{:favorites ["A" "\u0043"]}"#),
        ("escaped Café", r#"{:favorites ["A" "Caf\u00e9"]}"#),
        ("octal escape", r#"{:favorites ["A" "\o103"]}"#),
        ("a discard inside", r#"{:favorites ["A" #_"C"]}"#),
        ("a discard first", r#"{:favorites [#_"C" "A"]}"#),
        ("a comment at the end", "{:favorites [\"A\" ; c\n]}"),
        ("NBSP between", "{:favorites [\"A\"\u{a0}]}"),
        ("element metadata", r#"{:favorites ["A" ^:m "C"]}"#),
        ("vector metadata", r#"{:favorites ^:meta ["A"]}"#),
        ("a tagged queue", r#"{:favorites #queue ["A"]}"#),
        ("a set", r#"{:favorites #{"A"}}"#),
        ("a list", r#"{:favorites ("A")}"#),
        ("a keyword", r#"{:favorites :A}"#),
        ("a string", r#"{:favorites "A"}"#),
        ("a map", r#"{:favorites {"A" 1}}"#),
    ] {
        rows.push((
            label,
            file,
            (&["A", "B"], None),
            Some((&["A"], None)),
            Invalid,
        ));
    }
    // The pointer is checked only when a save writes it.
    for (label, file) in [
        (
            "pointer \"\"",
            r#"{:favorites ["A"] :tine/favorites-page ""}"#,
        ),
        (
            "pointer blank",
            r#"{:favorites ["A"] :tine/favorites-page " "}"#,
        ),
        (
            "pointer tab",
            "{:favorites [\"A\"] :tine/favorites-page \"\t\"}",
        ),
        (
            "pointer Unicode space",
            "{:favorites [\"A\"] :tine/favorites-page \"\u{2003}\"}",
        ),
        (
            "pointer \\uD800",
            r#"{:favorites ["A"] :tine/favorites-page "\uD800"}"#,
        ),
        (
            "pointer escaped",
            r#"{:favorites ["A"] :tine/favorites-page "F\u0061vs"}"#,
        ),
        (
            "pointer character",
            r#"{:favorites ["A"] :tine/favorites-page \F}"#,
        ),
        (
            "pointer keyword",
            r#"{:favorites ["A"] :tine/favorites-page :Favs}"#,
        ),
        (
            "pointer map",
            r#"{:favorites ["A"] :tine/favorites-page {:a "b"}}"#,
        ),
    ] {
        rows.push((
            label,
            file,
            (&["A"], Some("Favorites")),
            Some((&["A"], None)),
            Invalid,
        ));
        rows.push((
            label,
            file,
            (&["A", "B"], None),
            Some((&["A"], None)),
            Want::Write(""),
        ));
    }
    rows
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
