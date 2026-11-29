//! Generated property and directive rename cases (REG-MD-DIRECTIVE-RENAME-WS): every input is a template `{pre}{NAME}{post}`, a key or value line
//! put in a block shape and a line ending. The flags are the expected outcome (one per shape:
//! `R` renamed, `U` unchanged, `.` no such input), selected from its families with the runs space,
//! several spaces, tab, NBSP, NEL, FF, U+001A, U+FEFF and U+3000; every line ending agrees.

/// One input: the page text and its format; the slot holds `old` in any case.
pub(crate) struct Case {
    pub text: String,
    pub org: bool,
    /// The text after renaming `old` to `New` (`new` in a key slot, `New` in a value slot), or
    /// the text unchanged.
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
            for (&(shape, org), flag) in shapes.iter().zip(flags.bytes()) {
                if flag == b'.' {
                    continue;
                }
                for eol in eols {
                    let put = |l: &str| shape.replace("{L}", l).replace('\n', eol);
                    let want = put(if flag == b'R' { &renamed } else { line });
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
    ("#+\u{feff}old: value", "UUUUUUUUUUUU"),
    ("#+old\u{feff}: value", "UUUUUUUUUUUU"),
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
    ("\u{feff}old:: value", "URRR.."),
    ("old\u{feff}:: value", "UUUU.."),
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
    (":\u{feff}old: value", "....UU"),
    (":old\u{feff}: value", "....UU"),
    (":\u{3000}old: value", "....RR"),
    (":old\u{3000}: value", "....RR"),
];
