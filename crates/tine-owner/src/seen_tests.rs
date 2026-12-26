use super::*;
use crate::register::tests::first_key;
use std::fs;

struct Fixture {
    _temp: tempfile::TempDir,
    root: PathBuf,
    data: PathBuf,
    repo: Repository,
}
impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("graph");
        let data = temp.path().join("app-data");
        fs::create_dir_all(root.join("pages")).unwrap();
        let repo = Repository::init(&root).unwrap();
        repo.config().unwrap().set_str("user.name", "Me").unwrap();
        repo.config()
            .unwrap()
            .set_str("user.email", "me@example.test")
            .unwrap();
        Self {
            _temp: temp,
            root,
            data,
            repo,
        }
    }
    fn commit(&self, path: &str, text: Option<&str>, who: &str) -> Oid {
        let mut index = self.repo.index().unwrap();
        if let Some(text) = text {
            fs::write(self.root.join(path), text).unwrap();
            index.add_path(Path::new(path)).unwrap();
        } else {
            fs::remove_file(self.root.join(path)).unwrap();
            index.remove_path(Path::new(path)).unwrap();
        }
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = self.repo.find_tree(tree_id).unwrap();
        let sig =
            git2::Signature::now(who, &format!("{}@example.test", who.to_lowercase())).unwrap();
        let parent = self.repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parents = parent.iter().collect::<Vec<_>>();
        self.repo
            .commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &parents)
            .unwrap()
    }
    fn commit_as(&self, path: &str, text: &str, sig: &git2::Signature<'_>) -> Oid {
        let mut index = self.repo.index().unwrap();
        fs::write(self.root.join(path), text).unwrap();
        index.add_path(Path::new(path)).unwrap();
        index.write().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = self.repo.head().unwrap().peel_to_commit().unwrap();
        self.repo
            .commit(Some("HEAD"), sig, sig, "fixture", &tree, &[&parent])
            .unwrap()
    }
    /// One commit moving `from` to `to` (a rename, as Tine or git mv makes).
    fn rename(&self, from: &str, to: &str, who: &str) -> Oid {
        let mut index = self.repo.index().unwrap();
        fs::rename(self.root.join(from), self.root.join(to)).unwrap();
        index.remove_path(Path::new(from)).unwrap();
        index.add_path(Path::new(to)).unwrap();
        index.write().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let sig =
            git2::Signature::now(who, &format!("{}@example.test", who.to_lowercase())).unwrap();
        let parent = self.repo.head().unwrap().peel_to_commit().unwrap();
        self.repo
            .commit(Some("HEAD"), &sig, &sig, "rename", &tree, &[&parent])
            .unwrap()
    }
    /// A commit of `tree_of`'s tree on `parents`, made HEAD (detached): a
    /// squash, amend or rebase as git leaves it.
    fn rewrite(&self, tree_of: Oid, parents: &[Oid], who: &str) -> Oid {
        let tree = self.repo.find_commit(tree_of).unwrap().tree().unwrap();
        let parents: Vec<_> = parents
            .iter()
            .map(|p| self.repo.find_commit(*p).unwrap())
            .collect();
        let sig =
            git2::Signature::now(who, &format!("{}@example.test", who.to_lowercase())).unwrap();
        let oid = self
            .repo
            .commit(
                None,
                &sig,
                &sig,
                "rewritten",
                &tree,
                &parents.iter().collect::<Vec<_>>(),
            )
            .unwrap();
        self.repo.set_head_detached(oid).unwrap();
        oid
    }
    fn start(&self) {
        initialize(&self.data, &first_key(&self.root), &self.root).unwrap();
    }
    fn read(&self, text: &str) -> SeenChanges {
        changes(
            &self.data,
            &first_key(&self.root),
            &self.root,
            "p",
            "pages/p.md",
            text,
            "",
        )
        .unwrap()
    }
}

const BASE: &str = "- anchor\n- old content\n  id:: stable\n- removed content\n";
const OTHER: &str = "- anchor\n- new content\n  id:: stable\n";

#[test]
fn seen_attribution_removal_and_current_text_mapping() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Agent");
    let result = f.read(OTHER);
    assert_eq!(result.blocks.len(), 1);
    assert_eq!(result.blocks[0].block_path, vec![1]);
    assert_eq!(result.blocks[0].persisted_id.as_deref(), Some("stable"));
    assert_eq!(result.removed.len(), 1);
    assert_eq!(result.removed[0].text, "removed content");
    assert_eq!(result.removed[0].previous_sibling_path, Some(vec![1]));
    let local = "- locally inserted\n- anchor\n- new content\n  id:: stable\n";
    assert_eq!(f.read(local).blocks[0].block_path, vec![2]);
    let local = "- anchor\n- my unsaved replacement\n  id:: stable\n";
    assert!(f.read(local).blocks.is_empty(), "local edits are mine");
    f.commit("pages/p.md", Some(local), "Me");
    assert!(
        f.read(local).blocks.is_empty(),
        "latest touching author wins"
    );
    assert_eq!(
        f.read(local).removed.len(),
        1,
        "an unrelated own edit preserves another author's removal"
    );
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    assert!(f.read(local).removed.is_empty());
}

#[test]
fn seen_first_open_restart_mark_graph_forget_and_noop_writes() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    let path = record_path(&f.data, &first_key(&f.root));
    let original = fs::read(&path).unwrap();
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamp);
    f.commit("pages/p.md", Some(OTHER), "Agent");
    f.start(); // restart must preserve first open, including on never-visited pages
    assert_eq!(fs::read(&path).unwrap(), original);
    assert!(!f.read(OTHER).blocks.is_empty());
    mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
    assert!(f.read(OTHER).blocks.is_empty());
    let marked = fs::metadata(&path).unwrap().modified().unwrap();
    mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), marked);
    forget(&f.data, &first_key(&f.root), &f.root).unwrap();
    forget(&f.data, &first_key(&f.root), &f.root).unwrap();
    assert!(!path.exists());
    assert!(f.read(OTHER).blocks.is_empty());
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    assert!(path.exists());
}

#[test]
fn seen_damaged_unknown_record_absent_until_mark() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    let path = record_path(&f.data, &first_key(&f.root));
    for bytes in [
        b"torn".as_slice(),
        br#"{"version":99}"#,
        br#"{"version":1,"first_open_commit":"broken","first_open_at":1,"pages":{}}"#,
    ] {
        fs::write(&path, bytes).unwrap();
        assert!(f.read(BASE).blocks.is_empty());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
        assert!(load(&path).is_some());
    }
}

#[test]
fn seen_unborn_and_non_repository_and_renamed_path() {
    let f = Fixture::new();
    f.start();
    assert!(f.read("").blocks.is_empty());
    f.commit("pages/p.md", Some("- newly committed\n"), "Agent");
    assert_eq!(f.read("- newly committed\n").blocks.len(), 1);
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    f.commit("pages/q.md", Some("- newly committed\n"), "Agent");
    f.commit("pages/p.md", None, "Agent");
    assert!(changes(
        &f.data,
        &first_key(&f.root),
        &f.root,
        "p",
        "pages/q.md",
        "- newly committed\n",
        ""
    )
    .unwrap()
    .blocks
    .is_empty());
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/q.md")),
    )
    .unwrap();
    assert_eq!(
        load(&record_path(&f.data, &first_key(&f.root)))
            .unwrap()
            .pages["p"]
            .path,
        "pages/q.md"
    );
    let no_repo = tempfile::tempdir().unwrap();
    let result = changes(
        &f.data,
        &first_key(no_repo.path()),
        no_repo.path(),
        "p",
        "pages/p.md",
        "",
        "",
    )
    .unwrap();
    assert!(!result.available);
    assert!(result.reason.unwrap().contains("not in a git repository"));
    assert!(changes(
        &f.data,
        &first_key(&f.root),
        &f.root,
        "p",
        "../escape.md",
        "",
        ""
    )
    .is_err());
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, at: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn seen_read_is_git_byte_identical_and_ignores_both_write_locks() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Agent");
    fs::write(f.repo.path().join("index.lock"), b"someone else's lock").unwrap();
    let before = snapshot(f.repo.path());
    let record = fs::read(record_path(&f.data, &first_key(&f.root))).unwrap();
    // The run lock is the app's, out of this crate's reach: the app's
    // `seen_shows_a_squashed_runs_changes_after_a_mid_run_leave` reads while holding it.
    assert_eq!(f.read(OTHER).blocks.len(), 1);
    assert_eq!(snapshot(f.repo.path()), before);
    assert_eq!(
        fs::read(record_path(&f.data, &first_key(&f.root))).unwrap(),
        record
    );
}

#[test]
fn seen_two_hundred_touching_commits_then_unattributed_fallback() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some("- start\n  id:: stable\n"), "Me");
    f.start();
    for i in 0..200 {
        f.commit(
            "pages/p.md",
            Some(&format!("- revision {i}\n  id:: stable\n")),
            "Me",
        );
    }
    let text = "- revision 199\n  id:: stable\n";
    let result = f.read(text);
    assert!(!result.unattributed);
    assert!(result.blocks.is_empty());
    f.commit("pages/p.md", Some("- revision 200\n  id:: stable\n"), "Me");
    let result = f.read("- revision 200\n  id:: stable\n");
    assert!(result.unattributed);
    assert_eq!(result.blocks.len(), 1);
}

#[test]
fn seen_normalization_children_and_identity_fallback() {
    let f = Fixture::new();
    let base = "- parent\n\t- child content\n\t  id:: kid\n- tail\n";
    f.commit("pages/p.md", Some(base), "Me");
    f.start();
    let changed = "- parent  \n  collapsed:: true\n\t- child changed\n\t  id:: kid\n- tail\n";
    f.commit("pages/p.md", Some(changed), "Agent");
    assert_eq!(
        f.read(changed)
            .blocks
            .iter()
            .map(|b| b.block_path.clone())
            .collect::<Vec<_>>(),
        vec![vec![0, 0]]
    );
    // "Me" is exactly the autocommit identity (ADR 0078): the repository's
    // name with the placeholder email when no email is configured, so an
    // author merely named like "Your name" is someone else.
    f.repo.config().unwrap().set_str("user.email", "").unwrap();
    let result = changes(
        &f.data,
        &first_key(&f.root),
        &f.root,
        "p",
        "pages/p.md",
        changed,
        "Agent",
    )
    .unwrap();
    assert!(result.identity_known);
    assert_eq!(result.blocks.len(), 1, "repo user.name wins over Your name");
    f.repo.config().unwrap().set_str("user.name", "").unwrap();
    let result = changes(
        &f.data,
        &first_key(&f.root),
        &f.root,
        "p",
        "pages/p.md",
        changed,
        "Agent",
    )
    .unwrap();
    assert!(result.identity_known);
    assert_eq!(
        result.blocks.len(),
        1,
        "Agent <agent@example.test> is not Agent <user@tine.invalid>"
    );
    let result = f.read(changed);
    assert!(!result.identity_known);
    assert_eq!(result.blocks.len(), 1);
}

#[test]
fn seen_me_is_exactly_the_identity_tine_commits_as() {
    // Each row: repo name, repo email, Your name. The writer's own commit
    // never counts; another unconfigured Tine (same placeholder email,
    // another name) does, unless both share the fixed fallback.
    for (name, email, yours) in [
        ("Me", "me@example.test", ""),
        ("", "", "Ada"),
        ("", "me@example.test", "Ada"),
        ("Me", "", "Ada"),
        ("", "", ""),
    ] {
        let f = Fixture::new();
        f.repo.config().unwrap().set_str("user.name", name).unwrap();
        f.repo
            .config()
            .unwrap()
            .set_str("user.email", email)
            .unwrap();
        f.commit("pages/p.md", Some(BASE), "Me");
        f.start();
        let writer = crate::git_identity::user_identity(&f.repo, yours);
        f.commit_as("pages/p.md", OTHER, &writer.signature());
        let read = changes(
            &f.data,
            &first_key(&f.root),
            &f.root,
            "p",
            "pages/p.md",
            OTHER,
            yours,
        )
        .unwrap();
        assert!(
            read.blocks.is_empty(),
            "{name:?}/{email:?}/{yours:?}: own commit"
        );
        assert!(read.removed.is_empty());
        assert_eq!(
            read.identity_known,
            !(name.is_empty() && email.is_empty() && yours.is_empty())
        );
        let stranger = git2::Signature::now("Bob", "user@tine.invalid").unwrap();
        let next = "- anchor\n- bob's content\n  id:: stable\n";
        f.commit_as("pages/p.md", next, &stranger);
        let read = changes(
            &f.data,
            &first_key(&f.root),
            &f.root,
            "p",
            "pages/p.md",
            next,
            yours,
        )
        .unwrap();
        assert_eq!(
            read.blocks.len(),
            1,
            "{name:?}/{email:?}/{yours:?}: Bob counts"
        );
    }
}

#[test]
fn seen_rename_commit_attribution_decides_new_path() {
    // A page with no record inherits the graph baseline; whoever committed
    // the rename (the creation at the new path) owns its blocks.
    for (who, shown) in [("Me", 0), ("Agent", 2)] {
        let f = Fixture::new();
        f.commit("pages/p.md", Some("- one\n- two\n"), "Me");
        f.start();
        mark(
            &f.data,
            &first_key(&f.root),
            &f.root,
            Some(("p", "pages/p.md")),
        )
        .unwrap();
        f.rename("pages/p.md", "pages/q.md", who);
        let read = changes(
            &f.data,
            &first_key(&f.root),
            &f.root,
            "q",
            "pages/q.md",
            "- one\n- two\n",
            "",
        )
        .unwrap();
        assert_eq!(read.blocks.len(), shown, "renamed by {who}");
        assert!(read.removed.is_empty());
    }
}

#[test]
fn seen_forget_page_drops_only_that_page_and_writes_nothing_otherwise() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Agent");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    // A mark needs the page on disk (an uncommitted new page is enough).
    fs::write(f.root.join("pages/q.md"), "- q\n").unwrap();
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("q", "pages/q.md")),
    )
    .unwrap();
    assert!(f.read(OTHER).blocks.is_empty());
    let path = record_path(&f.data, &first_key(&f.root));
    forget_page(&f.data, &first_key(&f.root), &f.root, Some("p"), None).unwrap();
    let record = load(&path).unwrap();
    assert!(!record.pages.contains_key("p"));
    assert!(record.pages.contains_key("q"));
    assert_eq!(f.read(OTHER).blocks.len(), 1, "back on the graph baseline");
    let bytes = fs::read(&path).unwrap();
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    forget_page(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some("p"),
        Some("pages/p.md"),
    )
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), stamp);
    forget_page(
        &f.data,
        &first_key(&f.root),
        &f.root,
        None,
        Some("pages/q.md"),
    )
    .unwrap();
    assert!(load(&path).unwrap().pages.is_empty());
    forget(&f.data, &first_key(&f.root), &f.root).unwrap();
    forget_page(&f.data, &first_key(&f.root), &f.root, Some("p"), None).unwrap();
    assert!(!path.exists(), "no record is not created");
    assert!(forget_page(
        &f.root.join("app-data"),
        &first_key(&f.root),
        &f.root,
        Some("p"),
        None
    )
    .is_err());
}

/// An upper-case `.ORG` page is Org, as the store reads it.
#[test]
fn seen_reads_an_upper_case_org_extension_as_org() {
    let f = Fixture::new();
    seen_org_properties(&f, "pages/Notes.ORG");
}

fn seen_org_properties(f: &Fixture, path: &str) {
    let base = "* heading\n:PROPERTIES:\n:id: stable\n:END:\n";
    f.commit(path, Some(base), "Me");
    f.start();
    let fold = "* heading\n:PROPERTIES:\n:id: stable\n:collapsed: true\n:END:\n";
    f.commit(path, Some(fold), "Agent");
    let read =
        |text: &str| changes(&f.data, &first_key(&f.root), &f.root, "org", path, text, "").unwrap();
    assert!(read(fold).blocks.is_empty());
    let changed = "* heading\n:PROPERTIES:\n:id: stable\n:status: done\n:END:\n";
    f.commit(path, Some(changed), "Agent");
    assert_eq!(read(changed).blocks.len(), 1);
}

#[test]
fn seen_org_properties_and_literal_fold_text() {
    let f = Fixture::new();
    seen_org_properties(&f, "pages/p.org");
    let literal_before = "- ```\n  collapsed:: false\n  ```\n  id:: literal\n";
    f.commit("pages/p.md", Some(literal_before), "Me");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    let literal_after = "- ```\n  collapsed:: true\n  ```\n  id:: literal\n";
    f.commit("pages/p.md", Some(literal_after), "Agent");
    assert_eq!(
        f.read(literal_after).blocks.len(),
        1,
        "literal collapsed text counts"
    );
}

#[test]
fn seen_nested_graph_detached_head_and_app_data_containment() {
    let f = Fixture::new();
    fs::create_dir_all(f.root.join("Notes [work]/pages")).unwrap();
    let nested = f.root.join("Notes [work]");
    f.commit("Notes [work]/pages/p.md", Some(BASE), "Me");
    initialize(&f.data, &first_key(&nested), &nested).unwrap();
    let tip = f.commit("Notes [work]/pages/p.md", Some(OTHER), "Agent");
    f.repo.set_head_detached(tip).unwrap();
    let result = changes(
        &f.data,
        &first_key(&nested),
        &nested,
        "p",
        "pages/p.md",
        OTHER,
        "",
    )
    .unwrap();
    assert_eq!(result.blocks.len(), 1);
    assert!(initialize(&nested.join("app-data"), &first_key(&nested), &nested).is_err());
    assert!(mark(&nested.join("app-data"), &first_key(&nested), &nested, None).is_err());
    assert!(forget(&nested.join("app-data"), &first_key(&nested), &nested).is_err());
    assert!(!nested.join("app-data").exists());
}

#[test]
fn seen_removed_text_is_the_last_body_before_deletion_and_own_removals_do_not_count() {
    let f = Fixture::new();
    let base = "- anchor\n- original\n  id:: removed\n";
    f.commit("pages/p.md", Some(base), "Me");
    f.start();
    f.commit(
        "pages/p.md",
        Some("- anchor\n- edited before removal\n  id:: removed\n"),
        "Agent",
    );
    f.commit("pages/p.md", Some("- anchor\n"), "Agent");
    assert_eq!(
        f.read("- anchor\n").removed[0].text,
        "edited before removal\nid:: removed"
    );
    f.commit("pages/p.md", Some(base), "Me");
    f.commit("pages/p.md", Some("- anchor\n"), "Me");
    assert!(
        f.read("- anchor\n").removed.is_empty(),
        "restored then deleted by me"
    );
    mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
    f.commit("pages/p.md", Some(base), "Agent");
    mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
    f.commit("pages/p.md", Some("- anchor\n"), "Me");
    assert!(f.read("- anchor\n").removed.is_empty());
}

#[test]
fn seen_unit_cost_per_tracked_page() {
    let mut record = fresh(Some(Oid::from_str(&"a".repeat(40)).unwrap()));
    let empty = serde_json::to_vec(&record).unwrap().len();
    for i in 0..60 {
        record.pages.insert(
            format!("page-{i:03}"),
            PageRecord {
                path: format!("pages/page-{i:03}.md"),
                seen_commit: Some("b".repeat(40)),
                seen_at: now(),
            },
        );
    }
    let sixty = serde_json::to_vec(&record).unwrap().len();
    record.pages.retain(|key, _| key == "page-000");
    let one = serde_json::to_vec(&record).unwrap().len();
    eprintln!("seen unit cost: graph envelope {empty} B; one tracked page {one} B total; 60 tracked pages {sixty} B total; {} B per additional page including separator; 0 bytes/files per edit; 0 transport", (sixty-one)/59);
    assert_eq!((sixty - one) % 59, 0);
}

#[test]
fn seen_per_open_cost_600_blocks_20_commits() {
    let f = Fixture::new();
    let text = |revision: usize| {
        (0..600)
            .map(|i| {
                format!(
                    "- block {i} revision {}\n  id:: block-{i}\n",
                    if i == 300 { revision } else { 0 }
                )
            })
            .collect::<String>()
    };
    f.commit("pages/p.md", Some(&text(0)), "Me");
    f.start();
    for i in 1..=20 {
        f.commit("pages/p.md", Some(&text(i)), "Agent");
    }
    let current = text(20);
    let mut samples = Vec::new();
    for _ in 0..11 {
        let started = std::time::Instant::now();
        let result = f.read(&current);
        samples.push(started.elapsed());
        assert_eq!(result.blocks.len(), 1);
    }
    samples.sort();
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    let size = fs::metadata(record_path(&f.data, &first_key(&f.root)))
        .unwrap()
        .len();
    eprintln!("seen 600 blocks / 20 commits: median {:?}, min {:?}; one-page record {size} B; 0 bytes/edit", samples[5], samples[0]);
}

/// The round-1 algorithm, kept as the oracle for the faster one: parse every
/// snapshot, align every consecutive pair over whole pages (no trim), and
/// follow owners and removals forward. `snapshots[0]` is the baseline,
/// `other[i]` says step `i` was someone else's.
fn reference(
    snapshots: &[String],
    other: &[bool],
    current_text: &str,
) -> (
    Vec<(BlockPath, Option<String>)>,
    Vec<(BlockPath, String, Option<BlockPath>, Option<BlockPath>)>,
) {
    fn full_align(old: &[DocBlock], new: &[DocBlock]) -> Alignment {
        fn walk(
            rows: &[DiffRow],
            old: &[DocBlock],
            new: &[DocBlock],
            op: &[usize],
            np: &[usize],
            out: &mut Alignment,
        ) {
            let (mut oi, mut ni) = (0, 0);
            for row in rows {
                let mut a = op.to_vec();
                a.push(oi);
                let mut b = np.to_vec();
                b.push(ni);
                match (&row.theirs, &row.mine) {
                    (Some(_), Some(_)) => {
                        if old[oi].raw() != new[ni].raw() {
                            out.changed.insert(b.clone());
                        }
                        if row.children.is_empty() && old[oi] == new[ni] {
                            equal(&old[oi], a, b, out);
                        } else {
                            out.pairs.insert(a.clone(), b.clone());
                            walk(
                                &row.children,
                                &old[oi].children,
                                &new[ni].children,
                                &a,
                                &b,
                                out,
                            );
                        }
                        oi += 1;
                        ni += 1;
                    }
                    (Some(_), None) => {
                        out.removed.insert(a.clone());
                        each(&old[oi].children, &a, &mut |p| {
                            out.removed.insert(p);
                        });
                        oi += 1;
                    }
                    (None, Some(_)) => {
                        out.changed.insert(b.clone());
                        each(&new[ni].children, &b, &mut |p| {
                            out.changed.insert(p);
                        });
                        ni += 1;
                    }
                    _ => {}
                }
            }
        }
        let mut out = Alignment::default();
        walk(&diff_blocks(new, old), old, new, &[], &[], &mut out);
        out
    }
    let doc = |text: &str| {
        let (mut d, _) = tine_text::doc::parse_page(Format::Md, text, false);
        normalize(&mut d.roots, false);
        d
    };
    let old = doc(&snapshots[0]);
    let latest = doc(snapshots.last().unwrap());
    let net = full_align(&old.roots, &latest.roots);
    let mut owners = HashMap::<BlockPath, bool>::new();
    let mut origins = HashMap::<BlockPath, BlockPath>::new();
    let mut deletions = HashMap::<BlockPath, (bool, String)>::new();
    each(&old.roots, &[], &mut |p| {
        origins.insert(p.clone(), p);
    });
    let mut previous = doc(&snapshots[0]);
    for i in 1..snapshots.len() {
        let next = doc(&snapshots[i]);
        let step = full_align(&previous.roots, &next.roots);
        for deleted in &step.removed {
            if let Some(origin) = origins.get(deleted) {
                deletions.insert(
                    origin.clone(),
                    (other[i], block_at(&previous.roots, deleted).raw().into()),
                );
            }
        }
        owners = step
            .pairs
            .iter()
            .filter_map(|(a, b)| owners.get(a).map(|v| (b.clone(), *v)))
            .collect();
        origins = step
            .pairs
            .iter()
            .filter_map(|(a, b)| origins.get(a).map(|v| (b.clone(), v.clone())))
            .collect();
        if step.changed.iter().any(|p| !origins.contains_key(p)) {
            let mut used: HashSet<_> = origins.values().cloned().collect();
            for (base_path, next_path) in full_align(&old.roots, &next.roots).pairs {
                if !origins.contains_key(&next_path) && used.insert(base_path.clone()) {
                    origins.insert(next_path, base_path);
                }
            }
        }
        for changed in step.changed {
            owners.insert(changed, other[i]);
        }
        previous = next;
    }
    let current = doc(current_text);
    let working = full_align(&latest.roots, &current.roots);
    let mut blocks = Vec::new();
    for path in &net.changed {
        if !owners.get(path).copied().unwrap_or(false) {
            continue;
        }
        if let Some(mapped) = working
            .pairs
            .get(path)
            .filter(|p| !working.changed.contains(*p))
        {
            blocks.push((
                mapped.clone(),
                block_at(&current.roots, mapped).property("id"),
            ));
        }
    }
    let mapped = |p: &BlockPath| net.pairs.get(p).and_then(|p| working.pairs.get(p)).cloned();
    let mut removed = Vec::new();
    for path in &net.removed {
        if !deletions.get(path).is_some_and(|(other, _)| *other) {
            continue;
        }
        let mut parent = path[..path.len() - 1].to_vec();
        let mut slot = *path.last().unwrap();
        while !parent.is_empty() && mapped(&parent).is_none() {
            slot = parent.pop().unwrap();
        }
        let previous_sibling = (0..slot).rev().find_map(|i| {
            let mut p = parent.clone();
            p.push(i);
            mapped(&p)
        });
        let parent_path = if parent.is_empty() {
            None
        } else {
            mapped(&parent)
        };
        removed.push((
            path.clone(),
            deletions[path].1.clone(),
            parent_path,
            previous_sibling,
        ));
    }
    blocks.sort();
    removed.sort();
    (blocks, removed)
}

/// A small deterministic generator (no extra dependency).
struct Rng(u64);
impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// A page as (depth, body) rows; children follow their parent at depth + 1.
fn render(rows: &[(usize, String)]) -> String {
    rows.iter()
        .map(|(depth, body)| {
            let indent = "\t".repeat(*depth);
            let mut lines = body.lines();
            let mut out = format!("{indent}- {}\n", lines.next().unwrap_or(""));
            for line in lines {
                out.push_str(&format!("{indent}  {line}\n"));
            }
            out
        })
        .collect()
}

/// Read the page through the fast path (with an unsaved local edit one
/// time in three) and compare it with [`reference`]: (marks, removals).
fn assert_matches_reference(
    f: &Fixture,
    snapshots: &[String],
    other: &[bool],
    rng: &mut Rng,
    case: usize,
) -> (usize, usize) {
    let tip = snapshots.last().unwrap().clone();
    let local = if rng.next(3) == 0 {
        format!("- local first\n{tip}")
    } else {
        tip.clone()
    };
    let fast = f.read(&local);
    let blocks: Vec<_> = fast
        .blocks
        .iter()
        .map(|b| (b.block_path.clone(), b.persisted_id.clone()))
        .collect();
    let removed: Vec<_> = fast
        .removed
        .iter()
        .map(|r| {
            (
                r.baseline_block_path.clone(),
                r.text.clone(),
                r.parent_path.clone(),
                r.previous_sibling_path.clone(),
            )
        })
        .collect();
    let (want_blocks, want_removed) = reference(snapshots, other, &local);
    assert_eq!(blocks, want_blocks, "case {case}: blocks\n{snapshots:#?}");
    assert_eq!(
        removed, want_removed,
        "case {case}: removed\n{snapshots:#?}"
    );
    (blocks.len(), removed.len())
}

#[test]
fn seen_fast_attribution_equals_the_round_one_algorithm() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut fresh = 0usize;
    let mut compared = 0usize;
    let mut removals = 0usize;
    for case in 0..120 {
        let f = Fixture::new();
        let mut rows: Vec<(usize, String)> = Vec::new();
        // Every thirtieth page is large enough for sync_diff's patience branch.
        let size = if case % 30 == 0 {
            520 + rng.next(40)
        } else {
            5 + rng.next(30)
        };
        for _ in 0..size {
            fresh += 1;
            let depth = if rows.is_empty() {
                0
            } else {
                rng.next(rows.last().unwrap().0 + 2).min(2)
            };
            let body = match rng.next(4) {
                0 => format!("block {fresh}"),
                1 => format!("block {fresh} text\nid:: id-{fresh}"),
                2 => format!("TODO task {fresh}"),
                _ => format!("note {fresh}\nstatus:: open"),
            };
            rows.push((depth, body));
        }
        let mut snapshots = vec![render(&rows)];
        let mut other = vec![false];
        f.commit("pages/p.md", Some(&snapshots[0]), "Me");
        f.start();
        for _ in 0..(1 + rng.next(8)) {
            let edits = 1 + rng.next(3);
            for _ in 0..edits {
                if rows.is_empty() {
                    rows.push((0, "seed".into()));
                }
                let at = rng.next(rows.len());
                match rng.next(6) {
                    0 | 1 => {
                        rows[at].1 = format!(
                            "{} edited {}",
                            rows[at].1.lines().next().unwrap(),
                            rng.next(1000)
                        ) + &rows[at]
                            .1
                            .lines()
                            .skip(1)
                            .map(|l| format!("\n{l}"))
                            .collect::<String>()
                    }
                    2 => {
                        fresh += 1;
                        let depth = rows[at].0;
                        rows.insert(at + 1, (depth, format!("added {fresh}")));
                    }
                    3 => {
                        // Remove a block and its children.
                        let depth = rows[at].0;
                        let end = (at + 1..rows.len())
                            .find(|&i| rows[i].0 <= depth)
                            .unwrap_or(rows.len());
                        rows.drain(at..end);
                    }
                    4 => rows[at].1.push_str("\ncollapsed:: true"),
                    _ => {
                        if rows.len() > 1
                            && at > 0
                            && rows[at].0 > 0
                            && rows[at].0 == rows[at - 1].0 + 1
                        {
                            rows[at].0 -= 1; // outdent a first child
                        }
                    }
                }
            }
            let text = render(&rows);
            if &text == snapshots.last().unwrap() {
                continue;
            }
            let by_other = rng.next(2) == 0;
            f.commit(
                "pages/p.md",
                Some(&text),
                if by_other { "Agent" } else { "Me" },
            );
            snapshots.push(text);
            other.push(by_other);
        }
        let (marks, gone) = assert_matches_reference(&f, &snapshots, &other, &mut rng, case);
        compared += marks;
        removals += gone;
    }
    assert!(
        compared > 40 && removals > 10,
        "marks {compared}, removals {removals}"
    );
}

/// Where the subtree rooted at `at` ends (exclusive).
fn subtree_end(rows: &[(usize, String)], at: usize) -> usize {
    (at + 1..rows.len())
        .find(|&i| rows[i].0 <= rows[at].0)
        .unwrap_or(rows.len())
}

/// The shapes the end-trimming could get wrong: sibling reorders, moves
/// across parents, duplicate bodies, duplicate and missing ids. Each history
/// is compared with the untrimmed round-1 algorithm.
#[test]
fn seen_fast_attribution_equals_round_one_under_reorders_moves_and_duplicate_ids() {
    let mut rng = Rng(0x2545_f491_4f6c_dd1d);
    let mut fresh = 0usize;
    let (mut compared, mut removals, mut cases) = (0usize, 0usize, 0usize);
    let (mut reorders, mut moves, mut duplicates, mut stripped) = (0usize, 0, 0, 0);
    for case in 0..400 {
        let f = Fixture::new();
        let mut rows: Vec<(usize, String)> = Vec::new();
        // Every fiftieth page is large enough for sync_diff's patience branch.
        let size = if case % 50 == 0 {
            520 + rng.next(40)
        } else {
            4 + rng.next(30)
        };
        for _ in 0..size {
            fresh += 1;
            let depth = if rows.is_empty() {
                0
            } else {
                rng.next(rows.last().unwrap().0 + 2).min(2)
            };
            // A small shared vocabulary makes duplicate bodies and ids common.
            let body = match rng.next(6) {
                0 => format!("block {fresh}"),
                1 => format!("block {fresh} text\nid:: id-{fresh}"),
                2 => format!("TODO same {}", rng.next(4)),
                3 => format!("dup {}\nid:: id-shared-{}", rng.next(3), rng.next(3)),
                4 => "same".to_owned(),
                _ => format!("note {fresh}\nstatus:: open"),
            };
            rows.push((depth, body));
        }
        let mut snapshots = vec![render(&rows)];
        let mut other = vec![false];
        f.commit("pages/p.md", Some(&snapshots[0]), "Me");
        f.start();
        for _ in 0..(1 + rng.next(8)) {
            for _ in 0..(1 + rng.next(3)) {
                if rows.is_empty() {
                    rows.push((0, "seed".into()));
                }
                let at = rng.next(rows.len());
                match rng.next(9) {
                    0 => {
                        let first = rows[at].1.lines().next().unwrap().to_owned();
                        let rest: String = rows[at]
                            .1
                            .lines()
                            .skip(1)
                            .map(|l| format!("\n{l}"))
                            .collect();
                        rows[at].1 = format!("{first} edited {}{rest}", rng.next(1000));
                    }
                    1 => {
                        // Swap the subtree at `at` with its next sibling's.
                        let end = subtree_end(&rows, at);
                        if end < rows.len() && rows[end].0 == rows[at].0 {
                            let next_end = subtree_end(&rows, end);
                            let second: Vec<_> = rows.drain(end..next_end).collect();
                            for (k, row) in second.into_iter().enumerate() {
                                rows.insert(at + k, row);
                            }
                            reorders += 1;
                        }
                    }
                    2 => {
                        // Move a subtree under another parent (or to the top).
                        let end = subtree_end(&rows, at);
                        let mut moved: Vec<_> = rows.drain(at..end).collect();
                        let root = moved[0].0;
                        let (pos, depth) = if rows.is_empty() || rng.next(4) == 0 {
                            (0, 0)
                        } else {
                            let j = rng.next(rows.len());
                            (subtree_end(&rows, j), rows[j].0 + rng.next(2))
                        };
                        for row in &mut moved {
                            row.0 = row.0 - root + depth;
                        }
                        for (k, row) in moved.into_iter().enumerate() {
                            rows.insert(pos + k, row);
                        }
                        moves += 1;
                    }
                    3 => {
                        // Copy another block's body: duplicate content and ids.
                        let from = rng.next(rows.len());
                        rows[at].1 = rows[from].1.clone();
                        duplicates += 1;
                    }
                    4 => {
                        // Drop the id (a missing id), or borrow another block's.
                        if rows[at].1.contains("\nid:: ") {
                            rows[at].1 = rows[at]
                                .1
                                .lines()
                                .filter(|l| !l.starts_with("id:: "))
                                .collect::<Vec<_>>()
                                .join("\n");
                            stripped += 1;
                        } else if let Some(id) = rows
                            .iter()
                            .flat_map(|r| r.1.lines())
                            .find(|l| l.starts_with("id:: "))
                            .map(str::to_owned)
                        {
                            rows[at].1.push_str(&format!("\n{id}"));
                            duplicates += 1;
                        }
                    }
                    5 => {
                        fresh += 1;
                        let body = if rng.next(2) == 0 {
                            "same".to_owned()
                        } else {
                            format!("added {fresh}")
                        };
                        let depth = rows[at].0;
                        rows.insert(subtree_end(&rows, at), (depth, body));
                    }
                    6 => {
                        let end = subtree_end(&rows, at);
                        rows.drain(at..end);
                    }
                    7 => rows[at].1.push_str("\ncollapsed:: true"),
                    _ => {
                        // Swap two adjacent same-depth leaves anywhere.
                        if at + 1 < rows.len() && rows[at].0 == rows[at + 1].0 {
                            rows.swap(at, at + 1);
                            reorders += 1;
                        }
                    }
                }
            }
            let text = render(&rows);
            if &text == snapshots.last().unwrap() {
                continue;
            }
            let by_other = rng.next(2) == 0;
            f.commit(
                "pages/p.md",
                Some(&text),
                if by_other { "Agent" } else { "Me" },
            );
            snapshots.push(text);
            other.push(by_other);
        }
        let (marks, gone) = assert_matches_reference(&f, &snapshots, &other, &mut rng, case);
        compared += marks;
        removals += gone;
        cases += 1;
    }
    eprintln!(
        "seen differential: {cases} histories, {compared} marks, {removals} removals; \
         {reorders} reorders, {moves} moves, {duplicates} duplicates, {stripped} ids dropped"
    );
    assert!(
        compared > 200 && removals > 40 && reorders > 100 && moves > 100 && duplicates > 100,
        "coverage: marks {compared}, removals {removals}, reorders {reorders}, moves {moves}, duplicates {duplicates}"
    );
}

/// The same 600-block / 20-commit page, in the two slower shapes: an unsaved
/// local edit (one more parse and alignment), and a removal by another
/// author (the forward lineage pass parses every touching snapshot).
#[test]
fn seen_per_open_cost_with_local_edit_and_removal() {
    let f = Fixture::new();
    let text = |revision: usize, removed: bool| {
        (0..600)
            .filter(|&i| !(removed && i == 450))
            .map(|i| {
                format!(
                    "- block {i} revision {}\n  id:: block-{i}\n",
                    if i == 300 { revision } else { 0 }
                )
            })
            .collect::<String>()
    };
    f.commit("pages/p.md", Some(&text(0, false)), "Me");
    f.start();
    for i in 1..=20 {
        f.commit("pages/p.md", Some(&text(i, i >= 10)), "Agent");
    }
    let measure = |current: &str, blocks: usize, removed: usize| {
        let mut samples = Vec::new();
        for _ in 0..11 {
            let started = std::time::Instant::now();
            let result = f.read(current);
            samples.push(started.elapsed());
            assert_eq!(
                (result.blocks.len(), result.removed.len()),
                (blocks, removed)
            );
        }
        samples.sort();
        samples[5]
    };
    let head = text(20, true);
    let removal = measure(&head, 1, 1);
    let local = measure(&format!("- unsaved\n{head}"), 1, 1);
    eprintln!("seen 600 blocks / 20 commits with a removal: median {removal:?}; plus an unsaved local edit: median {local:?}");
}

/// A page shaped like real ones: repeated root bodies (empty bullets, `---`,
/// the same TODO line), nested children, some ids and properties; 600
/// blocks, then 20 commits by another author that each edit or add a block
/// or two. Returns the page history (snapshots) for the cost test.
fn real_shaped_history(rng: &mut Rng) -> Vec<String> {
    let mut rows: Vec<(usize, String)> = Vec::new();
    for i in 0..600 {
        let depth = if rows.is_empty() {
            0
        } else {
            [0, 0, 0, 1, 1, 2][rng.next(6)].min(rows.last().unwrap().0 + 1)
        };
        let body = match rng.next(20) {
            0 | 1 => String::new(),
            2 => "---".to_owned(),
            3 => "TODO review".to_owned(),
            4 => format!("[[Meeting]] notes {i}\nid:: 6720{i:04}-aaaa-bbbb-cccc-000000000000"),
            5 => format!("status:: open\ntopic {i}"),
            _ => format!("Some ordinary text about thing {i}, with a [[link]] or two"),
        };
        rows.push((depth, body));
    }
    let mut snapshots = vec![render(&rows)];
    for c in 0..20 {
        for _ in 0..(1 + rng.next(2)) {
            let at = rng.next(rows.len());
            match rng.next(4) {
                0 => rows.insert(at, (rows[at].0, String::new())),
                1 => rows.insert(at, (rows[at].0, format!("agent added {c}"))),
                _ => rows[at].1.push_str(&format!(" (agent edit {c})")),
            }
        }
        snapshots.push(render(&rows));
    }
    snapshots
}

#[test]
fn seen_per_open_cost_real_shaped_page() {
    let mut rng = Rng(0x51ed_270b_27a4_3c2d);
    let snapshots = real_shaped_history(&mut rng);
    let f = Fixture::new();
    f.commit("pages/p.md", Some(&snapshots[0]), "Me");
    f.start();
    for text in &snapshots[1..] {
        f.commit("pages/p.md", Some(text), "Agent");
    }
    let current = snapshots.last().unwrap().clone();
    let mut other = vec![false];
    other.extend([true; 20]);
    let mut samples = Vec::new();
    for _ in 0..11 {
        let started = std::time::Instant::now();
        let result = f.read(&current);
        samples.push(started.elapsed());
        assert!(!result.blocks.is_empty());
    }
    samples.sort();
    let (want, _) = reference(&snapshots, &other, &current);
    let got: Vec<_> = f
        .read(&current)
        .blocks
        .iter()
        .map(|b| (b.block_path.clone(), b.persisted_id.clone()))
        .collect();
    assert_eq!(got, want);
    eprintln!(
        "seen real-shaped 600 blocks / 20 commits: median {:?}, min {:?}",
        samples[5], samples[0]
    );
}

const RUN_1: &str = "- anchor\n- run edit one\n  id:: stable\n- removed content\n";
const RUN_2: &str = "- anchor\n- run edit one\n  id:: stable\n- removed content\n- run added two\n";
const RUN_3: &str = "- anchor\n- run edit one\n  id:: stable\n- run added two\n- run added three\n";

fn bodies(result: &SeenChanges, text: &str) -> Vec<String> {
    let (doc, _) = tine_text::doc::parse_page(Format::Md, text, false);
    result
        .blocks
        .iter()
        .map(|b| block_at(&doc.roots, &b.block_path).raw().to_owned())
        .collect()
}

/// R1: the user leaves the page mid-run (the mark lands on a run commit),
/// then the run is squashed: the baseline commit still exists but is off the
/// branch. The run's changes show, from the merge base (over-reported,
/// never hidden), and the result says so.
#[test]
fn seen_mid_run_leave_then_squash_still_shows_the_runs_changes() {
    let f = Fixture::new();
    let base = f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(RUN_1), "Agent");
    f.commit("pages/p.md", Some(RUN_2), "Agent");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    let r3 = f.commit("pages/p.md", Some(RUN_3), "Agent");
    assert_eq!(bodies(&f.read(RUN_3), RUN_3), ["run added three"]);
    let squash = f.rewrite(r3, &[base], "Agent");
    let result = f.read(RUN_3);
    assert!(result.available, "{:?}", result.reason);
    assert!(result.reason.as_deref().unwrap().contains("rewritten"));
    assert_eq!(result.baseline_commit, Some(base.to_string()));
    assert_eq!(
        bodies(&result, RUN_3),
        [
            "run edit one\nid:: stable",
            "run added two",
            "run added three"
        ]
    );
    assert_eq!(result.removed.len(), 1, "the run's removal shows too");
    // Leaving again moves the mark onto the squash: nothing is new then.
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    let after = f.read(RUN_3);
    assert!(after.blocks.is_empty() && after.reason.is_none());
    assert_eq!(after.head_commit, Some(squash.to_string()));
}

/// R1: "Mark graph seen" mid-run moves the first-open baseline onto a run
/// commit; after the squash every never-left page still shows the run.
/// An amend of the marked commit is the same case.
#[test]
fn seen_mark_graph_mid_run_then_squash_or_amend() {
    let f = Fixture::new();
    let base = f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(RUN_1), "Agent");
    mark(&f.data, &first_key(&f.root), &f.root, None).unwrap();
    let r2 = f.commit("pages/p.md", Some(RUN_2), "Agent");
    f.rewrite(r2, &[base], "Agent");
    let result = f.read(RUN_2);
    assert!(result.reason.as_deref().unwrap().contains("rewritten"));
    assert_eq!(
        bodies(&result, RUN_2),
        ["run edit one\nid:: stable", "run added two"]
    );

    // Amend: the marked commit is replaced by one with the same parent.
    let f = Fixture::new();
    let base = f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    let x = f.commit("pages/p.md", Some(RUN_1), "Agent");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    fs::write(f.root.join("pages/p.md"), RUN_2).unwrap();
    let mut index = f.repo.index().unwrap();
    index.add_path(Path::new("pages/p.md")).unwrap();
    index.write().unwrap();
    let amended_tree = index.write_tree().unwrap();
    let sig = git2::Signature::now("Agent", "agent@example.test").unwrap();
    let amended = f
        .repo
        .find_commit(x)
        .unwrap()
        .amend(
            None,
            Some(&sig),
            Some(&sig),
            None,
            None,
            Some(&f.repo.find_tree(amended_tree).unwrap()),
        )
        .unwrap();
    f.repo.set_head_detached(amended).unwrap();
    let result = f.read(RUN_2);
    assert_eq!(result.baseline_commit, Some(base.to_string()));
    assert_eq!(
        bodies(&result, RUN_2),
        ["run edit one\nid:: stable", "run added two"]
    );
}

/// R1: a page baseline sharing no history with the branch falls back to the
/// graph's first-open baseline; with neither, or a pruned baseline object
/// and no other, the page is unavailable with a reason (never an error).
#[test]
fn seen_unrelated_or_pruned_baseline_uses_first_open_else_unavailable() {
    let f = Fixture::new();
    let base = f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    let tip = f.commit("pages/p.md", Some(OTHER), "Agent");
    // The page's mark lands on an unrelated (orphan) history.
    f.rewrite(tip, &[], "Me");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    f.repo.set_head_detached(tip).unwrap();
    let result = f.read(OTHER);
    assert!(result.available);
    assert!(result.reason.as_deref().unwrap().contains("first-open"));
    assert_eq!(result.baseline_commit, Some(base.to_string()));
    assert_eq!(result.blocks.len(), 1);

    // A well-formed baseline whose object is gone (pruned after a squash).
    let path = record_path(&f.data, &first_key(&f.root));
    let mut record = load(&path).unwrap();
    record.pages.get_mut("p").unwrap().seen_commit = Some("1".repeat(40));
    save(&path, &record).unwrap();
    let result = f.read(OTHER);
    assert!(result.reason.as_deref().unwrap().contains("first-open"));
    assert_eq!(result.blocks.len(), 1);

    // Neither shares history with the branch.
    record.first_open_commit = Some("1".repeat(40));
    save(&path, &record).unwrap();
    let result = f.read(OTHER);
    assert!(!result.available);
    assert!(result
        .reason
        .unwrap()
        .contains("not in this branch's history"));
    record.pages.clear();
    save(&path, &record).unwrap();
    assert!(!f.read(OTHER).available);
}

/// R1: a baseline merged in from a side branch is an ancestor of HEAD but
/// not on its first-parent line: the walk falls back to the fork point.
#[test]
fn seen_baseline_on_a_merged_side_branch_falls_back_to_the_fork_point() {
    let f = Fixture::new();
    let fork = f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    let side = f.commit("pages/p.md", Some(RUN_1), "Agent");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    // The main line moves on from the fork; the merge takes the side branch.
    let main = f.rewrite(fork, &[fork], "Me");
    let merge = f.rewrite(side, &[main, side], "Me");
    f.repo.set_head_detached(merge).unwrap();
    f.commit("pages/p.md", Some(RUN_2), "Agent");
    let result = f.read(RUN_2);
    assert!(result.available);
    assert!(result.reason.is_some());
    // The merge base of the side commit and HEAD.
    assert_eq!(result.baseline_commit, Some(fork.to_string()));
    // The merge is mine (ADR 0079 first-parent rule); the last commit is
    // the agent's.
    assert_eq!(bodies(&result, RUN_2), ["run added two"]);
}

/// R2: the walk is bounded in total, touching commits or not. Past the
/// bound the open shows the unattributed net diff and says so.
#[test]
fn seen_walk_bound_counts_non_touching_commits_then_unattributed() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Me");
    for i in 0..WALK_LIMIT - 2 {
        f.commit("pages/other.md", Some(&format!("- {i}\n")), "Agent");
    }
    // Within the bound: attributed, and the own edit is not a change.
    let result = f.read(OTHER);
    assert!(!result.unattributed && result.reason.is_none());
    assert!(result.blocks.is_empty());
    f.commit("pages/other.md", Some("- one more\n"), "Agent");
    f.commit("pages/other.md", Some("- and another\n"), "Agent");
    let result = f.read(OTHER);
    assert!(result.unattributed);
    assert!(result.reason.as_deref().unwrap().contains("too long"));
    assert_eq!(result.blocks.len(), 1, "every author counts past the bound");
}

/// F3: a page version in history that is not UTF-8 makes that open
/// unavailable with a reason, not a command error.
#[test]
fn seen_non_utf8_history_is_unavailable_not_an_error() {
    let f = Fixture::new();
    fs::write(f.root.join("pages/p.md"), b"- caf\xe9\n").unwrap();
    let mut index = f.repo.index().unwrap();
    index.add_path(Path::new("pages/p.md")).unwrap();
    index.write().unwrap();
    let tree = f.repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("Me", "me@example.test").unwrap();
    f.repo
        .commit(Some("HEAD"), &sig, &sig, "latin-1", &tree, &[])
        .unwrap();
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Agent");
    let result = f.read(OTHER);
    assert!(!result.available);
    assert!(result.reason.unwrap().contains("not UTF-8"));
}

/// F6: Tine's own rename (or delete) drops the page's entry; the leave mark
/// that follows names the old path, which is gone from disk, and must not
/// re-create the entry for a page later created there.
#[test]
fn seen_leave_mark_after_a_rename_does_not_recreate_the_entry() {
    let f = Fixture::new();
    f.commit("pages/p.md", Some(BASE), "Me");
    f.start();
    f.commit("pages/p.md", Some(OTHER), "Agent");
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    let path = record_path(&f.data, &first_key(&f.root));
    assert!(load(&path).unwrap().pages.contains_key("p"));
    f.rename("pages/p.md", "pages/q.md", "Me");
    forget_page(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some("p"),
        Some("pages/p.md"),
    )
    .unwrap();
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    assert!(!load(&path).unwrap().pages.contains_key("p"));
    // A page created at the old name later starts from the graph baseline.
    f.commit("pages/p.md", Some(OTHER), "Agent");
    assert_eq!(f.read(OTHER).blocks.len(), 1);
    // Deleted on disk before the autocommit: the same.
    fs::remove_file(f.root.join("pages/p.md")).unwrap();
    mark(
        &f.data,
        &first_key(&f.root),
        &f.root,
        Some(("p", "pages/p.md")),
    )
    .unwrap();
    assert!(!load(&path).unwrap().pages.contains_key("p"));
}

/// R2 measurement (release, ignored): one open whose walk crosses a given
/// number of commits that do not touch the page, on a graph of 3000 pages
/// (each commit edits another page, so every commit has its own `pages/`
/// tree). `cargo test --release -p tine --lib seen_walk_cost -- --ignored --nocapture`.
#[test]
#[ignore]
fn seen_walk_cost_per_commit() {
    let f = Fixture::new();
    let sig = git2::Signature::now("Agent", "agent@example.test").unwrap();
    let blob = |text: &str| f.repo.blob(text.as_bytes()).unwrap();
    let mut pages = f.repo.treebuilder(None).unwrap();
    for i in 0..3000 {
        pages
            .insert(
                format!("page-{i:04}.md"),
                blob(&format!("- page {i}\n")),
                0o100644,
            )
            .unwrap();
    }
    pages.insert("p.md", blob(BASE), 0o100644).unwrap();
    let commit = |pages: &git2::TreeBuilder<'_>, parent: Option<Oid>| -> Oid {
        let mut root = f.repo.treebuilder(None).unwrap();
        root.insert("pages", pages.write().unwrap(), 0o040000)
            .unwrap();
        let tree = f.repo.find_tree(root.write().unwrap()).unwrap();
        let parents: Vec<_> = parent
            .map(|p| f.repo.find_commit(p).unwrap())
            .into_iter()
            .collect();
        f.repo
            .commit(
                None,
                &sig,
                &sig,
                "edit",
                &tree,
                &parents.iter().collect::<Vec<_>>(),
            )
            .unwrap()
    };
    let mut chain = vec![commit(&pages, None)];
    for i in 0..WALK_LIMIT + 500 {
        pages
            .insert(
                format!("page-{:04}.md", i % 3000),
                blob(&format!("- edit {i}\n")),
                0o100644,
            )
            .unwrap();
        chain.push(commit(&pages, chain.last().copied()));
    }
    f.repo.set_head_detached(*chain.last().unwrap()).unwrap();
    f.start();
    let path = record_path(&f.data, &first_key(&f.root));
    for walked in [0, 100, 250, WALK_LIMIT, WALK_LIMIT + 400] {
        let mut record = load(&path).unwrap();
        record.pages.insert(
            "p".into(),
            PageRecord {
                path: "pages/p.md".into(),
                seen_commit: Some(chain[chain.len() - 1 - walked].to_string()),
                seen_at: 0,
            },
        );
        save(&path, &record).unwrap();
        let mut samples: Vec<_> = (0..7)
            .map(|_| {
                let started = std::time::Instant::now();
                let result = f.read(BASE);
                assert!(result.blocks.is_empty());
                assert_eq!(result.unattributed, walked > WALK_LIMIT);
                started.elapsed()
            })
            .collect();
        samples.sort();
        eprintln!(
            "seen walk over {walked} non-touching commits (3000-page tree): median {:?}",
            samples[3]
        );
    }
}

/// A graph folder renamed only in case: what others changed, and bullet
/// dates, are found under the name Git has it by.
#[test]
fn seen_and_bullet_dates_find_a_graph_folder_renamed_in_case() {
    let f = Fixture::new();
    let (page, held) = ("pages/a.md", "Notes/pages/a.md");
    fs::create_dir_all(f.root.join("Notes/pages")).unwrap();
    f.commit(held, Some("- mine\n"), "Me");
    fs::rename(f.root.join("Notes"), f.root.join("notes")).unwrap();
    let graph = f.root.join("notes");
    let mut config = f.repo.config().unwrap();
    config.set_bool("core.ignorecase", true).unwrap();
    initialize(&f.data, &first_key(&graph), &graph).unwrap();
    fs::rename(&graph, f.root.join("Notes")).unwrap();
    f.commit(held, Some("- theirs\n"), "Other");
    fs::rename(f.root.join("Notes"), &graph).unwrap();
    let seen = changes(
        &f.data,
        &first_key(&graph),
        &graph,
        page,
        page,
        "- theirs\n",
        "Me",
    )
    .unwrap();
    assert_eq!(seen.blocks.len(), 1, "{seen:?}");
    let dates = last_changed::Cache::default()
        .read_page_dates(&graph, page, "- theirs\n")
        .unwrap();
    let dates = serde_json::to_string(&*dates).unwrap();
    assert!(dates.contains("\"committed\""), "{dates}");
}

/// A page renamed only in case: others' changes and bullet dates are found.
#[test]
fn seen_and_bullet_dates_find_a_page_renamed_in_case() {
    let f = Fixture::new();
    f.commit("pages/foo.md", Some("- mine\n"), "Me");
    initialize(&f.data, &first_key(&f.root), &f.root).unwrap();
    f.commit("pages/foo.md", Some("- theirs\n"), "Other");
    let mut config = f.repo.config().unwrap();
    config.set_bool("core.ignorecase", true).unwrap();
    let page = "pages/Foo.md";
    fs::rename(f.root.join("pages/foo.md"), f.root.join(page)).unwrap();
    let dates = last_changed::Cache::default()
        .read_page_dates(&f.root, page, "- theirs\n")
        .unwrap();
    let dates = serde_json::to_string(&*dates).unwrap();
    assert!(dates.contains("\"committed\""), "{dates}");
    let seen = changes(
        &f.data,
        &first_key(&f.root),
        &f.root,
        page,
        page,
        "- theirs\n",
        "Me",
    )
    .unwrap();
    assert_eq!(seen.blocks.len(), 1, "{seen:?}");
}
