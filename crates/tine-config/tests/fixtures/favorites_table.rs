//! The favorites decision's named inputs and their dispositions: shared by
//! the decision's own test and the store's byte-for-byte test.

#[derive(Debug)]
#[allow(dead_code)] // the store test reads no written text
pub enum Want {
    Write(&'static str),
    Unchanged,
    Changed(&'static [&'static str], Option<&'static str>),
    Invalid,
}

const AB: &[&str] = &["A", "B"];

/// (label, file, sent, expected, disposition). A non-write returns no text,
/// so the file keeps every byte.
#[allow(clippy::type_complexity)]
pub fn table() -> Vec<(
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
