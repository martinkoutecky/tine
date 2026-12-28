//! The way out's rule, file by file, where names, history and ignore rules
//! make "the same file" and "since the common state" less than obvious; and
//! what it says before anything is done.

use super::*;

type Changes<'a> = &'a [(&'a str, Option<&'a str>)];

/// Each side did its part, and something unrelated so that both have commits.
fn both(base: &[(&str, &str)], here: Changes<'_>, there: Changes<'_>) -> Phone {
    let phone = Phone::new(base);
    phone.there(&[there, &[("pages/laptop.md", Some("- laptop\n"))]].concat());
    phone.here(&[here, &[("pages/phone.md", Some("- phone\n"))]].concat());
    phone
}

fn through(phone: &Phone) -> WayOut {
    let ask = phone.ask();
    let went = phone.went(&ask);
    assert_eq!(went.code, "pushed", "{went:?}");
    assert_eq!(phone.remote_tip(), head(&phone.repo));
    ask
}

/// The refusal of a first press: before the question, nothing changed.
fn refused(phone: &Phone) -> (String, String) {
    let before = phone.disk();
    let WayOutAnswer::Went(went) = phone.press(None) else {
        panic!("it asked first")
    };
    assert_eq!(went.code, "pull-refused", "{went:?}");
    assert_eq!(phone.disk(), before);
    assert!(!phone.unfinished());
    (went.path.unwrap(), went.message)
}

fn text(phone: &Phone, path: &str) -> Option<String> {
    let bytes = phone.disk().remove(path)?;
    Some(String::from_utf8(bytes).unwrap())
}

fn sent(phone: &Phone, path: &str) -> bool {
    commit_now(&phone.graph.root, MESSAGE, &GIT).unwrap();
    phone.cycle();
    tree_files(&phone.bare, phone.remote_tip()).contains_key(path)
}

#[test]
fn deleted_only_here() {
    row(Row {
        base: &[("assets/n.txt", "note\n")],
        here: &[("pages/b.md", None), ("assets/n.txt", None)],
        there: &[],
        both: &[],
        deleted: &["assets/n.txt", "pages/b.md"],
        copies: &[],
        stays: &[],
    });
}

#[test]
fn a_week_of_edits_only_here_makes_no_copies() {
    let names: Vec<_> = (0..50).map(|n| format!("pages/week{n}.md")).collect();
    let base: Vec<_> = names.iter().map(|n| (n.as_str(), "- old\n")).collect();
    let mine: Vec<_> = names.iter().map(|n| (n.as_str(), "- mine\n")).collect();
    let here: Vec<_> = mine.iter().map(|(n, t)| (*n, Some(*t))).collect();
    row(Row {
        base: &base,
        here: &here,
        there: &[("pages/b.md", Some("- theirs\n"))],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &mine,
    });
}

#[test]
fn a_rename_here_keeps_the_links_it_rewrote() {
    row(Row {
        base: &[("pages/old.md", "- x\n"), ("pages/l.md", "- [[old]]\n")],
        here: &[
            ("pages/old.md", None),
            ("pages/new.md", Some("- x\n")),
            ("pages/l.md", Some("- [[new]]\n")),
        ],
        there: &[],
        both: &[],
        deleted: &["pages/old.md"],
        copies: &[],
        stays: &[("pages/new.md", "- x\n"), ("pages/l.md", "- [[new]]\n")],
    });
}

#[test]
fn a_block_moved_here_between_pages_the_server_changed_one_of() {
    // Its text is in the page it went to, or in a copy, wherever they changed.
    for theirs in ["pages/from.md", "pages/to.md"] {
        let phone = both(
            &[
                ("pages/from.md", "- stays\n- moves\n"),
                ("pages/to.md", "- t\n"),
            ],
            &[
                ("pages/from.md", Some("- stays\n")),
                ("pages/to.md", Some("- t\n- moves\n")),
            ],
            &[(theirs, Some("- theirs\n"))],
        );
        assert_eq!(through(&phone).both, [theirs]);
        assert_eq!(text(&phone, theirs).unwrap(), "- theirs\n");
        let has = |text: &[u8]| String::from_utf8_lossy(text).contains("- moves");
        assert!(phone.disk().values().any(|text| has(text)), "{theirs}");
    }
}

#[test]
fn conflict_copies_resolved_here_stay_away() {
    let copy = "pages/b (Tine conflicted copy 2026-12-01 10-00-00).md";
    row(Row {
        base: &[(copy, "- older\n")],
        here: &[(copy, None)],
        there: &[],
        both: &[],
        deleted: &[copy],
        copies: &[],
        stays: &[],
    });
}

#[test]
fn a_page_moved_to_a_folder_here_stays_moved() {
    row(Row {
        base: &[("pages/m.md", "- moving\n")],
        here: &[("pages/m.md", None), ("pages/sub/m.md", Some("- moving\n"))],
        there: &[],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[("pages/sub/m.md", "- moving\n")],
    });
}

#[test]
fn a_page_moved_to_a_folder_there_and_edited_here() {
    // However much or little the two texts still have in common.
    for mine in ["- line\n- line\n- line\n- mine\n", "all other\n"] {
        let theirs = "- line\n- line\n- line\n";
        row(Row {
            base: &[("pages/long.md", theirs)],
            here: &[("pages/long.md", Some(mine))],
            there: &[("pages/long.md", None), ("pages/sub/long.md", Some(theirs))],
            both: &["pages/long.md"],
            deleted: &[],
            copies: &[("pages/sub/long.md", mine)],
            stays: &[],
        });
    }
}

#[test]
fn a_page_in_two_formats_keeps_each_text_in_its_own() {
    let phone = row(Row {
        base: &[],
        here: &[("pages/n.md", Some("- mine\n"))],
        there: &[("pages/n.org", Some("* theirs\n"))],
        both: &["pages/n.md"],
        deleted: &[],
        copies: &[("pages/n.md", "- mine\n")],
        stays: &[],
    });
    assert_eq!(listed(&phone)[0].0, "n");
}

/// The old file goes before the new one comes: stopped between the two, the
/// next sync finishes it, and no autocommit records the gap.
#[test]
fn stopped_between_two_formats_of_a_page() {
    let phone = both(
        &[],
        &[("pages/n.md", Some("- mine\n"))],
        &[("pages/n.org", Some("* theirs\n"))],
    );
    let ask = phone.ask();
    test_hook::on_host(|op| {
        let comes = op.pages.iter().any(|page| page.0.as_str() == "pages/n.org");
        comes.then_some((false, Err(ApplyRefusal::Uncertain)))
    });
    assert_eq!(phone.went(&ask).code, "pull-incomplete");
    test_hook::clear();
    assert_eq!(
        (text(&phone, "pages/n.md"), text(&phone, "pages/n.org")),
        (None, None)
    );
    assert_eq!(phone.copies(), [("pages/n.md".into(), "- mine\n".into())]);
    test_hook::restart(&phone.graph.root);
    let kept = commit_now(&phone.graph.root, MESSAGE, &GIT).unwrap();
    assert_eq!(kept, Outcome::PullPending);
    assert_eq!(phone.cycle().code, "pushed");
    assert_eq!(text(&phone, "pages/n.org").unwrap(), "* theirs\n");
}

#[test]
fn one_journal_day_under_two_file_names() {
    row(Row {
        base: &[],
        here: &[("journals/2026-12-24.md", Some("- mine\n"))],
        there: &[("journals/2026_12_24.md", Some("- theirs\n"))],
        both: &["journals/2026-12-24.md"],
        deleted: &[],
        copies: &[("journals/2026_12_24.md", "- mine\n")],
        stays: &[],
    });
}

/// git pairs the page that went with another one that came, by its text.
#[test]
fn a_moved_page_is_not_mistaken_for_one_that_reads_like_it() {
    let text = "- one\n- two\n- three\n- four\n- five\n";
    row(Row {
        base: &[("pages/m.md", text)],
        here: &[],
        there: &[
            ("pages/m.md", None),
            ("pages/sub/m.md", Some("rewritten\n")),
            ("pages/like.md", Some(text)),
        ],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[],
    });
}

/// The two tips have two last common states: they disagree about `b`, `dup`
/// and `n`, so each counts as changed on both sides, and nothing is deleted.
#[test]
fn several_common_states_that_disagree() {
    let phone = Phone::new(&[]);
    let base = head(&phone.repo);
    let commit = |parents: &[Oid], files: Changes<'_>| {
        let repo = &phone.repo;
        let mut index = git2::Index::new().unwrap();
        let first = repo.find_commit(parents[0]).unwrap();
        index.read_tree(&first.tree().unwrap()).unwrap();
        for (path, text) in files {
            let Some(text) = text else {
                index.remove(path.as_ref(), 0).unwrap();
                continue;
            };
            let mut entry = index.get_path("pages/a.md".as_ref(), 0).unwrap();
            entry.id = repo.blob(text.as_bytes()).unwrap();
            entry.path = path.as_bytes().to_vec();
            index.add(&entry).unwrap();
        }
        let tree = repo.find_tree(index.write_tree_to(repo).unwrap()).unwrap();
        let parents: Vec<_> = parents
            .iter()
            .map(|p| repo.find_commit(*p).unwrap())
            .collect();
        let parents: Vec<_> = parents.iter().collect();
        repo.commit(None, &me(), &me(), "x", &tree, &parents)
            .unwrap()
    };
    let one = commit(
        &[base],
        &[
            ("pages/b.md", Some("- mine\n")),
            ("pages/dup.md", None),
            ("pages/n.md", Some("- only here\n")),
        ],
    );
    let two = commit(&[base], &[("pages/b.md", Some("- theirs\n"))]);
    let (here, there) = (commit(&[one, two], &[]), commit(&[two, one], &[]));
    let object = phone.repo.find_object(here, None).unwrap();
    let hard = git2::ResetType::Hard;
    phone.repo.reset(&object, hard, None).unwrap();
    let mut origin = phone.repo.find_remote("origin").unwrap();
    (origin.push(&[format!("+{there}:refs/heads/main")], None)).unwrap();
    phone.graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    let ask = through(&phone);
    assert_eq!((ask.both, ask.deleted), (vec!["pages/b.md".into()], vec![]));
    phone.assert_done(
        &tree_files(&phone.bare, there),
        &[("pages/n.md", "- only here\n")],
        &[("pages/b.md", "- mine\n")],
    );
}

/// Two histories with nothing in common: every file is both sides' own.
#[test]
fn no_common_state() {
    let phone = Phone::new(&[]);
    let dir = phone.graph.app_data.parent().unwrap().join("stranger");
    let peer = Repository::init(&dir).unwrap();
    configure(&peer);
    set(&dir, &[("pages/b.md", Some("- theirs\n"))]);
    let there = commit_all(&peer, "another history");
    let mut origin = peer.remote("origin", &phone.url).unwrap();
    let push = "+HEAD:refs/heads/main";
    origin.push(&[push], None).unwrap();
    let before = phone.disk();
    let ask = through(&phone);
    assert_eq!((ask.both, ask.deleted), (vec!["pages/b.md".into()], vec![]));
    let mut kept = before.clone();
    kept.extend(tree_files(&phone.bare, there));
    let mine = String::from_utf8(before["pages/b.md"].clone()).unwrap();
    phone.assert_done(&kept, &[], &[("pages/b.md", &mine)]);
}

#[test]
fn a_page_ignored_only_here_is_not_sent() {
    let phone = both(
        &[(".gitignore", "logseq/bak\n")],
        &[
            (".gitignore", Some("logseq/bak\npages/diary.md\n")),
            ("pages/diary.md", Some("- private\n")),
        ],
        &[],
    );
    assert_eq!(through(&phone).sent, [""; 0]);
    assert!(!sent(&phone, "pages/diary.md"));
}

/// Both sides changed the rules, and the server's no longer cover files that
/// were never sent: the question names them, a rule in a folder and one git
/// itself ignores included, and is asked again when another one appears.
#[test]
fn files_the_servers_rules_no_longer_ignore_are_named() {
    let phone = both(
        &[
            (".gitignore", "x\n"),
            ("assets/a/.gitignore", "/kept.txt\n"),
        ],
        &[
            (".gitignore", Some("x\npages/diary.md\nassets/priv/\n")),
            ("pages/diary.md", Some("- private\n")),
            ("assets/priv/one.txt", Some("private\n")),
            ("assets/a/kept.txt", Some("kept\n")),
            ("assets/priv/env/.gitignore", Some("*\n")),
            ("assets/priv/env/two.txt", Some("private\n")),
        ],
        &[(".gitignore", Some("x\ny\n"))],
    );
    let ask = phone.ask();
    assert_eq!(ask.both, [".gitignore"]);
    assert_eq!(ask.sent, ["assets/priv/one.txt", "pages/diary.md"]);
    phone.here(&[("assets/priv/three.txt", Some("private\n"))]);
    let WayOutAnswer::Ask(again) = phone.press(Some(&ask)) else {
        panic!("expected a new question")
    };
    assert_eq!(again.sent.len(), 3);
    assert_eq!(phone.went(&again).code, "pushed");
    for path in again.sent {
        assert!(sent(&phone, &path), "{path}");
    }
    assert!(!sent(&phone, "assets/a/kept.txt"));
    assert!(!sent(&phone, "assets/priv/env/two.txt"));
    assert!(!phone.repo.path().join("tine-ignore-rules").exists());
}

fn git(phone: &Phone, args: &[&str]) {
    let mut git = std::process::Command::new("git");
    let done = git.args(args).current_dir(&phone.graph.root).status();
    assert!(done.unwrap().success(), "git {args:?}");
}

/// The server's history is replaced by another child of `from`.
fn replace(phone: &Phone, from: Oid, page: &str, text: &str) {
    let dir = phone.graph.app_data.parent().unwrap().join("replaced");
    let peer = Repository::clone(&phone.url, &dir).unwrap();
    configure(&peer);
    let old = peer.find_object(from, None).unwrap();
    peer.reset(&old, git2::ResetType::Hard, None).unwrap();
    set(&dir, &[(page, Some(text))]);
    commit_all(&peer, "replaced");
    let mut origin = peer.find_remote("origin").unwrap();
    let push = "+refs/heads/main:refs/heads/main";
    origin.push(&[push], None).unwrap();
}

/// A pull stopped halfway, and the server then replaced what it was pulling.
fn pending_and_replaced() -> Phone {
    let phone = Phone::new(&[]);
    let first = phone.remote_tip();
    phone.there(&[("pages/b.md", Some("- first\n"))]);
    test_hook::crash_at(Step::BarrierFails);
    assert_eq!(phone.cycle().code, "pull-incomplete");
    replace(&phone, first, "pages/b.md", "- second\n");
    assert_eq!(phone.cycle().code, "diverged");
    phone
}

#[test]
fn a_replaced_target_of_a_pending_pull_does_not_block_the_press() {
    let phone = pending_and_replaced();
    assert_eq!(through(&phone).both, ["pages/b.md"]);
    assert_eq!(text(&phone, "pages/b.md").unwrap(), "- second\n");
    assert_eq!(phone.copies(), [("pages/b.md".into(), "- first\n".into())]);
}

#[test]
fn a_repair_in_a_terminal_ends_the_pending_pull() {
    let phone = pending_and_replaced();
    git(&phone, &["reset", "-q", "--hard", "origin/main"]);
    phone.graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    assert_eq!(phone.cycle().code, "up-to-date");
    phone.there(&[("pages/dup.md", Some("- third\n"))]);
    assert_eq!(phone.cycle().code, "pulled");
}

#[test]
fn a_file_against_a_folder_names_the_file_and_says_what_to_do() {
    let phone = both(
        &[],
        &[
            ("assets/aaa.txt", Some("unrelated\n")),
            ("assets/x/y.txt", Some("mine\n")),
        ],
        &[("assets/x", Some("theirs\n"))],
    );
    let (path, message) = refused(&phone);
    assert_eq!(path, "assets/x/y.txt");
    assert!(message.contains("rename or delete it here"), "{message}");
}

/// Another page here took the name in its text, which no path tells.
#[test]
fn a_page_name_two_files_share_only_in_their_text_is_named() {
    let phone = both(
        &[("pages/x.md", "- x\n")],
        &[("pages/x.md", Some("title:: Plan\n\n- mine\n"))],
        &[("pages/Plan.md", Some("- theirs\n"))],
    );
    let (path, message) = refused(&phone);
    assert_eq!(path, "pages/Plan.md");
    assert!(message.starts_with("pages/x.md already has"), "{message}");
}

#[test]
fn a_name_too_long_for_a_copy() {
    // An attachment, which cannot be renamed on a phone: the copy's name is
    // cut. A page's is not, since a cut name is another page's.
    let name = "a".repeat(230);
    let asset = format!("assets/{name}.txt");
    let phone = both(
        &[(&asset, "old\n")],
        &[(&asset, Some("mine\n"))],
        &[(&asset, Some("theirs\n"))],
    );
    assert_eq!(through(&phone).both, [asset.clone()]);
    assert_eq!(text(&phone, &asset).unwrap(), "theirs\n");
    let [(of, mine)] = &phone.copies()[..] else {
        panic!("one copy")
    };
    assert!(asset.starts_with(of.trim_end_matches(".txt")), "{of}");
    assert_eq!(mine, "mine\n");

    let page = format!("pages/{name}.md");
    let phone = both(
        &[(&page, "- old\n")],
        &[(&page, Some("- mine\n"))],
        &[(&page, Some("- theirs\n"))],
    );
    let (path, message) = refused(&phone);
    assert_eq!(path, page);
    assert!(message.contains("a shorter name"), "{message}");
}

#[test]
fn a_branch_renamed_below_the_old_name_can_go_on() {
    let (phone, server, ask) = interrupted();
    test_hook::crash_at(Step::AfterCopies);
    phone.went(&ask);
    test_hook::restart(&phone.graph.root);
    git(&phone, &["branch", "-m", "main", "tmp"]);
    git(&phone, &["branch", "-m", "tmp", "main/phone"]);
    // The branch is where it was, so what was agreed is finished.
    assert_eq!(phone.went(&ask).code, "pushed");
    phone.assert_done(&server, &[], EVERY_KIND_COPIES);
}

/// What the pull would refuse is refused at the first press.
#[cfg(unix)]
#[test]
fn a_refusal_of_the_pull_comes_before_the_question() {
    let phone = Phone::new(&[]);
    let dir = phone.graph.app_data.parent().unwrap().join("link");
    let peer = Repository::clone(&phone.url, &dir).unwrap();
    configure(&peer);
    std::os::unix::fs::symlink("b.md", dir.join("pages/link.md")).unwrap();
    commit_all(&peer, "a link");
    assert_eq!(push(&dir), Net::UpToDate);
    phone.here(&[("pages/phone.md", Some("- phone\n"))]);
    assert_eq!(refused(&phone).0, "pages/link.md");
}
