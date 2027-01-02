//! Print and PDF (chapter 15, row 88): snapshot HTML, short names, folded/comments options, queries, formulas, calc,
//! pictures, embeds, refs, scripts/RTL, 2,000 blocks, 2 MB block, empty/absent/reading/TooLarge, and deps tracking.
use crate::small::Small;
use facts::{Found, Lists, PrintLabels, PrintPage, PrintState, Printable, Question, Whole};
use page::Settings;
use std::collections::BTreeMap;

const REF_ID: &str = "6a3f0c1e-8801-4c2b-9d5a-7e10b2c48801";
const EMB_ID: &str = "6a3f0c1e-8802-4c2b-9d5a-7e10b2c48802";
const SECRET_ID: &str = "6a3f0c1e-8803-4c2b-9d5a-7e10b2c48803";
const DEAD_ID: &str = "6a3f0c1e-8804-4c2b-9d5a-7e10b2c48804";

pub(crate) fn labels() -> PrintLabels {
    PrintLabels {
        comment: "Comment".into(),
        resolved: "resolved".into(),
        missing: "this block is gone".into(),
        empty_block: "(empty)".into(),
        cycle: "Circular reference stopped".into(),
        query_title: "Query".into(),
        query_empty: "It has no condition yet.".into(),
        query_no_results: "No results".into(),
        hours: "{n} h".into(),
        minutes: "{n} min".into(),
        answer: facts::AnswerLabels {
            pages: "Pages".into(),
            blocks: "Blocks".into(),
            count_one: "1 result".into(),
            count_other: "{n} results".into(),
            sampled: "{n} of {of}".into(),
            not_counted: "not counted: {n}".into(),
            too_many: "More queries".into(),
            not_run: "Query could not run".into(),
            not_run_why: BTreeMap::from([("NotKnown".into(), "The query is not run, unknown: {part}".into())]),
            left_out_why: BTreeMap::new(),
            filter_off: "Filter off.".into(),
            digits: "0123456789".into(),
            thousands: ",".into(),
        },
        box_names: BTreeMap::from([("tip".into(), "Tip".into()), ("note".into(), "Note".into())]),
        fields: BTreeMap::new(),
    }
}

fn req(name: &str) -> PrintPage {
    PrintPage {
        name: name.into(),
        page: None,
        expand_folded: false,
        comments: false,
        short_names: false,
        shows_arrows: true,
        document_mode: false,
        labels: labels(),
    }
}

fn run_print(small: &Small, p: PrintPage) -> (Printable, Whole) {
    let ans = small.ask(&mut Lists::default(), &Question::Print(Box::new(p)));
    let Found::Printed(printed) = ans.rows else { panic!("expected Printed, got {:?}", ans.rows) };
    (printed, ans.whole)
}

fn ready(small: &Small, p: PrintPage) -> (String, Printable) {
    let (printed, _) = run_print(small, p);
    let PrintState::Ready { html } = printed.state.clone() else {
        panic!("expected Ready, got {:?}", printed.state);
    };
    (html, printed)
}

#[test]
fn rich_page_options_short_names_queries_and_no_leaks() {
    let settings = Settings { macros: vec![("hi".into(), "Hello **$1**!".into())], ..Default::default() };
    let g = Small::with(
        settings,
        &[
            (
                "pages/Garden.md",
                &format!(
                    "topic:: botany\ntine.icon:: ../assets/icon.png\nfilters:: {{\"Ada\" true}}\n\n\
                     - # Main **plan** with [[Work/Plans/Spring]] -> #herb\n  id:: {SECRET_ID}\n  collapsed:: true\n  status:: active\n  :LOGBOOK:\n  CLOCK: [2026-12-10 Thu 09:00:00]--[2026-12-10 Thu 09:30:00] =>  00:30:00\n  :END:\n\
                     \t- Folded child sees (({REF_ID})) and $a^2 + b^2$ and {{{{hi Ada}}}}\n\
                     \t\t- Hidden child comment\n\t\t  tine.quote:: Folded\n\
                     \t- Comment body\n\t  tine.quote:: plan\n\t  tine.author:: Bob\n\t  tine.date:: 2026-11-07T13:37Z\n\
                     \t\t- Reply text\n\t\t  tine.author:: Eve\n\
                     - {{{{embed (({EMB_ID}))}}}}\n\
                     - Pic ![leaf](../assets/leaf.png){{:width \"50%\"}}\n\
                     - Voice ![](../assets/talk.mp3), {{{{video https://youtu.be/abcdefghijk}}}} at {{{{youtube-timestamp 75}}}}\n\
                     - Calc:\n  ```calc\n  0.1 + 0.2\n  ```\n\
                     - Table:\n  | Item | Qty |\n  |---|---:|\n  | Seeds | 4 |\n\
                     - Czech: Příliš žluťoučký kůň; JP: 日本語; RTL: \u{200F}مرحبا\n\
                     - {{{{query (task TODO)}}}}\n  tine.view:: table\n  tine.columns:: title; cost\n  tine.col-aggregates:: cost=sum\n\
                     - {{{{query (nonsense foo)}}}}\n\
                     - Hidden @@html: <b>no</b>@@ and <script>x</script>\n"
                ),
            ),
            (
                "pages/Source.md",
                &format!(
                    "- Referenced **words**\n  id:: {REF_ID}\n- Embedded parent\n  id:: {EMB_ID}\n\t- Embedded child\n"
                ),
            ),
            ("pages/Tasks.md", "- TODO Buy seeds\n  cost:: 12\n- TODO Mend fence\n  cost:: 5\n"),
            ("pages/Work___Plans___Spring.md", "- spring\n"),
        ],
    );

    // Default: folded stays folded, comments excluded, full names, arrows turned to →.
    let (html, printed) = ready(&g, req("Garden"));
    for must in [
        "topic",
        "botany",
        "Main",
        "<strong class=\"mark Bold\">plan</strong>",
        "Work/Plans/Spring",
        "→",
        "30 min",
        "Embedded parent",
        "Embedded child",
        "data-file=\"assets/leaf.png\"",
        "width:50%",
        "Voice talk.mp3,",
        "https://youtu.be/abcdefghijk",
        "at 1:15",
        "0.3",
        "Seeds",
        "class=\"Right\"",
        "Příliš žluťoučký kůň",
        "日本語",
        "\u{200F}مرحبا",
        "Buy seeds",
        "17",
        "unknown: nonsense",
        "&lt;script&gt;x&lt;/script&gt;",
    ] {
        assert!(html.contains(must), "missing {must:?} in html:\n{html}");
    }
    for forbid in [
        SECRET_ID,
        REF_ID,
        EMB_ID,
        "collapsed::",
        "filters::",
        "tine.icon",
        "LOGBOOK",
        "CLOCK:",
        "Folded child",
        "Comment body",
        "Reply text",
        "@@html:",
        "<b>no</b>",
        "<script>",
        "No results",
    ] {
        assert!(!html.contains(forbid), "leaked {forbid:?} in html:\n{html}");
    }
    assert!(printed.pictures.contains(&"assets/leaf.png".to_owned()));
    assert!(printed.pictures.contains(&"assets/icon.png".to_owned()));
    // deps.pages includes Garden, Source (embedded), and Tasks (queried in View::Table!).
    let tasks_id = g.page("pages/Tasks.md").unwrap().id;
    let source_id = g.page("pages/Source.md").unwrap().id;
    assert!(printed.pages.contains(&tasks_id), "table query page missing from deps");
    assert!(printed.pages.contains(&source_id), "embedded page missing from deps");

    // Expand folded + include comments + short names.
    let mut p = req("Garden");
    p.expand_folded = true;
    p.comments = true;
    p.short_names = true;
    let (html2, _) = ready(&g, p);
    assert!(html2.contains("Folded child"));
    assert!(html2.contains("Referenced") && html2.contains("words"));
    assert!(html2.contains("data-tex=\"a^2 + b^2\""));
    assert!(html2.contains("Hello") && html2.contains("Ada"));
    assert!(html2.contains("Comment — Bob, 2026-11-07T13:37Z (plan)") && html2.contains("Comment body"));
    assert!(html2.contains("Reply text"));
    // Unambiguous nested name shortened to "Spring".
    assert!(html2.contains(">Spring<") && !html2.contains("Work/Plans/Spring"));

    // Keep folded blocks folded + include comments: ordinary children (and their comments) stay hidden, direct comment on visible folded block shows.
    let mut p3 = req("Garden");
    p3.expand_folded = false;
    p3.comments = true;
    let (html3, _) = ready(&g, p3);
    assert!(!html3.contains("Folded child") && !html3.contains("Hidden child comment"));
    assert!(html3.contains("Comment body") && html3.contains("Reply text"));
}

#[test]
fn two_thousand_blocks_and_two_megabyte_block_never_truncate() {
    let mut many = String::new();
    for i in 1..=2000 {
        many.push_str(&format!("- Block item {i:04} marker\n"));
    }
    let big_payload = format!("START_2MB {} END_2MB", "x".repeat(2 * 1024 * 1024));
    let huge_page = format!("- {big_payload}\n  id:: {SECRET_ID}\n");
    let g = Small::of(&[("pages/Many.md", &many), ("pages/Huge.md", &huge_page)]);

    let (html_many, _) = ready(&g, req("Many"));
    assert!(html_many.contains("Block item 0001 marker"));
    assert!(html_many.contains("Block item 1000 marker"));
    assert!(html_many.contains("Block item 2000 marker"));

    let (html_huge, _) = ready(&g, req("Huge"));
    assert!(html_huge.contains("START_2MB") && html_huge.contains("END_2MB"));
    assert!(html_huge.len() >= 2 * 1024 * 1024);
    assert!(!html_huge.contains(SECRET_ID), "hidden id leaked in >100KB Plain block");
}

#[test]
fn empty_absent_reading_zero_query_cycles_and_dag_too_large() {
    let mut files: Vec<(String, String)> = vec![
        ("pages/Empty.md".into(), "".into()),
        ("pages/OnlyQuery.md".into(), "- {{query (task NOW)}}\n".into()),
        ("pages/Dead.md".into(), format!("- see (({DEAD_ID}))\n")),
        ("pages/Cycle.md".into(), format!("- Loop\n  id:: {REF_ID}\n\t- {{{{embed (({REF_ID}))}}}}\n")),
    ];
    for i in 0..20 {
        let id = format!("6a3f0c1e-0200-4c2b-9d5a-7e10b2c4{:04}", i);
        let next_id = format!("6a3f0c1e-0200-4c2b-9d5a-7e10b2c4{:04}", i + 1);
        let body = if i == 19 {
            format!("- dagleaf payload\n  id:: {id}\n")
        } else {
            format!("- dag_{i}\n  id:: {id}\n\t- {{{{embed (({next_id}))}}}}\n\t- {{{{embed (({next_id}))}}}}\n")
        };
        files.push((format!("pages/Dag{i}.md"), body));
    }
    let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut g = Small::of(&refs);

    assert!(matches!(run_print(&g, req("Missing")).0.state, PrintState::Absent));
    assert!(matches!(run_print(&g, req("Empty")).0.state, PrintState::Empty));

    // A query with 0 results is Ready ("No results"), NEVER Empty!
    let (q0, _) = ready(&g, req("OnlyQuery"));
    assert!(q0.contains("No results"));

    // StillReading never claims Absent.
    g.graph.reading = true;
    let (p, whole) = run_print(&g, req("Missing"));
    assert_eq!(whole, Whole::StillReading);
    assert!(!matches!(p.state, PrintState::Absent));
    g.graph.reading = false;

    // Missing ref never leaks UUID.
    let (dead, _) = ready(&g, req("Dead"));
    assert!(dead.contains("this block is gone") && !dead.contains(DEAD_ID));

    // Cycle stops cleanly.
    let (cyc, _) = ready(&g, req("Cycle"));
    assert!(cyc.contains("Loop") && cyc.contains("Circular reference stopped"));

    // Diamond DAG refuses cleanly with TooLarge (no silent truncation!).
    assert!(matches!(run_print(&g, req("Dag0")).0.state, PrintState::TooLarge));
}

/// Two queries that find each other, and one found in an answer: only its title stands there, as in the window.
#[test]
fn a_query_in_an_answer_is_not_asked_and_covered_words_stay_covered() {
    let g = Small::of(&[
        (
            "pages/One.md",
            "- [[mark]] {{query (and [[mark]] [[mark]])}}\n- the capital is {{cloze Prague}}\n-\n- last\n- {{query (task todo)}}\n  collapsed:: true\n",
        ),
        ("pages/Two.md", "- [[mark]] {{query [[mark]]}}\n"),
    ]);
    let (html, _) = ready(&g, req("One"));
    assert_eq!(html.matches("Query</strong>").count(), 3, "{html}");
    assert!(!html.contains("Prague") && html.contains(&"\u{a0}".repeat(6)), "{html}");
    assert_eq!(html.matches("class=\"row leaf\"").count(), 3, "the empty row too:\n{html}");
    assert!(html.contains("class=\"row leaf print-query-head\""), "the folded query, with its bullet:\n{html}");
}

#[test]
fn landed_paper_warns_when_a_query_is_beyond_the_limit() {
    let source = format!("- {}{{{{query (task DONE)}}}}\n", "{{query (task TODO)}} ".repeat(20));
    let g = Small::of(&[("pages/Ask.md", &source), ("pages/Work.md", "- DONE finished\n")]);
    let (printed, _) = run_print(&g, req("Ask"));
    if let PrintState::Ready { html } = printed.state {
        assert!(html.contains("finished") || html.contains("problem"), "{}", &html[html.len().saturating_sub(400)..]);
    }
}

#[test]
fn landed_folded_bad_query_still_reports_failure() {
    let g = Small::of(&[("pages/Ask.md", "- {{query (nonsense foo)}}\n  collapsed:: true\n")]);
    let (html, _) = ready(&g, req("Ask"));
    assert!(html.contains("nonsense") || html.contains("could not run"), "{html}");
}

#[test]
fn landed_print_names_skipped_values() {
    let g = Small::of(&[
        (
            "pages/Ask.md",
            "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title; cost\n  tine.col-aggregates:: cost=sum\n",
        ),
        ("pages/Work.md", "- TODO milk\n  cost:: 32\n- TODO bread\n  cost:: unknown\n"),
    ]);
    let (html, _) = ready(&g, req("Ask"));
    assert!(html.contains("unknown") && html.contains("tfoot"), "{html}");
    let foot = html.split_once("<tfoot").unwrap().1.split_once("</tfoot>").unwrap().0;
    assert!(foot.contains('1'), "{foot}");
}

#[test]
fn landed_covered_words_stay_covered_in_query_tables() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n"),
        ("pages/Work.md", "- TODO Capital of France {{cloze Paris}}\n"),
    ]);
    let (html, _) = ready(&g, req("Ask"));
    assert!(html.contains("Capital of France"), "{html}");
    assert!(!html.contains("Paris"), "{html}");
}

#[test]
fn an_embedded_page_has_its_words_before_the_first_block() {
    let g = Small::of(&[
        ("pages/Ask.md", "- {{embed [[Source]]}}\n"),
        ("pages/Source.md", "kind:: x\n\nIntroductory paragraph\n\n- detail\n"),
    ]);
    let (html, _) = ready(&g, req("Ask"));
    assert!(html.contains("Introductory paragraph") && html.contains("detail"), "{html}");
}

#[test]
fn covered_words_stay_covered_in_references_and_on_the_way_to_a_result() {
    let g = Small::of(&[
        (
            "pages/Ask.md",
            "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n- {{query (task DONE)}}\n",
        ),
        ("pages/Said.md", &format!("- in {{{{cloze Paris}}}} now\n  id:: {REF_ID}\n")),
        ("pages/Work.md", &format!("- TODO see (({REF_ID}))\n- by {{{{cloze Paris}}}} there\n\t- DONE under it\n")),
    ]);
    let (html, _) = ready(&g, req("Ask"));
    assert!(html.contains("see in ") && html.contains("under it") && html.contains(" there"), "{html}");
    assert!(!html.contains("Paris"), "{html}");
}

#[test]
fn a_group_says_its_own_totals() {
    let g = Small::of(&[
        (
            "pages/P.md",
            "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n  tine.group-field:: tags\n  tine.col-aggregates:: cost=sum\n",
        ),
        ("pages/T.md", "- TODO paint #red\n  cost:: 32\n- TODO buy #blue\n  cost:: 17\n"),
    ]);
    let (html, _) = ready(&g, req("P"));
    assert!(html.contains("rowgroup") && html.contains("cost=sum: 49"), "{html}");
    assert!(html.contains("32") && html.contains("17"), "{html}");
}

#[test]
fn what_is_shown_as_a_table_is_one_on_paper() {
    let g = Small::of(&[(
        "pages/P.md",
        "- Budget\n  tine.view:: table\n  tine.col-aggregates:: cost=sum\n\t- buy\n\t  cost:: 17\n\t- paint\n\t  cost:: 32\n",
    )]);
    let (html, _) = ready(&g, req("P"));
    assert!(html.contains("paint") && html.contains("buy"));
    assert!(html.contains("49") && html.contains("<table>"), "{html}");
    assert!(!html.contains("class=\"row leaf\""), "and not once more as rows:\n{html}");
}

#[test]
fn the_words_before_the_first_block_of_an_embedded_page() {
    let g = Small::of(&[
        ("pages/P.md", "- {{embed [[Other]]}}\n"),
        ("pages/Other.md", "First paragraph\n- Second paragraph\n"),
    ]);
    let (html, _) = ready(&g, req("P"));
    assert!(html.contains("Second paragraph"));
    assert!(html.contains("First paragraph"), "{html}");
}

#[test]
fn a_query_before_the_first_block() {
    let g = Small::of(&[("pages/P.md", "{{query (task TODO)}}\n- other\n"), ("pages/T.md", "- TODO fetch bread\n")]);
    let (html, _) = ready(&g, req("P"));
    assert!(html.contains("fetch bread"), "{html}");
}

#[test]
fn a_long_cell_stands_there_whole() {
    let task = format!("- TODO {} final words\n", "word ".repeat(110));
    let g = Small::of(&[
        ("pages/P.md", "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n"),
        ("pages/T.md", &task),
    ]);
    let (html, _) = ready(&g, req("P"));
    assert!(html.contains("word word"));
    assert!(html.contains("final words"), "{html}");
}

#[test]
fn no_answer_shows_a_comment_that_was_to_stay_out() {
    let g = Small::of(&[
        ("pages/P.md", "- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title\n"),
        ("pages/T.md", "- draft\n\t- TODO private feedback\n\t  tine.quote:: draft\n\t  tine.author:: Bob\n"),
    ]);
    let (html, _) = ready(&g, req("P"));
    assert!(!html.contains("private feedback") && html.contains("No results"), "{html}");
}

/// What a page says of itself stands there as in the window: links without signs, and not again what its title shows.
#[test]
fn what_a_page_says_of_itself() {
    let head =
        "---\ntitle: Garden\nicon: x\ntags: Botany, [[Wild Herbs]]\nalias: [[Plot]]\nby: see [[Ann]]\n---\n- b\n";
    let g = Small::of(&[("pages/g.md", head)]);
    let (html, _) = ready(&g, req("Garden"));
    let said: Vec<&str> = html.split("<dt>").skip(1).map(|part| part.split("</dd>").next().unwrap()).collect();
    let wanted = [("tags", "Botany, Wild Herbs"), ("alias", "Plot"), ("by", "see Ann")];
    assert_eq!(said, wanted.map(|(name, value)| format!("{name}</dt><dd dir=\"auto\">{value}")));
}

/// Each row is read as on the screen (`page::direction`), and one without words as the outline goes.
#[test]
fn rows_are_read_as_on_the_screen() {
    let page = "- TODO مرور API\n- ```python\n  # کامنت\n  x = 1\n  ```\n- English [[سلام]]\n- سلام #work\n  SCHEDULED: <2027-01-02 Sat>\n- \n- {{query (task TODO)}}\n  tine.view:: table\n  tine.columns:: title; cost\n";
    let g = Small::of(&[("pages/Report.md", page)]);
    let mut asked = req("Report");
    asked.labels.fields = BTreeMap::from([("Title".into(), "متن".into())]);
    let (html, _) = ready(&g, asked);
    let rows: Vec<&str> = html.split("<div class=\"row ").skip(1).collect();
    let head = |row: &str| row.split('>').next().unwrap().to_owned();
    for (row, way) in rows.iter().zip([" dir=\"rtl\"", "", " dir=\"ltr\"", " dir=\"rtl\"", "", ""]) {
        assert!(if way.is_empty() { !head(row).contains("dir=") } else { head(row).ends_with(way) }, "{way}: {row}");
    }
    assert!(rows[0].contains("<span class=\"mark State Todo\" dir=\"ltr\">"), "{}", rows[0]);
    assert!(rows[3].contains("dir=\"ltr\">SCHEDULED") || rows[3].contains("mark Date\" dir=\"ltr\""), "{}", rows[3]);
    assert!(html.contains("<th>متن</th><th>cost</th>"), "{html}");
}

/// What the heads of its queries say on paper, one after the other, without their signs.
fn heads(html: &str) -> Vec<String> {
    let of = |head: &str| {
        let parts = head.split('<').filter_map(|part| part.split_once('>')).map(|(_, words)| words.trim());
        parts.filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" | ")
    };
    html.split("<header class=\"query\">").skip(1).map(|rest| of(rest.split_once("</header>").unwrap().0)).collect()
}

#[test]
fn a_query_says_how_many_it_found() {
    let done = "- DONE one of many\n".repeat(1234);
    let g = Small::of(&[
        (
            "pages/P.md",
            "- {{query (task TODO)}}\n- {{query (task NOW) {:title \"Now\"}}}\n- {{query (task LATER)}}\n- {{query (nonsense foo)}}\n- {{query }}\n",
        ),
        ("pages/Table.md", "- {{query (task TODO)}}\n  tine.view:: table\n"),
        (
            "pages/Folded.md",
            "- {{query (task TODO)}}\n  collapsed:: true\n- {{query (task DONE)}}\n  collapsed:: true\n",
        ),
        ("pages/Sample.md", "- {{query (task TODO)}}\n  tine.sample:: 2\n"),
        ("pages/Both.md", "- {{query [[Soil]]}}\n  tine.result-kinds:: pages-and-blocks\n"),
        ("pages/Own.md", "- Budget\n  tine.view:: table\n\t- buy\n\t- paint\n"),
        ("pages/Work.md", "- TODO milk\n- TODO bread\n\t- TODO flour\n- TODO salt\n- NOW rest\n"),
        ("pages/Soil.md", "- about [[Soil]]\n- more of [[Soil]]\n"),
        ("pages/Past.md", &done),
    ]);
    let said = |name: &str| heads(&ready(&g, req(name)).0);
    assert_eq!(
        said("P"),
        [
            "Query | 3 results",
            "Now | 1 result",
            "Query | No results",
            "Query | The query is not run, unknown: nonsense",
            "Query | It has no condition yet.",
        ]
    );
    assert_eq!(said("Table"), ["Query | 3 results"]);
    assert_eq!(said("Folded"), ["Query | 3 results", "Query | 1,234 results"], "it says so also when it is folded");
    assert!(!ready(&g, req("Folded")).0.contains("milk"), "and keeps them to itself");
    assert_eq!(said("Sample"), ["Query | 2 of 3"]);
    let both = said("Both");
    assert!(both.len() == 2 && both[1].starts_with("Blocks | 2 results"), "{both:?}");
    assert!(said("Own").is_empty(), "a block that is a table is no query");

    let mut persian = req("Folded");
    persian.labels.answer.digits = "۰۱۲۳۴۵۶۷۸۹".into();
    persian.labels.answer.thousands = "٬".into();
    assert!(ready(&g, persian).0.contains("۱٬۲۳۴ results"), "its numbers are those of the window");
}
