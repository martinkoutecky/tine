//! One entry of the settings file changed, the rest byte for byte.
use page::{Kind, NEW_SETTINGS, Setting, Settings};

fn bold(keys: Option<Vec<String>>) -> Setting {
    Setting::Shortcut { command: "editor/bold".into(), keys }
}

#[test]
fn shortcuts_keep_their_order_and_the_rest_of_the_file() {
    let was =
        "{; mine\r\n :shortcuts {:go/search [\"mod+k\" \"mod+shift+k\"] ; keep\r\n :plug/one 42 :editor/bold false}}";
    let set = bold(Some(vec!["g j".into(), "mod+\\".into()]));
    let text = set.put_into(was).unwrap();
    assert_eq!(text, was.replace("false", r#"["g j" "mod+\\"]"#));
    let before = Settings::read(was).unwrap();
    let after = Settings::read(&text).unwrap();
    assert_eq!(after.shortcuts.as_ref().unwrap()[0].0, "go/search");
    assert_eq!(after.shortcuts.as_ref().unwrap()[1], ("plug/one".into(), None));
    assert_eq!(Setting::differing(&before, &after), [set]);
    assert_eq!(bold(Some(vec![])).put_into(&text).as_deref(), Some(was));
    let back = bold(None).put_into(&text).unwrap();
    assert!(back.contains(":plug/one 42") && !back.contains("editor/bold"));
    assert_eq!(Setting::differing(&after, &Settings::read(&back).unwrap()), [bold(None)]);

    let repeated = r#"{:shortcuts {:plug/x "u" :plug/x "j" :editor/bold false}}"#;
    let add = bold(Some(vec!["t".into()]));
    let changed = Settings::read(&add.put_into(repeated).unwrap()).unwrap();
    assert_eq!(Setting::differing(&Settings::read(repeated).unwrap(), &changed), [add]);
    let huge = format!("{{:shortcuts {{:plugin/large \"{}\" :editor/bold false}}}}", "a ".repeat(100_000));
    assert_eq!(bold(Some(vec!["b".into()])).put_into(&huge), Some(huge.replace("false", "\"b\"")));
}

#[test]
fn shortcuts_from_a_file_and_what_cannot_be_edited() {
    let rich = Settings::read(include_str!("../../../fixtures/graphs/config-states/rich.edn")).unwrap();
    assert_eq!(bold(None).as_in(&rich), bold(Some(vec![])));
    let search = Setting::Shortcut { command: "go/search".into(), keys: None };
    assert_eq!(
        search.as_in(&rich),
        Setting::Shortcut { command: "go/search".into(), keys: Some(vec!["mod+k".into(), "mod+shift+k".into()]) }
    );
    assert_eq!(Settings::read("{}").unwrap().shortcuts, Settings::read("{:shortcuts {}}").unwrap().shortcuts);
    let list = Settings::read(r#"{:shortcuts {:editor/bold ("B" "t t")}}"#).unwrap();
    assert_eq!(bold(None).as_in(&list), bold(Some(vec!["b".into(), "t t".into()])));
    for none in ["[]", "nil", "false"] {
        let was = format!("{{:shortcuts {{:editor/bold {none}}}}}");
        assert_eq!(bold(None).as_in(&Settings::read(&was).unwrap()), bold(Some(vec![])), "{none}: no key");
        assert_eq!(bold(Some(vec!["b".into()])).put_into(&was).as_deref(), Some(r#"{:shortcuts {:editor/bold "b"}}"#));
    }
    assert_eq!(
        bold(Some(vec!["b".into()])).put_into("{:shortcuts nil :a 1}").as_deref(),
        Some(r#"{:shortcuts {:editor/bold "b"} :a 1}"#)
    );
    for invalid in [
        "7",
        "{} :shortcuts {}",
        r#"{"editor/bold" "b"}"#,
        "{:editor/bold [1]}",
        "{:editor/bold true}",
        "{:editor/bold false :editor/bold false}",
    ] {
        assert!(bold(Some(vec!["b".into()])).put_into(&format!("{{:shortcuts {invalid}}}")).is_none());
    }
}

fn favorites(names: &[&str]) -> Setting {
    Setting::Favorites(names.iter().map(|n| page::Kept::Page(n.to_string())).collect())
}
fn home(page: &str) -> Setting {
    Setting::Home(Some(page.to_owned()))
}

#[test]
fn only_that_entry_changes() {
    let cases = [
        // there already
        (
            "{:a 1 ; one\n :favorites [\"x\"], :b 2}\n",
            favorites(&["y", "z"]),
            "{:a 1 ; one\n :favorites [\"y\" \"z\"], :b 2}\n",
        ),
        ("{:favorites #{\"x\"}}", favorites(&[]), "{:favorites []}"),
        // new, last, as the others stand
        ("{:a 1}\n", favorites(&["x"]), "{:a 1\n :favorites [\"x\"]}\n"),
        ("{:a 1\n\n  ;; two\n  :b 2}\n", favorites(&["x"]), "{:a 1\n\n  ;; two\n  :b 2\n  :favorites [\"x\"]}\n"),
        ("{:a 1\n  :b 2 ; no }\n}\n", favorites(&["x"]), "{:a 1\n  :b 2 ; no }\n  :favorites [\"x\"]\n}\n"),
        ("{:a 1\r\n :b 2}\r\n", favorites(&["x"]), "{:a 1\r\n :b 2\r\n :favorites [\"x\"]}\r\n"),
        ("{}", favorites(&["x"]), "{:favorites [\"x\"]}"),
        ("; mine\n", favorites(&["x"]), "; mine\n{:favorites [\"x\"]}\n"),
        (NEW_SETTINGS, favorites(&["x"]), "{:file/name-format :triple-lowbar\n :favorites [\"x\"]}\n"),
        // one that does not count is not taken for it
        (
            "{#_ :favorites #_ [1] :a \":favorites\"}",
            favorites(&["x"]),
            "{#_ :favorites #_ [1] :a \":favorites\"\n :favorites [\"x\"]}",
        ),
        ("{}", favorites(&["a \"b\" \\\\ é"]), "{:favorites [\"a \\\"b\\\" \\\\\\\\ é\"]}"),
        // what else is kept in there stays
        ("{:default-home {:page \"x\" :sidebar \"s\"}}", home("y"), "{:default-home {:page \"y\" :sidebar \"s\"}}"),
        ("{:default-home {:sidebar \"s\"}}", home("y"), "{:default-home {:sidebar \"s\"\n :page \"y\"}}"),
        ("{:default-home {:page \"x\" :sidebar \"s\"}}", Setting::Home(None), "{:default-home { :sidebar \"s\"}}"),
        ("{:a 1\n :default-home {:page \"x\"}\n :b 2}", Setting::Home(None), "{:a 1\n :b 2}"),
        ("{:a 1 ; one\n :default-home {:page \"x\"}}", Setting::Home(None), "{:a 1 ; one\n }"),
        ("{:default-home {:page \"x\" ; mine\n}}", Setting::Home(None), "{:default-home { ; mine\n}}"),
        ("{:a 1}", Setting::Home(None), "{:a 1}"),
        ("{:default-home nil}", Setting::Home(Some("x".into())), "{:default-home {:page \"x\"}}"),
        ("{:preferred-workflow :now}", Setting::LaterNow(false), "{:preferred-workflow :todo}"),
        ("{:preferred-format :Markdown}", Setting::PreferredKind(Kind::Org), "{:preferred-format \"Org\"}"),
        (
            "{:logbook/settings {:with-second-support? true ; mine\n :b 1}}",
            Setting::ClockSeconds(false),
            "{:logbook/settings {:with-second-support? false ; mine\n :b 1}}",
        ),
        ("{:scheduled/future-days 3}", Setting::DaysAhead(14), "{:scheduled/future-days 14}"),
        (
            "{:date-formatter \"yyyy_MM_dd\"}",
            Setting::DayTitle("dd.MM.yyyy".into()),
            "{:date-formatter \"yyyy_MM_dd\"\n :journal/page-title-format \"dd.MM.yyyy\"}",
        ),
        ("{:start-of-week 6}", Setting::FirstWeekday(0), "{:start-of-week 0}"),
        (
            "{:a 1}",
            Setting::FavoritesPage(Some("My \"own\"".into())),
            "{:a 1\n :tine/favorites-page \"My \\\"own\\\"\"}",
        ),
        ("{:a 1\n :tine/favorites-page \"x\"}", Setting::FavoritesPage(None), "{:a 1\n }"),
        (
            "{:a 1}",
            Setting::Quiet(page::Quiet(vec!["icon".into(), "my key".into()])),
            "{:a 1\n :block-hidden-properties #{:icon :my-key}}",
        ),
        ("{:a 1\n :block-hidden-properties #{:icon}}", Setting::Quiet(page::Quiet(vec![])), "{:a 1\n }"),
        ("{}", Setting::AccentsCount(true), "{:feature/enable-search-remove-accents? false}"),
    ];
    for (before, setting, after) in cases {
        assert_eq!(setting.put_into(before).as_deref(), Some(after), "{before} {setting:?}");
        assert_eq!(setting.put_into(after).as_deref(), Some(after), "once more");
    }
}

/// Each entry can be set to what it is not, and back, and nothing else changes by it.
#[test]
fn every_switch_goes_both_ways() {
    let there_and_back: [fn(bool) -> Setting; 8] = [
        Setting::DatedWithToday,
        |yes| Setting::PreferredKind(if yes { Kind::Org } else { Kind::Markdown }),
        Setting::LaterNow,
        Setting::LogicalOutdenting,
        Setting::TimeTracking,
        Setting::ClockSeconds,
        Setting::AccentsCount,
        Setting::SplitsInDocumentMode,
    ];
    for setting in there_and_back {
        let usual = Settings::read(NEW_SETTINGS).unwrap();
        for yes in [true, false, true] {
            let config = setting(yes).put_into(NEW_SETTINGS).unwrap();
            let differing = Setting::differing(&usual, &Settings::read(&config).unwrap());
            assert!(differing.is_empty() || differing == [setting(yes)], "{config}");
        }
        let [on, off] = [true, false].map(|yes| Settings::read(&setting(yes).put_into(NEW_SETTINGS).unwrap()).unwrap());
        assert_eq!(Setting::differing(&on, &off), [setting(false)]);
    }
}

#[test]
fn a_broken_file_is_left_alone() {
    for broken in ["{:a 1", "{:a}", "[1 2]", "{:a \"x}", "nonsense"] {
        assert_eq!(home("x").put_into(broken), None, "{broken}");
    }
}

/// A file may name a setting in a way that is no setting: then it does not count.
#[test]
fn what_is_no_list_of_names() {
    let read = |config| Settings::read(config).unwrap();
    assert_eq!(read("{:favorites \"x\"}").favorites, []);
    assert_eq!(read("{:favorites [\"x\" 1 \"y\"]}").favorites, ["x", "y"].map(|n| page::Kept::Page(n.into())));
    // the id of a block is one, however it is written
    let kept = read("{:favorites [\"6A3F0C1E-0001-4C2B-9D5A-000000000003\"]}").favorites;
    assert_eq!(kept, [page::Kept::Block("6a3f0c1e-0001-4c2b-9d5a-000000000003".into())]);
    assert_eq!(read("{:default-home \"x\"}").home, None);
    assert_eq!(read("{:default-home {:page \"x\"}}").home.as_deref(), Some("x"));
}

#[test]
fn how_lists_of_references_begin() {
    let read = |config| {
        let settings = Settings::read(config).unwrap();
        (settings.references_fold_from, settings.references_levels)
    };
    assert_eq!(read("{}"), (100, 2));
    assert_eq!(read("{:ref/linked-references-collapsed-threshold 50 :ref/default-open-blocks-level 3}"), (50, 3));
    assert_eq!(read("{:ref/linked-references-collapsed-threshold -1 :ref/default-open-blocks-level \"x\"}"), (100, 2));
}

/// Each as it is written there; what is no query stands there too, to be named by whoever runs it.
#[test]
fn the_queries_that_show_with_today() {
    let read = |config: &str| Settings::read(config).unwrap().queries_with_today;
    let two = "{:default-queries {:journals [{:title \"A ]\" ; one\n :query (task NOW)} #_ {:query x}\n ;; {:query y}\n \
               {:query (task TODO)}]}}";
    assert_eq!(read(two), ["{:title \"A ]\" ; one\n :query (task NOW)}", "{:query (task TODO)}"]);
    for none in ["{}", "{:default-queries nil}", "{:default-queries {}}", "{:default-queries {:journals []}}"] {
        assert_eq!(read(none), [""; 0], "{none}");
    }
    assert_eq!(read("{:default-queries {:journals \"NOW\"}}"), ["\"NOW\""]);
    assert_eq!(read("{:default-queries [{:query x}]}"), ["[{:query x}]"], "in the wrong place it is said");
}

#[test]
fn how_far_ahead() {
    let read = |config: &str| Settings::read(config).unwrap();
    assert_eq!((read("{}").days_ahead, read("{}").dated_with_today), (7, true));
    assert_eq!(read("{:scheduled/future-days 0}").days_ahead, 0);
    assert_eq!(read("{:scheduled/future-days \"x\"}").days_ahead, 7);
    assert!(!read("{:feature/disable-scheduled-and-deadline-query? true}").dated_with_today);
}

#[test]
fn what_is_put_back_leaves_the_remark_in_its_place() {
    let config = "{:default-home {:page ; my desk\n \"Inbox\" :sidebar \"Plan\"}}";
    assert_eq!(Settings::read(config).unwrap().home.as_deref(), Some("Inbox"));
    let changed = Setting::Home(None).put_into(config).unwrap();
    assert!(changed.contains("; my desk"), "{changed}");
}

#[test]
fn a_remark_inside_what_is_changed_stays() {
    let config = "{:shortcuts {:editor/bold [\"mod+b\" ; easy on laptop\n \"mod+j\"]}}";
    let changed = bold(Some(vec!["mod+j".into()])).put_into(config).unwrap();
    assert!(changed.contains("; easy on laptop"), "{changed}");
}

#[test]
fn the_first_setting_behind_a_remark() {
    let config = "; shared with the office";
    assert!(Settings::read(config).unwrap().journals);
    let new = Setting::Journals(false).put_into(config).expect("first setting");
    assert!(!Settings::read(&new).unwrap().journals);
}

#[test]
fn a_remark_stands_there_once_however_often_it_is_changed() {
    let config = "{:a 1\r\n :shortcuts ; mine\r\n {:editor/bold #_\"mod+x\" [\"mod+b\" ; easy on laptop\r\n \"mod+j\"]}\r\n :z 2}\r\n";
    let once = bold(Some(vec!["mod+j".into()])).put_into(config).unwrap();
    let twice = bold(Some(vec!["mod+k".into()])).put_into(&once).unwrap();
    assert_eq!(
        twice,
        "{:a 1\r\n :shortcuts ; mine\r\n {:editor/bold #_\"mod+x\" ; easy on laptop\r\n \"mod+k\"}\r\n :z 2}\r\n"
    );
    let gone = bold(None).put_into(&twice).unwrap();
    assert_eq!(gone, "{:a 1\r\n :shortcuts ; mine\r\n {#_\"mod+x\" ; easy on laptop\r\n }\r\n :z 2}\r\n");
}

/// Each sign as the grammar has it, so nothing in the file changes what stands behind it.
#[test]
fn characters_and_quotes_are_read_as_what_they_are() {
    for before in [r"\;", r"\}", r#"\""#, r"\{", r"\newline", r"\u0041", "'[]", "'x", "' (a b)", r#""\u002f\b""#] {
        let config = format!("{{:a {before} :hidden [\"/priv\"]\n}}");
        let read = Settings::read(&config);
        assert_eq!(read.map(|s| s.hidden), Some(vec!["priv".to_owned()]), "{config}");
    }
    assert_eq!(Settings::read(r#"{:hidden ["\u002fpriv"]}"#).unwrap().hidden, ["priv"]);
    assert!(Settings::read(r#"{:hidden ["pages\priv"]}"#).is_none(), "there is no such sign");
}

#[test]
fn a_folder_has_pages_unless_it_is_hidden_or_a_tools() {
    let settings = Settings::read(r#"{:hidden ["/pages/a" "/priv"]}"#).unwrap();
    assert!(settings.has_pages("pages") && settings.has_pages("pages/b"));
    assert!(!["priv", "pages/a", "assets", "assets/x", ".git"].iter().any(|folder| settings.has_pages(folder)));
}

/// Logseq reads nothing of a file with such a keyword in it.
#[test]
fn no_shortcut_by_a_name_that_logseq_cannot_read() {
    let set = |name: &str| Setting::Shortcut { command: name.into(), keys: Some(vec!["mod+j".into()]) }.put_into("{}");
    assert_eq!(set("tine-plugin.Habits/mark").as_deref(), Some(r#"{:shortcuts {:tine-plugin.Habits/mark "mod+j"}}"#));
    for name in ["plugin/habits/mark", "habits/1st", "habits/", "/mark", "habits", "my habits/mark", "habits/a:b"] {
        assert_eq!(set(name), None, "{name}");
    }
}
