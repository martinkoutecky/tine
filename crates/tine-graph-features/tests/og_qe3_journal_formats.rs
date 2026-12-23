use std::fs;
use tine_config::date::{Format, JournalDate};
use tine_config::Config;
use tine_interface::journals;
use tine_ops::config;
use tine_store::Store;

#[test]
fn config_resolves_modern_then_legacy_then_default() {
    let _integration_guard = crate::integration_lock();
    for (edn, expected) in [
        ("{}", None),
        (
            "{:journal/page-title-format \"\" :date-formatter \"yyyy-MM-dd\"}",
            Some("yyyy-MM-dd"),
        ),
        ("{:date-formatter \"E, dd-MM-yyyy\"}", Some("E, dd-MM-yyyy")),
        (
            "{:date-formatter \"yyyy-MM-dd\" :journal/page-title-format \"dd-MM-yyyy\"}",
            Some("dd-MM-yyyy"),
        ),
        (
            "{:extension {:date-formatter \"shadow\"} :date-formatter \"yyyy-MM-dd\"}",
            Some("yyyy-MM-dd"),
        ),
        (
            "{;; :journal/page-title-format \"shadow\"\n :date-formatter \"yyyy-MM-dd\"}",
            Some("yyyy-MM-dd"),
        ),
    ] {
        assert_eq!(
            Config::parse(edn).journal_page_title_format.as_deref(),
            expected,
            "{edn}"
        );
    }
}

#[test]
fn feed_and_routed_page_use_every_og_format_without_rewriting_files() {
    let _integration_guard = crate::integration_lock();
    let golden: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/og-journal-formats.json"
    ))
    .unwrap();
    let date = JournalDate::from_ordinal(20240105);
    for row in golden["formats"].as_array().unwrap() {
        let pattern = row["pattern"].as_str().unwrap();
        let title = row["title"].as_str().unwrap();
        assert_eq!(Format::compile(pattern).format(date), title, "{pattern}");
        assert_eq!(
            Format::compile(pattern).parse(title),
            Some(date),
            "{pattern}"
        );
        for (ext, content) in [
            ("md", "- existing bullet\n"),
            ("org", "* existing bullet\n"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            fs::create_dir_all(dir.path().join("logseq")).unwrap();
            fs::create_dir_all(dir.path().join("your-directory")).unwrap();
            let edn = format!(
                "{{:journals-directory \"your-directory\" :date-formatter \"{pattern}\"}}\n"
            );
            let cfg = dir.path().join("logseq/config.edn");
            let file = dir.path().join(format!("your-directory/2024_01_05.{ext}"));
            fs::write(&cfg, &edn).unwrap();
            fs::write(&file, content).unwrap();
            let store = Store::open(dir.path(), Default::default()).unwrap().0;
            let feed = journals::feed_page(&store, 10, None).unwrap();
            assert_eq!(feed.pages.len(), 1, "{pattern}/{ext}");
            assert_eq!(feed.pages[0].doc.title, title, "{pattern}/{ext}");
            let routed = store
                .page(&store.day_file_or_proposal(tine_names::Day::from_ordinal(20240105).unwrap()))
                .unwrap();
            assert_eq!(routed.doc.title, title);
            assert!(routed
                .doc
                .blocks
                .iter()
                .any(|b| b.raw.contains("existing bullet")));
            store.close();
            assert_eq!(fs::read_to_string(&cfg).unwrap(), edn);
            assert_eq!(fs::read_to_string(&file).unwrap(), content);
        }
    }
}

#[test]
fn refused_month_title_opens_and_feeds_each_journal_without_changing_files() {
    let _integration_guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    let files = [
        (
            "logseq/config.edn",
            "{:journal/page-title-format \"yyyy-MM\"}\n",
        ),
        ("journals/2026_11_03.md", "- November 3\r\n"),
        ("journals/2026_11_09.md", "- November 9\n"),
        ("pages/2026-11.md", "- Ordinary month notes\n"),
    ];
    for (name, body) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    }
    let snapshot = || {
        let mut files = std::collections::BTreeMap::new();
        for area in ["journals", "pages", "logseq"] {
            for entry in fs::read_dir(dir.path().join(area)).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_file() {
                    let path = entry.path();
                    files.insert(
                        path.strip_prefix(dir.path()).unwrap().to_owned(),
                        (
                            fs::read(path).unwrap(),
                            entry.metadata().unwrap().modified().unwrap(),
                        ),
                    );
                }
            }
        }
        files
    };
    let before = snapshot();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    assert_eq!(snapshot(), before);
    let feed = journals::feed_page(&store, 10, None).unwrap();
    assert_eq!(snapshot(), before);
    let named_day = store.day_file_or_proposal(tine_names::Day::from_ordinal(20261109).unwrap());
    let page = store.page(&named_day).unwrap();
    assert_eq!(snapshot(), before);
    assert_eq!(page.doc.title, "Nov 9th, 2026");
    assert_eq!(page.doc.blocks[0].raw, "November 9");
    assert_eq!(
        feed.pages
            .iter()
            .map(|row| (row.id.as_str(), row.doc.title.as_str()))
            .collect::<Vec<_>>(),
        [
            ("journals/2026_11_09.md", "Nov 9th, 2026"),
            ("journals/2026_11_03.md", "Nov 3rd, 2026"),
        ]
    );
    store.close();
    assert_eq!(snapshot(), before);
}

#[test]
fn settings_modern_write_preserves_legacy_key_and_wins_after_reopen() {
    let _integration_guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("logseq")).unwrap();
    let path = dir.path().join("logseq/config.edn");
    let original = "{:date-formatter \"E, dd-MM-yyyy\"}\n";
    fs::write(&path, original).unwrap();
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    assert_eq!(
        store.config().config.journal_page_title_format.as_deref(),
        Some("E, dd-MM-yyyy")
    );
    let fallback =
        serde_json::to_value(config::store_journal_page_title_format(&store, "MM-dd").unwrap())
            .unwrap();
    assert_eq!(fallback["journal_page_title_format"], "MMM do, yyyy");
    assert_eq!(fallback["journal_title_format_refusal"], "missing-year");
    assert!(fs::read_to_string(&path)
        .unwrap()
        .contains(":journal/page-title-format \"MM-dd\""));
    let corrected = serde_json::to_value(
        config::store_journal_page_title_format(&store, "yyyy-MM-dd").unwrap(),
    )
    .unwrap();
    assert_eq!(corrected["journal_page_title_format"], "yyyy-MM-dd");
    assert_eq!(
        corrected["journal_title_format_refusal"],
        serde_json::Value::Null
    );
    store.close();
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains(":date-formatter \"E, dd-MM-yyyy\""));
    let store = Store::open(dir.path(), Default::default()).unwrap().0;
    assert_eq!(
        store.config().config.journal_page_title_format.as_deref(),
        Some("yyyy-MM-dd")
    );
    store.close();
}

#[test]
fn bundled_guide_explains_legacy_precedence_and_weekday_choices() {
    let _integration_guard = crate::integration_lock();
    let pages = tine_ops::guide::bundled_guide_pages();
    let page = pages
        .iter()
        .find(|p| p.title == "Reference/Journals, tasks, and scheduling")
        .unwrap();
    for phrase in [
        ":date-formatter",
        "takes precedence",
        "yyyy年MM月dd日",
        "abbreviated weekdays",
        "legacy setting untouched",
        "Tine does not support",
        "renames and rewrites nothing",
        "Leaving the picker without choosing anything changes nothing",
    ] {
        assert!(
            page.markdown.contains(phrase),
            "Guide must explain {phrase}"
        );
    }
}

/// Card g4czVA: a graph whose journal patterns use parts Tine does not
/// support opens with a visible diagnostic in its `GraphMeta`, and opening
/// rewrites neither `config.edn` nor the journal file.
#[test]
fn unsupported_journal_pattern_is_diagnosed_without_touching_files() {
    let _integration_guard = crate::integration_lock();
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join("logseq")).unwrap();
    fs::create_dir_all(dir.path().join("journals")).unwrap();
    let cfg = dir.path().join("logseq/config.edn");
    let file = dir.path().join("journals/2024_01_05.md");
    let edn = "{:journal/page-title-format \"yyyy-MM-dd 'w'ww-E\"}\n";
    fs::write(&cfg, edn).unwrap();
    fs::write(&file, "- existing bullet\n").unwrap();
    let (store, meta, _) = Store::open(dir.path(), Default::default()).unwrap();
    assert_eq!(meta.journal_config_diagnostics.len(), 1);
    let diagnostic = &meta.journal_config_diagnostics[0];
    for part in [
        ":journal/page-title-format",
        "\"yyyy-MM-dd 'w'ww-E\"",
        "'w' (quote marks kept",
        "ww (written as literal text)",
        "renames and rewrites nothing",
    ] {
        assert!(diagnostic.contains(part), "{diagnostic}");
    }
    let feed = journals::feed_page(&store, 10, None).unwrap();
    assert_eq!(feed.pages.len(), 1);
    store.close();
    assert_eq!(fs::read_to_string(&cfg).unwrap(), edn);
    assert_eq!(fs::read_to_string(&file).unwrap(), "- existing bullet\n");
}
