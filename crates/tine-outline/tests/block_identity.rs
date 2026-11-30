//! A pasted block's id and fold, the one row paste removes, and when it
//! refuses, on the inputs past reviews found (both formats); and paste's cost
//! on large blocks.
use std::time::{Duration, Instant};
use tine_outline::block_identity::{claim, parses, plan, Built, Lookups, Pasted, Plan};

const U: &str = "aaaaaaaa-0000-4000-8000-000000000001";
const V: &str = "bbbbbbbb-0000-4000-8000-000000000002";

fn md(rows: &str) -> String {
    format!("T\n{rows}")
}
fn org(rows: &str) -> String {
    format!("T\n:PROPERTIES:\n{rows}\n:END:")
}

/// One paste of `raws` against holders `held` (exact spellings, compared
/// lower-cased), its ids asked as the window asks them; and how many batches
/// it asked.
fn paste_all(raws: &[&str], is_org: bool, held: &[&str]) -> (Option<Vec<Pasted>>, usize) {
    let mut lookups = Lookups::default();
    let mut batches = 0;
    loop {
        let answer = plan(
            raws,
            is_org,
            &mut |_, raw| Some(Built::same(raw, is_org)),
            &mut |_| false,
            &mut lookups,
            true,
        )
        .expect("builds");
        match answer {
            Plan::Lookup(ids) => {
                batches += 1;
                assert!(batches <= 2, "a third batch: {ids:?}");
                for id in ids {
                    if held.iter().any(|h| h.eq_ignore_ascii_case(&id)) {
                        lookups.held.push(id.clone());
                    }
                    lookups.asked.push(id);
                }
            }
            Plan::Refused => return (None, batches),
            Plan::Pasted(blocks) => return (Some(blocks), batches),
        }
    }
}

/// `raw` pasted alone: its text and claimed id, or none when refused.
fn pasted(raw: &str, is_org: bool, held: &[&str]) -> Option<(String, Option<String>)> {
    let (blocks, _) = paste_all(&[raw], is_org, held);
    blocks.map(|mut b| {
        let b = b.remove(0);
        (b.raw, b.id)
    })
}
fn kept(raw: &str, is_org: bool, held: &[&str]) -> (String, Option<String>) {
    pasted(raw, is_org, held).unwrap_or_else(|| panic!("refused: {raw:?}"))
}

#[test]
fn a_padded_id_is_held_only_by_its_own_spelling() {
    let padded = format!("\u{a0}\u{1a}{U}");
    for (raw, is_org) in [
        (md(&format!("id:: {padded}")), false),
        (org(&format!(":id: {padded}")), true),
    ] {
        assert_eq!(
            kept(&raw, is_org, &[U]),
            (raw.clone(), Some(padded.clone()))
        );
        assert_eq!(kept(&raw, is_org, &[&padded]).0, "T");
    }
    for gap in [" ", "  ", " \t", " \u{c}"] {
        let raw = md(&format!("id::{gap}\u{1a}{U}"));
        assert_eq!(kept(&raw, false, &[U]).0, "T", "{gap:?}");
        let raw = org(&format!(":id:{gap}\u{1a}{U}"));
        assert_eq!(kept(&raw, true, &[U]).0, "T", "{gap:?}");
    }
}

#[test]
fn invisible_edges_read_as_reopen_reads_them() {
    let nel = format!("\u{85}{U}");
    assert_eq!(
        claim(&md(&format!("id:: {nel}")), false).id.as_deref(),
        Some(nel.as_str())
    );
    assert_eq!(
        claim(&org(&format!(":id: {nel}")), true).id.as_deref(),
        Some(nel.as_str())
    );
    let bom = format!("\u{feff}\u{85}{U}");
    for (raw, is_org) in [
        (org(&format!(":id:{bom}")), true),
        (md(&format!("id:: {bom}")), false),
    ] {
        assert_eq!(kept(&raw, is_org, &[U]), (raw.clone(), Some(bom.clone())));
    }
    assert!(!claim(&org(":collapsed:\u{feff}\u{85}true"), true).collapsed);
}

#[test]
fn rows_led_by_invisible_characters() {
    assert_eq!(kept(&md(&format!("\u{1a}id:: {U}")), false, &[U]).0, "T");
    assert_eq!(kept(&org(&format!("\u{1a}:id: {U}")), true, &[U]).0, "T");
    assert_eq!(kept(&md(&format!("\u{85}id:: {U}")), false, &[U]).0, "T");
    let bom_led = md(&format!("\u{feff}id:: {U}"));
    assert_eq!(kept(&bom_led, false, &[U]), (bom_led.clone(), None));
    assert_eq!(
        kept(&md(&format!("\u{feff}\rid:: {U}")), false, &[U]).0,
        "T\n\u{feff}"
    );
}

#[test]
fn a_bare_cr_ends_a_line_as_reopen_reads_it() {
    let raw = md(&format!("id:: {U}\rid:: x"));
    assert_eq!(kept(&raw, false, &["x"]), (raw.clone(), Some(U.into())));
    assert_eq!(kept(&raw, false, &[U]), (md("id:: x"), Some("x".into())));
    let raw = org(&format!(":id: {U}\r:id: {V}"));
    assert_eq!(
        kept(&raw, true, &[U]),
        (org(&format!(":id: {V}")), Some(V.into()))
    );
    // Line terminators are never rewritten.
    let crlf = format!("T\r\nid:: {U}\r\ncollapsed:: true\r\n");
    assert_eq!(kept(&crlf, false, &[U]).0, "T\r\ncollapsed:: true\r\n");
    assert!(claim(&crlf, false).collapsed);
}

#[test]
fn a_drawer_frame_goes_only_when_both_lines_are_exact() {
    assert_eq!(kept(&org(&format!(":id: {U}")), true, &[U]).0, "T");
    let spaced = format!("T\n :PROPERTIES:\n:id: {U}\n:END:\t\nbody");
    assert_eq!(claim(&spaced, true).id.as_deref(), Some(U));
    assert_eq!(kept(&spaced, true, &[U]).0, "T\nbody");
    let junk = format!("T\n:PROPERTIES:\n:id: {U}\n:END: junk");
    assert_eq!(kept(&junk, true, &[U]).0, "T\n:PROPERTIES:\n:END: junk");
    // Frame names are exact in case: a lower-case frame stays, empty.
    let lower = format!("T\n:properties:\n:id: {U}\n:END:");
    assert_eq!(kept(&lower, true, &[U]).0, "T\n:properties:\n:END:");
    // A Markdown block carrying an Org drawer.
    assert_eq!(kept(&org(&format!(":id: {U}")), false, &[U]).0, "T");
    // Other entries keep the drawer.
    assert_eq!(
        kept(&org(&format!(":id: {U}\n:a: b")), true, &[U]).0,
        org(":a: b")
    );
}

#[test]
fn one_removal_then_one_read() {
    // R1: `#+id:` is a property only after a `::` row; once that row goes it is
    // body text, and the block claims nothing.
    let raw = md(&format!("id:: {V}\n#+id: {U}"));
    assert_eq!(
        kept(&raw, false, &[U, V]),
        (md(&format!("#+id: {U}")), None)
    );
    // A second id row stays when only the first is held, and the block claims it.
    let two = md(&format!("id:: {U}\nid:: {V}"));
    assert_eq!(
        kept(&two, false, &[U]),
        (md(&format!("id:: {V}")), Some(V.into()))
    );
    // A first id row that is not held keeps every row.
    assert_eq!(kept(&two, false, &[V]), (two.clone(), Some(U.into())));
}

#[test]
fn a_block_still_held_after_its_one_removal_refuses_the_paste() {
    // Both rows held, or the same id twice.
    assert_eq!(
        pasted(&md(&format!("id:: {U}\nid:: {V}")), false, &[U, V]),
        None
    );
    assert_eq!(
        pasted(&md(&format!("id:: {U}\nid:: {U}")), false, &[U]),
        None
    );
    assert_eq!(
        pasted(&org(&format!(":id: {U}\n:id: {U}")), true, &[U]),
        None
    );
    // R2: the next row loses its byte-order-mark lead once the first row goes.
    assert_eq!(
        pasted(&format!("\nid:: {V}\n\u{feff}id:: {U}"), false, &[U, V]),
        None
    );
    // An id exposed by the removal and claimed by an earlier block of the paste.
    let (blocks, _) = paste_all(
        &[
            &md(&format!("id:: {V}")),
            &md(&format!("id:: {U}\nid:: {V}")),
        ],
        false,
        &[U],
    );
    assert_eq!(blocks, None);
    // The rest of the paste is refused with it.
    let (blocks, _) = paste_all(
        &[&md("fine"), &md(&format!("id:: {U}\nid:: {U}"))],
        false,
        &[U],
    );
    assert_eq!(blocks, None);
}

#[test]
fn an_earlier_block_holds_an_id_against_a_later_one() {
    let (blocks, batches) = paste_all(
        &[&md(&format!("id:: {U}")), &md(&format!("id:: {U}"))],
        false,
        &[],
    );
    let blocks = blocks.unwrap();
    assert_eq!(blocks[0].raw, md(&format!("id:: {U}")));
    assert_eq!((blocks[1].raw.as_str(), blocks[1].removed), ("T", true));
    assert_eq!(batches, 1);
}

#[test]
fn only_ids_a_re_read_first_shows_are_asked_again() {
    let mut asked = Vec::new();
    let mut lookups = Lookups::default();
    let raws = [md(&format!("id:: {U}\nid:: {V}")), md("id:: x")];
    let raws: Vec<&str> = raws.iter().map(String::as_str).collect();
    loop {
        match plan(
            &raws,
            false,
            &mut |_, raw| Some(Built::same(raw, false)),
            &mut |_| false,
            &mut lookups,
            true,
        )
        .unwrap()
        {
            Plan::Lookup(ids) => {
                asked.push(ids.clone());
                lookups
                    .held
                    .extend(ids.iter().filter(|id| *id == &U.to_lowercase()).cloned());
                lookups.asked.extend(ids);
            }
            other => {
                assert!(matches!(other, Plan::Pasted(_)), "{other:?}");
                break;
            }
        }
    }
    assert_eq!(
        asked,
        vec![vec![U.to_string(), "x".to_string()], vec![V.to_string()]]
    );
}

#[test]
fn empty_ids_claim_nothing_and_are_kept() {
    for raw in [
        md("id::"),
        md("id::\u{1a}"),
        md(&format!("id::\nid:: {U}")),
        org(":id:"),
    ] {
        let is_org = raw.contains(":PROPERTIES:");
        assert_eq!(
            kept(&raw, is_org, &[U, "", "\u{1a}"]),
            (raw.clone(), None),
            "{raw:?}"
        );
    }
}

#[test]
fn folds_read_as_reopen_reads_them() {
    let fold = |rows: &str| claim(&md(rows), false).collapsed;
    assert!(fold("collapsed:: true"));
    assert!(fold("collapsed:: \u{1a}true"));
    assert!(!fold("collapsed:: \u{a0}\u{1a}true"));
    assert!(!fold("collapsed:: \u{85}true"));
    assert!(!fold("collapsed:: TRUE"));
    assert!(!fold("collapsed:: false\ncollapsed:: true"));
    assert!(!fold("> Q\n\u{a0}collapsed:: true"));
    assert!(!fold("k:: v\n#+collapsed: \u{feff}true"));
    assert!(fold("k:: v\n#+collapsed: true"));
    assert!(fold("\u{1a}collapsed:: true"));
    assert!(claim(&md("collapsed:: true\rcollapsed:: false"), false).collapsed);
    assert!(claim(&org(":collapsed: true"), true).collapsed);
}

// F2 folds: what develop's private paste folded and reopen does not.
#[test]
fn develop_folds_reopen_does_not() {
    for v in [
        "\u{a0}true",
        "\u{3000}true",
        "\u{feff}true",
        "\u{85}true",
        "TRUE",
    ] {
        assert!(
            !claim(&md(&format!("collapsed:: {v}")), false).collapsed,
            "{v:?}"
        );
        assert!(
            !claim(&org(&format!(":collapsed: {v}")), true).collapsed,
            "{v:?}"
        );
    }
    assert!(!claim(&org(":collapsed: true "), true).collapsed);
    assert!(!claim(&md("collapsed:: false\ncollapsed:: true"), false).collapsed);
    assert!(!claim(&md("> Q\n collapsed:: true"), false).collapsed);
}

// ---- Cost: acceptance 8 ----

/// The three 2,048-row (`n`-row) blocks: distinct unheld ids, copies of a
/// held id, and ordinary rows before one held id.
fn large(n: usize, is_org: bool) -> [(String, &'static str); 3] {
    let row = |k: &str, v: &str| {
        if is_org {
            format!(":{k}: {v}")
        } else {
            format!("{k}:: {v}")
        }
    };
    let block = |rows: Vec<String>| {
        let rows = rows.join("\n");
        if is_org {
            org(&rows)
        } else {
            md(&rows)
        }
    };
    [
        (
            block((0..n).map(|i| row("id", &format!("x{i}"))).collect()),
            "distinct",
        ),
        (block((0..n).map(|_| row("id", U)).collect()), "held copies"),
        (
            block(
                (0..n)
                    .map(|i| row(&format!("k{i}"), "v"))
                    .chain([row("id", U)])
                    .collect(),
            ),
            "rows before a held id",
        ),
    ]
}

#[test]
fn a_large_block_costs_two_parses_and_two_batches_at_most() {
    for is_org in [false, true] {
        for (raw, name) in large(2048, is_org) {
            let before = parses();
            let (_, batches) = paste_all(&[&raw], is_org, &[U]);
            let parsed = parses() - before;
            assert!(parsed <= 2, "{name} (org {is_org}): {parsed} parses");
            assert!(batches <= 2, "{name} (org {is_org}): {batches} batches");
        }
    }
}

fn median(mut runs: Vec<Duration>) -> Duration {
    runs.sort();
    runs[runs.len() / 2]
}
/// The median of 5 runs of each of `fs`, a run being 10 calls, the runs
/// interleaved (one of each in turn, after one warm-up of each) so that all see
/// the same machine; per call.
fn timed<const N: usize>(fs: [&mut dyn FnMut(); N]) -> [Duration; N] {
    let mut fs = fs;
    fs.iter_mut().for_each(|f| f());
    let mut runs: [Vec<Duration>; N] = std::array::from_fn(|_| Vec::new());
    for _ in 0..5 {
        for (f, runs) in fs.iter_mut().zip(&mut runs) {
            let at = Instant::now();
            (0..10).for_each(|_| f());
            runs.push(at.elapsed() / 10);
        }
    }
    runs.map(median)
}

/// Release build only (`cargo test --release -- --ignored`): the 2,048-row
/// paste within 2.5x the 1,024-row one, and within 5x the block-region read
/// of the same block (develop's reader), each the median of 5 runs.
#[test]
#[ignore = "timing; run in a release build"]
fn a_large_block_pastes_in_linear_time() {
    for is_org in [false, true] {
        let small = large(1024, is_org);
        for (i, (raw, name)) in large(2048, is_org).into_iter().enumerate() {
            let [owner, half, region] = timed([
                &mut || {
                    paste_all(&[&raw], is_org, &[U]);
                },
                &mut || {
                    paste_all(&[&small[i].0], is_org, &[U]);
                },
                &mut || {
                    std::hint::black_box(tine_outline::block_regions::parse(&raw, is_org));
                },
            ]);
            println!(
                "{name} (org {is_org}): 2048 rows {owner:?}, 1024 rows {half:?}, region read {region:?}"
            );
            assert!(
                owner.as_secs_f64() <= 2.5 * half.as_secs_f64(),
                "{name}: {owner:?} vs {half:?}"
            );
            assert!(
                owner.as_secs_f64() <= 5.0 * region.as_secs_f64(),
                "{name}: {owner:?} vs {region:?}"
            );
        }
    }
}

/// Which bytes are a line and its terminator is `tine-text`'s answer: no other
/// paste code scans for line breaks.
#[test]
fn no_paste_code_scans_for_line_breaks() {
    let root = env!("CARGO_MANIFEST_DIR");
    let read = |path: &str| std::fs::read_to_string(format!("{root}/../../{path}")).unwrap();
    // Production text: an inline test module (`#[cfg(test)] mod tests { .. }`,
    // closed at column 0) is cut out.
    let production = |text: String| match text.find("#[cfg(test)]\nmod tests {") {
        Some(at) => {
            let end = text[at..].find("\n}\n").map_or(text.len(), |e| at + e + 3);
            format!("{}{}", &text[..at], &text[end..])
        }
        None => text,
    };
    // A character or byte compare, a split or search on a terminator, or a
    // line iterator (`Layout::lines` is the answerer's own range).
    let scans = [
        "'\\n'",
        "'\\r'",
        "b'\\n'",
        "b'\\r'",
        "\"\\r\"",
        "\\r\\n",
        "/\\r",
        "/\\n",
        "split(\"\\n\")",
        "find(\"\\n\")",
        "indexOf(\"\\n\")",
        "split_terminator",
        "split_inclusive",
        "memchr",
        ".lines().map",
        ".lines().enumerate",
        ".lines().collect",
        ".lines().count",
        ".lines().next",
        ".lines().filter",
        ".lines() {",
        "char_indices",
    ];
    for path in [
        "crates/tine-outline/src/block_identity.rs",
        "crates/tine-outline/src/outline/insert.rs",
        "src/document/edits/paste.ts",
    ] {
        let text = production(read(path));
        for scan in scans {
            assert!(!text.contains(scan), "{path} scans for line breaks: {scan}");
        }
    }
}
