use super::*;
use std::fs;
use std::io::{BufRead, BufReader};

/// The text `text` of the file `id`; its state is named by the text itself.
fn kept(id: &str, text: &str) -> KeptText {
    KeptText {
        id: id.into(),
        rev: text.into(),
        place: serde_json::json!({ "kind": "reply", "page": "Notes" }),
        text: text.into(),
        at: 7,
    }
}

fn seen(states: &[&str]) -> Vec<String> {
    states.iter().map(|&state| state.to_owned()).collect()
}

fn texts(folder: &Path) -> Vec<String> {
    let found = list(folder).unwrap();
    assert_eq!(found.unreadable, Vec::<String>::new());
    found.texts.into_iter().map(|kept| kept.text).collect()
}

const CHILD: &str = "TINE_TEST_KEPT_TEXT";

/// The child types without a pause: each text goes on from the one before, and is
/// told to the parent once it is kept. Every tenth is sent, and that is told too.
#[test]
fn a_killed_process_leaves_the_last_kept_text_whole_and_no_sent_one() {
    if let Some(folder) = std::env::var_os(CHILD) {
        let folder = PathBuf::from(folder);
        let mut was: Vec<String> = Vec::new();
        for n in 0.. {
            if n % 10 == 9 {
                assert!(remove(&folder, "typed", &was).unwrap());
                was.clear();
                println!("KEPT {n} -");
                continue;
            }
            let text = format!("{n}:{}", "žluť ".repeat(4000));
            assert!(write(&folder, &kept("typed", &text), &was).unwrap());
            println!("KEPT {n} {n}");
            was = vec![text];
        }
    }
    for round in 1..=12 {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("kept-text/notes");
        let mut child = std::process::Command::new(tine_store::test_binary::own_test_binary())
            .args([
                "--exact",
                "kept_text::tests::a_killed_process_leaves_the_last_kept_text_whole_and_no_sent_one",
                "--nocapture",
            ])
            .env(CHILD, &folder)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut told = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut last = None;
        let mut hear = |line: String| {
            // The harness prints on the first line too.
            let Some((_, said)) = line.split_once("KEPT ") else {
                return;
            };
            let (n, left) = said.split_once(' ').unwrap();
            last = Some((n.parse::<usize>().unwrap(), left.to_owned()));
        };
        for _ in 0..round * 7 {
            hear(told.next().expect("the child stopped by itself").unwrap());
        }
        child.kill().unwrap();
        assert!(!child.wait().unwrap().success());
        told.map_while(Result::ok).for_each(&mut hear);
        let (n, left) = last.unwrap();
        // What was told, or the step after it, which had no time to be told.
        let step = |n: usize| (n % 10 != 9).then(|| n.to_string());
        let told_last = Some(left).filter(|left| left != "-");
        assert_eq!(told_last, step(n));
        let found: Vec<_> = texts(&folder);
        assert!(found.len() <= 1, "one stretch of typing is one text");
        let found = found.first().map(|text| {
            let (n, rest) = text.split_once(':').unwrap();
            assert_eq!(rest, "žluť ".repeat(4000), "the text is whole");
            n.to_owned()
        });
        assert!(
            found == step(n) || found == step(n + 1),
            "round {round}: told {n}, found {found:?}"
        );
    }
}

#[test]
fn a_text_that_was_not_typed_on_from_the_kept_one_does_not_replace_it() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("a", "one"), &[]).unwrap());
    assert!(write(&folder, &kept("a", "one two"), &seen(&["one"])).unwrap());
    // Another start of Tine went on from "one" as well.
    assert!(!write(&folder, &kept("a", "one three"), &seen(&["one"])).unwrap());
    assert!(!write(&folder, &kept("a", "new"), &[]).unwrap());
    assert!(write(&folder, &kept("b", "one three"), &[]).unwrap());
    assert_eq!(texts(&folder), ["one two", "one three"]);
    // Throw away removes the text that was shown, and no other.
    assert!(!remove(&folder, "a", &seen(&["one"])).unwrap());
    assert!(remove(&folder, "a", &seen(&["one two"])).unwrap());
    assert!(
        remove(&folder, "a", &seen(&["one two"])).unwrap(),
        "gone is gone"
    );
    assert_eq!(texts(&folder), ["one three"]);
}

/// The place is typed too: the title of a capture, the name of a new formula.
#[test]
fn a_text_whose_place_alone_changed_is_another_state_of_it() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/device");
    let titled = |id: &str, title: &str| KeptText {
        rev: title.into(),
        place: serde_json::json!({ "kind": "capture", "title": title }),
        ..kept(id, "milk")
    };
    assert!(write(&folder, &titled("a", "Monday"), &[]).unwrap());
    let monday = seen(&["Monday"]);
    assert!(write(&folder, &titled("a", "Tuesday"), &monday).unwrap());
    assert!(!write(&folder, &titled("a", "Friday"), &monday).unwrap());
    assert!(!remove(&folder, "a", &monday).unwrap());
    assert_eq!(list(&folder).unwrap().texts, [titled("a", "Tuesday")]);
    assert!(remove(&folder, "a", &seen(&["Monday", "Tuesday"])).unwrap());
    assert_eq!(texts(&folder), Vec::<String>::new());
}

#[test]
fn a_file_that_cannot_be_read_is_named_kept_and_never_written_over() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("good.json", "good"), &[]).unwrap());
    let bad = [
        ("cut.json", &b"{\"version\":1,\"rev\":\"cut\",\"te"[..]),
        ("list.json", b"[1]"),
        ("textless.json", b"{\"version\":2,\"text\":7}"),
    ];
    for (name, bytes) in &bad {
        fs::write(folder.join(name), bytes).unwrap();
    }
    let found = list(&folder).unwrap();
    assert_eq!(found.texts, [kept("good.json", "good")]);
    let mut unreadable = found.unreadable;
    unreadable.sort();
    let path = |name| folder.join(name).display().to_string();
    assert_eq!(unreadable, bad.map(|(name, _)| path(name)));
    // Typing goes on beside it.
    assert!(!write(&folder, &kept("cut.json", "more"), &seen(&["cut"])).unwrap());
    assert!(write(&folder, &kept("cut.json", "more"), &[]).is_err());
    assert!(remove(&folder, "cut.json", &seen(&["cut"])).is_err());
    for (name, bytes) in &bad {
        assert_eq!(fs::read(folder.join(name)).unwrap(), *bytes);
    }
}

/// A backup, or a copy that a sync made: the name of the file is the text's only name.
#[test]
fn a_copy_under_another_name_is_a_text_of_its_own() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("a.json", "text"), &[]).unwrap());
    let stored: serde_json::Value =
        serde_json::from_slice(&fs::read(folder.join("a.json")).unwrap()).unwrap();
    assert_eq!(stored.get("id"), None, "no second name inside");
    let copies = [
        "a (copy).json",
        "a.sync-conflict-20261226-ABC.json",
        "a.json.bak",
    ];
    for copy in copies {
        fs::copy(folder.join("a.json"), folder.join(copy)).unwrap();
    }
    let found = list(&folder).unwrap();
    assert_eq!(found.unreadable, Vec::<String>::new());
    assert_eq!(found.texts.len(), 4);
    for copy in copies {
        assert!(found.texts.contains(&kept(copy, "text")), "{copy}");
        assert!(remove(&folder, copy, &seen(&["text"])).unwrap());
    }
    assert_eq!(list(&folder).unwrap().texts, [kept("a.json", "text")]);
}

#[test]
fn a_text_from_another_version_is_listed_without_a_place_and_never_written_again() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    make(&folder).unwrap();
    let path = folder.join("n.json");
    let newer = |text: &str| {
        serde_json::json!({ "version": 2, "rev": 5, "place": { "kind": "reply" }, "text": text, "at": "today" })
            .to_string()
    };
    fs::write(&path, newer("theirs")).unwrap();
    let shown = list(&folder).unwrap();
    assert_eq!(shown.unreadable, Vec::<String>::new());
    let [text] = &shown.texts[..] else {
        panic!("{shown:?}")
    };
    assert_eq!(
        (&*text.id, &*text.text, &text.place),
        ("n.json", "theirs", &serde_json::Value::Null)
    );
    assert!(!write(&folder, &kept("n.json", "mine"), &[]).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), newer("theirs"));
    // Throw away removes what was shown, and not what that Tine wrote since.
    let was = vec![text.rev.clone()];
    fs::write(&path, newer("theirs, more")).unwrap();
    assert!(!remove(&folder, "n.json", &was).unwrap());
    fs::write(&path, newer("theirs")).unwrap();
    assert!(remove(&folder, "n.json", &was).unwrap());
    assert!(!path.exists());
}

/// A folder of the store that is a file fails every call, for any user.
#[test]
fn a_folder_that_takes_no_writes_fails_the_write_and_harms_nothing() {
    let temp = tempfile::tempdir().unwrap();
    fs::write(temp.path().join(FOLDER), b"in the way").unwrap();
    let folder = folder(temp.path(), None);
    assert!(write(&folder, &kept("a", "text"), &[]).is_err());
    assert!(list(&folder).is_err(), "never passed over");
    assert_eq!(fs::read(temp.path().join(FOLDER)).unwrap(), b"in the way");
    assert!(any_in(temp.path()));
}

#[cfg(unix)]
#[test]
fn a_write_that_fails_leaves_the_older_text() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("a", "older"), &[]).unwrap());
    let mode = |mode| fs::set_permissions(&folder, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o500);
    // Root writes anywhere.
    let refused = fs::write(folder.join("probe"), b"").is_err();
    let result = write(&folder, &kept("a", "older and newer"), &seen(&["older"]));
    let removed = remove(&folder, "a", &seen(&["older"]));
    mode(0o700);
    if refused {
        assert!(result.is_err() && removed.is_err());
        assert_eq!(texts(&folder), ["older"]);
    }
}

#[test]
fn only_a_leftover_write_of_yesterday_is_cleared() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("a", "text"), &[]).unwrap());
    let leftover = |seq| {
        let tag = tine_files::atomic_file::TempTag::Private;
        let path = tine_files::atomic_file::temp_path(&folder.join("a.json"), seq, tag);
        fs::write(&path, b"{\"ver").unwrap();
        path
    };
    let (fresh, old) = (leftover(1), leftover(2));
    let yesterday = std::time::SystemTime::now() - STALE_TMP * 2;
    let file = fs::File::options().write(true).open(&old).unwrap();
    file.set_modified(yesterday).unwrap();
    assert_eq!(texts(&folder), ["text"]);
    assert!(fresh.exists() && !old.exists());
}

#[test]
fn an_id_names_no_other_folder() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    let mut ids = vec![
        "",
        "../a",
        "a/b",
        "a/",
        "/a",
        ".",
        "..",
        ".a.json.7.1.private.tmp",
    ];
    if cfg!(windows) {
        ids.extend(["a\\b", "C:a"]);
    }
    for id in ids {
        assert!(write(&folder, &kept(id, "text"), &[]).is_err(), "{id}");
        assert!(remove(&folder, id, &seen(&["text"])).is_err(), "{id}");
    }
    assert!(!folder.exists());
}

#[test]
fn a_css_draft_an_older_tine_left_in_the_settings_is_kept() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path();
    let settings_file = settings::settings_path_in(data);
    let graph = crate::state::first_key(Path::new("/graphs/notes"));
    let of_graph = format!("css_draft_graph_v1:{}", graph.as_str());
    settings::update_settings_at(&settings_file, |json| {
        json["css_draft_global_v1"] = r#"{"text":"b{}","saved":"","revision":"r1"}"#.into();
        json[&of_graph] = r#"{"text":"i{}","saved":"a{}"}"#.into();
        json["css_draft_graph_v1:/graphs/other"] = "not json".into();
        json["theme"] = "dark".into();
    })
    .unwrap();
    for (key, text, saved) in [(None, "b{}", ""), (Some(&graph), "i{}", "a{}")] {
        for _ in 0..2 {
            let found = list_all(data, key).unwrap();
            assert_eq!(found.unreadable, Vec::<String>::new());
            assert_eq!(found.texts.len(), 1);
            assert_eq!(found.texts[0].text, text);
            assert_eq!(found.texts[0].place["saved"], saved);
            assert_eq!(found.texts[0].place["global"], key.is_none());
        }
        assert!(drop_found(data, key).unwrap());
        assert_eq!(list_all(data, key).unwrap(), KeptTexts::default());
    }
    let other = crate::state::first_key(Path::new("/graphs/other"));
    assert_eq!(list_all(data, Some(&other)).unwrap().unreadable.len(), 1);
    let left = settings::read_settings_value_at(&settings_file).unwrap();
    assert_eq!(
        left,
        serde_json::json!({ "css_draft_graph_v1:/graphs/other": "not json", "theme": "dark" })
    );
}

fn drop_found(data: &Path, graph: Option<&GraphKey>) -> Result<bool, String> {
    let found = list_all(data, graph).unwrap().texts.remove(0);
    drop_text(data, graph, &found.id, &[found.rev])
}

/// An older Tine was used again and left a second draft; and one that cannot leave the
/// settings is not said to be thrown away, for it would come back.
#[test]
fn every_css_draft_left_in_the_settings_is_kept_once() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path();
    let settings_file = settings::settings_path_in(data);
    let leave = |text: &str| {
        let draft = serde_json::json!({ "text": text, "saved": "", "revision": null }).to_string();
        settings::update_settings_at(&settings_file, |json| {
            json["css_draft_global_v1"] = draft.clone().into();
        })
        .unwrap();
    };
    let listed = || -> Vec<_> {
        let found = list_all(data, None).unwrap().texts;
        found.into_iter().map(|kept| kept.text).collect()
    };
    leave("first");
    assert_eq!(listed(), ["first"]);
    leave("second");
    let mut both = listed();
    both.sort();
    assert_eq!(both, ["first", "second"]);

    fs::write(&settings_file, b"{ cut").unwrap();
    assert_eq!(list_all(data, None).unwrap().unreadable.len(), 1);
    assert!(drop_found(data, None).is_err());
}

/// Two processes, or two windows, type on from the same text at once: one goes on, and
/// the other is told that it did not.
#[test]
fn of_two_that_type_on_at_once_only_one_goes_on() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    for round in 0..50 {
        let id = format!("r{round}");
        assert!(write(&folder, &kept(&id, "one"), &[]).unwrap());
        let on = |more: &'static str| {
            let (folder, id) = (folder.clone(), id.clone());
            std::thread::spawn(move || write(&folder, &kept(&id, more), &seen(&["one"])).unwrap())
        };
        let (a, b) = (on("one two"), on("one three"));
        assert_ne!(a.join().unwrap(), b.join().unwrap());
    }
}

#[test]
fn a_write_that_arrived_though_it_failed_is_no_other_text() {
    let temp = tempfile::tempdir().unwrap();
    let folder = temp.path().join("kept-text/g");
    assert!(write(&folder, &kept("a", "one two"), &[]).unwrap());
    assert!(write(&folder, &kept("a", "one two"), &seen(&["one"])).unwrap());
    assert_eq!(texts(&folder), ["one two"]);
}

/// Two copies made by hand, or one CSS draft of both graphs: the name is taken.
#[test]
fn a_text_whose_name_is_taken_stays_and_the_others_move() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path();
    let graph = crate::state::first_key(Path::new("/graphs/notes"));
    let (old, new) = (data.join(FOLDER).join("moved"), folder(data, Some(&graph)));
    for (folder, id, text) in [
        (&old, "a.json", "theirs"),
        (&old, "b.json", "only theirs"),
        (&new, "a.json", "ours"),
    ] {
        assert!(write(folder, &kept(id, text), &[]).unwrap());
    }
    hand_texts_to(data, "moved", &graph).unwrap();
    assert_eq!(texts(&new), ["ours", "only theirs"]);
    assert_eq!(texts(&old), ["theirs"]);
    assert!(
        graphs_in(data).contains(&"moved".to_owned()),
        "offered again"
    );
    assert!(remove(&new, "a.json", &seen(&["ours"])).unwrap());
    hand_texts_to(data, "moved", &graph).unwrap();
    assert_eq!(texts(&new), ["theirs", "only theirs"]);
    assert!(!old.exists());
}
