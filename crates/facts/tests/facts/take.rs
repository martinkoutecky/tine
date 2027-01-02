//! Take a piece along (chapter 15, row 87): all five formats, all sources, options, word conservation over many made pages,
//! external OPML/HTML parsing, edge cases (absent, empty, huge, cycles, reading) and piece-only walking.
use crate::small::{Small, clock};
use facts::{
    Asked, AskedQuery, Found, Lists, Question, Take, TakeFormat, TakeFrom, TakeIndent, TakeLabels, TakeNote, TakeState,
    Taken, Whole, answer,
};
use page::{Filters, Kind, Language, Settings};
use std::io::Write;
use std::process::{Command, Stdio};

const FORMATS: [TakeFormat; 5] =
    [TakeFormat::Text, TakeFormat::Markdown, TakeFormat::Org, TakeFormat::Opml, TakeFormat::Html];

const REF_ID: &str = "6a3f0c1e-0001-4c2b-9d5a-7e10b2c40001";
const EMB_ID: &str = "6a3f0c1e-0002-4c2b-9d5a-7e10b2c40002";
const SECRET_ID: &str = "6a3f0c1e-0003-4c2b-9d5a-7e10b2c40003";
const DEAD_ID: &str = "6a3f0c1e-0004-4c2b-9d5a-7e10b2c40004";

pub(crate) fn labels() -> TakeLabels {
    TakeLabels {
        comment: "Comment".into(),
        cut_short: "Cut short".into(),
        missing: "Missing reference".into(),
        cycle: "Circular reference stopped".into(),
        large_block: "Very large block".into(),
        not_read: "Not read".into(),
        resolved: "resolved".into(),
        answer: facts::AnswerLabels {
            not_run: "Query could not run".into(),
            too_many: "More queries".into(),
            sampled: "{n} of {of}, a sample".into(),
            not_counted: "not counted: {n}".into(),
            left_out_why: [("AsksNothing".into(), "Asks for nothing: {part}".into())].into(),
            filter_off: "Filter off.".into(),
            ..Default::default()
        },
    }
}

fn opts(from: TakeFrom, format: TakeFormat) -> Take {
    Take {
        from,
        format,
        indent: TakeIndent::Tab,
        blank_lines: false,
        max_depth: None,
        drop_brackets: false,
        drop_emphasis: false,
        drop_tags: false,
        drop_properties: false,
        comments: false,
        labels: labels(),
    }
}

fn run_take(small: &Small, take: Take) -> (Taken, Whole) {
    let ans = small.ask(&mut Lists::default(), &Question::Take(Box::new(take)));
    let Found::Taken(taken) = ans.rows else { panic!("expected Taken, got {:?}", ans.rows) };
    (taken, ans.whole)
}

fn ready_text(small: &Small, take: Take) -> (String, Vec<TakeNote>) {
    let (taken, _) = run_take(small, take);
    match taken.state {
        TakeState::Ready { text, notes, .. } => (text, notes),
        other => panic!("expected Ready, got {other:?}"),
    }
}

fn page_from(name: &str) -> TakeFrom {
    TakeFrom::Page { name: name.into(), page: None }
}

fn rich_graph() -> Small {
    let settings = Settings { macros: vec![("hi".into(), "Hello **$1**!".into())], ..Default::default() };
    Small::with(
        settings,
        &[
            (
                "pages/Garden.md",
                &format!(
                    "topic:: botany\nfilters:: {{\"Ada\" true}}\n\n\
                     - Main **plan** with [[Work/Plans/Spring]] and #herb\n  id:: {SECRET_ID}\n  collapsed:: true\n  status:: active\n  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 09:00:00]--[2026-12-10 Thu 09:30:00] =>  00:30:00\n  :END:\n\
                     \t- Child sees (({REF_ID})) and [named]((({REF_ID})))\n\
                     \t\t- Deep formula $a < b$ and {{{{hi Ada}}}} and {{{{cloze secret}}}}\n\
                     \t- Comment note\n\t  tine.quote:: plan\n\t  tine.author:: Bob\n\t  tine.date:: 2026-11-07T13:37Z\n\
                     \t\t- Reply text\n\t\t  tine.author:: Eve\n\t\t  tine.date:: 2026-11-08T10:00Z\n\
                     - {{{{embed (({EMB_ID}))}}}}\n\
                     - {{{{namespace Work}}}}\n\
                     - Code:\n  ```py\n  if a < b and [[keep]]:\n      print('x')\n  ```\n\
                     - Pic ![leaf](../assets/leaf.png) and <script>alert(1)</script> and [ok](https://example.org) and [bad](javascript:alert(1)) and [disk](file:///home/me/secret.txt) and @@html: <b>hidden</b>@@\n"
                ),
            ),
            (
                "pages/Source.md",
                &format!(
                    "- Referenced words\n  id:: {REF_ID}\n- Embedded parent\n  id:: {EMB_ID}\n\t- Embedded child\n"
                ),
            ),
            ("pages/Work___Plans___Spring.md", "- spring note\n"),
            ("pages/Work___Autumn.md", "- autumn note\n"),
            (
                "pages/OrgNote.org",
                "#+title: OrgNote\n#+topic: tree\n\n* Top *bold* and /ital/\n:PROPERTIES:\n:id: 6a3f0c1e-0009-4c2b-9d5a-7e10b2c40009\n:kind: oak\n:END:\n** Sub [[Work/Plans/Spring]]\n#+BEGIN_SRC rust\nlet x = 1;\n#+END_SRC\n",
            ),
        ],
    )
}

#[test]
fn all_five_formats_and_options() {
    let g = rich_graph();

    // Markdown default: full page names, refs/embeds/macros/namespace expanded, code & formulas preserved, no IDs/hidden/export-html.
    let (md, notes) = ready_text(&g, opts(page_from("Garden"), TakeFormat::Markdown));
    assert_eq!(notes, [TakeNote::Pictures, TakeNote::Folded(1)]);
    for must in [
        "topic:: botany",
        "Main **plan**",
        "[[Work/Plans/Spring]]",
        "#herb",
        "status:: active",
        "Referenced words",
        "named",
        "$a < b$",
        "Hello **Ada**!",
        "secret",
        "Embedded parent",
        "Embedded child",
        "Work/Autumn",
        "if a < b and [[keep]]:",
        "leaf.png",
    ] {
        assert!(md.contains(must), "missing {must:?} in md:\n{md}");
    }
    for forbid in [
        SECRET_ID,
        REF_ID,
        EMB_ID,
        "collapsed::",
        "filters::",
        "LOGBOOK",
        "CLOCK:",
        "Comment note",
        "Reply text",
        "tine.quote",
        "tine.author",
        "@@html:",
        "<b>hidden</b>",
    ] {
        assert!(!md.contains(forbid), "leaked {forbid:?} in md:\n{md}");
    }

    // Comments included with author, date, quote, and reply.
    let mut with_c = opts(page_from("Garden"), TakeFormat::Markdown);
    with_c.comments = true;
    let (md_c, _) = ready_text(&g, with_c);
    assert!(md_c.contains("Comment — Bob, 2026-11-07T13:37Z (plan)") && md_c.contains("Comment note"));
    assert!(md_c.contains("Comment — Eve, 2026-11-08T10:00Z") && md_c.contains("Reply text"));

    // Indent + blank lines + drop brackets/emphasis/tags/properties.
    let mut custom = opts(page_from("Garden"), TakeFormat::Markdown);
    custom.indent = TakeIndent::Two;
    custom.blank_lines = true;
    custom.drop_brackets = true;
    custom.drop_emphasis = true;
    custom.drop_tags = true;
    custom.drop_properties = true;
    let (md_d, _) = ready_text(&g, custom);
    assert!(md_d.contains("\n\n  - Child sees"));
    assert!(md_d.contains("Main plan with Work/Plans/Spring"));
    assert!(!md_d.contains("[[Work/Plans/Spring]]") && !md_d.contains("**plan**") && !md_d.contains("#herb"));
    assert!(!md_d.contains("status::") && !md_d.contains("topic::"));
    assert!(md_d.contains("if a < b and [[keep]]:"), "code stays untouched");
    assert!(md_d.contains("$a < b$"), "formula stays pasteable");

    // Org export from Markdown uses page::copy_in_kind (converts bold, fences, properties).
    let (org, _) = ready_text(&g, opts(page_from("Garden"), TakeFormat::Org));
    assert!(org.contains("#+topic: botany") && org.contains("* Main *plan*") && org.contains("** Child sees"));
    assert!(org.contains("#+BEGIN_SRC py") && org.contains(":status: active"));
    assert!(!org.contains(SECRET_ID));

    // Markdown export from Org converts Org syntax back cleanly.
    let (from_org, _) = ready_text(&g, opts(page_from("OrgNote"), TakeFormat::Markdown));
    assert!(
        from_org.contains("Top **bold** and *ital*") && from_org.contains("kind:: oak") && from_org.contains("```rust")
    );
    assert!(!from_org.contains("6a3f0c1e-0009"));

    // Clean readable text.
    let (txt, _) = ready_text(&g, opts(page_from("Garden"), TakeFormat::Text));
    assert!(
        txt.contains("Main plan with Work/Plans/Spring")
            && !txt.contains("**plan**")
            && !txt.contains("[[Work/Plans/Spring]]")
    );
    assert!(txt.contains("$a < b$") && txt.contains("if a < b and [[keep]]:") && txt.contains("leaf"));

    // OPML & HTML checked with external Python parsers.
    let (opml, _) = ready_text(&g, opts(page_from("Garden"), TakeFormat::Opml));
    let (html, _) = ready_text(&g, opts(page_from("Garden"), TakeFormat::Html));
    assert!(html.contains("<strong>plan</strong>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("href=\"https://example.org\""));
    assert!(!html.contains("javascript:") && !html.contains("file:///"));
    verify_with_python(&[(&opml, &html, &["Main", "plan", "Referenced", "words", "Embedded", "child"])]);
}

#[test]
fn sources_blocks_query_table_not_run_and_links_to() {
    let g = Small::of(&[
        ("pages/A.md", "- Top\n\t- Mid\n\t\t- Leaf\n- Sibling\n"),
        (
            "pages/Tasks.md",
            "- TODO Buy seeds\n  cost:: 12\n- TODO Mend fence\n  cost:: 5\n- See [[Target]] #urgent\n- See [[Target]] later\n",
        ),
        ("pages/Target.md", "- Own\n"),
    ]);
    let page_a = g.page("pages/A.md").unwrap();
    let top_id = page_a.row()[1].id;
    let leaf_id = page_a.row()[3].id;
    // Passing both ancestor and descendant deduplicates to the ancestor subtree once.
    let (blk, _) =
        ready_text(&g, opts(TakeFrom::Blocks(vec![(page_a.id, vec![top_id, leaf_id])]), TakeFormat::Markdown));
    assert_eq!(blk.matches("Leaf").count(), 1);
    assert!(blk.contains("Top") && blk.contains("Mid") && !blk.contains("Sibling"));

    // Query table preserves chosen columns and totals.
    let q_block =
        "{{query (task TODO)}}\ntine.view:: table\ntine.columns:: title; cost\ntine.col-aggregates:: cost=sum";
    let q_row = rules::Block::new(rules::BlockId(rules::Stamp::new(1, 1)), 0, q_block.into(), rules::Stamp::new(1, 1));
    let qt = page::queries(&q_row, Kind::Markdown).remove(0);
    let asked_q = AskedQuery {
        text: qt.text,
        language: qt.language,
        looks: qt.looks,
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    };
    let (q_md, _) = ready_text(&g, opts(TakeFrom::Query(Box::new(asked_q.clone())), TakeFormat::Markdown));
    assert!(
        q_md.contains("| title | cost |") && q_md.contains("Buy seeds") && q_md.contains("12") && q_md.contains("17")
    );
    let (q_html, _) = ready_text(&g, opts(TakeFrom::Query(Box::new(asked_q)), TakeFormat::Html));
    assert!(q_html.contains("<table>") && q_html.contains("<th>cost</th>") && q_html.contains("<tfoot>"));

    // Unrunnable query reports why, NEVER Empty (spec/08:15).
    let bad_q = AskedQuery {
        text: "(nonsense foo)".into(),
        language: Language::Logseq,
        looks: Default::default(),
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    };
    let (bad_txt, bad_notes) = ready_text(&g, opts(TakeFrom::Query(Box::new(bad_q)), TakeFormat::Text));
    assert!(bad_txt.contains("Query could not run") && bad_txt.contains("nonsense"));
    assert!(bad_notes.iter().any(|n| matches!(n, TakeNote::QueryNotRun(_))));

    // Narrowed Linked References export only matching entries.
    let narrowed = TakeFrom::LinksTo {
        page: "Target".into(),
        words: String::new(),
        filters: Some(Filters { with: vec!["urgent".into()], without: vec![] }),
    };
    let (refs, _) = ready_text(&g, opts(narrowed, TakeFormat::Markdown));
    assert!(refs.contains("[[Tasks]]") && refs.contains("#urgent") && !refs.contains("later"));
}

#[test]
fn empty_absent_huge_reading_cycles_and_deep_chain() {
    let mut files: Vec<(String, String)> = vec![
        ("pages/Empty.md".into(), "".into()),
        ("pages/DeadRef.md".into(), format!("- see (({DEAD_ID}))\n")),
        ("pages/Cycle.md".into(), format!("- Loop\n  id:: {REF_ID}\n\t- {{{{embed (({REF_ID}))}}}}\n")),
        ("pages/HugeBlock.md".into(), format!("- {}\n", "word ".repeat(25_000))),
    ];
    // 12-deep valid embed chain (must NOT be artificially cut at 8!).
    for i in 0..12 {
        let id = format!("6a3f0c1e-0100-4c2b-9d5a-7e10b2c4{:04}", i);
        let next_id = format!("6a3f0c1e-0100-4c2b-9d5a-7e10b2c4{:04}", i + 1);
        let body = if i == 11 {
            format!("- chain_{i}\n  id:: {id}\n")
        } else {
            format!("- chain_{i}\n  id:: {id}\n\t- {{{{embed (({next_id}))}}}}\n")
        };
        files.push((format!("pages/Chain{i}.md"), body));
    }
    // Exponential diamond DAG (2^20 if unbounded) must hit budget cleanly and keep valid OPML/HTML!
    for i in 0..20 {
        let id = format!("6a3f0c1e-0200-4c2b-9d5a-7e10b2c4{:04}", i);
        let next_id = format!("6a3f0c1e-0200-4c2b-9d5a-7e10b2c4{:04}", i + 1);
        let body = if i == 19 {
            format!("- dagleaf payload text\n  id:: {id}\n")
        } else {
            format!("- dag_{i}\n  id:: {id}\n\t- {{{{embed (({next_id}))}}}}\n\t- {{{{embed (({next_id}))}}}}\n")
        };
        files.push((format!("pages/Dag{i}.md"), body));
    }
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut g = Small::of(&refs);

    // Absent page vs empty page vs max_depth 0 vs huge max_depth.
    assert!(matches!(run_take(&g, opts(page_from("NoSuchPage"), TakeFormat::Text)).0.state, TakeState::Absent));
    assert!(matches!(run_take(&g, opts(page_from("Empty"), TakeFormat::Text)).0.state, TakeState::Empty));
    let mut d0 = opts(page_from("Chain11"), TakeFormat::Text);
    d0.max_depth = Some(0);
    assert!(matches!(run_take(&g, d0).0.state, TakeState::Empty));
    let mut dhuge = opts(page_from("Chain11"), TakeFormat::Text);
    dhuge.max_depth = Some(u16::MAX);
    assert!(ready_text(&g, dhuge).0.contains("chain_11"));

    // StillReading preserves Whole::StillReading and does NOT claim Absent!
    g.graph.reading = true;
    let (taken, whole) = run_take(&g, opts(page_from("NoSuchPage"), TakeFormat::Text));
    assert_eq!(whole, Whole::StillReading);
    assert!(!matches!(taken.state, TakeState::Absent));
    g.graph.reading = false;

    // Missing ref never leaks UUID.
    let (dead, dead_notes) = ready_text(&g, opts(page_from("DeadRef"), TakeFormat::Markdown));
    assert!(!dead.contains(DEAD_ID) && dead.contains("Missing reference"));
    assert!(dead_notes.contains(&TakeNote::MissingRef));

    // Cycle stops cleanly.
    let (cyc, cyc_notes) = ready_text(&g, opts(page_from("Cycle"), TakeFormat::Markdown));
    assert!(cyc.contains("Loop") && cyc.contains("Circular reference stopped") && !cyc.contains(REF_ID));
    assert!(cyc_notes.contains(&TakeNote::Cycle));

    // 12-deep chain completes in full without cutting!
    let (chain, chain_notes) = ready_text(&g, opts(page_from("Chain0"), TakeFormat::Text));
    assert!(chain.contains("chain_0") && chain.contains("chain_11") && chain_notes.is_empty());

    // >100 KB block flags LargeBlock without dropping words.
    for format in FORMATS {
        let (big, big_notes) = ready_text(&g, opts(page_from("HugeBlock"), format));
        assert!(big_notes.contains(&TakeNote::LargeBlock) && big.contains("Very large block"), "{format:?}");
    }

    // Diamond DAG hits work/byte budget cleanly AND still produces valid OPML & HTML!
    let (dag_opml, dag_notes) = ready_text(&g, opts(page_from("Dag0"), TakeFormat::Opml));
    assert!(dag_notes.contains(&TakeNote::CutSize) && dag_opml.contains("Cut short"));
    let (dag_html, _) = ready_text(&g, opts(page_from("Dag0"), TakeFormat::Html));
    assert!(dag_html.contains("Cut short"));
    verify_with_python(&[(&dag_opml, &dag_html, &["dag_0", "Cut short"])]);
}

#[test]
fn retarget_reuses_matches_and_invalidates_on_referenced_edit() {
    let mut g = rich_graph();
    let mut lists = Lists::default();
    let mut asked = Asked::new(Question::Take(Box::new(opts(page_from("Garden"), TakeFormat::Markdown))), 1);
    let mut seen = Vec::new();
    answer(&g.graph, clock(), &mut lists, &mut [&mut asked], |_, a| seen.push(a));
    assert_eq!(seen.len(), 1);
    assert!(format!("{:?}", seen[0]).contains("Referenced words"));

    // Editing the REFERENCED page (`Source.md`) invalidates and refreshes the preview of `Garden`!
    g.write("pages/Source.md", &format!("- Updated ref words\n  id:: {REF_ID}\n- Embedded parent\n  id:: {EMB_ID}\n"));
    answer(&g.graph, clock(), &mut lists, &mut [&mut asked], |_, a| seen.push(a));
    assert_eq!(seen.len(), 2);
    assert!(format!("{:?}", seen[1]).contains("Updated ref words"));

    // A page that begins to fit a query in the piece comes into it.
    g.write("pages/Asks.md", "- {{query (task NOW)}}\n");
    let mut asks = Asked::new(Question::Take(Box::new(opts(page_from("Asks"), TakeFormat::Markdown))), 1);
    let mut said = Vec::new();
    answer(&g.graph, clock(), &mut lists, &mut [&mut asks], |_, a| said.push(format!("{a:?}")));
    g.write("pages/Work___Autumn.md", "- NOW rake the leaves\n");
    answer(&g.graph, clock(), &mut lists, &mut [&mut asks], |_, a| said.push(format!("{a:?}")));
    assert!(said.len() == 2 && said[1].contains("rake the leaves"), "{said:?}");

    // Retargeting options on a Query reuses cached matches (same_source).
    let q = AskedQuery {
        text: "[[Work/Plans/Spring]]".into(),
        language: Language::Logseq,
        looks: Default::default(),
        here: None,
        within: None,
        draw: 1,
        half: None,
        seen: vec![],
        stays: vec![],
    };
    let q1 = Question::Take(Box::new(opts(TakeFrom::Query(Box::new(q.clone())), TakeFormat::Markdown)));
    let q2 = Question::Take(Box::new(opts(TakeFrom::Query(Box::new(q)), TakeFormat::Html)));
    assert!(q1.same_source(&q2));
    let mut qa = Asked::new(q1, 1);
    let mut out = Vec::new();
    answer(&g.graph, clock(), &mut lists, &mut [&mut qa], |_, a| out.push(a));
    assert!(qa.retarget(q2));
    answer(&g.graph, clock(), &mut lists, &mut [&mut qa], |_, a| out.push(a));
    assert_eq!(out.len(), 2);
    assert!(
        matches!(&out[1].rows, Found::Taken(Taken { state: TakeState::Ready { text, .. }, .. }) if text.contains("<!DOCTYPE html>"))
    );
}

#[test]
fn many_made_pages_conserve_words_order_depth_and_parse_externally() {
    let mut seed: u64 = 0x5EED_8715;
    let mut next = || -> usize {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as usize
    };
    let specials = ["&", "<tag>", "\"quoted\"", "'apos'", "café", "český", "水", "a < b & c > d"];
    let mut check_batch: Vec<(String, String, Vec<String>)> = Vec::new();

    for case in 0..36 {
        let is_org = case % 3 == 0;
        let path = if is_org { format!("pages/Gen{case}.org") } else { format!("pages/Gen{case}.md") };
        let name = format!("Gen{case}");
        let mut src = String::new();
        let mut expected_words: Vec<String> = Vec::new();
        let mut depths: Vec<(u16, String)> = Vec::new();
        let mut depth: u16 = 0;
        let count = 3 + (next() % 8);
        // up to four properties of the page; in every other page without a head a first bullet has them, and blocks under it
        let own: Vec<String> = (0..case % 5).map(|p| format!("own{case}p{p}")).collect();
        let is_bullet = case % 2 == 1 && !own.is_empty();
        let line = |p: &String| match (is_org, is_bullet) {
            (true, false) => format!("#+name-{p}: {p}\n"),
            (true, true) => format!(":name-{p}: {p}\n"),
            (false, false) => format!("name-{p}:: {p}\n"),
            (false, true) => format!("  name-{p}:: {p}\n"),
        };
        let lines: String = own.iter().map(line).collect();
        src += &match (is_org, is_bullet) {
            _ if own.is_empty() => String::new(),
            (_, false) => format!("{lines}\n"),
            (true, true) => format!("*\n:PROPERTIES:\n{lines}:END:\n"),
            (false, true) => format!("- {}", lines.trim_start()),
        };
        for b in 0..count {
            if b == 0 {
                depth = u16::from(is_bullet);
            } else {
                let r = next() % 3;
                depth = if r == 0 {
                    (depth + 1).min(4)
                } else if r == 1 {
                    depth.saturating_sub(1)
                } else {
                    depth
                };
            }
            let tok = format!("w{case}b{b}");
            let sp = specials[next() % specials.len()];
            let kind = next() % 6;
            let content = match kind {
                _ if b % 5 == 4 && is_org => format!("\n#+BEGIN_SRC sh\n{tok} {b}\n#+END_SRC"),
                _ if b % 5 == 4 => format!("```sh\n{0}  {tok} {b}\n{0}  ```", "\t".repeat(depth.into())),
                _ if b % 5 == 3 && !is_org => {
                    format!("| {tok} | cell |\n{0}  |---|---|\n{0}  | x | y |", "\t".repeat(depth.into()))
                }
                0 => {
                    if is_org {
                        format!("{tok} *{sp}*")
                    } else {
                        format!("{tok} **{sp}**")
                    }
                }
                1 => format!("{tok} [[Space/Sub{b}]] {sp}"),
                2 => format!("{tok} ${b} < {b}$ {sp}"),
                3 => format!("{tok} <script>bad_{b}()</script> {sp}"),
                4 => {
                    if is_org {
                        format!("{tok} ~code_{b}~")
                    } else {
                        format!("{tok} `code_{b}`")
                    }
                }
                _ => {
                    if is_org {
                        format!("{tok} [[https://example.org/{b}][link{b}]]")
                    } else {
                        format!("{tok} [link{b}](https://example.org/{b})")
                    }
                }
            };
            let id = format!("6a3f0c1e-{case:04}-4c2b-9d5a-7e10b2c4{b:04}");
            if is_org {
                let stars = "*".repeat(usize::from(depth) + 1);
                src.push_str(&format!("{stars} {content}\n:PROPERTIES:\n:id: {id}\n:collapsed: true\n:END:\n"));
            } else {
                let tabs = "\t".repeat(usize::from(depth));
                src.push_str(&format!("{tabs}- {content}\n{tabs}  id:: {id}\n{tabs}  collapsed:: true\n"));
            }
            expected_words.push(tok.clone());
            depths.push((depth, tok));
        }

        let g = Small::of(&[(path.as_str(), src.as_str())]);
        let mut opml_out = String::new();
        let mut html_out = String::new();
        for fmt in FORMATS {
            let (out, _) = ready_text(&g, opts(page_from(&name), fmt));
            // The page's own properties once each, before the blocks.
            for p in &own {
                assert_eq!(out.matches(&format!("name-{p}")).count(), 1, "case {case} ({fmt:?}): {p} in:\n{out}");
            }
            // Every word appears in exact order, and no ID or hidden property leaks.
            let mut cursor = 0usize;
            for w in &expected_words {
                let found = out[cursor..]
                    .find(w)
                    .unwrap_or_else(|| panic!("case {case} ({fmt:?}): missing or out-of-order word {w:?} in:\n{out}"));
                cursor += found + w.len();
            }
            assert!(!out.contains("6a3f0c1e-"), "case {case} ({fmt:?}) leaked id:\n{out}");
            assert!(!out.contains("collapsed"), "case {case} ({fmt:?}) leaked collapsed:\n{out}");
            // Verify depth indentation for Markdown and Org.
            if fmt == TakeFormat::Markdown {
                for (d, w) in &depths {
                    let pad = "\t".repeat(usize::from(*d));
                    let begins = [format!("{pad}- {w}"), format!("{pad}- | {w}"), format!("{pad}  {w}")];
                    assert!(
                        out.lines().any(|l| begins.iter().any(|b| l.starts_with(b))),
                        "case {case} md depth {d} for {w}:\n{out}"
                    );
                }
            }
            if fmt == TakeFormat::Org {
                for (d, w) in &depths {
                    let stars = format!("{} ", "*".repeat(usize::from(*d) + 1));
                    let (words, own_line) = (format!("{stars}{w}"), [format!("{w} "), format!("| {w} ")]);
                    // code and tables have a line of their own under the stars
                    let is_under = |l: &[&str]| {
                        l[0] == stars && own_line.iter().any(|b| l[1].starts_with(b) || l[2].starts_with(b))
                    };
                    let lines: Vec<&str> = out.lines().collect();
                    assert!(
                        lines.iter().any(|l| l.starts_with(&words)) || lines.windows(3).any(is_under),
                        "case {case} org depth {d} for {w}:\n{out}"
                    );
                }
            }
            if fmt == TakeFormat::Opml {
                opml_out = out;
            } else if fmt == TakeFormat::Html {
                html_out = out;
            }
        }
        check_batch.push((opml_out, html_out, expected_words));
    }

    let refs: Vec<(&str, &str, Vec<&str>)> = check_batch
        .iter()
        .map(|(o, h, ws)| (o.as_str(), h.as_str(), ws.iter().map(String::as_str).collect()))
        .collect();
    let borrowed: Vec<(&str, &str, &[&str])> = refs.iter().map(|(o, h, ws)| (*o, *h, ws.as_slice())).collect();
    verify_with_python(&borrowed);
}

#[test]
fn what_stands_under_a_first_block_of_properties_goes_along() {
    let g = Small::of(&[
        ("pages/Under.md", "- topic:: botany\n\t- hidden child\n\t\t- its leaf\n- last\n"),
        ("pages/Drawer.org", ":PROPERTIES:\n:kind: oak\n:END:\n\n* one\n"),
        ("pages/Head.md", "a:: 1\nb:: 2\nid:: x\nc:: 3\nwords of the head\n\n- first\n"),
    ]);
    for format in FORMATS {
        let (text, _) = ready_text(&g, opts(page_from("Under"), format));
        for word in ["botany", "hidden child", "its leaf", "last"] {
            assert_eq!(text.matches(word).count(), 1, "{format:?} {word}:\n{text}");
        }
        let (text, _) = ready_text(&g, opts(page_from("Drawer"), format));
        assert!(text.contains("oak") && text.contains("one") && !text.contains("END"), "{format:?}:\n{text}");
        let (text, _) = ready_text(&g, opts(page_from("Head"), format));
        assert!(text.contains("first") && !text.contains("id"), "{format:?}:\n{text}");
    }
    let (text, _) = ready_text(&g, opts(page_from("Head"), TakeFormat::Markdown));
    assert_eq!(text, "a:: 1\nb:: 2\nc:: 3\n\n- words of the head\n- first");
}

#[test]
fn org_is_read_as_what_it_was() {
    let g = Small::of(&[
        (
            "pages/Rows.md",
            &format!(
                "- ```py\n  x = 1\n  ```\n- | a | b |\n  |---|---|\n  | 1 | 2 |\n- see (({REF_ID}))\n- say **it**\n"
            ),
        ),
        ("pages/Said.md", &format!("- ## Some **bold** *words*\n  id:: {REF_ID}\n")),
        ("pages/Said.org", "* a *strong* word\n:PROPERTIES:\n:id: 6a3f0c1e-0005-4c2b-9d5a-7e10b2c40005\n:END:\n"),
        ("pages/Other.md", "- its ((6a3f0c1e-0005-4c2b-9d5a-7e10b2c40005))\n"),
    ]);
    let (org, _) = ready_text(&g, opts(page_from("Rows"), TakeFormat::Org));
    assert_eq!(
        org,
        "* \n#+BEGIN_SRC py\nx = 1\n#+END_SRC\n* \n| a | b |\n|---+---|\n| 1 | 2 |\n* see Some *bold* /words/\n* say *it*"
    );
    let (md, _) = ready_text(&g, opts(page_from("Rows"), TakeFormat::Markdown));
    assert!(
        md.starts_with("- ```py\n  x = 1\n  ```\n- | a | b |\n") && md.contains("- see Some **bold** *words*"),
        "{md}"
    );
    assert_eq!(ready_text(&g, opts(page_from("Other"), TakeFormat::Markdown)).0, "- its a **strong** word");
}

#[test]
fn a_comment_on_code_leaves_it_code_and_a_page_found_says_its_own() {
    let g = Small::of(&[
        ("pages/A.md", "- text\n\t- ```py\n\t  x = 1\n\t  ```\n\t  tine.quote:: text\n\t  tine.author:: Bob\n"),
        ("pages/Oak.md", "kind:: tree\nage:: 9\n\n- wood\n"),
        ("pages/Ask.md", "top:: 1\n\n- {{query (property kind tree)}}\n"),
    ]);
    let with_comments = Take { comments: true, ..opts(page_from("A"), TakeFormat::Markdown) };
    let (md, _) = ready_text(&g, with_comments);
    assert!(md.contains("\t- [Comment — Bob (text)]\n\t  ```py\n\t  x = 1"), "{md}");
    let (md, _) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Markdown));
    assert!(md.starts_with("top:: 1\n\n- [[Oak]]\n\t- kind:: tree\n\t  age:: 9"), "{md}");
}

#[test]
fn what_is_missing_is_said_in_every_form() {
    let many = "- {{query [[Oak]]}}\n\t- under\n".replace("{{query [[Oak]]}}", &"{{query [[Oak]]}} ".repeat(21));
    let g = Small::of(&[
        ("pages/Many.md", &many),
        ("pages/Twenty.md", &format!("- {}\n", "{{query [[Oak]]}} ".repeat(20))),
        ("pages/Oak.md", "- see [[Oak]]\n"),
        ("pages/Folded.md", "- a\n  collapsed:: true\n\t- b\n\t  collapsed:: true\n- c\n  collapsed:: true\n\t- d\n"),
        ("pages/Nothing.md", "- {{query (task)}}\n"),
        ("pages/Off.md", "- {{query [[Oak]]}}\n  tine.filter:: 1 +\n"),
    ]);
    for format in FORMATS {
        let (text, _) = ready_text(&g, opts(page_from("Off"), format));
        assert!(text.contains("Filter off.") && text.contains("see "), "{format:?}:\n{text}");
        let (text, notes) = ready_text(&g, opts(page_from("Many"), format));
        assert!(text.contains("More queries") && notes == [TakeNote::CutQueries], "{format:?} {notes:?}:\n{text}");
        let (text, notes) = ready_text(&g, opts(page_from("Twenty"), format));
        assert!(!text.contains("More queries") && notes.is_empty(), "{format:?} {notes:?}");
        assert!(
            ready_text(&g, opts(page_from("Nothing"), format)).0.contains("Asks for nothing: (task)"),
            "{format:?}"
        );
        // the window says it, not the piece
        assert_eq!(ready_text(&g, opts(page_from("Folded"), format)).1, [TakeNote::Folded(2)], "{format:?}");
    }
    let only_top = Take { max_depth: Some(1), ..opts(page_from("Folded"), TakeFormat::Text) };
    assert_eq!(ready_text(&g, only_top), ("a\nc".into(), vec![]));
}

#[test]
fn a_long_page_goes_along_whole_and_empty_embeds_that_double_end() {
    let long: String = (0..30_000).map(|i| format!("- r{i}\n")).collect();
    let id = |i: usize| format!("6a3f0c1e-0300-4c2b-9d5a-7e10b2c4{i:04}");
    let twice = |i: usize| {
        format!("- {{{{embed (({}))}}}}\n  id:: {}\n\t- {{{{embed (({}))}}}}\n", id(i + 1), id(i), id(i + 1))
    };
    let doubled: String = (0..40).map(twice).collect::<String>() + &format!("-\n  id:: {}\n", id(40));
    let g = Small::of(&[("pages/Long.md", &long), ("pages/Doubled.md", &doubled)]);
    let (text, notes) = ready_text(&g, opts(page_from("Long"), TakeFormat::Text));
    assert!(text.ends_with("r29999") && notes.is_empty());
    assert!(ready_text(&g, opts(page_from("Doubled"), TakeFormat::Text)).1.contains(&TakeNote::CutSize));
}

#[test]
fn html_has_the_plain_text_beside_it() {
    let g = Small::of(&[("pages/A.md", "- some **bold** words\n\t- under\n")]);
    let of = |format| match run_take(&g, opts(page_from("A"), format)).0.state {
        TakeState::Ready { plain, .. } => plain,
        other => panic!("{other:?}"),
    };
    assert_eq!(of(TakeFormat::Html).as_deref(), Some("some bold words\n\tunder"));
    assert_eq!(of(TakeFormat::Markdown), None);
}

/// Feeds every OPML to Python's `xml.etree.ElementTree` and every HTML to Python's `html.parser.HTMLParser`.
fn verify_with_python(cases: &[(&str, &str, &[&str])]) {
    #[derive(serde::Serialize)]
    struct Case<'a> {
        opml: &'a str,
        html: &'a str,
        words: &'a [&'a str],
    }
    let payload: Vec<Case<'_>> = cases.iter().map(|&(opml, html, words)| Case { opml, html, words }).collect();
    let script = r#"
import json, sys
import xml.etree.ElementTree as ET
from html.parser import HTMLParser

VOID = {"meta", "img", "br", "hr", "input", "link"}

class Checker(HTMLParser):
    def __init__(self):
        super().__init__()
        self.stack = []
        self.text = []
    def handle_starttag(self, tag, attrs):
        t = tag.lower()
        assert t not in ("script", "iframe", "object", "embed", "style"), f"forbidden tag: {t}"
        for k, v in attrs:
            kl = k.lower()
            assert not kl.startswith("on"), f"forbidden event attr: {kl}"
            if kl in ("href", "src") and v:
                vl = v.strip().lower()
                assert not vl.startswith(("javascript:", "vbscript:", "data:", "file:")), f"forbidden url: {v}"
        if t not in VOID:
            self.stack.append(t)
    def handle_endtag(self, tag):
        t = tag.lower()
        assert self.stack and self.stack[-1] == t, f"unbalanced tag </{t}> with stack {self.stack}"
        self.stack.pop()
    def handle_data(self, data):
        self.text.append(data)

cases = json.load(sys.stdin)
for i, c in enumerate(cases):
    root = ET.fromstring(c["opml"])
    assert root.tag == "opml" and root.attrib.get("version") == "2.0", f"bad opml root in {i}"
    opml_text = "\n".join(el.attrib.get("text", "") for el in root.findall(".//outline"))
    pos = 0
    for w in c["words"]:
        idx = opml_text.find(w, pos)
        assert idx >= 0, f"opml {i}: missing or out-of-order {w!r}"
        pos = idx + len(w)

    p = Checker()
    p.feed(c["html"])
    p.close()
    assert not p.stack, f"html {i}: unclosed tags {p.stack}"
    html_text = "".join(p.text)
    pos = 0
    for w in c["words"]:
        idx = html_text.find(w, pos)
        assert idx >= 0, f"html {i}: missing or out-of-order {w!r}"
        pos = idx + len(w)
"#;
    let mut child = Command::new("python3")
        .env("PYTHONUTF8", "1") // Windows has a code page of its own for what comes in and goes out
        .arg("-c")
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("python3 must run");
    child.stdin.take().unwrap().write_all(serde_json::to_string(&payload).unwrap().as_bytes()).unwrap();
    let out = child.wait_with_output().expect("python3 finishes");
    assert!(out.status.success(), "external OPML/HTML check failed:\n{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn landed_both_halves_travel() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{tine-query @block and content match 'oak'}}\n  tine.result-kinds:: pages-and-blocks\n"),
        ("pages/Oakland.md", "- city\n"),
        ("pages/Forest.md", "- oak sapling\n"),
    ]);
    let (piece, notes) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Text));
    assert!(piece.contains("Oakland") && piece.contains("oak sapling"), "{piece:?} {notes:?}");
}

#[test]
fn landed_sample_is_marked() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{query (and (task TODO) (sample 1))}}\n"),
        ("pages/Work.md", "- TODO milk\n- TODO bread\n"),
    ]);
    let (piece, notes) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Text));
    assert_ne!(piece.contains("milk"), piece.contains("bread"));
    assert!(piece.contains('2') || piece.contains("sample"), "{piece:?} {notes:?}");
}

#[test]
fn landed_dropping_emphasis_keeps_links_and_code() {
    let g = Small::of(&[("pages/Ask.md", "- **See [[Paris]] and `x`**\n")]);
    let mut take = opts(page_from("Ask"), TakeFormat::Markdown);
    take.drop_emphasis = true;
    let (piece, _) = ready_text(&g, take);
    assert!(piece.contains("See [[Paris]] and `x`"), "{piece:?}");
}

#[test]
fn landed_code_keeps_its_first_empty_line() {
    let g = Small::of(&[("pages/Ask.md", "- ```py\n  \n  print(42)\n  ```\n")]);
    let (piece, _) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Html));
    assert!(piece.contains("<code>\nprint(42)"), "{piece:?}");
}

#[test]
fn landed_markdown_keeps_link_target_when_emphasis_goes() {
    let g = Small::of(&[("pages/Ask.md", "- **Read [here](https://example.org)**\n")]);
    let mut take = opts(page_from("Ask"), TakeFormat::Markdown);
    take.drop_emphasis = true;
    let (piece, _) = ready_text(&g, take);
    assert!(piece.contains("[here](https://example.org)"), "{piece:?}");
}

#[test]
fn landed_embedded_page_keeps_its_prose() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{embed [[Source]]}}\n"),
        ("pages/Source.md", "Introductory paragraph\n\n- detail\n"),
    ]);
    let (piece, _) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Text));
    assert!(piece.contains("Introductory paragraph"), "{piece:?}");
}

#[test]
fn landed_kept_comment_on_an_embed_is_marked() {
    let g = Small::of(&[
        ("pages/Ask.md", "- draft\n\t- {{embed [[Source]]}}\n\t  tine.quote:: draft\n\t  tine.author:: Bob\n"),
        ("pages/Source.md", "- suggestion\n"),
    ]);
    let mut take = opts(page_from("Ask"), TakeFormat::Text);
    take.comments = true;
    let (piece, _) = ready_text(&g, take);
    assert!(piece.contains("suggestion"));
    assert!(piece.contains("Bob") && piece.contains("Comment"), "{piece:?}");
}

#[test]
fn what_a_block_brings_in_stands_in_the_order_of_its_text() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{query (task TODO)}} {{embed [[Source]]}}\n"),
        ("pages/Source.md", "- of the embed\n"),
        ("pages/Work.md", "- TODO of the query\n"),
    ]);
    let (piece, _) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Text));
    assert!(piece.find("of the query") < piece.find("of the embed"), "{piece}");
}

#[test]
fn a_table_says_what_it_leaves_out_too() {
    let g = Small::of(&[
        (
            "pages/Ask.md",
            "- {{query (and (task TODO) (sample 2))}}\n  tine.view:: table\n  tine.columns:: title; cost\n  tine.col-aggregates:: cost=sum\n",
        ),
        ("pages/Work.md", "- TODO a\n  cost:: much\n- TODO b\n  cost:: much\n- TODO c\n  cost:: much\n"),
    ]);
    for format in FORMATS {
        let (piece, _) = ready_text(&g, opts(page_from("Ask"), format));
        assert!(piece.contains("2 of 3, a sample") && piece.contains("not counted: 2"), "{format:?} {piece}");
    }
}

#[test]
fn tags_beside_each_other_go_all() {
    let g = Small::of(&[("pages/Ask.md", "- #a #b see #c #d this #e\n- #a #b\n- x\n")]);
    for format in [TakeFormat::Text, TakeFormat::Markdown] {
        let take = Take { drop_tags: true, indent: TakeIndent::None, ..opts(page_from("Ask"), format) };
        let (piece, _) = ready_text(&g, take);
        assert!(piece.contains("see this") && !piece.contains('#') && !piece.contains("  "), "{piece:?}");
    }
}

#[test]
fn what_he_chose_himself_goes_along_whole_however_long() {
    let long: String = (0..60_000).map(|i| format!("- row {i} {}\n", "word ".repeat(10))).collect();
    let g = Small::of(&[("pages/Long.md", &long)]);
    let (text, notes) = ready_text(&g, opts(page_from("Long"), TakeFormat::Text));
    assert!(text.len() > 3_000_000 && text.contains("row 59999") && notes.is_empty(), "{notes:?}");
}

#[test]
fn what_stands_before_the_first_block_brings_in_as_a_block_does() {
    let g = Small::of(&[
        ("pages/Ask.md", "so: {{query (task TODO)}} {{embed [[Other]]}}\n- x\n"),
        ("pages/Other.md", "its words\n"),
        ("pages/Work.md", "- TODO fetch bread\n"),
    ]);
    let (piece, _) = ready_text(&g, opts(page_from("Ask"), TakeFormat::Text));
    assert!(piece.contains("so:") && piece.contains("fetch bread") && piece.contains("its words"), "{piece}");
    assert!(!piece.contains("{{"), "{piece}");
}

#[test]
fn a_table_has_its_cells_whole_and_no_comment_that_was_to_stay_out() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n"),
        (
            "pages/Work.md",
            &format!(
                "- TODO {}the end\n\t- a remark\n\t  tine.quote:: word\n\t\t- TODO private\n",
                "word ".repeat(200)
            ),
        ),
    ]);
    for comments in [false, true] {
        let (piece, _) = ready_text(&g, Take { comments, ..opts(page_from("Ask"), TakeFormat::Text) });
        assert!(piece.contains("the end"), "{piece}");
        assert_eq!(piece.contains("private"), comments, "{piece}");
    }
}
