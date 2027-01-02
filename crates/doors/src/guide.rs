//! The Guide is a graph like any other, in Tine's own folder (chapter 18); `store::guide` makes it and keeps what was
//! written there.
use std::path::{Path, PathBuf};

/// The page it begins with.
pub(crate) const FIRST: &str = "Guide";

const CONFIG: &str = "{:file/name-format :triple-lowbar\n :default-home {:page \"Guide\"}\n}\n";

const FILES: &[(&str, &str)] = &[
    ("logseq/config.edn", CONFIG),
    ("pages/Guide.md", include_str!("../../../guide/Guide.md")),
    ("pages/Guide___Writing.md", include_str!("../../../guide/Writing.md")),
    ("pages/Guide___Coming from Logseq.md", include_str!("../../../guide/Coming from Logseq.md")),
    ("pages/Guide___Links and pages.md", include_str!("../../../guide/Links and pages.md")),
    ("pages/Guide___Days and tasks.md", include_str!("../../../guide/Days and tasks.md")),
    ("pages/Guide___Finding and queries.md", include_str!("../../../guide/Finding and queries.md")),
    ("pages/Guide___Math and calculations.md", include_str!("../../../guide/Math and calculations.md")),
    ("pages/Guide___Safety and command line.md", include_str!("../../../guide/Safety and command line.md")),
    ("pages/Guide___What Tine can do.md", include_str!("../../../guide/What Tine can do.md")),
];

/// For a Guide in this folder: `{guide}` in a page is the folder, as one types it in a terminal.
fn pages(folder: &Path) -> Vec<(&'static str, String)> {
    let typed = format!("'{}'", folder.display().to_string().replace('\'', r"'\''"));
    let keys = |text: &str| if cfg!(target_os = "macos") { for_mac(text) } else { text.to_owned() };
    FILES.iter().map(|(way, text)| (*way, keys(text).replace("{guide}", &typed))).collect()
}

/// The pages name the keys as Linux and Windows have them. A Mac has Cmd and Option there, and no Alt+Left to go back.
fn for_mac(text: &str) -> String {
    let back = text.replace("`Alt+Left` (or `Ctrl+[`, or ", "`Cmd+[` (or ").replace("`Alt+Left` / `Ctrl+[`", "`Cmd+[`");
    back.replace("Ctrl+", "Cmd+").replace("Alt+", "Option+")
}

/// Whether this folder is that of a Guide, the newest or another: they stand beside the drawers.
pub(crate) fn is_one(drawers: &Path, folder: &Path) -> bool {
    folder.parent() == Some(drawers)
}

/// The folder of the newest, which is made if there is none; `afresh`: of a new one in any case, and that of the one before,
/// which stays where it is, with all that was written in it.
pub(crate) fn ready(drawers: &Path, afresh: bool) -> std::io::Result<(PathBuf, Option<PathBuf>)> {
    let before = if afresh { store::outside::newest_guide(drawers)? } else { None };
    Ok((store::outside::ready_guide(drawers, afresh, pages)?, before))
}

#[cfg(test)]
mod tests {
    use super::*;
    use authority::Running;
    use facts::{AskedQuery, Clock, Found, Lists, Question, ask};
    use page::{Answer as DirAnswer, Kind, SlotKind, queries, slots};
    use std::time::{Duration, Instant};

    #[test]
    fn a_mac_reads_its_own_keys() {
        for (way, text) in FILES {
            let read = for_mac(text);
            for other in ["Ctrl", "Alt+", "Option+Left", "Cmd+Left"] {
                assert!(!read.contains(other), "{way} says {other}");
            }
        }
    }

    #[test]
    fn guide_graph_opens_and_every_live_example_answers_without_starting_a_clock() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let drawers = std::env::temp_dir().join(format!("tine-guide-graph-{}-{nanos}", std::process::id()));
        let graph = store::outside::ready_guide(&drawers, false, pages).expect("a Guide");
        let running = Running::open(&graph, &drawers, false).expect("open guide graph");
        let until = Instant::now() + Duration::from_secs(10);
        let snap = loop {
            let s = running.snapshot();
            if !s.reading {
                break s;
            }
            assert!(Instant::now() < until, "guide graph did not finish reading");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert_eq!(snap.settings.home.as_deref(), Some(FIRST));
        let page_of = |name: &str| match snap.directory.page_named(name) {
            DirAnswer::Is(Some(id)) => snap.pages.get(id).cloned().expect("page present"),
            other => panic!("missing {name}: {other:?}"),
        };
        let (clock, mut lists) = (Clock { now: Running::now(), since_1970: Running::since_1970 }, Lists::default());

        // Namespace tree and linked references on Guide
        let Found::Names(tree) = ask(&snap, clock, &mut lists, &Question::Pages { under: Some(FIRST.into()) }, 50).rows
        else {
            panic!("expected namespace pages");
        };
        assert!(tree.len() >= 8, "Guide subpages: {tree:?}");
        let Found::Blocks(refs) = ask(
            &snap,
            clock,
            &mut lists,
            &Question::LinksTo { page: FIRST.into(), words: String::new(), filters: Some(Default::default()) },
            50,
        )
        .rows
        else {
            panic!("expected linked references");
        };
        assert!(refs.len() >= 8, "linked references to Guide: {}", refs.len());

        // Block reference & embed source in Guide/Links and pages
        let links = page_of("Guide/Links and pages");
        let ref_id = page::GivenId::of("67740000-0000-4000-8000-000000000001");
        assert!(matches!(snap.directory.who_has(&ref_id, &snap.pages), DirAnswer::Is(Some(_))));
        assert!(links.blocks().any(|b| b.text().contains("template:: Guide Note")));

        // Days and tasks: DOING must NOT gain a stray CLOCK on opening
        let days = page_of("Guide/Days and tasks");
        assert!(days.blocks().all(|b| !b.text().contains("CLOCK:")), "opening Guide must not start a clock");

        // All 4 live queries in Guide/Finding and queries return results without errors
        let finding = page_of("Guide/Finding and queries");
        let qs: Vec<_> = finding
            .blocks()
            .flat_map(|b| {
                let id = b.id;
                queries(b, Kind::Markdown).into_iter().map(move |q| (id, q))
            })
            .collect();
        assert_eq!(qs.len(), 4, "four live query examples");
        for (bid, q) in qs {
            let asked = AskedQuery {
                text: q.text.clone(),
                language: q.language,
                looks: q.looks,
                here: Some(finding.name.clone()),
                within: Some((finding.id, bid)),
                draw: 1,
                half: None,
                seen: vec![],
                stays: vec![],
            };
            let ans = ask(&snap, clock, &mut lists, &Question::Query(asked), 50);
            assert!(!matches!(ans.rows, Found::NotRun(_)), "query failed: {}: {:?}", q.text, ans.rows);
            assert!(ans.left_out.is_empty(), "query had left_out clauses: {}: {:?}", q.text, ans.left_out);
            assert!(ans.arranged.as_ref().is_some_and(|a| a.results > 0), "query empty: {}", q.text);
        }

        // Math: live calc results + offline KaTeX formulas
        let math = page_of("Guide/Math and calculations");
        let calc_results: Vec<String> = math
            .blocks()
            .flat_map(|b| slots(b, Kind::Markdown))
            .filter_map(|s| match s.what {
                SlotKind::Calculated { beside: page::Beside::Result(r), .. } => Some(r),
                _ => None,
            })
            .collect();
        assert_eq!(calc_results, ["120", "25.2", "145.2"]);
        let formulas = math
            .blocks()
            .flat_map(|b| slots(b, Kind::Markdown))
            .filter(|s| matches!(s.what, SlotKind::Formula { .. }))
            .count();
        assert!(formulas >= 3, "inline, chemistry, display formulas");
        let _ = running.close(Duration::from_secs(5));
    }
}
