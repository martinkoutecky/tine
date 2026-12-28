//! The way out of a diverged sync (ADR 0078 §4) against real repositories,
//! stores and page hosts: this device (`Phone`) and another one share a bare
//! remote over `file://`, and both have new commits.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use git2::{Oid, Repository, Signature};

use super::Graph;
use crate::owner::GIT;
use crate::state::GraphSlot;
use tine_names::PageId;
use tine_owner::git_autocommit::{commit_now, Outcome, MESSAGE};
use tine_owner::git_pull::{test_hook, Step};
use tine_owner::git_sync::{Operation, Outcome as Net, TransportOptions};
use tine_owner::git_sync_cycle::{cycle, way_out, WayOutAnswer};
use tine_owner::git_way_out::WayOut;
use tine_owner::git_worker_sync::{Credentials, Cycle, NoCredentials};
use tine_pagehost::conflicts::{conflict_inventory, sync_copy_winner};
use tine_pagehost::ApplyRefusal;

type Files = BTreeMap<String, Vec<u8>>;

fn me() -> Signature<'static> {
    Signature::now("Martin", "martin@example.org").unwrap()
}

fn configure(repo: &Repository) {
    let mut config = repo.config().unwrap();
    config.set_str("user.name", "Martin").unwrap();
    config.set_str("user.email", "martin@example.org").unwrap();
    config.set_bool("core.autocrlf", false).unwrap();
    config.set_bool("core.precomposeunicode", true).unwrap();
}

fn commit_all(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.update_all(["*"], None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().map(|h| h.peel_to_commit().unwrap());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &me(), &me(), message, &tree, &parents)
        .unwrap()
}

fn head(repo: &Repository) -> Oid {
    repo.head().unwrap().peel_to_commit().unwrap().id()
}

fn push(root: &Path) -> Net {
    Operation::new(
        credentials(),
        Arc::new(AtomicBool::new(false)),
        &TransportOptions::default(),
        &GIT,
    )
    .unwrap()
    .push_upstream(root)
}

fn credentials() -> Arc<dyn Credentials> {
    Arc::new(NoCredentials)
}

fn tree_files(repo: &Repository, commit: Oid) -> Files {
    let mut files = Files::new();
    let tree = repo.find_commit(commit).unwrap().tree().unwrap();
    tree.walk(git2::TreeWalkMode::PreOrder, |dir, entry| {
        if entry.kind() == Some(git2::ObjectType::Blob) {
            let blob = repo.find_blob(entry.id()).unwrap();
            files.insert(
                format!("{dir}{}", entry.name().unwrap()),
                blob.content().to_vec(),
            );
        }
        git2::TreeWalkResult::Ok
    })
    .unwrap();
    files
}

fn set(root: &Path, files: &[(&str, Option<&str>)]) {
    // Removals first: a case-only pair is one entry on some volumes.
    for (path, _) in files.iter().filter(|(_, text)| text.is_none()) {
        std::fs::remove_file(root.join(path)).unwrap();
    }
    for (path, text) in files {
        if let Some(text) = text {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), text).unwrap();
        }
    }
}

struct Phone {
    graph: Graph,
    repo: Repository,
    bare: Repository,
    url: String,
    slot: GraphSlot,
}

impl Phone {
    /// Both devices start from the standard graph plus `extra`.
    fn new(extra: &[(&str, &str)]) -> Self {
        Self::with_host_faults(extra, || {})
    }

    /// `plant` runs on the thread that then starts the page host.
    fn with_host_faults(extra: &[(&str, &str)], plant: impl FnOnce()) -> Self {
        test_hook::clear();
        let graph = Graph::seeded(Default::default(), extra);
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repo = Repository::init_opts(&graph.root, &options).unwrap();
        configure(&repo);
        commit_all(&repo, "initial");
        let bare_path = graph.app_data.parent().unwrap().join("remote.git");
        let bare = Repository::init_bare(&bare_path).unwrap();
        bare.set_head("refs/heads/main").unwrap();
        let url = reqwest::Url::from_file_path(&bare_path)
            .unwrap()
            .to_string();
        repo.remote("origin", &url).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("branch.main.remote", "origin").unwrap();
        config
            .set_str("branch.main.merge", "refs/heads/main")
            .unwrap();
        drop(config);
        assert_eq!(push(&graph.root), Net::UpToDate);
        plant();
        let slot = graph.slot();
        Self {
            graph,
            repo,
            bare,
            url,
            slot,
        }
    }

    /// The other device: clone, change files, push.
    fn there(&self, files: &[(&str, Option<&str>)]) -> Oid {
        let dir = self
            .graph
            .app_data
            .parent()
            .unwrap()
            .join(format!("peer-{}", uuid::Uuid::new_v4()));
        let peer = Repository::clone(&self.url, &dir).unwrap();
        configure(&peer);
        set(&dir, files);
        let tip = commit_all(&peer, "from the laptop");
        assert_eq!(push(&dir), Net::UpToDate);
        tip
    }

    /// Changed here, not committed yet.
    fn here(&self, files: &[(&str, Option<&str>)]) {
        set(&self.graph.root, files);
        self.graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    }

    fn press(&self, agreed: Option<&WayOut>) -> WayOutAnswer {
        way_out(&self.slot, &credentials(), agreed, &GIT)
    }

    fn ask(&self) -> WayOut {
        match self.press(None) {
            WayOutAnswer::Ask(way_out) => way_out,
            other => panic!("expected a question, got {other:?}"),
        }
    }

    fn went(&self, agreed: &WayOut) -> Cycle {
        match self.press(Some(agreed)) {
            WayOutAnswer::Went(cycle) => cycle,
            other => panic!("expected it to be done, got {other:?}"),
        }
    }

    fn cycle(&self) -> Cycle {
        cycle(&self.slot, &credentials(), &GIT)
    }

    fn remote_tip(&self) -> Oid {
        self.bare.refname_to_id("refs/heads/main").unwrap()
    }

    /// Every file of the graph on disk, Tine's own folders left out.
    fn disk(&self) -> Files {
        fn walk(root: &Path, dir: &Path, out: &mut Files) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let rel = path.strip_prefix(root).unwrap().to_str().unwrap();
                let rel = rel.replace('\\', "/");
                if rel == ".git" || rel.starts_with("logseq/.") {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    out.insert(rel, std::fs::read(&path).unwrap());
                }
            }
        }
        let mut out = Files::new();
        walk(&self.graph.root, &self.graph.root, &mut out);
        out
    }

    /// The conflict copies on disk: the file each is a copy of, and its text.
    fn copies(&self) -> Vec<(String, String)> {
        copies_in(&self.disk())
    }

    fn unfinished(&self) -> bool {
        self.repo.find_reference("refs/tine/way-out").is_ok()
    }

    /// The whole promise: the disk is `server` plus `extra`, the copies hold
    /// exactly `copies`, sync is up to date and nothing is left.
    fn assert_done(&self, server: &Files, extra: &[(&str, &str)], copies: &[(&str, &str)]) {
        let mut disk = self.disk();
        let found = copies_in(&disk);
        let wanted: Vec<_> = copies
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect();
        assert_eq!(found, wanted, "the copies");
        disk.retain(|path, _| sync_copy_winner(path).is_none());
        let mut expected = server.clone();
        for (path, text) in extra {
            expected.insert(path.to_string(), text.as_bytes().to_vec());
        }
        assert_eq!(texts(&disk), texts(&expected), "the files");
        assert!(!self.unfinished());
        assert_eq!(self.remote_tip(), head(&self.repo), "sent to the server");
        assert_eq!(self.cycle().code, "up-to-date");
        assert_eq!(
            commit_now(&self.graph.root, MESSAGE, &GIT).unwrap(),
            Outcome::Clean
        );
    }
}

fn texts(files: &Files) -> BTreeMap<&str, String> {
    files
        .iter()
        .map(|(p, b)| (p.as_str(), String::from_utf8_lossy(b).into_owned()))
        .collect()
}

fn copies_in(files: &Files) -> Vec<(String, String)> {
    let mut copies: Vec<_> = files
        .iter()
        .filter_map(|(path, bytes)| {
            Some((
                sync_copy_winner(path)?,
                String::from_utf8_lossy(bytes).into_owned(),
            ))
        })
        .collect();
    copies.sort();
    copies
}

/// One row of the table: what each side did, and what comes of it.
struct Row<'a> {
    base: &'a [(&'a str, &'a str)],
    here: &'a [(&'a str, Option<&'a str>)],
    there: &'a [(&'a str, Option<&'a str>)],
    /// What the question names: files both sides changed, files deleted here.
    both: &'a [&'a str],
    deleted: &'a [&'a str],
    copies: &'a [(&'a str, &'a str)],
    /// This device's files that stand, beside or instead of the server's.
    stays: &'a [(&'a str, &'a str)],
}

fn row(row: Row<'_>) -> Phone {
    // Something unrelated on each side makes every row a divergence.
    let phone = Phone::new(row.base);
    let mut there = row.there.to_vec();
    there.push(("pages/laptop.md", Some("- laptop\n")));
    let mut here = row.here.to_vec();
    here.push(("pages/phone.md", Some("- phone\n")));
    let server = phone.there(&there);
    phone.here(&here);
    let before = phone.disk();
    let ask = phone.ask();
    assert_eq!(ask.both, row.both);
    assert_eq!(ask.deleted, row.deleted);
    assert_eq!(ask.sent, [""; 0]);
    assert_eq!(phone.disk(), before, "asking changes nothing");
    assert_eq!(phone.remote_tip(), server);
    let device = head(&phone.repo);
    let went = phone.went(&ask);
    assert_eq!(went.code, "pushed", "{went:?}");
    let mut stays = row.stays.to_vec();
    stays.push(("pages/phone.md", "- phone\n"));
    let mut files = tree_files(&phone.bare, server);
    // What only this device removed, or moved elsewhere, is gone.
    files.retain(|path, _| {
        let named = |files: &[(&str, Option<&str>)], text: Option<()>| {
            (files.iter()).any(|(p, t)| p == path && t.map(|_| ()) == text)
        };
        !named(row.here, None) || named(row.there, Some(()))
    });
    phone.assert_done(&files, &stays, row.copies);
    // Point 7: this device's commits are the first parent's history.
    let parents: Vec<Oid> = {
        let done = phone.repo.find_commit(head(&phone.repo)).unwrap();
        done.parent_ids().collect()
    };
    assert_eq!(parents, [device, server]);
    phone
}

/// The page and journal copies are in the conflict list, each under its page.
fn listed(phone: &Phone) -> Vec<(String, Option<String>)> {
    phone.graph.store.refresh(tine_store::Depth::Bytes).unwrap();
    conflict_inventory(&phone.graph.store)
        .unwrap()
        .sync_conflicts
        .into_iter()
        .map(|copy| (copy.base_name, copy.base_path))
        .collect()
}

#[test]
fn changed_on_both_sides() {
    let phone = row(Row {
        base: &[
            ("journals/2026_12_20.md", "- day\n"),
            ("assets/n.txt", "note\n"),
            ("logseq/custom.css", "a{}\n"),
            ("assets/LICENSE", "one\n"),
            (".gitignore", "x\n"),
        ],
        here: &[
            ("pages/b.md", Some("- mine\n")),
            ("journals/2026_12_20.md", Some("- my day\n")),
            ("assets/n.txt", Some("my note\n")),
            ("assets/LICENSE", Some("mine\n")),
            ("logseq/custom.css", Some("mine{}\n")),
            (
                "logseq/config.edn",
                Some("{:file/name-format :triple-lowbar :mine 1}\n"),
            ),
            (".gitignore", Some("x\nmine\n")),
        ],
        there: &[
            ("pages/b.md", Some("- theirs\n")),
            ("journals/2026_12_20.md", Some("- their day\n")),
            ("assets/n.txt", Some("their note\n")),
            ("assets/LICENSE", Some("theirs\n")),
            ("logseq/custom.css", Some("theirs{}\n")),
            (
                "logseq/config.edn",
                Some("{:file/name-format :triple-lowbar :theirs 1}\n"),
            ),
            (".gitignore", Some("x\ntheirs\n")),
        ],
        both: &[
            ".gitignore",
            "assets/LICENSE",
            "assets/n.txt",
            "journals/2026_12_20.md",
            "logseq/config.edn",
            "logseq/custom.css",
            "pages/b.md",
        ],
        deleted: &[],
        copies: &[
            (".gitignore", "x\nmine\n"),
            ("assets/LICENSE", "mine\n"),
            ("assets/n.txt", "my note\n"),
            ("journals/2026_12_20.md", "- my day\n"),
            (
                "logseq/config.edn",
                "{:file/name-format :triple-lowbar :mine 1}\n",
            ),
            ("logseq/custom.css", "mine{}\n"),
            ("pages/b.md", "- mine\n"),
        ],
        stays: &[],
    });
    let listed = listed(&phone);
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed.contains(&("b".into(), Some("pages/b.md".into()))));
    assert!(listed
        .iter()
        .any(|(_, base)| base.as_deref() == Some("journals/2026_12_20.md")));
}

#[test]
fn changed_only_here() {
    row(Row {
        base: &[],
        here: &[("pages/b.md", Some("- mine\n"))],
        there: &[],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[("pages/b.md", "- mine\n")],
    });
}

#[test]
fn changed_only_there() {
    row(Row {
        base: &[],
        here: &[],
        there: &[("pages/b.md", Some("- theirs\n")), ("pages/dup.md", None)],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[],
    });
}

#[test]
fn new_only_here() {
    row(Row {
        base: &[],
        here: &[
            ("pages/new.md", Some("- new\n")),
            ("assets/a/new.txt", Some("new\n")),
        ],
        there: &[],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[("pages/new.md", "- new\n"), ("assets/a/new.txt", "new\n")],
    });
}

#[test]
fn new_on_both_sides_with_other_content() {
    row(Row {
        base: &[],
        here: &[("journals/2026_12_24.md", Some("- mine\n"))],
        there: &[("journals/2026_12_24.md", Some("- theirs\n"))],
        both: &["journals/2026_12_24.md"],
        deleted: &[],
        copies: &[("journals/2026_12_24.md", "- mine\n")],
        stays: &[],
    });
}

#[test]
fn deleted_here_changed_there() {
    row(Row {
        base: &[],
        here: &[("pages/b.md", None)],
        there: &[("pages/b.md", Some("- theirs\n"))],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[],
    });
}

#[test]
fn changed_here_deleted_there() {
    let phone = row(Row {
        base: &[("assets/n.txt", "note\n")],
        here: &[
            ("pages/b.md", Some("- mine\n")),
            ("assets/n.txt", Some("my note\n")),
        ],
        there: &[("pages/b.md", None), ("assets/n.txt", None)],
        both: &["assets/n.txt", "pages/b.md"],
        deleted: &[],
        copies: &[("assets/n.txt", "my note\n"), ("pages/b.md", "- mine\n")],
        stays: &[],
    });
    assert_eq!(listed(&phone), [("b".to_string(), None)]);
}

#[test]
fn renamed_here() {
    row(Row {
        base: &[],
        here: &[
            ("pages/dup.md", None),
            ("pages/renamed.md", Some("- same\n- same\n")),
        ],
        there: &[],
        both: &[],
        deleted: &["pages/dup.md"],
        copies: &[],
        stays: &[("pages/renamed.md", "- same\n- same\n")],
    });
}

#[test]
fn the_same_content_on_both_sides() {
    row(Row {
        base: &[],
        here: &[
            ("pages/b.md", Some("- alike\n")),
            ("pages/c.md", Some("- new\n")),
        ],
        there: &[
            ("pages/b.md", Some("- alike\n")),
            ("pages/c.md", Some("- new\n")),
        ],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[],
    });
}

#[test]
fn names_that_differ_only_in_case() {
    // New on both sides under two spellings, with unlike text; one page
    // respelled here only; one respelled there only and edited here.
    row(Row {
        base: &[
            ("pages/one.md", "- first page here\n"),
            ("pages/two.md", "- second page here\n"),
        ],
        here: &[
            ("pages/Trip.md", Some("- mine, about mountains\n")),
            ("pages/one.md", None),
            ("pages/One.md", Some("- first page here\n")),
            ("pages/two.md", Some("- edited beyond recognition\n")),
        ],
        there: &[
            ("pages/trip.md", Some("theirs\n")),
            ("pages/two.md", None),
            ("pages/Two.md", Some("- second page here\n")),
        ],
        both: &["pages/Trip.md", "pages/two.md"],
        deleted: &[],
        copies: &[
            ("pages/Two.md", "- edited beyond recognition\n"),
            ("pages/trip.md", "- mine, about mountains\n"),
        ],
        stays: &[("pages/One.md", "- first page here\n")],
    });
}

/// A file marked as a program (a graph copied from a Windows disk) has an
/// ordinary file as its copy: a pull adds no new program.
#[cfg(unix)]
#[test]
fn the_copy_of_a_program_is_an_ordinary_file() {
    use std::os::unix::fs::PermissionsExt;
    let phone = Phone::new(&[]);
    let server = phone.there(&[("pages/b.md", None)]);
    let page = phone.graph.root.join("pages/b.md");
    std::fs::set_permissions(&page, std::fs::Permissions::from_mode(0o755)).unwrap();
    phone.here(&[
        ("assets/run.sh", Some("mine\n")),
        ("pages/b.md", Some("- mine\n")),
    ]);
    let ask = phone.ask();
    let committed = phone.repo.head().unwrap().peel_to_tree().unwrap();
    let page = committed.get_path("pages/b.md".as_ref()).unwrap();
    assert_eq!(page.filemode(), 0o100755);
    assert_eq!(phone.went(&ask).code, "pushed");
    phone.assert_done(
        &tree_files(&phone.bare, server),
        &[("assets/run.sh", "mine\n")],
        &[("pages/b.md", "- mine\n")],
    );
}

/// On a volume that folds case two spellings of an attachment are one entry,
/// which only a page can be moved between: refused by name, nothing changed.
#[test]
fn an_attachment_in_another_case_on_a_folding_volume_refuses() {
    let phone = Phone::new(&[]);
    phone.there(&[("assets/pic.txt", Some("theirs\n"))]);
    phone.here(&[("assets/Pic.txt", Some("mine\n"))]);
    let mut config = phone.repo.config().unwrap();
    config.set_bool("core.ignorecase", true).unwrap();
    let before = phone.disk();
    let WayOutAnswer::Went(went) = phone.press(None) else {
        panic!("expected a refusal")
    };
    assert_eq!(
        (went.code, went.path.as_deref()),
        ("pull-refused", Some("assets/Pic.txt"))
    );
    assert_eq!(phone.disk(), before);
    assert!(!phone.unfinished());
}

/// A new file there and a new page here can claim one name. Both stay.
#[test]
fn one_page_name_in_two_files() {
    row(Row {
        base: &[],
        here: &[("pages/Plan.md", Some("- mine\n"))],
        there: &[("pages/x.md", Some("title:: Plan\n\n- theirs\n"))],
        both: &[],
        deleted: &[],
        copies: &[],
        stays: &[("pages/Plan.md", "- mine\n")],
    });
}

/// Point 4: a page that already waits for a decision keeps its copy, and its
/// text here becomes another one; merge markers are text like any other.
#[test]
fn a_page_with_an_unsolved_conflict() {
    let old = "pages/b (Tine conflicted copy 2026-12-01 10-00-00).md";
    let marked = "- a\n<<<<<<< HEAD\n- x\n=======\n- y\n>>>>>>> other\n";
    let phone = Phone::new(&[]);
    let server = phone.there(&[
        ("pages/b.md", Some("- theirs\n")),
        ("pages/dup.md", Some("- theirs\n")),
    ]);
    phone.here(&[
        ("pages/b.md", Some("- mine\n")),
        (old, Some("- older\n")),
        ("pages/dup.md", Some(marked)),
    ]);
    assert_eq!(phone.went(&phone.ask()).code, "pushed");
    phone.assert_done(
        &tree_files(&phone.bare, server),
        &[],
        &[
            ("pages/b.md", "- mine\n"),
            ("pages/b.md", "- older\n"),
            ("pages/dup.md", marked),
        ],
    );
    assert_eq!(phone.disk()[old], b"- older\n");
}

fn open_window(slot: &GraphSlot, page: &str, text: &str) {
    crate::page_commands::with_host(slot, |host| {
        let page = PageId::from(page);
        let session = serde_json::to_value(host.window_reloaded()).unwrap();
        let generation = session["session"].as_u64().unwrap();
        let id = session["nextId"].as_u64().unwrap();
        let opened =
            serde_json::to_value(host.open(generation, id, &page, "window").unwrap()).unwrap();
        let read = host.read(&page).unwrap();
        let version = read.revision.unwrap().1;
        let doc = slot.store.page_of(&page, text.as_bytes()).unwrap().doc;
        host.submit(
            generation,
            id + 1,
            opened["key"].as_str().unwrap(),
            &doc,
            version,
            None,
            &[tine_store::EditKind::SaveBlock],
        )
        .unwrap();
    })
    .unwrap();
}

/// Point 4: text the editor sent and Tine has not saved yet is saved first,
/// and so is in the copy.
#[test]
fn text_in_an_open_editor_is_in_the_copy() {
    let phone = Phone::new(&[]);
    let server = phone.there(&[("pages/b.md", Some("- theirs\n"))]);
    phone.here(&[("pages/phone.md", Some("- phone\n"))]);
    open_window(&phone.slot, "pages/b.md", "- just typed\n");
    let ask = phone.ask();
    assert_eq!(ask.both, ["pages/b.md"]);
    assert_eq!(phone.went(&ask).code, "pushed");
    phone.assert_done(
        &tree_files(&phone.bare, server),
        &[("pages/phone.md", "- phone\n")],
        &[("pages/b.md", "- just typed\n")],
    );
}

/// Point 4: a page whose text cannot be saved (here a disk error) refuses by
/// its name.
#[test]
fn a_page_that_cannot_be_saved_refuses_by_name() {
    use tine_pagehost::host_faults::{fail, Phase};
    let phone = Phone::with_host_faults(&[], || {
        fail(Phase::PageTemp, std::io::ErrorKind::Other, 1000)
    });
    phone.there(&[("pages/b.md", Some("- theirs\n"))]);
    phone.here(&[("pages/phone.md", Some("- phone\n"))]);
    open_window(&phone.slot, "pages/b.md", "- just typed\n");
    let before = phone.disk();
    let WayOutAnswer::Went(went) = phone.press(None) else {
        panic!("expected a refusal")
    };
    assert_eq!(
        (went.code, went.path.as_deref()),
        ("pull-held-unsaved", Some("pages/b.md"))
    );
    assert_eq!(phone.disk(), before);
    assert!(!phone.unfinished());
}

/// Point 4: typing that starts between the press and the first write holds
/// it before anything is written.
#[test]
fn typing_during_the_press_changes_nothing() {
    let phone = Phone::new(&[]);
    phone.there(&[("pages/b.md", Some("- theirs\n"))]);
    phone.here(&[("pages/b.md", Some("- mine\n"))]);
    let ask = phone.ask();
    let before = phone.disk();
    test_hook::on_host(|_| {
        Some((
            false,
            Err(ApplyRefusal::Unsaved {
                participant: PageId::from("pages/b.md"),
                spelling: PageId::from("pages/b.md"),
            }),
        ))
    });
    let went = phone.went(&ask);
    test_hook::clear();
    assert_eq!(
        (went.code, went.path.as_deref()),
        ("pull-held-unsaved", Some("pages/b.md"))
    );
    assert_eq!(phone.disk(), before);
    assert!(!phone.unfinished());
    assert_eq!(phone.cycle().code, "diverged");
    assert_eq!(phone.went(&phone.ask()).code, "pushed");
}

const EVERY_KIND_HERE: &[(&str, Option<&str>)] = &[
    ("pages/b.md", Some("- mine\n")),
    ("assets/n.txt", Some("my note\n")),
    ("pages/dup.md", Some("- mine too\n")),
];
const EVERY_KIND_THERE: &[(&str, Option<&str>)] = &[
    ("pages/b.md", Some("- theirs\n")),
    ("assets/n.txt", Some("their note\n")),
    ("pages/dup.md", None),
    ("pages/c.md", Some("- new there\n")),
];
const EVERY_KIND_COPIES: &[(&str, &str)] = &[
    ("assets/n.txt", "my note\n"),
    ("pages/b.md", "- mine\n"),
    ("pages/dup.md", "- mine too\n"),
];

/// Every version of every file is on disk under its name or as a copy.
fn assert_nothing_lost(phone: &Phone, what: &str) {
    let disk = phone.disk();
    for (path, text) in EVERY_KIND_COPIES {
        assert!(
            disk.get(*path).map(Vec::as_slice) == Some(text.as_bytes())
                || copies_in(&disk).contains(&(path.to_string(), text.to_string())),
            "{what}: {path} lost its text here: {:?}",
            texts(&disk)
        );
    }
}

fn interrupted() -> (Phone, Files, WayOut) {
    let phone = Phone::new(&[("assets/n.txt", "note\n")]);
    let server = phone.there(EVERY_KIND_THERE);
    phone.here(EVERY_KIND_HERE);
    let ask = phone.ask();
    let files = tree_files(&phone.bare, server);
    (phone, files, ask)
}

/// Point 5: stopped at any step, the next sync finishes it, also without a
/// network, and until then says it is not done; or a second press does.
#[test]
fn stopped_at_any_step_it_is_finished_by_the_next_sync_or_press() {
    for step in [
        Step::AfterCopies,
        Step::AfterPages,
        Step::BarrierFails,
        Step::AfterBarrier,
        Step::AfterIndex,
    ] {
        for press in [false, true] {
            let what = format!("{step:?} press={press}");
            let (phone, server, ask) = interrupted();
            let device = head(&phone.repo);
            test_hook::crash_at(step);
            assert_eq!(phone.went(&ask).code, "pull-incomplete", "{what}");
            assert_eq!(head(&phone.repo), device, "{what}");
            assert!(phone.unfinished(), "{what}");
            assert_nothing_lost(&phone, &what);
            let _ = std::fs::remove_file(phone.repo.path().join("index.lock"));
            test_hook::restart(&phone.graph.root);
            // No autocommit records half of it.
            assert!(!matches!(
                commit_now(&phone.graph.root, MESSAGE, &GIT).unwrap(),
                Outcome::Committed(_)
            ));
            let went = if press {
                phone.went(&ask)
            } else {
                // The network is gone: the graph is finished all the same.
                let away = phone.graph.app_data.parent().unwrap().join("away.git");
                let bare = phone.bare.path().to_path_buf();
                std::fs::rename(&bare, &away).unwrap();
                let offline = phone.cycle();
                std::fs::rename(&away, &bare).unwrap();
                assert_ne!(offline.code, "up-to-date", "{what}");
                assert_ne!(head(&phone.repo), device, "{what}: {offline:?}");
                phone.cycle()
            };
            assert_eq!(went.code, "pushed", "{what}: {went:?}");
            phone.assert_done(&server, &[], EVERY_KIND_COPIES);
        }
    }
}

/// Point 5: an edit made while it was interrupted ends that attempt. The next
/// press takes it along and makes no copy twice.
#[test]
fn an_edit_after_an_interruption_is_kept_and_copies_do_not_repeat() {
    for step in [Step::AfterCopies, Step::AfterPages, Step::AfterBarrier] {
        let (phone, server, ask) = interrupted();
        test_hook::crash_at(step);
        assert_eq!(phone.went(&ask).code, "pull-incomplete");
        let _ = std::fs::remove_file(phone.repo.path().join("index.lock"));
        test_hook::restart(&phone.graph.root);
        phone.here(&[("pages/a.md", Some("- written after\n"))]);
        assert_eq!(phone.cycle().code, "diverged", "{step:?}");
        assert_nothing_lost(&phone, "after the edit");
        assert_eq!(phone.went(&phone.ask()).code, "pushed");
        let after = [("pages/a.md", "- written after\n")];
        phone.assert_done(&server, &after, EVERY_KIND_COPIES);
    }
}

/// Point 5: without a network nothing is changed, before and after asking.
#[test]
fn without_a_network_nothing_changes() {
    let (phone, server, ask) = interrupted();
    let (before, device) = (phone.disk(), head(&phone.repo));
    let away = phone.graph.app_data.parent().unwrap().join("away.git");
    let bare = phone.bare.path().to_path_buf();
    std::fs::rename(&bare, &away).unwrap();
    for agreed in [None, Some(&ask)] {
        assert!(matches!(phone.press(agreed), WayOutAnswer::Went(c) if c.backs_off()));
        assert_eq!((phone.disk(), head(&phone.repo)), (before.clone(), device));
        assert!(!phone.unfinished());
    }
    std::fs::rename(&away, &bare).unwrap();
    assert_eq!(phone.went(&ask).code, "pushed");
    phone.assert_done(&server, &[], EVERY_KIND_COPIES);
}

/// Point 6: the server, or this device, moved on after the question: the user
/// is asked again with the new numbers, and what lands is the newer state.
#[test]
fn a_side_that_moved_since_the_question_is_asked_about_again() {
    let (phone, _, ask) = interrupted();
    let before = phone.disk();
    let newer = phone.there(&[("pages/a.md", Some("- newer there\n"))]);
    let WayOutAnswer::Ask(again) = phone.press(Some(&ask)) else {
        panic!("expected a new question")
    };
    assert_eq!((&again.both, again == ask), (&ask.both, false));
    assert_eq!(phone.disk(), before);
    phone.here(&[("pages/a.md", Some("- newer here\n"))]);
    let WayOutAnswer::Ask(third) = phone.press(Some(&again)) else {
        panic!("expected a new question")
    };
    assert_eq!(third.both.len(), ask.both.len() + 1);
    assert_eq!(phone.went(&third).code, "pushed");
    let mut copies = EVERY_KIND_COPIES.to_vec();
    copies.insert(1, ("pages/a.md", "- newer here\n"));
    phone.assert_done(&tree_files(&phone.bare, newer), &[], &copies);
}

/// Point 6: the server moves between the landing and the push. Nothing is
/// forced; the next press adds no copy.
#[test]
fn a_server_that_moves_before_the_push_is_not_overwritten() {
    let (phone, _, ask) = interrupted();
    let bare = phone.bare.path().to_path_buf();
    // A server that refuses this push: its hook-free stand-in is one that is
    // gone while the graph lands.
    let away = bare.with_file_name("away.git");
    let (from, to) = (bare.clone(), away.clone());
    test_hook::on_before_lock(move || std::fs::rename(from, to).unwrap());
    let went = phone.went(&ask);
    assert_ne!(went.code, "pushed");
    std::fs::rename(&away, &bare).unwrap();
    let newer = phone.there(&[("pages/b.md", Some("- newer there\n"))]);
    assert_eq!(phone.cycle().code, "diverged");
    assert_eq!(phone.remote_tip(), newer);
    assert_eq!(phone.went(&phone.ask()).code, "pushed");
    phone.assert_done(&tree_files(&phone.bare, newer), &[], EVERY_KIND_COPIES);
}

/// Point 8: the other device simply syncs, and when both take the way out in
/// turn, over and over, each version has one copy.
#[test]
fn two_devices_in_turn_do_not_multiply_copies() {
    let phone = Phone::new(&[]);
    let laptop = Graph::new();
    // The laptop is a clone whose graph folder Tine has open too.
    let clone = Repository::clone(&phone.url, laptop.app_data.join("clone")).unwrap();
    configure(&clone);
    let root = std::fs::canonicalize(laptop.app_data.join("clone")).unwrap();
    let store = tine_store::Store::open(&root, Default::default())
        .unwrap()
        .0;
    let store = Arc::new(store);
    store.whole_graph().unwrap();
    let drafts = laptop.app_data.join("laptop-drafts");
    std::fs::create_dir_all(&drafts).unwrap();
    let mut slot = GraphSlot::new(store.clone(), root.clone());
    let host = tine_pagehost::PageHost::start_for_tests(&store, &drafts).unwrap();
    *slot.host.get_mut().unwrap() = crate::state::PageHostSlot::Running(host);
    let laptop_press = |agreed: Option<&WayOut>| way_out(&slot, &credentials(), agreed, &GIT);

    phone.here(&[("pages/b.md", Some("- phone 1\n"))]);
    commit_now(&phone.graph.root, MESSAGE, &GIT).unwrap();
    set(&root, &[("pages/b.md", Some("- laptop 1\n"))]);
    store.refresh(tine_store::Depth::Bytes).unwrap();
    commit_now(&root, MESSAGE, &GIT).unwrap();
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "pushed");
    assert_eq!(phone.went(&phone.ask()).code, "pushed");
    // The laptop just syncs, and gets the copy as an ordinary file.
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "pulled");
    assert_eq!(
        phone.copies(),
        [("pages/b.md".into(), "- phone 1\n".into())]
    );

    // Now both diverge again, and the laptop takes the way out.
    phone.here(&[("pages/b.md", Some("- phone 2\n"))]);
    commit_now(&phone.graph.root, MESSAGE, &GIT).unwrap();
    assert_eq!(phone.cycle().code, "pushed");
    set(&root, &[("pages/b.md", Some("- laptop 2\n"))]);
    store.refresh(tine_store::Depth::Bytes).unwrap();
    let WayOutAnswer::Ask(ask) = laptop_press(None) else {
        panic!("expected a question")
    };
    assert_eq!(ask.both, ["pages/b.md"]);
    assert!(matches!(laptop_press(Some(&ask)), WayOutAnswer::Went(c) if c.code == "pushed"));
    assert_eq!(phone.cycle().code, "pulled");
    assert_eq!(
        phone.copies(),
        [
            ("pages/b.md".into(), "- laptop 2\n".into()),
            ("pages/b.md".into(), "- phone 1\n".into())
        ]
    );
    assert_eq!(phone.cycle().code, "up-to-date");
    assert_eq!(cycle(&slot, &credentials(), &GIT).code, "up-to-date");
}

#[path = "git_way_out_rule_tests.rs"]
mod rule;
