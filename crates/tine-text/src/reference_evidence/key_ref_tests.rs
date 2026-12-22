//! Generated property and directive rename cases (REG-MD-DIRECTIVE-RENAME-WS): every input is a template `{pre}{NAME}{post}`, a key or value line
//! put in a block shape and a line ending. The flags are the expected outcome (one per shape:
//! `R` renamed, `M` renamed and the U+FEFF beside the name goes with it, `U` unchanged, `.` no such input), selected from its families with the runs space,
//! several spaces, tab, NBSP, NEL, FF, U+001A, U+FEFF and U+3000; every line ending agrees.
//! Then the value lines (REG-PROP-VALUE-LEAD, `value_cases`), the bare-CR raw blocks and the
//! NEL-led prose. `tine-graph-features` reads this file too (its publishing test), so it names
//! nothing of this crate.

/// One input: the page text and its format; the slot holds `old` in any case.
pub(crate) struct Case {
    pub text: String,
    pub org: bool,
    /// The text after renaming `old` to `New` (`new` in a key slot, `New` in a value slot), or
    /// the text unchanged.
    #[allow(dead_code, reason = "expected rename bytes are checked in tine-core")]
    pub want: String,
}

const EOLS: [&str; 3] = ["\n", "\r\n", "\r"];

const SHAPES: [(&str, bool); 12] = [
    ("- Title\n  {L}\n", false),
    ("- Title\n  {L}\n  Body\n", false),
    ("Title\n{L}", false),
    ("{L}\n- Block\n", false),
    ("- Title\n  #+a: x\n  {L}\n", false),
    ("- {L}\n", false),
    ("- {L}\n  Body\n", false),
    ("- Title\n  a:: x\n  {L}\n", false),
    ("- Title\n  {L}\n  a:: x\n", false),
    ("a:: x\n{L}\n- Block\n", false),
    ("* Title\n{L}\n", true),
    ("{L}\n* Block\n", true),
];
const PROPERTY_SHAPES: [(&str, bool); 6] = [
    ("- Title\n  {L}\n", false),
    ("- {L}\n", false),
    ("- {L}\n  Body\n", false),
    ("{L}\n- Block\n", false),
    ("* Title\n:PROPERTIES:\n{L}\n:END:\n", true),
    (":PROPERTIES:\n{L}\n:END:\n* Block\n", true),
];

/// Every case, in table order.
pub(crate) fn cases() -> Vec<Case> {
    let mut out = Vec::new();
    let tables: [(&[(&str, &str)], &[(&str, bool)], &[&str], &str); 3] = [
        (DIRECTIVE_KEYS, &SHAPES, &EOLS, "new"),
        (DIRECTIVE_VALUES, &SHAPES, &EOLS, "New"),
        (PROPERTY_KEYS, &PROPERTY_SHAPES, &["\n", "\r\n"], "new"),
    ];
    for (lines, shapes, eols, new) in tables {
        for (line, flags) in lines {
            let at = line.to_ascii_lowercase().find("old").unwrap();
            let renamed = format!("{}{new}{}", &line[..at], &line[at + 3..]);
            let marked = renamed.replace('\u{feff}', "");
            for (&(shape, org), flag) in shapes.iter().zip(flags.bytes()) {
                if flag == b'.' {
                    continue;
                }
                for eol in eols {
                    let put = |l: &str| shape.replace("{L}", l).replace('\n', eol);
                    let want = put(match flag {
                        b'R' => &renamed,
                        b'M' => &marked,
                        _ => line,
                    });
                    let text = put(line);
                    out.push(Case { text, org, want });
                }
            }
        }
    }
    out
}

/// Directive key lines; the name slot holds `old`.
const DIRECTIVE_KEYS: &[(&str, &str)] = &[
    ("#+old: value", "RRRRRRRRRRRR"),
    ("#+old:value", "RRRRRRRRRRRR"),
    ("#+old:", "RRRRRRRRRRRR"),
    ("#+Old: value", "RRRRRRRRRRRR"),
    ("#+old:: value", "RRRRRRRURURR"),
    ("#+ old : value", "RRRURUURRURU"),
    (" #+old: value", "RRRRRRRRRRRR"),
    ("#+ old: value", "RRRURUURRURU"),
    ("#+old : value", "RRRURUURRURU"),
    ("   #+old: value", "RRRRRRRRRRRR"),
    ("#+   old: value", "RRRURUURRURU"),
    ("#+old   : value", "RRRURUURRURU"),
    ("\t#+old: value", "RRRRRRRRRRRR"),
    ("#+\told: value", "RRRURUURRURR"),
    ("#+old\t: value", "RRRURUURRURR"),
    ("\u{a0}#+old: value", "UUURURRUURUR"),
    ("#+\u{a0}old: value", "RRRRRRRRRRRR"),
    ("#+old\u{a0}: value", "RRRRRRRRRRRR"),
    ("\u{85}#+old: value", "UUUUUUUUUUUU"),
    ("#+\u{85}old: value", "RRRRRRRRRRRR"),
    ("#+old\u{85}: value", "RRRRRRRRRRRR"),
    ("\u{c}#+old: value", "RRRRRRRRRRRR"),
    ("#+\u{c}old: value", "RRRURUURRURR"),
    ("#+old\u{c}: value", "RRRURUURRURR"),
    ("\u{1a}#+old: value", "RRRRRRRRRRRR"),
    ("#+\u{1a}old: value", "UUUUUUUUUUUU"),
    ("#+old\u{1a}: value", "UUUUUUUUUUUU"),
    ("\u{feff}#+old: value", "UUURURRUURUR"),
    ("#+\u{feff}old: value", "MMMMMMMMMMMM"),
    ("#+old\u{feff}: value", "MMMMMMMMMMMM"),
    ("\u{3000}#+old: value", "UUURURRUURUR"),
    ("#+\u{3000}old: value", "RRRRRRRRRRRR"),
    ("#+old\u{3000}: value", "RRRRRRRRRRRR"),
];
/// Directive value lines; the name slot holds `Old`.
const DIRECTIVE_VALUES: &[(&str, &str)] = &[
    ("#+alias: Old", "RRRRRRRRRRRR"),
    ("#+alias:Old", "RRRRRRRRRRRR"),
    ("#+alias:\tOld", "RRRRRRRRRRRR"),
    ("#+alias:\u{a0}Old", "RRRRRRRRRRRR"),
    ("#+alias:\u{85}Old", "RRRRRRRRRRRR"),
    ("#+alias:\u{c}Old", "RRRRRRRRRRRR"),
    ("#+alias:\u{1a}Old", "RRRRRRRRRRRR"),
    ("#+alias:\u{feff}Old", "RRRRRRRRRRRR"),
    ("#+alias:\u{3000}Old", "RRRRRRRRRRRR"),
    ("#+alias: Old ", "RRRRRRRRRRRR"),
    ("#+alias: Old\u{1a}", "UUUUUUUUUUUU"),
    ("\u{1a}#+alias: Old", "RRRRRRRRRRRR"),
    ("\u{feff}#+alias: Old", "UUURURRUURUR"),
    ("\u{1a}#+alias:\u{1a}Old", "RRRRRRRRRRRR"),
    ("#+alias: [[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\t[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{a0}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{85}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{c}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{1a}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{feff}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias:\u{3000}[[Old]]", "RRRRRRRRRRRR"),
    ("#+alias: [[Old]] ", "RRRRRRRRRRRR"),
    ("#+alias: [[Old]]\u{1a}", "RRRRRRRRRRRR"),
    ("\u{1a}#+alias: [[Old]]", "RRRRRRRRRRRR"),
    ("\u{feff}#+alias: [[Old]]", "RRRRRRRRRRRR"),
    ("\u{1a}#+alias:\u{1a}[[Old]]", "RRRRRRRRRRRR"),
    ("#+tags: Old", "RRRRRRRRRRRR"),
    ("#+tags:Old", "RRRRRRRRRRRR"),
    ("#+tags:\tOld", "RRRRRRRRRRRR"),
    ("#+tags:\u{a0}Old", "RRRRRRRRRRRR"),
    ("#+tags:\u{85}Old", "RRRRRRRRRRRR"),
    ("#+tags:\u{c}Old", "RRRRRRRRRRRR"),
    ("#+tags:\u{1a}Old", "RRRRRRRRRRRR"),
    ("#+tags:\u{feff}Old", "RRRRRRRRRRRR"),
    ("#+tags:\u{3000}Old", "RRRRRRRRRRRR"),
    ("#+tags: Old ", "RRRRRRRRRRRR"),
    ("#+tags: Old\u{1a}", "UUUUUUUUUUUU"),
    ("\u{1a}#+tags: Old", "RRRRRRRRRRRR"),
    ("\u{feff}#+tags: Old", "UUURURRUURUR"),
    ("\u{1a}#+tags:\u{1a}Old", "RRRRRRRRRRRR"),
    ("#+tags: Old, Other", "RRRRRRRRRR.."),
    ("#+tags:Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\tOld, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{a0}Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{85}Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{c}Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{1a}Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{feff}Old, Other", "RRRRRRRRRR.."),
    ("#+tags:\u{3000}Old, Other", "RRRRRRRRRR.."),
    ("#+tags: Old, Other ", "RRRRRRRRRR.."),
    ("#+tags: Old, Other\u{1a}", "RRRRRRRRRR.."),
    ("\u{1a}#+tags: Old, Other", "RRRRRRRRRR.."),
    ("\u{feff}#+tags: Old, Other", "UUURURRUUR.."),
    ("\u{1a}#+tags:\u{1a}Old, Other", "RRRRRRRRRR.."),
    ("#+ref: [[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\t[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{a0}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{85}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{c}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{1a}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{feff}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref:\u{3000}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref: [[Old]] ", "RRRRRRRRRRRR"),
    ("#+ref: [[Old]]\u{1a}", "RRRRRRRRRRRR"),
    ("\u{1a}#+ref: [[Old]]", "RRRRRRRRRRRR"),
    ("\u{feff}#+ref: [[Old]]", "RRRRRRRRRRRR"),
    ("\u{1a}#+ref:\u{1a}[[Old]]", "RRRRRRRRRRRR"),
    ("#+ref: Old, Other", "UUUUUUUUUU.."),
    ("#+ref:Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\tOld, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{a0}Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{85}Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{c}Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{1a}Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{feff}Old, Other", "UUUUUUUUUU.."),
    ("#+ref:\u{3000}Old, Other", "UUUUUUUUUU.."),
    ("#+ref: Old, Other ", "UUUUUUUUUU.."),
    ("#+ref: Old, Other\u{1a}", "UUUUUUUUUU.."),
    ("\u{1a}#+ref: Old, Other", "UUUUUUUUUU.."),
    ("\u{feff}#+ref: Old, Other", "UUUUUUUUUU.."),
    ("\u{1a}#+ref:\u{1a}Old, Other", "UUUUUUUUUU.."),
];
/// Markdown `key::` lines and Org drawer entries; the slot holds `old`.
const PROPERTY_KEYS: &[(&str, &str)] = &[
    ("old:: value", "RRRR.."),
    ("Old:: value", "RRRR.."),
    (" old:: value", "RRRR.."),
    ("old :: value", "UUUU.."),
    ("\told:: value", "RRRR.."),
    ("old\t:: value", "UUUU.."),
    ("old::\tvalue", "UUUU.."),
    ("\u{a0}old:: value", "RRRR.."),
    ("old\u{a0}:: value", "RRRR.."),
    ("old::\u{a0}value", "UUUU.."),
    ("\u{85}old:: value", "RRRR.."),
    ("old\u{85}:: value", "RRRR.."),
    ("old::\u{85}value", "UUUU.."),
    ("\u{c}old:: value", "RRRR.."),
    ("old\u{c}:: value", "UUUU.."),
    ("old::\u{c}value", "UUUU.."),
    ("\u{1a}old:: value", "RUUR.."),
    ("old\u{1a}:: value", "UUUU.."),
    ("old::\u{1a}value", "UUUU.."),
    ("\u{feff}old:: value", "MRRR.."),
    ("old\u{feff}:: value", "MMMM.."),
    ("old::\u{feff}value", "UUUU.."),
    ("\u{3000}old:: value", "RRRR.."),
    ("old\u{3000}:: value", "RRRR.."),
    ("old::\u{3000}value", "UUUU.."),
    (":old: value", "....RR"),
    (": old: value", "....UU"),
    (":old : value", "....UU"),
    (":\told: value", "....RR"),
    (":old\t: value", "....RR"),
    (":\u{a0}old: value", "....RR"),
    (":old\u{a0}: value", "....RR"),
    (":\u{85}old: value", "....RR"),
    (":old\u{85}: value", "....RR"),
    (":\u{c}old: value", "....RR"),
    (":old\u{c}: value", "....RR"),
    (":\u{1a}old: value", "....UU"),
    (":old\u{1a}: value", "....UU"),
    (":\u{feff}old: value", "....MM"),
    (":old\u{feff}: value", "....MM"),
    (":\u{3000}old: value", "....RR"),
    (":old\u{3000}: value", "....RR"),
];

/// A property value line (REG-PROP-VALUE-LEAD): a key of `VALUE_KEYS` after an edge of
/// `VALUE_EDGES`, in one of four forms, as a block's property or a page's.
#[allow(
    dead_code,
    reason = "value cases are checked in tine-core and tine-graph-features"
)]
pub(crate) struct ValueCase {
    /// The page text, its format and its rename (`Old` → `New`, the edges kept).
    pub case: Case,
    pub key: &'static str,
    /// The line is the page's first line (a page property) rather than a block's.
    pub page: bool,
    /// The parser row's value, or `None` where the form admits no row: the parser's value part
    /// (mldoc skips space, tab, U+001A and FF after the separator) trimmed at both ends as
    /// Logseq's `parse-property` trims it (JS `trim`: U+FEFF, NBSP, U+3000 go; NEL and U+001A stay).
    pub value: Option<String>,
}

const VALUE_KEYS: [(&str, &str); 10] = [
    ("tags", "Old"),
    ("alias", "Old"),
    ("aliases", "Old, Other"),
    ("ref", "[[Old]]"),
    ("public", "true"),
    ("public", "false"),
    ("title", "Foo"),
    ("collapsed", "true"),
    ("id", "123e4567-e89b-12d3-a456-426614174000"),
    ("tine.exports", "true"),
];
/// (lead after the separator, tail after the value, the lead and the tail the value keeps).
pub(crate) const VALUE_EDGES: [(&str, &str, &str, &str); 20] = [
    ("", "", "", ""),
    (" ", "", "", ""),
    ("\u{1a}", "", "", ""),
    (" \u{1a}", "", "", ""),
    ("\u{1a} ", "", "", ""),
    (" \u{1a} ", "", "", ""),
    ("\u{c}", "", "", ""),
    (" \u{c}", "", "", ""),
    ("\t", "", "", ""),
    (" \t", "", "", ""),
    ("\u{1a}\u{1a}", "", "", ""),
    (" \u{a0}", "", "", ""),
    (" \u{feff}", "", "", ""),
    (" \u{85}", "", "\u{85}", ""),
    ("\u{85}", "", "\u{85}", ""),
    (" \u{3000}", "", "", ""),
    (" ", "\u{feff}", "", ""),
    (" ", "\u{85}", "", "\u{85}"),
    (" ", " \u{1a}", "", " \u{1a}"),
    (" ", "\u{a0}", "", ""),
];
/// (line prefix, block shape, page shape, Org); `{L}` is the line.
#[rustfmt::skip]
const VALUE_FORMS: [(&str, &str, &str, bool); 4] = [
    ("{k}::", "- T\n  {L}\n", "{L}\n\n- B\n", false),
    ("#+{k}:", "- T\n  {L}\n", "{L}\n\n- B\n", false),
    (":{k}:", "* T\n:PROPERTIES:\n{L}\n:END:\n", ":PROPERTIES:\n{L}\n:END:\n* B\n", true),
    ("#+{k}:", "* T\n{L}\n", "{L}\n* B\n", true),
];

/// Every value case, in table order.
#[allow(
    dead_code,
    reason = "value cases are checked in tine-core and tine-graph-features"
)]
pub(crate) fn value_cases() -> Vec<ValueCase> {
    let mut out = Vec::new();
    for (key, v) in VALUE_KEYS {
        for (lead, tail, kept_lead, kept_tail) in VALUE_EDGES {
            let kept = format!("{kept_lead}{v}{kept_tail}");
            for (form, (prefix, block, page_shape, org)) in VALUE_FORMS.into_iter().enumerate() {
                let line = format!("{}{lead}{v}{tail}", prefix.replace("{k}", key));
                // A Markdown `key::` line needs a space after `::`; a standalone Markdown
                // `#+key:` line is read by `markdown_directives`, never as a parser row (and a
                // Markdown page's `#+key:` is no page property, Not claimed).
                let read = form != 0 || lead.starts_with(' ');
                let value = (read && form != 1).then(|| kept.clone());
                // A value names `Old` as a link anywhere on the line, or as its first member.
                let first = kept.split(',').next().unwrap().trim();
                let renamed = v.starts_with("[[") || (read && first == "Old");
                for (page, shape) in [(false, block), (true, page_shape)] {
                    let text = shape.replace("{L}", &line);
                    let mut want = text.clone();
                    if renamed {
                        want = want.replacen("Old", "New", 1);
                    }
                    let case = Case { text, org, want };
                    let value = value.clone();
                    out.push(ValueCase {
                        case,
                        key,
                        page,
                        value,
                    });
                }
            }
        }
    }
    out
}

/// Live raw blocks (`DocBlock` text) whose folded or Org `#+` line shares its LF line with other
/// text through a bare CR (M2/W3): (raw, Org, its rows `key=value`, its evidence `name@bytes`).
/// That row has none; with only whitespace or U+FEFF after the CR it stays, valued without it.
#[rustfmt::skip]
pub(crate) const BARE_CR: [(&str, bool, &str, &str); 22] = [
    ("T\nk:: v\n#+key: [[Old]]\rBody", false, "k=v", "k@k"),
    ("T\r\nk:: v\r\n#+key: [[Old]]\rBody", false, "k=v", "k@k"),
    ("T\nk:: v\n#+tags: Old\rBody", false, "k=v", "k@k"),
    ("T\nk:: v\n#+aliases: Old\rBody", false, "k=v", "k@k"),
    ("T\nk:: v\n#+key: [[Old]]\r#+b: x", false, "k=v", "k@k"),
    ("T\nk:: v\n#+key: [[Old]]\rk2:: y", false, "k=v", "k@k"),
    ("T\n#+key: [[Old]]\rBody", false, "", "key@key;Old@[[Old]]"),
    ("T\nkey:: [[Old]]\rBody", false, "", "Old@[[Old]]"),
    ("T\nk:: v\nkey:: [[Old]]\rBody", false, "k=v", "k@k;Old@[[Old]]"),
    ("T\ntags:: Old\rBody", false, "", ""),
    ("T\n:PROPERTIES:\n:key: [[Old]]\n:END:\n#+key: [[Old]]\rBody", false, "key=[[Old]]", ""),
    ("T\nk:: v\n#+key: [[Old]]\n\rBody", false, "k=v;key=[[Old]]", "k@k;key@key;Old@[[Old]]"),
    ("T\nk:: v\n#+tags: Old\r\u{feff}", false, "k=v;tags=Old", "k@k;Old@Old"),
    ("T\nk:: v\n#+tags: Old\r ", false, "k=v;tags=Old", "k@k;Old@Old"),
    ("T\nk:: v\n#+tags: Old\r\u{85}", false, "k=v;tags=Old", "k@k;Old@Old"),
    ("T\nk:: v\n#+key: [[Old]]\r\u{feff}", false, "k=v;key=[[Old]]", "k@k;key@key;Old@[[Old]]"),
    ("T\nkey:: [[Old]]\r ", false, "", "Old@[[Old]]"),
    ("T\ntags:: Old\r\u{feff}", false, "", ""),
    ("T\n#+key: [[Old]]\rBody", true, "", ""),
    ("T\n:PROPERTIES:\n:key: [[Old]]\n:END:\rBody", true, "key=[[Old]]", "key@key;Old@[[Old]]"),
    ("T\n#+tags: Old\rBody", true, "", ""),
    ("T\n#+tags: Old\r\u{feff}", true, "tags=Old", "Old@Old"),
];

/// The bare-CR rows as pages; files are read with line endings normalised, so each renames as on
/// develop: its last `Old` (a drawer inside a Markdown block is no property of it).
#[allow(dead_code, reason = "bare-CR page renames are checked in tine-core")]
pub(crate) fn bare_cr_pages() -> Vec<Case> {
    (BARE_CR.iter())
        .map(|&(raw, org, _, _)| {
            let text = if org {
                format!("* {raw}\n")
            } else {
                format!("- {}\n", raw.replace("\r\n", "\n").replace('\n', "\n  "))
            };
            let at = text.rfind("Old").unwrap();
            let want = format!("{}New{}", &text[..at], &text[at + 3..]);
            Case { text, org, want }
        })
        .collect()
}

/// Markdown prose led by NEL (D7): no directive in any tree, so `#+key` is a tag over exactly
/// those bytes and the line's links rename like any prose link; with a U+FEFF before the NEL
/// (develop panicked). (text, the tag's key, its rename.)
#[rustfmt::skip]
pub(crate) const NEL_PROSE: [(&str, &str, &str); 16] = [
    ("\u{85}#+ref: [[Old]]\n\n- B\n", "ref", "\u{85}#+ref: [[New]]\n\n- B\n"),
    ("- \u{85}#+ref: [[Old]]\n", "ref", "- \u{85}#+ref: [[New]]\n"),
    ("- T\n  \u{85}#+ref: [[Old]]\n", "ref", "- T\n  \u{85}#+ref: [[New]]\n"),
    ("\u{85}#+old: v\n\n- B\n", "old", "\u{85}#+old: v\n\n- B\n"),
    ("\u{feff}\u{85}#+tags: [[Old]]\n- B", "tags", "\u{feff}\u{85}#+tags: [[New]]\n- B"),
    ("- T\n  \u{feff}\u{85}#+tags: [[Old]]", "tags", "- T\n  \u{feff}\u{85}#+tags: [[New]]"),
    ("- T\n  k:: v\n  \u{feff}\u{85}#+tags: [[Old]]", "tags", "- T\n  k:: v\n  \u{feff}\u{85}#+tags: [[New]]"),
    ("- \u{feff}\u{85}#+tags: [[Old]]", "tags", "- \u{feff}\u{85}#+tags: [[New]]"),
    ("\u{feff}\u{85}#+tags: #Old\n- B", "tags", "\u{feff}\u{85}#+tags: #New\n- B"),
    ("- T\n  \u{feff}\u{85}#+tags: #Old", "tags", "- T\n  \u{feff}\u{85}#+tags: #New"),
    ("- T\n  k:: v\n  \u{feff}\u{85}#+tags: #Old", "tags", "- T\n  k:: v\n  \u{feff}\u{85}#+tags: #New"),
    ("- \u{feff}\u{85}#+tags: #Old", "tags", "- \u{feff}\u{85}#+tags: #New"),
    ("\u{feff}\u{85}#+tags: Old\n- B", "tags", "\u{feff}\u{85}#+tags: Old\n- B"),
    ("- T\n  \u{feff}\u{85}#+tags: Old", "tags", "- T\n  \u{feff}\u{85}#+tags: Old"),
    ("- T\n  k:: v\n  \u{feff}\u{85}#+tags: Old", "tags", "- T\n  k:: v\n  \u{feff}\u{85}#+tags: Old"),
    ("- \u{feff}\u{85}#+tags: Old", "tags", "- \u{feff}\u{85}#+tags: Old"),
];
