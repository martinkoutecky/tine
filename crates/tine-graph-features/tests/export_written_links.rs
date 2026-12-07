//! The HTML export links a written name where the owner opens it: one owner
//! call per exported link, an alias to its owner's page, any accepted
//! spelling of a day to the day's page, and nothing that is not public.
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tine_base::cost_counters::name_work;
use tine_store::Store;

fn site(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let dir = crate::test_support::fresh_dir("tine-export-written-");
    for sub in ["pages", "journals", "logseq"] {
        fs::create_dir_all(dir.join(sub)).unwrap();
    }
    for (rel, text) in files {
        fs::write(dir.join(rel), text).unwrap();
    }
    let store = Store::open(&dir, Default::default()).unwrap().0;
    let (out, _) = crate::published_site(&store).unwrap();
    let mut site = BTreeMap::new();
    for entry in fs::read_dir(Path::new(&out)).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            site.insert(name, fs::read_to_string(&path).unwrap_or_default());
        }
    }
    store.close();
    let _ = fs::remove_dir_all(&dir);
    site
}

fn links_to(html: &str, slug: &str) -> bool {
    html.contains(&format!("href=\"{slug}.html\""))
}

#[test]
fn an_exported_link_goes_where_the_owner_opens_the_written_name() {
    let _integration_guard = crate::integration_lock();
    let before = name_work().0;
    let files = site(&[
        (
            "logseq/config.edn",
            "{:publishing/all-pages-public? true}\n",
        ),
        (
            "pages/Source.md",
            "- [[Al]] and [[2026-11-04]] and #Owner\n- [[Missing]] and [[Private]]\n",
        ),
        ("pages/Owner.md", "alias:: Al\n\n- Owner body\n"),
        ("pages/Private.md", "public:: false\n\n- Private body\n"),
        ("journals/2026_11_04.md", "- November 4 body\n"),
    ]);
    // Five written links on the one page that has any: one owner call each.
    assert_eq!(name_work().0 - before, 5);
    let source = &files["source.html"];
    assert!(
        links_to(source, "owner"),
        "the alias links its owner: {source}"
    );
    assert!(
        links_to(source, "nov-4th-2026"),
        "an ISO date links its day: {source}"
    );
    assert!(!links_to(source, "missing"), "{source}");
    assert!(
        !links_to(source, "private"),
        "a private page stays inert: {source}"
    );
    assert_eq!(source.matches("ref-outside").count(), 2, "{source}");
}

#[test]
fn under_crossed_formats_a_journals_own_title_links_its_own_day() {
    let _integration_guard = crate::integration_lock();
    let files = site(&[
        (
            "logseq/config.edn",
            concat!(
                "{:publishing/all-pages-public? true :journal/page-title-format \"yyyy_dd_MM\"",
                " :journal/file-name-format \"yyyy_MM_dd\"}\n"
            ),
        ),
        ("pages/Source.md", "- [[2026_04_11]] and [[2026_11_04]]\n"),
        ("journals/2026_11_04.md", "- November 4 body\n"),
    ]);
    let source = &files["source.html"];
    // Nov 4's title is `2026_04_11`; `2026_11_04` reads as April 11, which
    // has no file.
    assert!(links_to(source, "2026-04-11"), "{source}");
    assert_eq!(source.matches("ref-outside").count(), 1, "{source}");
}
