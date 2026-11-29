//! Family 22: `:tine/favorites-page` is written with membership in ONE guarded
//! config write, byte-identical to master's `set_favorites_page` then
//! `set_favorites` (20d986e67), and read back through GraphMeta.
use std::fs;
use tine_graph_features::config;
use tine_store::Store;

fn graph(label: &str, config_edn: Option<&str>) -> (std::path::PathBuf, Store) {
    let root = crate::test_support::fresh_dir(&format!("tine-fav-config-{label}-"));
    fs::create_dir_all(root.join("pages")).unwrap();
    fs::create_dir_all(root.join("logseq")).unwrap();
    if let Some(text) = config_edn {
        fs::write(root.join("logseq/config.edn"), text).unwrap();
    }
    let store = Store::open(&root, Default::default()).unwrap().0;
    (root, store)
}

fn written(root: &std::path::Path) -> String {
    fs::read_to_string(root.join("logseq/config.edn")).unwrap()
}

#[test]
fn favorites_page_key_is_written_with_membership_like_master() {
    let _integration_guard = crate::integration_lock();
    // Master's two writes on `{}`: the page key inserted after `{`, then the
    // membership vector inserted after `{` in front of it.
    let (root, store) = graph("empty", Some("{}\n"));
    config::set_favorites(
        &store,
        &["A".into()],
        Some("Favorites"),
        &config::FavoritesState::of(&store.config().config),
    )
    .unwrap();
    assert_eq!(
        written(&root),
        "{\n :favorites [\"A\"]\n\n :tine/favorites-page \"Favorites\"\n}\n"
    );
    let config = store.config().config;
    let format = tine_config::date::JournalFormat::new(None, None);
    let meta = tine_core::model::GraphMeta::from_config(String::new(), &config, &format);
    assert_eq!(meta.favorites, vec!["A".to_string()]);
    assert_eq!(meta.favorites_page.as_deref(), Some("Favorites"));

    // Replacing keeps one key, the rest of the file, and escapes the name.
    config::set_favorites(
        &store,
        &["A".into(), "B".into()],
        Some("od\"d"),
        &config::FavoritesState::of(&store.config().config),
    )
    .unwrap();
    let text = written(&root);
    assert_eq!(
        text,
        "{\n :favorites [\"A\" \"B\"]\n\n :tine/favorites-page \"od\\\"d\"\n}\n"
    );
    assert_eq!(text.matches(":tine/favorites-page").count(), 1);
    assert_eq!(
        tine_config::Config::parse(&text).favorites_page.as_deref(),
        Some("od\"d")
    );

    // Membership-only writes leave the page key alone.
    config::set_favorites(
        &store,
        &[],
        None,
        &config::FavoritesState::of(&store.config().config),
    )
    .unwrap();
    assert_eq!(
        written(&root),
        "{\n :favorites []\n\n :tine/favorites-page \"od\\\"d\"\n}\n"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn favorites_page_key_preserves_unknown_keys_and_comments() {
    let _integration_guard = crate::integration_lock();
    let input = "{ ; keep me\n :favorites [\"Old\"]\n :unrelated 42}\n";
    let (root, store) = graph("typical", Some(input));
    config::set_favorites(
        &store,
        &["New".into()],
        Some("Favorites"),
        &config::FavoritesState::of(&store.config().config),
    )
    .unwrap();
    assert_eq!(
        written(&root),
        "{\n :tine/favorites-page \"Favorites\"\n ; keep me\n :favorites [\"New\"]\n :unrelated 42}\n"
    );
    // A blank value reads as "no arrangement page".
    assert_eq!(
        tine_config::Config::parse("{:tine/favorites-page \"  \"}").favorites_page,
        None
    );
    fs::remove_dir_all(root).unwrap();
}

/// A strict EDN reader for the round trip: every collection closes, every map
/// has an even number of forms, and the file is exactly one top-level map.
/// Returns that map's forms as source text.
fn strict_top_map(text: &str) -> Result<Vec<String>, String> {
    fn blank(b: &[u8], mut i: usize) -> usize {
        loop {
            while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\n' | b'\r' | b',') {
                i += 1;
            }
            if i < b.len() && b[i] == b';' {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            return i;
        }
    }
    // One form at `i`; returns (end, child forms if it is a map).
    fn form(b: &[u8], i: usize) -> Result<(usize, Option<Vec<(usize, usize)>>), String> {
        let (open, close, start) = match (b.get(i), b.get(i + 1)) {
            (Some(b'"'), _) => {
                let mut j = i + 1;
                while j < b.len() && b[j] != b'"' {
                    j += if b[j] == b'\\' { 2 } else { 1 };
                }
                return if j < b.len() {
                    Ok((j + 1, None))
                } else {
                    Err("unterminated string".into())
                };
            }
            (Some(b'#'), Some(b'{')) => (b'{', b'}', i + 2),
            (Some(b'{'), _) => (b'{', b'}', i + 1),
            (Some(b'['), _) => (b'[', b']', i + 1),
            (Some(b'('), _) => (b'(', b')', i + 1),
            (Some(c), _) if matches!(c, b'}' | b']' | b')') => {
                return Err(format!("stray {}", *c as char))
            }
            (None, _) => return Err("missing form".into()),
            _ => {
                let mut j = i;
                while j < b.len()
                    && !matches!(
                        b[j],
                        b' ' | b'\t'
                            | b'\n'
                            | b'\r'
                            | b','
                            | b'{'
                            | b'}'
                            | b'['
                            | b']'
                            | b'('
                            | b')'
                            | b'"'
                            | b';'
                    )
                {
                    j += 1;
                }
                return Ok((j, None));
            }
        };
        let mut kids = Vec::new();
        let mut j = blank(b, start);
        while b.get(j) != Some(&close) {
            let (end, _) = form(b, j)?;
            kids.push((j, end));
            j = blank(b, end);
        }
        if open == b'{' && b[i] == b'{' && kids.len() % 2 != 0 {
            return Err(format!("map with {} forms", kids.len()));
        }
        Ok((j + 1, (b[i] == b'{').then_some(kids)))
    }
    let b = text.as_bytes();
    let i = blank(b, 0);
    let (end, kids) = form(b, i)?;
    if blank(b, end) != b.len() {
        return Err("trailing forms".into());
    }
    let kids = kids.ok_or("top-level form is not a map")?;
    Ok(kids
        .into_iter()
        .map(|(s, e)| text[s..e].to_string())
        .collect())
}

fn value_of(forms: &[String], key: &str) -> Option<String> {
    forms
        .chunks(2)
        .find(|kv| kv[0] == key)
        .map(|kv| kv[1].clone())
}

#[test]
fn a_vector_nil_or_missing_value_is_replaced_whole_and_the_file_stays_parsable() {
    let _integration_guard = crate::integration_lock();
    for (label, input) in [
        (
            "nil-page",
            "{:tine/favorites-page nil :favorites [\"Old\"]}\n",
        ),
        ("nil-favs", "{:favorites nil :x 1}\n"),
        ("no-value", "{:x 1 :favorites}\n"),
        (
            "comment-first",
            "; config { with a brace \"and a {string\"\n;; another {\n{:x 1}\n",
        ),
        ("comments-only", "; nothing but a comment {"),
    ] {
        let (root, store) = graph(label, Some(input));
        config::set_favorites(
            &store,
            &["A".into(), "B \"q\"".into()],
            Some("Favs"),
            &config::FavoritesState::of(&store.config().config),
        )
        .unwrap();
        let text = written(&root);
        let forms = strict_top_map(&text).unwrap_or_else(|e| panic!("{label}: {e}\n{text}"));
        assert_eq!(
            value_of(&forms, ":favorites").as_deref(),
            Some("[\"A\" \"B \\\"q\\\"\"]"),
            "{label}\n{text}"
        );
        assert_eq!(
            value_of(&forms, ":tine/favorites-page").as_deref(),
            Some("\"Favs\""),
            "{label}\n{text}"
        );
        let parsed = tine_config::Config::parse(&text);
        assert_eq!(
            parsed.favorites,
            vec!["A".to_string(), "B \"q\"".to_string()],
            "{label}"
        );
        assert_eq!(parsed.favorites_page.as_deref(), Some("Favs"), "{label}");
        if label.starts_with("comment") {
            assert!(text.starts_with("; "), "{label}: comments kept\n{text}");
        }
        fs::remove_dir_all(root).unwrap();
    }
}

#[test]
fn a_config_it_cannot_edit_safely_is_refused_unchanged() {
    let _integration_guard = crate::integration_lock();
    for (label, input) in [
        ("list-value", "{:favorites (\"A\") :x 1}\n"),
        // A shape that reads as no favorites: replacing it would drop entries.
        ("kw-favs", "{:favorites :none :x 1}\n"),
        ("set-favs", "{:favorites #{\"A\" \"B\"} :x 1}\n"),
        ("string-favs", "{:favorites \"A\" :x 1}\n"),
        (
            "map-page",
            "{:tine/favorites-page {:a \"b\"} :favorites []}\n",
        ),
        ("not-a-map", "[:favorites]\n"),
        ("unterminated", "{:favorites [\"A\"\n"),
    ] {
        let (root, store) = graph(label, Some(input));
        let error = config::set_favorites(
            &store,
            &["A".into()],
            Some("Favs"),
            &config::FavoritesState::of(&store.config().config),
        )
        .unwrap_err();
        assert_eq!(
            error.kind(),
            std::io::ErrorKind::InvalidData,
            "{label}: {error}"
        );
        assert_eq!(written(&root), input, "{label}");
        fs::remove_dir_all(root).unwrap();
    }
}

/// A delivered value the read does not hold whole (an element it drops, a page
/// pointer it reads as absent) compares equal to what the window saw; the save
/// is refused before the comparison and the delivered text stays, as does the
/// rename path's edit.
#[test]
fn a_value_the_read_drops_is_refused_before_the_comparison() {
    let _integration_guard = crate::integration_lock();
    let seen = config::FavoritesState {
        names: vec!["A".into()],
        page: None,
    };
    let mut inputs: Vec<(String, Option<&str>)> = [
        "42",
        "true",
        "nil",
        ":C",
        "C",
        "[\"C\"]",
        "{\"C\" 1}",
        "#{\"C\"}",
        "(\"C\")",
        "\"\\uD800\"",
    ]
    .iter()
    .map(|x| (format!("{{:favorites [\"A\" {x}]}}\n"), None))
    .collect();
    inputs.push((
        "{:favorites [\"A\"] :tine/favorites-page \"\\uD800\"}\n".into(),
        Some("Favorites"),
    ));
    let names = vec!["A".to_string(), "B".to_string()];
    let erased: Vec<String> = inputs
        .into_iter()
        .filter(|(input, page)| {
            let (root, store) = graph("lossy", Some(input));
            let answer = config::set_favorites(&store, &names, *page, &seen);
            let refused = answer.is_err_and(|e| e.kind() == std::io::ErrorKind::InvalidData)
                && written(&root) == *input
                && tine_config::edit::set_favorites(input, &names, *page).is_err();
            fs::remove_dir_all(root).unwrap();
            !refused
        })
        .map(|(input, _)| input)
        .collect();
    assert!(erased.is_empty(), "not refused: {erased:#?}");
}

#[test]
fn every_config_writer_inserts_into_the_map_not_a_brace_in_a_comment() {
    let _integration_guard = crate::integration_lock();
    let input = "; a { in a comment\n{:x 1}\n";
    let (root, store) = graph("sibling-writers", Some(input));
    config::set_preferred_workflow(&store, "todo").unwrap();
    config::set_start_of_week(&store, 2).unwrap();
    config::set_default_journal_template(&store, Some("Daily")).unwrap();
    config::set_journal_page_title_format(&store, "yyyy-MM-dd").unwrap();
    config::set_preferred_format(&store, tine_core::model::Format::Org).unwrap();
    config::set_show_brackets(&store, false).unwrap();
    config::set_guide_announced(&store, true).unwrap();
    let text = written(&root);
    let forms = strict_top_map(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    for key in [
        ":preferred-workflow",
        ":start-of-week",
        ":default-templates",
        ":journal/page-title-format",
        ":preferred-format",
        ":ui/show-brackets?",
        ":tine/guide-announced?",
    ] {
        assert!(value_of(&forms, key).is_some(), "{key} missing\n{text}");
    }
    assert!(text.starts_with("; a { in a comment\n"), "{text}");
    fs::remove_dir_all(root).unwrap();
}

/// A save carries what the window last saw (`expected`); a delivery may land
/// between that and the store's read. For every action x delivered change: a
/// file that already holds the sent values answers `Unchanged`, a file that no
/// longer holds `expected` answers `Changed` with its values (both leave the
/// bytes, and a missing file stays missing); otherwise the write is develop's.
#[test]
fn a_favorites_save_writes_only_over_what_the_window_saw() {
    let _integration_guard = crate::integration_lock();
    let flat = "{:favorites [\"A\" \"B\"]}\n";
    let paged = "{:favorites [\"A\" \"B\"] :tine/favorites-page \"Favorites\"}\n";
    let only_a = "{:favorites [\"A\"]}\n";
    let commented = "{:favorites [\"A\" ; keep\n \"B\"] :tine/favorites-page \"Favorites\"}\n";
    // (label, what the window saw, delivered file; None = no config.edn)
    let delivered: &[(&str, &str, Option<&str>)] = &[
        ("none", flat, Some(flat)),
        ("add C", flat, Some("{:favorites [\"A\" \"B\" \"C\"]}\n")),
        ("remove B", flat, Some("{:favorites [\"A\"]}\n")),
        ("reorder", flat, Some("{:favorites [\"B\" \"A\"]}\n")),
        (
            "pointer switch",
            paged,
            Some("{:favorites [\"A\" \"B\"] :tine/favorites-page \"Other\"}\n"),
        ),
        ("pointer removed", paged, Some(flat)),
        ("missing key", flat, Some("{:hidden []}\n")),
        (
            "comment in vector",
            flat,
            Some("{:favorites [\"A\" ; keep\n \"B\"]}\n"),
        ),
        ("case variant", flat, Some("{:favorites [\"a\" \"B\"]}\n")),
        ("set", flat, Some("{:favorites #{\"A\" \"B\" \"C\"}}\n")),
        ("A removed: empty", only_a, Some("{:favorites []}\n")),
        ("A removed: nil", only_a, Some("{:favorites nil}\n")),
        ("A removed: key", only_a, Some("{:hidden []}\n")),
        ("A removed: file", only_a, None),
        (
            "A replaced: C with comment",
            only_a,
            Some("{:favorites [\"C\" ; note\n]}\n"),
        ),
        ("arranged, commented", commented, Some(commented)),
    ];
    let names = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    // (label, outgoing names from what the window saw, page sent beyond the seen one)
    let actions: &[(&str, &dyn Fn(&[String]) -> Vec<String>, Option<&str>)] = &[
        ("add X", &|seen| [seen, &names(&["X"])[..]].concat(), None),
        (
            "remove A",
            &|seen| seen.iter().filter(|n| *n != "A").cloned().collect(),
            None,
        ),
        (
            "move last first",
            &|seen| seen.iter().rev().cloned().collect(),
            None,
        ),
        (
            "page edit, same members",
            &|seen| seen.to_vec(),
            Some("Favorites"),
        ),
        (
            "page adopt, P added",
            &|seen| [seen, &names(&["P"])[..]].concat(),
            Some("Favorites"),
        ),
    ];
    for (action, outgoing, arranged) in actions {
        for (change, seen, file) in delivered {
            let label = format!("{action} / {change}");
            let (root, store) = graph("race", Some(seen));
            let expected = config::FavoritesState::of(&tine_config::Config::parse(seen));
            let sent = outgoing(&expected.names);
            // The window sends the page it knows (a flat graph none).
            let page = expected.page.as_deref().or(*arranged);
            let path = root.join("logseq/config.edn");
            match file {
                Some(text) => fs::write(&path, text).unwrap(),
                None => fs::remove_file(&path).unwrap(),
            }
            let before = fs::read_to_string(&path).ok();
            let answer = config::set_favorites(&store, &sent, page, &expected);
            let after = fs::read_to_string(&path).ok();
            let text = file.unwrap_or("{}\n");
            let held = config::FavoritesState::of(&tine_config::Config::parse(text));
            let set = text.contains("#{");
            if set {
                let error = answer.unwrap_err();
                assert_eq!(error.kind(), std::io::ErrorKind::InvalidData, "{label}");
                assert_eq!(after, before, "{label}");
            } else if held.names == sent && page.is_none_or(|p| held.page.as_deref() == Some(p)) {
                assert_eq!(
                    answer.unwrap(),
                    config::FavoritesWrite::Unchanged,
                    "{label}"
                );
                assert_eq!(after, before, "{label}");
            } else if held.names != expected.names || (page.is_some() && held.page != expected.page)
            {
                assert_eq!(answer.unwrap(), config::FavoritesWrite::Changed, "{label}");
                assert_eq!(after, before, "{label}");
            } else {
                match tine_config::edit::set_favorites(text, &sent, page) {
                    Ok(develop) => {
                        assert_eq!(answer.unwrap(), config::FavoritesWrite::Written, "{label}");
                        assert_eq!(after.as_deref(), Some(develop.as_str()), "{label}");
                    }
                    Err(_) => {
                        assert!(answer.is_err(), "{label}");
                        assert_eq!(after, before, "{label}");
                    }
                }
            }
            fs::remove_dir_all(root).unwrap();
        }
    }
}
