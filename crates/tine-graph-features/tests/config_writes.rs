//! Family 11: every settings write to `logseq/config.edn` edits only its own
//! top-level key (DUP-3 on master, 4ae2f6f4f), refuses a config it cannot
//! parse as a map instead of writing over it, and is atomic across a crash.
//! Contract: `docs/contracts/config-live-reload.md`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use tine_config::Config;
use tine_core::model::Format;
use tine_graph_features::config;
use tine_store::{Area, FaultPoint, Store};

fn scratch(label: &str, input: Option<&str>) -> PathBuf {
    let dir = crate::test_support::fresh_dir(&format!("tine-config-writes-{label}-"));
    fs::create_dir_all(dir.join("pages")).unwrap();
    fs::create_dir_all(dir.join("logseq")).unwrap();
    if let Some(input) = input {
        fs::write(dir.join("logseq/config.edn"), input).unwrap();
    }
    dir
}

fn open(dir: &Path) -> Store {
    Store::open(dir, Default::default()).unwrap().0
}

fn content(dir: &Path) -> String {
    fs::read_to_string(dir.join("logseq/config.edn")).unwrap()
}

type Setter = fn(&Store) -> io::Result<()>;

/// Every public config.edn setter, with the top-level key it owns and a check
/// that the written file serves the new value.
fn setters() -> Vec<(&'static str, Setter, fn(&Config) -> bool)> {
    vec![
        (
            ":favorites",
            |s| {
                config::set_favorites(
                    s,
                    &["New".into()],
                    None,
                    &config::FavoritesState::of(&s.config().config),
                )
                .map(drop)
            },
            |c| c.favorites == ["New"],
        ),
        (
            ":tine/favorites-page",
            |s| {
                config::set_favorites(
                    s,
                    &["New".into()],
                    Some("Arranged"),
                    &config::FavoritesState::of(&s.config().config),
                )
                .map(drop)
            },
            |c| c.favorites_page.as_deref() == Some("Arranged"),
        ),
        (
            ":default-home",
            |s| config::set_default_home_page(s, Some("Home")),
            |c| c.default_home.as_deref() == Some("Home"),
        ),
        (
            ":preferred-workflow",
            |s| config::set_preferred_workflow(s, "todo"),
            |c| format!("{:?}", c.preferred_workflow).eq_ignore_ascii_case("todo"),
        ),
        (
            ":feature/enable-timetracking?",
            |s| config::set_timetracking_enabled(s, false),
            |c| !c.enable_timetracking,
        ),
        (
            ":ui/show-brackets?",
            |s| config::set_show_brackets(s, false),
            |c| !c.show_brackets,
        ),
        (
            ":ui/enable-tooltip?",
            |s| config::set_enable_tooltip(s, false),
            |c| !c.enable_tooltip,
        ),
        (
            ":shortcut/doc-mode-enter-for-new-block?",
            |s| config::set_doc_mode_enter_for_new_block(s, true),
            |c| c.doc_mode_enter_for_new_block,
        ),
        (
            ":editor/logical-outdenting?",
            |s| config::set_logical_outdenting(s, true),
            |c| c.logical_outdenting,
        ),
        (
            ":tine/guide-announced?",
            |s| config::set_guide_announced(s, true),
            |c| c.guide_announced,
        ),
        (
            ":preferred-format",
            |s| config::set_preferred_format(s, Format::Org),
            |c| c.preferred_format == Format::Org,
        ),
        (
            ":journal/page-title-format",
            |s| config::set_journal_page_title_format(s, "yyyy-MM-dd"),
            |c| c.journal_page_title_format.as_deref() == Some("yyyy-MM-dd"),
        ),
        (
            ":default-templates",
            |s| config::set_default_journal_template(s, Some("Daily")),
            |c| c.default_journal_template.as_deref() == Some("Daily"),
        ),
        (
            ":start-of-week",
            |s| config::set_start_of_week(s, 3),
            |c| c.start_of_week == 3,
        ),
    ]
}

#[test]
fn unreadable_settings_use_the_config_refusal_family_without_changing_bytes() {
    let _integration_guard = crate::exclusive_integration_lock();
    let dir = scratch("unreadable-family", None);
    let bytes = b"{:a \"\xff\"}\n";
    fs::write(dir.join("logseq/config.edn"), bytes).unwrap();
    let store = open(&dir);
    for (key, setter, _) in setters() {
        let before = tine_base::cost_counters::snapshot();
        let error = setter(&store).unwrap_err();
        let after = tine_base::cost_counters::snapshot();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{key}");
        assert!(
            error.to_string().starts_with("config-unreadable: "),
            "{key}: {error}"
        );
        assert_eq!(
            after.store_reads, before.store_reads,
            "{key}: reuse the known problem"
        );
        assert_eq!(after.fsyncs, before.fsyncs, "{key}: refused before writes");
        assert_eq!(
            after.bytes_written, before.bytes_written,
            "{key}: no bytes written"
        );
        assert_eq!(
            fs::read(dir.join("logseq/config.edn")).unwrap(),
            bytes,
            "{key}"
        );
    }
    store.close();
}

/// DUP-3 (master 4ae2f6f4f): the depth-blind keyword search found a key
/// nested inside another map before the real top-level entry, and the setter
/// spliced its value there. Each setter must leave the nested map
/// byte-for-byte and write its own key at the top level.
#[test]
fn every_setter_edits_the_top_level_key_never_a_nested_shadow() {
    let _integration_guard = crate::integration_lock();
    for (key, set, reads_new) in setters() {
        let shadow = format!(":shadow {{{key} {{:journals \"Shadow\"}} :other 1}}");
        let input = format!(
            ";; user comment {{:keep me}}\n{{{shadow}\n :unknown/key #{{\"a\" \"b\"}}\n}}\n"
        );
        let dir = scratch("dup3", Some(&input));
        let store = open(&dir);
        set(&store).unwrap_or_else(|error| panic!("{key}: {error}"));
        let written = content(&dir);
        assert!(
            written.contains(&shadow),
            "{key}: the nested map must survive byte-for-byte:\n{written}"
        );
        assert!(
            written.starts_with(";; user comment {:keep me}\n{"),
            "{key}:\n{written}"
        );
        assert!(
            written.contains(":unknown/key #{\"a\" \"b\"}"),
            "{key}:\n{written}"
        );
        assert!(
            written.replace(&shadow, "").contains(key),
            "{key}: must be written at the top level:\n{written}"
        );
        assert!(reads_new(&Config::parse(&written)), "{key}:\n{written}");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// Checkpoint-5 L01-S1: a map KEY must be found at a key position. A keyword
/// that is the VALUE of an earlier entry (`:backup :favorites`) equals a
/// setting key but is not that key; the setter used to splice over it and the
/// entry after it, deleting the unrelated `:private` setting.
#[test]
fn every_setter_leaves_a_keyword_value_that_spells_its_key_alone() {
    let _integration_guard = crate::integration_lock();
    for (key, set, reads_new) in setters() {
        let input = format!("{{:backup {key} :private \"keep\"}}\n");
        let dir = scratch("keyword-value", Some(&input));
        let store = open(&dir);
        set(&store).unwrap_or_else(|error| panic!("{key}: {error}"));
        let written = content(&dir);
        assert!(
            written.contains(&format!(":backup {key} :private \"keep\"")),
            "{key}: the earlier entry and its neighbour must survive byte-for-byte:\n{written}"
        );
        assert!(reads_new(&Config::parse(&written)), "{key}:\n{written}");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// The reported S1 input exactly: the real key comes after the keyword value.
#[test]
fn a_real_key_after_a_keyword_value_is_the_one_replaced() {
    let _integration_guard = crate::integration_lock();
    let input = "{:favorites-backup :favorites :private \"keep\" :favorites [\"Real\"]}\n";
    let dir = scratch("keyword-value-real", Some(input));
    let store = open(&dir);
    assert_eq!(Config::parse(input).favorites, ["Real"]);
    config::set_favorites(
        &store,
        &["New".into()],
        None,
        &config::FavoritesState::of(&store.config().config),
    )
    .unwrap();
    assert_eq!(
        content(&dir),
        "{:favorites-backup :favorites :private \"keep\" :favorites [\"New\"]}\n"
    );
}

/// The same key-position rule inside the nested maps the setters edit
/// (`:default-home {:page …}`, `:default-templates {:journals …}`).
#[test]
fn a_keyword_value_in_a_nested_map_is_not_its_key_either() {
    let _integration_guard = crate::integration_lock();
    let dir = scratch(
        "keyword-value-nested",
        Some("{:default-home {:alias :page :other 1}}\n"),
    );
    let store = open(&dir);
    config::set_default_home_page(&store, Some("Home")).unwrap();
    let written = content(&dir);
    assert!(written.contains(":alias :page :other 1"), "{written}");
    assert_eq!(
        Config::parse(&written).default_home.as_deref(),
        Some("Home"),
        "{written}"
    );
    config::set_default_home_page(&store, None).unwrap();
    let cleared = content(&dir);
    assert!(
        cleared.contains(":alias :page :other 1"),
        "clearing removed a neighbour:\n{cleared}"
    );
    assert_eq!(Config::parse(&cleared).default_home, None, "{cleared}");

    fs::write(
        dir.join("logseq/config.edn"),
        "{:default-templates {:alias :journals :pages \"P\"}}\n",
    )
    .unwrap();
    config::set_default_journal_template(&store, Some("Daily")).unwrap();
    let written = content(&dir);
    assert!(
        written.contains(":alias :journals :pages \"P\""),
        "{written}"
    );
    assert_eq!(
        Config::parse(&written).default_journal_template.as_deref(),
        Some("Daily"),
        "{written}"
    );
}

/// Master's DUP-3 case in meaning: an existing top-level key after a nested
/// shadow is replaced in place, the shadow untouched.
#[test]
fn an_existing_top_level_key_after_a_nested_shadow_is_replaced_in_place() {
    let _integration_guard = crate::integration_lock();
    let input = "{:default-queries {:preferred-format :org}\n :preferred-format \"Markdown\"}\n";
    let dir = scratch("dup3-existing", Some(input));
    let store = open(&dir);
    config::set_preferred_format(&store, Format::Org).unwrap();
    assert_eq!(
        content(&dir),
        "{:default-queries {:preferred-format :org}\n :preferred-format \"Org\"}\n"
    );
    let input =
        "{:default-templates {:journals \"J\" :favorites [\"nested\"]}\n :favorites [\"real\"]}\n";
    fs::write(dir.join("logseq/config.edn"), input).unwrap();
    // Written after open: the save carries the file's own values.
    let seen = config::FavoritesState::of(&Config::parse(input));
    config::set_favorites(&store, &["Replaced".into()], None, &seen).unwrap();
    assert_eq!(
        content(&dir),
        "{:default-templates {:journals \"J\" :favorites [\"nested\"]}\n :favorites [\"Replaced\"]}\n"
    );
}

/// Refusal scenario (external-editor race / sync delivery): a config.edn that
/// is truncated mid-delivery or is not a map is never written over by a
/// settings change; its bytes stay exactly as delivered.
#[test]
fn every_setter_refuses_a_config_that_is_not_a_balanced_map() {
    let _integration_guard = crate::integration_lock();
    for malformed in [
        "{:favorites [\"A\"] :default-home {:page \"H\"",
        "{:favorites [\"A\"]\n :shadow {:start-of-week 1\n",
        "[:not :a :map]\n",
        ":preferred-format :md\n",
    ] {
        let dir = scratch("malformed", Some(malformed));
        let store = open(&dir);
        for (key, set, _) in setters() {
            let error = set(&store).expect_err(key);
            assert_eq!(error.kind(), io::ErrorKind::InvalidData, "{key}: {error}");
            assert_eq!(
                content(&dir),
                malformed,
                "{key} wrote over a malformed config"
            );
        }
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn favorites_write_uses_the_effective_config_keys() {
    let _integration_guard = crate::integration_lock();
    for input in [
        r#"{:x ^:tag [] :favorites ["Old"]}"#,
        r#"#:graph{:_/favorites #_ [:private] ["Old"] :favorites ["Shadow"]}"#,
        r#"^:cfg {:favorites ["Old"] :note #uuid "ABC"}"#,
    ] {
        let dir = scratch("effective-keys", Some(input));
        let store = open(&dir);
        config::set_favorites(
            &store,
            &["New".into()],
            None,
            &config::FavoritesState::of(&store.config().config),
        )
        .unwrap();
        let saved = content(&dir);
        assert_eq!(saved, input.replace("\"Old\"", "\"New\""));
        assert_eq!(Config::parse(&saved).favorites, ["New"]);
    }
    for input in [
        r#"{:favorites ["Old"] :bad #unknown []}"#,
        r#"{:favorites ^:tag ["Old"]}"#,
    ] {
        let dir = scratch("protected-keys", Some(input));
        let store = open(&dir);
        assert_eq!(
            config::set_favorites(
                &store,
                &["New".into()],
                None,
                &config::FavoritesState::of(&store.config().config)
            )
            .unwrap_err()
            .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(content(&dir), input);
    }
}

/// A missing, empty or comment-only config.edn is not malformed: the first
/// setting write creates a map and keeps the comments.
#[test]
fn a_missing_or_comment_only_config_gets_a_map_and_keeps_its_comments() {
    let _integration_guard = crate::integration_lock();
    for (input, expected) in [
        (None, "{\n :start-of-week 3\n}\n"),
        (Some(""), "{:start-of-week 3}\n"),
        (
            Some(";; my notes {not a map}\n"),
            ";; my notes {not a map}\n{:start-of-week 3}\n",
        ),
    ] {
        let dir = scratch("blank", input);
        let store = open(&dir);
        config::set_start_of_week(&store, 3).unwrap();
        assert_eq!(content(&dir), expected);
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

/// A malformed config.edn never blocks opening the graph: pages are listed and
/// readable, and the served configuration is the default one.
#[test]
fn a_malformed_config_never_blocks_open() {
    let _integration_guard = crate::integration_lock();
    for malformed in ["{:favorites [\"A\"", "\u{0}\u{1}garbage", "}}}{{{"] {
        let dir = scratch("open", Some(malformed));
        fs::write(dir.join("pages/Kept.md"), "- still here\n").unwrap();
        let store = open(&dir);
        store.whole_graph().unwrap();
        let page = store.file_id(Area::Pages, "Kept.md").unwrap();
        let (bytes, _) = store.read(&page, None).unwrap();
        assert_eq!(bytes, b"- still here\n", "config {malformed:?}");
        drop(store);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn crash_config_write_worker() {
    let _integration_guard = crate::integration_lock();
    let Ok(root) = std::env::var("TINE_CONFIG_CRASH_ROOT") else {
        return;
    };
    let store = open(Path::new(&root));
    store.inject_fault(FaultPoint::AbortAfterStep(0));
    let _ = config::set_favorites(
        &store,
        &["After".into()],
        Some("Arranged"),
        &config::FavoritesState::of(&store.config().config),
    );
    panic!("I-2: config write fault did not abort; exemplar config::update");
}

/// I-2: a settings write killed right after its one step reached disk leaves a
/// whole, parseable config.edn with the new value and the rest intact, and the
/// reopened store serves it.
#[test]
fn a_config_write_killed_after_its_step_reopens_whole() {
    let _integration_guard = crate::integration_lock();
    let before = ";; keep\n{:favorites [\"Before\"]\n :unknown {:a [1 2]}}\n";
    let dir = scratch("crash", Some(before));
    let output = Command::new(tine_store::test_binary::own_test_binary())
        .args([
            "--exact",
            "config_writes::crash_config_write_worker",
            "--nocapture",
        ])
        .env("TINE_CONFIG_CRASH_ROOT", &dir)
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "I-2: the child must abort at the config step: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let after = content(&dir);
    // The step reached disk before the abort, so the new bytes are whole.
    assert!(
        after.starts_with(";; keep\n{")
            && after.contains(":favorites [\"After\"]")
            && after.contains(":tine/favorites-page \"Arranged\"")
            && after.contains(":unknown {:a [1 2]}")
            && after.ends_with("}\n"),
        "I-2: config.edn is whole new bytes after a crash at its step:\n{after}"
    );
    let reopened = open(&dir);
    assert_eq!(reopened.config().config.favorites, ["After"]);
    drop(reopened);
    fs::remove_dir_all(dir).unwrap();
}

/// I-1 / Rule 8 door: every config.edn setter reaches the store through the
/// one guarded `update` (a base-revision-checked `Transaction::replace` or
/// `create`), never a filesystem call. Exemplar: `config::set_start_of_week`.
#[test]
fn every_config_setter_goes_through_the_one_guarded_update() {
    let _integration_guard = crate::integration_lock();
    const SOURCE: &str = include_str!("../src/config.rs");
    assert_eq!(
        SOURCE.matches("store.transaction(").count(),
        1,
        "I-1: config.edn has one write door, `update`; exemplar config::set_start_of_week"
    );
    assert!(!SOURCE.contains("std::fs") && !SOURCE.contains("fs::write"));
    let setters: Vec<&str> = SOURCE.split("\npub fn set_").skip(1).collect();
    assert_eq!(
        setters.len(),
        13,
        "a new config setter must be added to `setters()` above"
    );
    for body in setters {
        let body = &body[..body.find("\n}\n").unwrap()];
        assert!(
            body.contains("update(") || body.contains("update_scalar("),
            "I-1: config setter bypasses `update`: {}",
            &body[..body.find('(').unwrap()]
        );
    }
}

/// Living contract: every test docs/contracts/config-live-reload.md cites
/// exists, so the contract cannot outlive its evidence.
#[test]
fn the_config_contract_cites_only_existing_tests() {
    let _integration_guard = crate::integration_lock();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let contract =
        std::fs::read_to_string(format!("{root}docs/contracts/config-live-reload.md")).unwrap();
    let cited: Vec<&str> = contract
        .lines()
        .filter_map(|line| line.strip_prefix("- crates/"))
        .collect();
    assert!(cited.len() >= 10, "the contract's Tests list went missing");
    for entry in cited {
        let (file, name) = entry.split_once("::").unwrap();
        let source = std::fs::read_to_string(format!("{root}crates/{file}")).unwrap();
        assert!(
            source.contains(&format!("fn {name}(")),
            "docs/contracts/config-live-reload.md cites missing test {file}::{name}"
        );
    }
}
