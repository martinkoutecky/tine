//! The page-properties form's text edit, shared by the window and owner verbs.
//! Parser-owned entries only; unrelated lines and preamble prose retain bytes.
use crate::block_regions::{parse_document, splice, Property};
use crate::block_text::storable;
use crate::editor_text::js_trim;

/// Each page property's row, with its key spelling and byte ranges.
fn entries(raw: &str, org: bool) -> Result<Vec<Property>, String> {
    let regions = parse_document(raw, org);
    if regions.quarantined {
        return Err("page properties could not be parsed".into());
    }
    Ok(regions.page_properties().cloned().collect())
}

/// Write the value into every row of the key, removing nothing but the old
/// values ([`Property::refill`]), or prepend a new property to the first
/// source. The value written is [`storable`], as the block writer writes it;
/// a blank one removes every row. O(total source bytes); no I/O or persisted
/// format of its own.
pub fn set(
    parts: &[String],
    org: bool,
    key: &str,
    value: Option<&str>,
) -> Result<Vec<String>, String> {
    if parts.is_empty() {
        return Ok(vec![]);
    }
    let value = value.map(js_trim);
    if key.is_empty()
        || key.contains(['\n', '\r', ':'])
        || value.is_some_and(|v| v.contains(['\n', '\r']))
    {
        return Err("Invalid page property edit".into());
    }
    let value = value.map(storable).filter(|v| !v.is_empty());
    let value = value.as_deref();
    let lower = key.to_lowercase();
    // The rows this edit owns are the rows the property panel shows as this
    // field: the shared key identity, read from the authored spelling.
    let folded = tine_text::property_keys::fold_property_key(key);
    let mut found = false;
    let mut out = Vec::new();
    for raw in parts {
        let properties = entries(raw, org)?;
        let rows = properties.iter().filter(|p| {
            // An invisible character beside the key makes it another key, as before.
            let authored = p.key_range.slice(raw);
            authored == authored.trim()
                && tine_text::property_keys::normalized_property_key_eq(authored, &folded)
        });
        if let Some(value) = value {
            let edits: Vec<_> = rows.map(|p| p.refill(raw, value)).collect();
            found |= !edits.is_empty();
            out.push(splice(raw, edits));
            continue;
        }
        let line_of = |p: &Property| raw[..p.line.0].matches('\n').count();
        let dropped: std::collections::HashSet<_> = rows.map(line_of).collect();
        found |= !dropped.is_empty();
        let lines: Vec<&str> = if raw.is_empty() {
            vec![]
        } else {
            raw.split('\n').collect()
        };
        let mut kept: Vec<_> = lines
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !dropped.contains(i))
            .collect();
        if org {
            let mut empty_drawers = std::collections::HashSet::new();
            for (open, close) in parse_document(raw, true).property_drawer_boundaries(raw) {
                let start = raw[..open].matches('\n').count();
                let end = raw[..close].matches('\n').count();
                if kept
                    .windows(2)
                    .any(|pair| pair[0].0 == start && pair[1].0 == end)
                    && dropped.iter().any(|d| start < *d && *d < end)
                {
                    empty_drawers.extend([start, end]);
                }
            }
            kept.retain(|(i, _)| !empty_drawers.contains(i));
        } else if dropped.contains(&0) {
            if let Some(first) = kept.iter().position(|(_, line)| !line.trim().is_empty()) {
                if properties.iter().any(|p| line_of(p) == kept[first].0) {
                    kept.drain(..first);
                }
            }
        }
        out.push(
            kept.into_iter()
                .map(|(_, line)| line)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    if !found {
        if let Some(value) = value {
            let line = if org {
                format!("#+{lower}: {value}")
            } else {
                format!("{key}:: {value}")
            };
            // Validate the generated line with the same reader, before touching text.
            if !entries(&line, org)?
                .iter()
                .any(|p| p.key.to_lowercase() == lower)
            {
                return Err("Invalid page property key".into());
            }
            // A Markdown header may follow blank lines; the new line joins
            // it there, since a blank line below it would end the header.
            let headed = !org && !entries(&out[0], org)?.is_empty();
            let head: usize = out[0]
                .split_inclusive('\n')
                .take_while(|l| headed && l.ends_with('\n') && l.trim().is_empty())
                .map(str::len)
                .sum();
            let (blank, rest) = out[0].split_at(head);
            out[0] = if rest.is_empty() {
                format!("{blank}{line}")
            } else {
                format!("{blank}{line}\n{rest}")
            };
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn form_policy_keeps_prose_and_removes_duplicate_and_empty_drawer() {
        assert_eq!(
            set(
                &["Tags:: old\ntags:: duplicate\n\nprose".into()],
                false,
                "tags",
                Some("new")
            )
            .unwrap(),
            ["Tags:: new\ntags:: new\n\nprose"]
        );
        // A property node after a blank line is prose, not a page property
        // (OG reads only the first node): it keeps its bytes.
        assert_eq!(
            set(
                &["Tags:: old\n\ntags:: duplicate\n\nprose".into()],
                false,
                "tags",
                Some("new")
            )
            .unwrap(),
            ["Tags:: new\n\ntags:: duplicate\n\nprose"]
        );
        assert_eq!(
            set(
                &["#+ALIAS: one\n:PROPERTIES:\n:alias: two\n:END:\nprose".into()],
                true,
                "alias",
                None
            )
            .unwrap(),
            ["prose"]
        );
    }

    /// The page properties and the prose `raw` reads as.
    fn reading(raw: &str) -> (Vec<String>, Option<&str>) {
        let header = crate::page_preamble::page_header(raw);
        let prose = crate::page_preamble::preamble_content_range(raw, false);
        (
            header.entries.into_iter().map(|e| e.key).collect(),
            prose.map(|r| &raw[r.0..r.1]),
        )
    }

    /// Review F2: editing one key keeps every other line's role and bytes.
    #[test]
    fn an_edit_keeps_the_other_lines_reading() {
        // Opening text before a property line: no page property, all prose. A
        // new key goes on top; the alias line stays prose, never a declaration.
        let before = "Intro [[X]]\nalias:: y";
        assert_eq!(reading(before), (vec![], Some(before)));
        let out = set(&[before.into()], false, "tags", Some("new")).unwrap();
        assert_eq!(out, ["tags:: new\nIntro [[X]]\nalias:: y"]);
        assert_eq!(reading(&out[0]), (vec!["tags".into()], Some(before)));
        // Removing the only page property leaves a later node first, so it
        // becomes the page's properties. OG does the same: its removal
        // (`batch-set-block-property!` → `property/remove-properties`, which
        // drops the leading `key:: value` lines of the pre-block's content)
        // saves `\nalias:: Surprise` (left-trimmed by `wrap-parse-block`), and
        // mldoc 1.5.9 reads `alias` from that text. Tine keeps the newline.
        let out = set(&["a:: 1\n\nalias:: Surprise".into()], false, "a", None).unwrap();
        assert_eq!(out, ["\nalias:: Surprise"]);
        assert_eq!(reading(&out[0]), (vec!["alias".into()], None));
        // A header after blank lines stays one header when a key is added.
        for (before, after) in [
            (
                "\ntitle:: Existing\nalias:: y",
                "\ntags:: new\ntitle:: Existing\nalias:: y",
            ),
            (
                "\r\n \r\ntitle:: Existing\r\nalias:: y",
                "\r\n \r\ntags:: new\ntitle:: Existing\r\nalias:: y",
            ),
        ] {
            assert_eq!(reading(before).0, ["title", "alias"]);
            let out = set(&[before.into()], false, "tags", Some("new")).unwrap();
            assert_eq!(out, [after]);
            assert_eq!(reading(after).0, ["tags", "title", "alias"]);
        }
        let out = set(&["\n\nprose".into()], false, "tags", Some("new")).unwrap();
        assert_eq!(out, ["tags:: new\n\n\nprose"]);
        assert_eq!(reading(&out[0]), (vec!["tags".into()], Some("prose")));
    }

    // Acceptance 8 of `text-directive-refs.md` (W0-W1h, B1, S1-S3, G1), at
    // both writers: a set made in place writes the storable value into every
    // row of the key the writer selects and changes no other byte but G1's
    // space; no line is deleted; a blank storable value is the blank set.
    use crate::block_regions::{self, Edit};

    /// mldoc's `spaces`, the table's own copy (the oracle does not call the
    /// writer's).
    const SKIP: [char; 4] = [' ', '\t', '\u{c}', '\u{1a}'];

    struct Case {
        id: String,
        org: bool,
        key: String,
        value: Option<String>,
        raw: String,
    }
    fn case(id: String, org: bool, key: &str, value: Option<&str>, raw: String) -> Case {
        let (key, value) = (key.to_string(), value.map(str::to_string));
        Case {
            id,
            org,
            key,
            value,
            raw,
        }
    }

    /// The as-is writer run's generator loops (`text-directive-refs-gen-edit.py`,
    /// 4,410 inputs), then the duplicate family: the key twice, the second row in
    /// both spellings, plain and U+001A-led, every form, page and block.
    fn generated() -> Vec<Case> {
        const SUB: &str = "\u{1a}";
        let leads = [
            "",
            " ",
            "  ",
            "\t",
            SUB,
            "\u{1a}\u{1a}",
            "\u{1a} ",
            " \u{1a}",
            "\t\u{1a}",
            "\u{1a}\t",
            "\u{c}",
            "\u{c}\u{1a}",
            "\u{feff}",
            "\u{feff}\u{1a}",
            "\u{a0}",
            "\u{3000}",
            "\u{85}",
            "\r",
        ];
        let forms: [(&str, bool, &str); 13] = [
            ("md", false, "{k}:: {v}"),
            ("md2sp", false, "{k}::  {v}"),
            ("mdtail", false, "{k}:: {v}  "),
            ("mdempty", false, "{k}::"),
            ("mdempty1", false, "{k}:: "),
            ("drawer", true, ":{k}: {v}"),
            ("drawer2sp", true, ":{k}:  {v}"),
            ("drawertail", true, ":{k}: {v} "),
            ("drawerempty", true, ":{k}:"),
            ("dir", true, "#+{k}: {v}"),
            ("dir2sp", true, "#+{k}:  {v}"),
            ("dirtail", true, "#+{k}: {v} "),
            ("direempty", true, "#+{k}:"),
        ];
        let row = |tpl: &str, k: &str, v: &str| tpl.replace("{k}", k).replace("{v}", v);
        let page = |form: &str, org: bool, lines: &[String], nl: &str| {
            let lines = lines.join(nl);
            if form.starts_with("drawer") {
                [":PROPERTIES:", &lines, ":other: w", ":END:", "Body"].join(nl)
            } else if org {
                [&lines, "#+other: w", "", "Body"].join(nl)
            } else {
                [&lines, "other:: w", "", "Body"].join(nl)
            }
        };
        let block = |org: bool, lines: &[String], nl: &str| {
            let lines = lines.join(nl);
            if org {
                ["T", ":PROPERTIES:", &lines, ":other: w", ":END:"].join(nl)
            } else {
                ["T", &lines, "other:: w"].join(nl)
            }
        };
        let mut out = Vec::new();
        let ops = [
            ("set", "old", Some("z")),
            ("clear", "old", None),
            ("setother", "other", Some("y")),
            ("clearother", "other", None),
        ];
        for (form, org, tpl) in forms {
            for lead in leads {
                for k in ["old", "Old"] {
                    for nl in ["\n", "\r\n"] {
                        let text =
                            page(form, org, &[lead.to_string() + &row(tpl, k, "v [[A]]")], nl);
                        for (op, key, value) in ops {
                            let id = format!("{form}|{lead:?}|{k}|{nl:?}|{op}");
                            out.push(case(id, org, key, value, text.clone()));
                        }
                    }
                }
            }
        }
        for (form, org, tpl) in [forms[0], forms[5], forms[9]] {
            for lead in [SUB, " ", "\t\u{1a}"] {
                let line = lead.to_string() + &row(tpl, "old", "v");
                let text = match form {
                    "drawer" => [":PROPERTIES:", ":title: T", &line, ":END:", "Body"].join("\n"),
                    "dir" => ["#+title: T", &line, "", "Body"].join("\n"),
                    _ => ["title:: T", &line, "", "Body"].join("\n"),
                };
                for (op, value) in [("set", Some("z")), ("clear", None)] {
                    let id = format!("second-{form}|{lead:?}|{op}");
                    out.push(case(id, org, "old", value, text.clone()));
                }
            }
        }
        for (form, org, tpl) in &forms[..9] {
            for lead in leads {
                for nl in ["\n", "\r\n"] {
                    let text = block(*org, &[lead.to_string() + &row(tpl, "old", "v [[A]]")], nl);
                    for (op, value) in [("set", Some("z")), ("clear", None)] {
                        let id = format!("blk-{form}|{lead:?}|old|{nl:?}|{op}");
                        out.push(case(id, *org, "old", value, text.clone()));
                    }
                }
            }
        }
        assert_eq!(out.len(), 4410, "the generator's family");
        for (form, org, tpl) in forms {
            for (k, lead) in [("old", ""), ("Old", ""), ("old", SUB), ("Old", SUB)] {
                for nl in ["\n", "\r\n"] {
                    let lines = [row(tpl, "old", "a"), lead.to_string() + &row(tpl, k, "b")];
                    let texts = [
                        ("page", page(form, org, &lines, nl)),
                        ("blk", block(org, &lines, nl)),
                    ];
                    for (shape, text) in texts {
                        for (op, value) in [("set", Some("z")), ("clear", None)] {
                            let id = format!("dup-{shape}-{form}|{lead:?}|{k}|{nl:?}|{op}");
                            out.push(case(id, org, "old", value, text.clone()));
                        }
                    }
                }
            }
        }
        out
    }

    /// The set's domain (C114 probe, `text-domain/scripts/probe.mjs`): ten row
    /// forms × gaps before a value and around an empty one × typed values whose
    /// edges a row cannot keep (S1, S2, S2') or that start with `:` (G1).
    fn domain() -> Vec<Case> {
        // `|`-separated, the first value of each list empty.
        let typed = "|z|\u{1a}z| \u{1a}z|\u{feff}|\u{feff}\u{feff}| \u{feff} |\u{1a}|\u{85}|\u{85}z|z\u{85}\
            | \u{1a} \u{1a}z|z\u{1a}|\u{3000}z\u{3000}|\u{b}z|\u{a0}z|\u{a0}\u{1a}z|\u{feff}\u{1a}z\
            |\u{1a} z| |\u{feff}\u{1a}|\u{1a}\u{feff}| \t\u{85}z  |\u{a0}\u{1a}\u{a0}\u{1a}z|:|: z";
        let gaps = "| |  |\t|   | \u{feff}| \u{3000}| \u{a0}| \u{1a} |  \u{feff}|\u{1a}";
        let empty_gaps =
            "| |\t|\u{c}|\t |\u{1a}| \u{1a} |\t\u{1a} |  |\u{1a} | \u{feff}|\u{1a}\u{feff}";
        // Markdown page rows (plain, U+001A-led, duplicates with an NBSP gap),
        // Org page drawer, `#+` and `#+` duplicates; then block forms.
        let forms: [(bool, &str); 10] = [
            (false, "old::{g}{x}\nkeep:: w\n\n- Body"),
            (false, "\u{1a}old::{g}{x}\nkeep:: w\n\n- Body"),
            (
                false,
                "old:: a\nold:: \u{a0}b\nold::{g}{x}\nkeep:: w\n\n- Body",
            ),
            (true, ":PROPERTIES:\n:old:{g}{x}\n:END:\nBody"),
            (true, "#+old:{g}{x}\nBody"),
            (true, "#+old: a\n#+OLD:{g}{x}\nBody"),
            (false, "T\nold::{g}{x}"),
            (false, "T\nold:: a\nold:: \u{a0}b\nold::{g}{x}"),
            (false, "T\nkeep:: w\n#+old:{g}{x}"),
            (true, "T\n:PROPERTIES:\n:old:{g}{x}\n:END:"),
        ];
        let mut out = Vec::new();
        for (form, (org, tpl)) in forms.into_iter().enumerate() {
            for (gaps, x) in [(gaps, "x"), (empty_gaps, "")] {
                for g in gaps.split('|') {
                    let raw = tpl.replace("{g}", g).replace("{x}", x);
                    for t in typed.split('|') {
                        let id = format!("domain-{form}|{g:?}{x}|{t:?}");
                        out.push(case(id, org, "old", Some(t), raw.clone()));
                    }
                }
            }
        }
        out
    }

    /// The W1f, W1h and B1 witnesses (`in/sol4-min.jsonl`, `in/r7chk*.jsonl`,
    /// `in/sol5-pad.jsonl`, `in/sol5-move.jsonl`, `in/sol6-*.jsonl`), as `[file/id,
    /// org, key, value, text]`.
    fn witnesses() -> Vec<Case> {
        let rows: Vec<(String, bool, String, Option<String>, String)> =
            serde_json::from_str(include_str!("../tests/fixtures/property_sets.json")).unwrap();
        rows.into_iter()
            .map(|(id, org, key, value, raw)| case(id, org, &key, value.as_deref(), raw))
            .collect()
    }

    fn rows(page: bool, raw: &str, org: bool) -> Vec<block_regions::Property> {
        if page {
            parse_document(raw, org)
                .page_properties()
                .cloned()
                .collect()
        } else {
            block_regions::parse(raw, org).properties
        }
    }

    /// The rows of the key the writer edits in place, and the quote-swallowed
    /// rows it deletes (the writers' selection).
    fn selected<'a>(
        page: bool,
        c: &Case,
        rows: &'a [block_regions::Property],
    ) -> (
        Vec<&'a block_regions::Property>,
        Vec<&'a block_regions::Property>,
    ) {
        let own = rows.iter().find(|p| p.primary).map(|p| p.region);
        let swallowed = if page || c.org {
            Vec::new()
        } else {
            crate::swallowed_rows::swallowed_lines(&c.raw, &c.key)
        };
        rows.iter()
            .filter(|p| {
                if page {
                    p.key.to_lowercase() == c.key.to_lowercase()
                } else {
                    p.key.eq_ignore_ascii_case(&c.key) && (!c.org || Some(p.region) == own)
                }
            })
            .partition(|p| !swallowed.contains(&p.line))
    }

    /// The input with `value` written into each row (W1: the span replaced, or
    /// an empty value inserted after the skipped run; G1: a space after the
    /// delimiter when the gap before the value does not start with one) and
    /// each quote-swallowed row deleted, and each written row's line start in it.
    fn written(
        raw: &str,
        rows: &[&block_regions::Property],
        stuck: &[&block_regions::Property],
        value: &str,
    ) -> (String, Vec<usize>) {
        let (mut out, mut at, mut starts) = (String::new(), 0, Vec::new());
        let mut all: Vec<_> = rows.iter().map(|p| (p, false)).collect();
        all.extend(stuck.iter().map(|p| (p, true)));
        all.sort_by_key(|(p, _)| p.line.0);
        for (p, delete) in all {
            if delete {
                out.push_str(&raw[at..p.line.0]);
                at = p.line.1;
                if at == raw.len() && !raw.ends_with('\n') {
                    // An unterminated last line goes with the line break before it.
                    out.truncate(out.trim_end_matches('\n').trim_end_matches('\r').len());
                }
                continue;
            }
            starts.push(p.line.0 + out.len() - at);
            let after_key = &raw[p.key_range.1..];
            let delimiter = raw.len() - after_key.trim_start_matches(':').len();
            let block_regions::Range(mut start, mut end) = p.value_range;
            if start == end && !value.is_empty() {
                let gap = &raw[delimiter..];
                start = delimiter + gap.len() - gap.trim_start_matches(SKIP).len();
                end = start;
            }
            out.push_str(&raw[at..delimiter]);
            if !value.is_empty() && !raw[delimiter..start].starts_with(' ') {
                out.push(' ');
            }
            out.push_str(&raw[delimiter..start]);
            out.push_str(value);
            at = end;
        }
        out.push_str(&raw[at..]);
        (out, starts)
    }

    /// `storable(t)` as the model defines it, from the block reader alone:
    /// `t` read as the value of a `k:: t` row, again until it does not change.
    fn stored(typed: &str) -> String {
        let mut value = typed.to_string();
        loop {
            let rows = block_regions::parse(&format!("T\nk:: {value}"), false).properties;
            let read = &rows.iter().find(|p| p.key == "k").expect("a row").value;
            if *read == value {
                return value;
            }
            value = read.clone();
        }
    }

    #[derive(Default)]
    struct Tally {
        sets: [usize; 2],
        added: usize,
        stuck: usize,
        blank: usize,
        skipped: usize,
        wrong: Vec<String>,
    }

    /// One case at one writer: the output's bytes, then its read-back.
    fn check(page: bool, c: &Case, t: &mut Tally) {
        let name = format!("{} {}", if page { "page" } else { "block" }, c.id);
        let typed = stored(c.value.as_deref().unwrap_or(""));
        let typed = typed.as_str();
        let before = rows(page, &c.raw, c.org);
        let (rows_in_place, stuck) = selected(page, c, &before);
        let no_row = rows_in_place.is_empty() && stuck.is_empty();
        if c.value.is_none() || no_row {
            t.skipped += 1; // a clear, or a set of a key with no row: r6's output
            return;
        }
        let write = |value: Option<&str>| {
            if page {
                set(&[c.raw.clone()], c.org, &c.key, value).map(|o| o.concat())
            } else {
                let (key, value) = (c.key.clone(), value.map(str::to_string));
                block_regions::edit(
                    &c.raw,
                    c.org,
                    Edit::Property {
                        key,
                        value,
                        exact: false,
                    },
                )
            }
        };
        let out = match write(c.value.as_deref()) {
            Ok(out) => out,
            Err(e) => return t.wrong.push(format!("{name}: {e}")),
        };
        if typed.is_empty() {
            // S2: the page writer's clear, the block writer's empty value.
            t.blank += 1;
            let blank = write(if page { None } else { Some("") });
            if blank.as_ref() != Ok(&out) {
                t.wrong.push(format!("{name}: {out:?} != {blank:?}"));
            }
            return;
        }
        t.sets[usize::from(!page)] += 1;
        let (want, mut starts) = written(&c.raw, &rows_in_place, &stuck, typed);
        // Add's head row, only where the block writer adds one before the
        // key's first row (a legacy trailer row).
        let mut added = None;
        if out != want && !page && !c.org && out.len() > want.len() {
            let d = out.len() - want.len();
            let common = out
                .bytes()
                .zip(want.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let row = format!("{}:: {typed}", c.key);
            let first = rows_in_place
                .iter()
                .chain(&stuck)
                .map(|p| p.line.0)
                .min()
                .unwrap();
            added = (0..=common.min(first)).rev().find(|&i| {
                out.get(i + d..) == want.get(i..)
                    && out.get(..i) == want.get(..i)
                    && out
                        .get(i..i + d)
                        .is_some_and(|s| s.trim_matches(['\r', '\n']) == row)
            });
        }
        if out != want && added.is_none() {
            return t.wrong.push(format!("{name}: {out:?} != {want:?}"));
        }
        if let Some(i) = added {
            t.added += 1;
            let d = out.len() - want.len();
            starts.iter_mut().filter(|s| **s >= i).for_each(|s| *s += d);
        }
        let after = rows(page, &out, c.org);
        let keys = |rows: &[block_regions::Property]| {
            let mut keys: Vec<_> = rows.iter().map(|p| p.key.to_lowercase()).collect();
            keys.sort();
            keys
        };
        let mut want_keys = keys(&before);
        for _ in &stuck {
            let at = want_keys
                .iter()
                .position(|k| *k == c.key.to_lowercase())
                .unwrap();
            want_keys.remove(at);
        }
        want_keys.extend(added.map(|_| c.key.to_lowercase()));
        want_keys.sort();
        if keys(&after) != want_keys {
            return t
                .wrong
                .push(format!("{name}: keys {:?} != {want_keys:?}", keys(&after)));
        }
        for s in starts {
            let row = after
                .iter()
                .find(|p| p.line.0 == s && p.key.eq_ignore_ascii_case(&c.key));
            let read = row.map(|p| p.value.as_str());
            if read == Some(typed) {
                continue;
            }
            return t
                .wrong
                .push(format!("{name}: {out:?} reads {read:?}, typed {typed:?}"));
        }
        // Every row of the key, the quote's recovered rows included (which paste
        // and insertion read), has the new value: no old value stays beside it.
        if let Some(old) = after
            .iter()
            .find(|p| p.key.eq_ignore_ascii_case(&c.key) && stored(&p.value) != typed)
        {
            return t
                .wrong
                .push(format!("{name}: {out:?} keeps {:?}", old.value));
        }
        if !stuck.is_empty() {
            // Swallowed lines are deleted (`out == want` above); the AST, which
            // folding reads, has the new value.
            t.stuck += 1;
            let text = tine_text::BlockText::titled(&out, crate::block_text::text_format(c.org));
            let ast: Vec<_> = (text.tree().iter())
                .filter_map(|b| match b {
                    lsdoc::ast::Block::Properties { props, .. } => Some(props),
                    _ => None,
                })
                .flatten()
                .filter(|p| p.0.eq_ignore_ascii_case(&c.key))
                .map(|p| p.1.as_str())
                .collect();
            // lsdoc's AST value is untrimmed (review `49aa16af3` F2).
            if ast.is_empty() || ast.iter().any(|v| stored(v) != typed) {
                t.wrong.push(format!("{name}: AST {ast:?}"));
            }
        }
    }

    fn table(cases: &[Case]) -> Tally {
        let mut t = Tally::default();
        for c in cases {
            for page in [true, false] {
                check(page, c, &mut t);
            }
        }
        assert!(
            t.wrong.is_empty(),
            "{} wrong:\n{}",
            t.wrong.len(),
            t.wrong.join("\n")
        );
        t
    }

    #[test]
    fn a_generated_set_writes_only_the_values_of_the_keys_rows() {
        let t = table(&generated());
        // [page, block] sets made in place; clears and sets of a key with no
        // row are r6's (pinned below).
        assert_eq!(
            (t.sets, t.added, t.stuck, t.blank, t.skipped),
            ([1641, 1300], 0, 0, 0, 6711)
        );
    }

    /// The set's domain (S1-S3, G1): every set writes and reads back
    /// `storable(t)`, a blank one is the blank set, with no exception.
    #[test]
    fn a_set_writes_the_value_its_rows_read_back() {
        let t = table(&domain());
        assert_eq!(
            (t.sets, t.added, t.stuck, t.blank, t.skipped),
            ([2754, 2754], 0, 0, 2448, 4004)
        );
    }

    #[test]
    fn a_witness_set_writes_only_the_values_of_the_keys_rows() {
        let t = table(&witnesses());
        assert_eq!(
            (t.sets, t.added, t.stuck, t.blank, t.skipped),
            ([77, 136], 29, 20, 17, 346)
        );
    }

    /// Review `b9ce320bb` F1: both writers write `storable` of the typed value,
    /// so U+0085 at either edge reads back (R2 keeps it) and U+0085 alone
    /// writes the row rather than clearing it, in every form.
    #[test]
    fn a_page_set_reads_back_r2_of_a_nel_edged_value() {
        // [org, raw, whether the block writer edits this row in place]
        let forms = [
            (false, "old:: x\n\nBody", true),
            (true, "#+old: x\nBody", false),
            (true, ":PROPERTIES:\n:old: x\n:END:\nBody", true),
        ];
        for (org, raw, block) in forms {
            for typed in ["\u{85}z", "z\u{85}", "\u{85}", " \t\u{85}z\u{a0} "] {
                let [page_out, block_out] = both(org, raw, "old", Some(typed));
                let read = |page, out: &str| -> Vec<_> {
                    let rows = rows(page, out, org).into_iter();
                    rows.filter(|p| p.key == "old").map(|p| p.value).collect()
                };
                let want = [stored(typed)];
                assert_eq!(read(true, &page_out), want, "page {raw:?} set {typed:?}");
                if block {
                    assert_eq!(read(false, &block_out), want, "block {raw:?} {typed:?}");
                }
            }
        }
    }

    /// Review `b9ce320bb` F3: an empty value sits where lsdoc's value part
    /// starts, after the padding mldoc skips, in every form and at both readers.
    #[test]
    fn an_empty_value_sits_after_the_padding_the_parser_skips() {
        let pad = "\t\u{1a}\u{c} ";
        let forms = [
            (false, format!("old::{pad}\nother:: w\n\nBody")),
            (true, format!(":PROPERTIES:\n:old:{pad}\n:END:\nBody")),
            (true, format!("#+old:{pad}\nBody")),
        ];
        for (org, raw) in forms {
            let at = raw.find(pad).unwrap() + pad.len();
            for page in [true, false] {
                let ranges: Vec<_> = rows(page, &raw, org)
                    .into_iter()
                    .filter(|p| p.key == "old")
                    .map(|p| p.value_range)
                    .collect();
                assert_eq!(ranges, [block_regions::Range(at, at)], "{raw:?} {page}");
            }
        }
    }

    fn both(org: bool, raw: &str, key: &str, value: Option<&str>) -> [String; 2] {
        let page = set(&[raw.to_string()], org, key, value).unwrap().concat();
        let (key, value) = (key.to_string(), value.map(str::to_string));
        let block = block_regions::edit(
            raw,
            org,
            Edit::Property {
                key,
                value,
                exact: false,
            },
        );
        [page, block.unwrap()]
    }

    /// Review `49aa16af3` F1: a U+001A-led `old::` line and drawer entry, alone,
    /// repeated and beside space, tab and FF, LF and CRLF, set and clear, at
    /// both writers. A set writes the value and keeps the lead (W0, W1b); a
    /// clear, and the block writer's set where the line is the block's title,
    /// are r6's output (`out/edit-r6.jsonl`).
    #[test]
    fn a_u001a_led_row_is_set_in_place_and_cleared_as_on_r6() {
        let leads = [
            "\u{1a}",
            "\u{1a}\u{1a}",
            "\u{1a} ",
            " \u{1a}",
            "\t\u{1a}",
            "\u{1a}\t",
            "\u{c}\u{1a}",
        ];
        for lead in leads {
            for nl in ["\n", "\r\n"] {
                let md = |row: &str| format!("{lead}old:: {row}{nl}other:: w{nl}{nl}Body");
                let raw = md("v [[A]]");
                let title = format!("{lead}old:: v [[A]]{nl}other:: w{nl}old:: z{nl}{nl}Body");
                assert_eq!(
                    both(false, &raw, "old", Some("z")),
                    [md("z"), title],
                    "{raw:?}"
                );
                let cleared = format!("other:: w{nl}{nl}Body");
                assert_eq!(
                    both(false, &raw, "old", None),
                    [cleared, raw.clone()],
                    "{raw:?}"
                );
                let drawer = |row: &str| format!(":PROPERTIES:{nl}{row}:other: w{nl}:END:{nl}Body");
                let raw = drawer(&format!("{lead}:old: v [[A]]{nl}"));
                let written = drawer(&format!("{lead}:old: z{nl}"));
                assert_eq!(
                    both(true, &raw, "old", Some("z")),
                    [written.clone(), written]
                );
                assert_eq!(
                    both(true, &raw, "old", None),
                    [drawer(""), drawer("")],
                    "{raw:?}"
                );
            }
        }
    }

    /// A sample of clears and sets of a key with no row, pinned to r6's output
    /// (`out/edit-r6.jsonl`, `out/sol4-min-r6.jsonl`): `[org, input, key,
    /// value, page writer, block writer]`.
    #[test]
    fn clears_and_new_rows_are_r6s() {
        let rows = [
            (
                true,
                "\u{1a}#+old: v [[A]]\r\n#+other: w\r\n\r\nBody",
                "old",
                None,
                "#+other: w\r\n\r\nBody",
                "\u{1a}#+old: v [[A]]\r\n#+other: w\r\n\r\nBody",
            ),
            (
                false,
                "\u{feff}old:: v [[A]]\nother:: w\n\nBody",
                "old",
                Some("z"),
                "old:: z\n\u{feff}old:: v [[A]]\nother:: w\n\nBody",
                "\u{feff}old:: z\nother:: w\n\nBody",
            ),
            (
                true,
                ":PROPERTIES:\r\n:Old:\r\n:other: w\r\n:END:\r\nBody",
                "old",
                None,
                ":PROPERTIES:\r\n:other: w\r\n:END:\r\nBody",
                ":PROPERTIES:\r\n:other: w\r\n:END:\r\nBody",
            ),
            (
                true,
                "#+Old: v [[A]]\n#+other: w\n\nBody",
                "other",
                None,
                "#+Old: v [[A]]\n\nBody",
                "#+Old: v [[A]]\n#+other: w\n\nBody",
            ),
            (
                false,
                "title:: T\n\t\u{1a}old:: v\n\nBody",
                "old",
                None,
                "title:: T\n\nBody",
                "title:: T\n\nBody",
            ),
            (
                false,
                "T\r\n\u{1a}old:: v [[A]]\r\nother:: w",
                "old",
                None,
                "T\r\n\u{1a}old:: v [[A]]\r\nother:: w",
                "T\r\nother:: w",
            ),
            (
                false,
                "\u{a0}old:: v [[A]]\nother:: w\n\nBody",
                "old",
                None,
                "\u{a0}old:: v [[A]]\nother:: w\n\nBody",
                "other:: w\n\nBody",
            ),
            (
                false,
                "old::  a  \n\u{1a}old:: b\nkeep:: w\n",
                "old",
                None,
                "keep:: w\n",
                "keep:: w\n",
            ),
            (
                true,
                "T\n:PROPERTIES:\n\u{1a}:old: v [[A]]\n:other: w\n:END:",
                "old",
                None,
                "T\n:PROPERTIES:\n:other: w\n:END:",
                "T\n:PROPERTIES:\n:other: w\n:END:",
            ),
        ];
        for (org, raw, key, value, page, block) in rows {
            assert_eq!(
                both(org, raw, key, value),
                [page, block],
                "{raw:?} {key} {value:?}"
            );
        }
    }

    #[test]
    fn a_key_owns_the_rows_the_shared_identity_joins() {
        let page = |raw: &str, key: &str, value: Option<&str>| {
            set(&[raw.to_string()], false, key, value).map(|parts| parts.concat())
        };
        // Case pairs outside ASCII are two fields: neither write touches the other.
        for (upper, lower) in [("É", "é"), ("Σ", "σ"), ("İ", "i̇"), ("ǅ", "ǆ")] {
            let raw = format!("{upper}:: original\n\nBody");
            assert_eq!(
                page(&raw, lower, Some("new")),
                Ok(format!("{lower}:: new\n{upper}:: original\n\nBody"))
            );
            let two = format!("{upper}:: a\n{lower}:: b\n\nBody");
            assert_eq!(page(&two, lower, None), Ok(format!("{upper}:: a\n\nBody")));
            assert_eq!(
                page(&two, upper, Some("c")),
                Ok(format!("{upper}:: c\n{lower}:: b\n\nBody"))
            );
        }
        // ASCII case still joins, and so do the separators the identity joins.
        assert_eq!(
            page("Status:: a\nstatus:: b\n\nBody", "STATUS", Some("c")),
            Ok("Status:: c\nstatus:: c\n\nBody".to_string())
        );
        assert_eq!(
            page("Due_Date:: a\ndue-date:: b\n\nBody", "due-date", Some("c")),
            Ok("Due_Date:: c\ndue-date:: c\n\nBody".to_string())
        );
    }
}
