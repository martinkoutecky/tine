//! The real Git looks at what was made. Each repository is one of its own, never the one around this folder.
#![allow(clippy::disallowed_methods)]
use super::keeper::Keeper;
use super::save::{Attempt, Of, Stop};
use super::{GitAction, GitStatus, History};
use authority::Running;
use conformance::system::{set_mode, symlink};
use git2::Oid;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

fn folder() -> PathBuf {
    let all = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scratch/tests-of-git");
    let one = all.join(store::outside::new_id());
    fs::create_dir_all(&one).unwrap();
    one.canonicalize().unwrap()
}

/// As Git takes it: not the way Windows itself writes a path.
fn plain(path: &Path) -> String {
    path.display().to_string().trim_start_matches(r"\\?\").to_owned()
}

/// A repository, and a graph in it or in a folder of it.
struct Repo {
    top: PathBuf,
    graph: PathBuf,
    running: Running,
}

impl Repo {
    fn new() -> Self {
        Self::with("")
    }
    fn with(graph: &str) -> Self {
        let top = folder();
        git(&top, &["init", "-q", "-b", "main"]);
        git(&top, &["config", "core.symlinks", "true"]); // Git for Windows begins without
        git(&top, &["config", "user.name", "Writer"]);
        git(&top, &["config", "user.email", "writer@example.org"]);
        let repo = Self::at(top.clone(), top.join(graph));
        repo.put("pages/A.md", "- old\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "-qm", "start"]);
        repo
    }
    fn at(top: PathBuf, graph: PathBuf) -> Self {
        fs::create_dir_all(graph.join("pages")).unwrap();
        let running = Running::open(&graph, &folder(), true).unwrap();
        // what opening writes is no part of these tests
        let _ = fs::remove_file(graph.join("logseq/tine-graph-id"));
        Repo { top, graph, running }
    }
    fn put(&self, file: &str, bytes: impl AsRef<[u8]>) {
        let path = self.graph.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    fn git(&self, args: &[&str]) -> String {
        git(&self.top, args)
    }
    fn save(&self) -> Attempt<Option<Oid>> {
        self.saves(&Of::Folder(&BTreeMap::new()))
    }
    fn saves(&self, of: &Of) -> Attempt<Option<Oid>> {
        History::around(&self.graph).unwrap().save(self.running.own(), of, None)
    }
    fn commits(&self) -> String {
        self.git(&["rev-list", "--count", "HEAD"]).trim().to_owned()
    }
    /// What `git status` says, and that every other file is in the last commit byte for byte.
    fn stands(&self, status: &str) {
        assert_eq!(self.git(&["status", "--porcelain", "-uall"]), status);
        self.git(&["fsck", "--strict"]);
        for name in self.git(&["ls-tree", "-r", "--name-only", "-z", "HEAD"]).split_terminator('\0') {
            let path = self.top.join(name);
            if path.is_file() && !path.is_symlink() && !status.contains(name) {
                assert!(read(&self.top, &["show", &format!("HEAD:{name}")]) == fs::read(path).unwrap(), "{name}");
            }
        }
        let left = fs::read_dir(History::of(&self.graph).unwrap().repository.path()).unwrap();
        let left = left.map(|f| f.unwrap().file_name().into_string().unwrap());
        assert_eq!(left.filter(|f| f.contains("tine") || f.ends_with("lock")).collect::<Vec<_>>(), [""; 0]);
    }
}

fn read(folder: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .current_dir(folder)
        .args(["-c", "core.quotePath=false"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}
fn git(folder: &Path, args: &[&str]) -> String {
    String::from_utf8(read(folder, args)).unwrap()
}

#[test]
fn all_that_is_there_and_nothing_twice() {
    let r = Repo::new();
    r.put(".gitignore", "cache/\n");
    r.put("cache/a", "ignored");
    r.put(".hidden", [1, 0, 254]);
    r.put("pages/A.md", "");
    r.put("pages/é a.md", "- ž\r\n");
    r.put("assets/book.pdf", vec![0xfb; 3 << 20]);
    r.put("run.sh", "#!/bin/sh\n");
    set_mode(r.graph.join("run.sh"), 0o755).unwrap();
    symlink("pages/A.md", r.graph.join("link")).unwrap();
    for left_out in [".syncthing.a.tmp", "logseq/.recycle/1", "logseq/.tine-tmp/1", "pages/A.md~", ".DS_Store"] {
        r.put(left_out, "private");
    }
    r.put("nested/file", "another's");
    git(&r.graph.join("nested"), &["init", "-q"]);
    let commit = r.save().unwrap().unwrap();
    assert_eq!(r.save(), Ok(None));
    assert_eq!(
        r.git(&["log", "-1", "--format=%H %an %ce %s"]),
        format!("{commit} Writer writer@example.org Tine: autosave\n")
    );
    r.stands(
        "?? .DS_Store\n?? .syncthing.a.tmp\n?? logseq/.recycle/1\n?? logseq/.tine-tmp/1\n?? nested/\n?? pages/A.md~\n",
    );
    let tree = r.git(&["ls-tree", "HEAD", "run.sh", "link"]);
    assert!(tree.contains("120000 blob") && (cfg!(windows) || tree.contains("100755 blob")), "{tree}");

    fs::remove_file(r.graph.join("link")).unwrap();
    fs::remove_file(r.graph.join("run.sh")).unwrap();
    fs::create_dir(r.graph.join("run.sh")).unwrap();
    r.put("run.sh/now a folder", "1");
    r.save().unwrap().unwrap();
    assert_eq!(r.git(&["ls-tree", "-r", "--name-only", "HEAD", "run.sh", "link"]), "run.sh/now a folder\n");
}

#[test]
fn what_git_tracks_already_stays_tracked() {
    let r = Repo::new();
    r.put("logseq/.recycle/known", "1");
    r.put("logseq/.tine-x", "1");
    r.git(&["add", "-f", "."]);
    r.git(&["commit", "-qm", "all"]);
    r.put(".gitignore", "logseq/.recycle\n");
    r.put("logseq/.recycle/known", "2");
    r.put("logseq/.recycle/new", "2");
    // of another length: Git goes by whole seconds, and a change in the same one may escape it when the index is written in the next
    r.put("logseq/.tine-x", "other");
    r.save().unwrap().unwrap();
    r.stands(" M logseq/.tine-x\n");
}

#[test]
fn what_is_prepared_is_not_lost() {
    let r = Repo::with("notes");
    fs::write(r.top.join("program"), "half done").unwrap();
    r.put("pages/A.md", "a part");
    r.git(&["add", "."]);
    let prepared = r.git(&["diff", "--cached"]);
    for now in ["more", "- old\n"] {
        r.put("pages/A.md", now);
        assert_eq!(r.save(), Err(Stop::Prepared("pages/A.md".into())));
        assert_eq!(r.git(&["diff", "--cached"]), prepared);
    }
    fs::remove_file(r.graph.join("pages/A.md")).unwrap();
    assert_eq!(r.save(), Err(Stop::Prepared("pages/A.md".into())));
    // as it stands in the file
    r.put("pages/A.md", "a part");
    r.save().unwrap().unwrap();
    r.stands("A  program\n");
    // taken out of Git by hand, and there
    r.git(&["rm", "-q", "--cached", "notes/pages/A.md"]);
    assert_eq!(r.save(), Err(Stop::Prepared("pages/A.md".into())));
    fs::write(r.top.join(".gitignore"), "A.md\n").unwrap();
    r.save().unwrap().unwrap();
    r.stands("A  program\n?? .gitignore\n");
    assert_eq!(r.git(&["ls-files"]), "program\n");
}

#[test]
fn a_second_work_tree_and_a_submodule() {
    let r = Repo::new();
    let list = fs::read(r.top.join(".git/index")).unwrap();
    let other = folder().join("other");
    r.git(&["worktree", "add", "-q", "-b", "other", &plain(&other)]);
    let w = Repo::at(other.clone(), other);
    w.put("pages/B.md", "b");
    w.save().unwrap().unwrap();
    w.stands("");
    assert_eq!(fs::read(r.top.join(".git/index")).unwrap(), list);
    assert_eq!(r.commits(), "1");

    let (around, inside) = (Repo::new(), Repo::new());
    around.git(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", &plain(&inside.top), "notes"]);
    around.git(&["commit", "-qm", "with notes"]);
    let at = around.top.join("notes");
    let s = Repo::at(at.clone(), at);
    s.put("pages/B.md", "b");
    s.save().unwrap().unwrap();
    s.stands("");
    around.put("pages/C.md", "c");
    around.save().unwrap().unwrap();
    // that the submodule stands elsewhere is for him to record
    assert_eq!(around.git(&["status", "--porcelain"]), " M notes\n");
}

#[test]
fn no_plain_text_where_a_filter_is_meant() {
    let r = Repo::new();
    r.put(".gitattributes", "*.key filter=crypt\nassets/** filter=lfs\n");
    r.put("assets/known.pdf", "pointer");
    r.git(&["add", "."]);
    r.git(&["commit", "-qm", "rules"]);
    // a file under such a rule that nobody changes is in nobody's way
    r.put("pages/A.md", "- new\n");
    r.save().unwrap().unwrap();
    // the rule that is prepared counts, also when the file says otherwise
    r.put(".gitattributes", "");
    r.put("a.key", "the secret");
    assert_eq!(r.save(), Err(Stop::Filter("a.key".into())));
    let id = r.git(&["hash-object", "--no-filters", "a.key"]);
    let history = History::of(&r.graph).unwrap();
    assert!(!history.repository.odb().unwrap().exists(Oid::from_str(id.trim()).unwrap()));
    assert_eq!(r.commits(), "3");
}

#[test]
fn line_ends_are_recorded_as_they_are_or_not_at_all() {
    for rule in ["attributes", "settings"] {
        let r = Repo::new();
        match rule {
            "attributes" => r.put(".gitattributes", "* text=auto\n"),
            _ => drop(r.git(&["config", "core.autocrlf", "true"])),
        }
        r.put("pages/B.md", "- one\n");
        r.save().unwrap().unwrap();
        r.stands("");
        r.put("pages/B.md", "- one\r\n- two\r\n");
        assert_eq!(r.save(), Err(Stop::LineEnds("pages/B.md".into())));
        assert_eq!(r.git(&["show", "HEAD:pages/B.md"]), "- one\n");
    }
}

#[test]
fn what_git_would_ask_or_run_is_refused() {
    let r = Repo::new();
    r.put("pages/A.md", "- new\n");
    let hook = r.top.join(".git/hooks/post-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\n").unwrap();
    set_mode(&hook, 0o755).unwrap();
    let Err(Stop::Hook(named)) = r.save() else { panic!("the hook would not run") };
    assert_eq!(plain(Path::new(&named)), plain(&hook));
    if cfg!(windows) {
        fs::remove_file(&hook).unwrap(); // every file is a program there
    } else {
        set_mode(&hook, 0o644).unwrap();
    }
    r.git(&["config", "commit.gpgsign", "true"]);
    assert_eq!(r.save(), Err(Stop::Signed));
    r.git(&["config", "commit.gpgsign", "false"]);
    r.git(&["update-index", "--skip-worktree", "pages/A.md"]);
    assert_eq!(r.save(), Err(Stop::NotLaidOut("pages/A.md".into())));
    r.git(&["update-index", "--no-skip-worktree", "pages/A.md"]);
    r.git(&["checkout", "-q", "--detach"]);
    assert_eq!(r.save(), Err(Stop::NoBranch));
    r.git(&["switch", "-q", "main"]);
    fs::write(r.top.join(".git/MERGE_HEAD"), r.git(&["rev-parse", "HEAD"])).unwrap();
    assert_eq!(r.save(), Err(Stop::Unfinished));
    fs::remove_file(r.top.join(".git/MERGE_HEAD")).unwrap();
    let list = r.top.join(".git/index");
    fs::rename(&list, r.top.join(".git/away")).unwrap();
    assert_eq!(r.save(), Err(Stop::NoList));
    fs::write(&list, "").unwrap();
    assert_eq!(r.save(), Err(Stop::NoList));
    fs::rename(r.top.join(".git/away"), &list).unwrap();
    assert_eq!(r.commits(), "1");
    r.save().unwrap().unwrap();
    r.stands("");
}

#[test]
fn cut_off_between_the_list_and_the_branch() {
    for (i, lock) in ["index.lock", "refs/heads/main.lock"].into_iter().enumerate() {
        let r = Repo::with("notes");
        fs::write(r.top.join("program"), "half done").unwrap();
        r.git(&["add", "program"]);
        r.put("pages/A.md", "- two\n");
        let commit = r.save().unwrap().unwrap();
        // as it is then: the list has it, the branch hasn't, and the lock is there
        r.git(&["update-ref", "refs/heads/main", "HEAD^"]);
        fs::write(r.top.join(".git").join(lock), format!("{commit}{}", ["", "\n"][i])).unwrap();
        r.put("pages/A.md", "- three\n");
        r.save().unwrap().unwrap();
        r.stands("A  program\n");
        assert_eq!(r.commits(), "2");
        // another's stays
        r.put("pages/A.md", "- four\n");
        fs::write(r.top.join(".git").join(lock), "").unwrap();
        assert!(matches!(r.save(), Err(Stop::Busy(path)) if path.ends_with(lock)));
        fs::remove_file(r.top.join(".git").join(lock)).unwrap();
    }
}

#[test]
fn if_the_branch_refuses_the_list_is_as_it_was() {
    let r = Repo::new();
    r.put("pages/B.md", "- prepared\n");
    r.git(&["add", "."]);
    let list = fs::read(r.top.join(".git/index")).unwrap();
    r.git(&["pack-refs", "--all"]);
    let branch = r.top.join(".git/refs/heads/main");
    fs::create_dir_all(branch.join("in the way")).unwrap();
    fs::write(branch.join("in the way/file"), "").unwrap();
    r.put("pages/A.md", "- new\n");
    let saved = r.save();
    assert!(matches!(saved, Err(Stop::Failed(_))), "{saved:?}");
    assert_eq!(r.commits(), "1");
    assert!(fs::read(r.top.join(".git/index")).unwrap() == list);
    fs::remove_dir_all(&branch).unwrap();
    r.save().unwrap().unwrap();
    r.stands("");
}

#[test]
fn an_act_has_a_commit_of_its_own() {
    let r = Repo::new();
    r.put("other", "1");
    // the disk holds what came after the act already
    fs::remove_file(r.graph.join("pages/A.md")).unwrap();
    r.put("pages/B.md", "- typed before\n- typed after\n");
    let held = |text: &str| Some(text.as_bytes().into());
    let before = BTreeMap::from([("pages/A.md".to_owned(), held("- typed before\n")), ("pages/B.md".to_owned(), None)]);
    let after = BTreeMap::from([("pages/A.md".to_owned(), None), ("pages/B.md".to_owned(), held("- typed before\n"))]);
    r.saves(&Of::Folder(&before)).unwrap().unwrap();
    r.saves(&Of::Act("Rename page \"A\" to \"B\"", &after)).unwrap().unwrap();
    assert_eq!(r.git(&["show", "HEAD^:pages/A.md"]), "- typed before\n");
    assert_eq!(r.git(&["show", "HEAD^:other"]), "1");
    assert_eq!(
        r.git(&["show", "--format=%s", "--name-status", "-M", "HEAD"]),
        "Rename page \"A\" to \"B\"\n\nR100\tpages/A.md\tpages/B.md\n"
    );
    r.stands(" M pages/B.md\n");
    r.save().unwrap().unwrap();
    r.stands("");
}

#[test]
fn what_cant_be_read_is_not_recorded_as_gone() {
    let r = Repo::new();
    let pages = r.graph.join("pages");
    set_mode(&pages, 0o000).unwrap();
    if fs::read_dir(&pages).is_err() {
        r.put("other", "1");
        let saved = r.save();
        set_mode(&pages, 0o755).unwrap();
        assert!(!matches!(saved, Ok(Some(_))) || r.git(&["ls-files", "pages"]) == "pages/A.md\n", "{saved:?}");
        assert_eq!(r.git(&["ls-tree", "-r", "--name-only", "HEAD", "pages"]), "pages/A.md\n");
    }
    set_mode(&pages, 0o755).unwrap();
    // a page's folder that has become a repository of its own
    git(&pages, &["init", "-q"]);
    let _ = r.save();
    assert_eq!(r.git(&["ls-tree", "-r", "--name-only", "HEAD", "pages"]), "pages/A.md\n");
}

#[test]
fn packed_and_nothing_dropped() {
    let r = Repo::new();
    let history = History::of(&r.graph).unwrap();
    let nobodys = history.repository.blob(b"no branch leads here").unwrap().to_string();
    for i in 0..5 {
        r.put("pages/A.md", format!("- {i}\n"));
        r.save().unwrap().unwrap();
    }
    fs::create_dir_all(r.top.join(".git/objects/tine-cut-off/pack")).unwrap();
    let ids = || r.git(&["cat-file", "--batch-all-objects", "--batch-check"]);
    let before = ids();
    assert!(history.pack(1000).unwrap() > 0);
    assert!(!r.git(&["count-objects"]).starts_with("0 "));
    history.pack(1).unwrap();
    assert!(r.git(&["count-objects"]).starts_with("0 "));
    assert_eq!(ids(), before);
    assert_eq!(r.git(&["cat-file", "blob", &nobodys]), "no branch leads here");
    assert!(
        !fs::read_dir(r.top.join(".git/objects")).unwrap().any(|f| f
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("tine"))
    );
    r.put("pages/A.md", "- after\n");
    r.save().unwrap().unwrap();
    r.stands("");
}

// --- the thread

fn told(r: &Repo) -> (Keeper, Receiver<GitStatus>) {
    let (tell, hears) = channel();
    (Keeper::of(&r.running, &r.graph, move |status| drop(tell.send(status))), hears)
}
fn until(hears: &Receiver<GitStatus>, is_it: impl Fn(&GitStatus) -> bool) -> GitStatus {
    let mut last = None;
    loop {
        match hears.recv_timeout(Duration::from_secs(20)) {
            Ok(status) if is_it(&status) => return status,
            Ok(status) => last = Some(status),
            Err(_) => panic!("it tells no more; last: {last:?}"),
        }
    }
}
fn on(r: &Repo) -> GitAction {
    GitAction::On { seconds: 86_400, top: r.top.display().to_string() }
}

#[test]
fn off_until_it_is_turned_on_and_off_again() {
    let r = Repo::new();
    let list = fs::read(r.top.join(".git/index")).unwrap();
    let (keeper, hears) = told(&r);
    r.put("pages/A.md", "- two\n");
    keeper.ask(GitAction::Now);
    keeper.ask(GitAction::Show);
    let shown = until(&hears, |_| true);
    assert_eq!((shown.every, shown.top, shown.is_part), (None, r.top.display().to_string(), false));
    keeper.close();
    assert!(!r.graph.join(".gitignore").exists() && r.commits() == "1");
    assert!(fs::read(r.top.join(".git/index")).unwrap() == list);

    let (keeper, hears) = told(&r);
    keeper.ask(on(&r));
    let saved = until(&hears, |s| s.last.as_ref().is_some_and(|l| l.0 == "Tine: autosave"));
    assert_eq!(saved.problem, None);
    assert_eq!(saved.added, [".syncthing.*", "logseq/.recycle", "logseq/.tine-*"]);
    r.stands("");
    r.put(".hidden", "last");
    keeper.close();
    r.stands("");

    fs::remove_file(r.graph.join(".gitignore")).unwrap();
    let (keeper, hears) = told(&r); // the next start
    assert_eq!(until(&hears, |_| true).every, Some(86_400));
    r.put(".hidden", "once more");
    let last = r.git(&["rev-parse", "HEAD"]);
    keeper.ask(GitAction::Now);
    until(&hears, |s| s.last.as_ref().is_some_and(|l| l.1 != last.trim()));
    assert!(!r.graph.join(".gitignore").exists(), "a line he took away stays away");
    keeper.ask(GitAction::Off);
    until(&hears, |s| s.every.is_none());
    let commits = r.commits();
    r.put(".hidden", "later");
    keeper.close();
    assert_eq!(r.commits(), commits);
}

#[test]
fn the_lines_of_gitignore() {
    #[derive(serde::Deserialize)]
    struct Case {
        before: Option<String>,
        after: String,
    }
    let all: Vec<Case> = serde_json::from_str(include_str!("../../../../fixtures/export/gitignore.json")).unwrap();
    for case in all {
        let r = Repo::new();
        if let Some(before) = &case.before {
            r.put(".gitignore", before);
        }
        let (keeper, hears) = told(&r);
        keeper.ask(on(&r));
        until(&hears, |s| !s.added.is_empty());
        keeper.close();
        assert_eq!(fs::read_to_string(r.graph.join(".gitignore")).unwrap(), case.after);
        r.stands("");
    }
}

#[test]
fn only_the_repository_that_was_named() {
    let around = Repo::new();
    let graph = around.top.join("notes");
    let r = Repo::at(graph.clone(), graph.clone());
    r.put("pages/N.md", "- mine\n");
    let (keeper, hears) = told(&r);
    keeper.ask(GitAction::Show);
    let shown = until(&hears, |_| true);
    assert_eq!((shown.top, shown.is_part), (around.top.display().to_string(), true));
    // ignored there: then it is none of the graph's, and it can have its own
    fs::write(around.top.join(".gitignore"), "/notes/\n").unwrap();
    keeper.ask(GitAction::On { seconds: 60, top: around.top.display().to_string() });
    assert_eq!(until(&hears, |_| true).problem, Some(Stop::NoRepository));
    keeper.ask(GitAction::Create { seconds: 86_400 });
    let made = until(&hears, |s| s.bytes.is_some());
    assert_eq!((made.top, made.is_part), (graph.display().to_string(), false));
    assert_eq!(git(&graph, &["log", "--format=%s"]), "Tine: initial graph\n", "one, with .gitignore in it");
    assert!(git(&graph, &["ls-files"]).contains(".gitignore"));
    let usual = git2::Config::open_default().unwrap().get_string("init.defaultbranch").unwrap_or("main".into());
    assert_eq!(git(&graph, &["branch", "--show-current"]), format!("{usual}\n"));
    // his own is gone: what lies around it was never agreed to
    fs::write(around.top.join(".gitignore"), "").unwrap();
    fs::rename(graph.join(".git"), folder().join("away")).unwrap();
    keeper.ask(GitAction::Now);
    let stopped = until(&hears, |s| s.problem.is_some());
    assert_eq!(stopped.problem, Some(Stop::Other(around.top.display().to_string())));
    keeper.close();
    assert_eq!(around.commits(), "1");
}

#[test]
fn anothers_lock_goes_when_he_says_so() {
    let r = Repo::new();
    let lock = r.top.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    let (keeper, hears) = told(&r);
    keeper.ask(on(&r));
    let since = until(&hears, |s| s.lock.is_some()).lock.unwrap();
    std::thread::sleep(Duration::from_millis(20)); // or both have the same time
    fs::remove_file(&lock).unwrap();
    fs::write(&lock, "another one by now").unwrap();
    keeper.ask(GitAction::Unlock(since));
    until(&hears, |s| s.problem == Some(Stop::Changed));
    assert!(lock.exists());
    keeper.ask(GitAction::Now);
    let since = until(&hears, |s| s.lock.is_some_and(|new| new != since)).lock.unwrap();
    keeper.ask(GitAction::Unlock(since));
    until(&hears, |s| s.bytes.is_some());
    keeper.close();
    r.stands("");
}

#[test]
fn what_is_in_the_middle_comes_before_the_branch() {
    for begun in ["rebase", "bisect", "nothing"] {
        let r = Repo::new();
        r.put("pages/A.md", "- two\n");
        r.git(&["commit", "-qam", "two"]);
        match begun {
            "rebase" => {
                r.git(&["branch", "other"]);
                r.git(&["reset", "-q", "--keep", "HEAD~1"]);
                r.put("pages/A.md", "- three\n");
                r.git(&["commit", "-qam", "three"]);
                let all = ["-c", "user.name=W", "-c", "user.email=w@example.org", "rebase", "-q", "other"];
                assert!(!Command::new("git").args(all).current_dir(&r.top).output().unwrap().status.success());
            }
            "bisect" => drop(r.git(&["bisect", "start", "HEAD", "HEAD~1"]) + &r.git(&["checkout", "-q", "HEAD~1"])),
            _ => drop(r.git(&["checkout", "-q", "--detach"])),
        }
        let (keeper, hears) = told(&r);
        keeper.ask(GitAction::Show);
        let shown = until(&hears, |_| true);
        let why = if begun == "nothing" { Stop::NoBranch } else { Stop::Unfinished };
        assert_eq!((shown.problem, shown.branch.as_str()), (Some(why), ""), "{begun}");
        assert!(shown.last.is_some(), "{begun}: there are commits");
        keeper.close();
    }
}

/// The repository is there and the history on, but the end came before the first commit.
#[test]
fn the_next_start_makes_the_first_commit() {
    let r = Repo::new();
    fs::rename(r.top.join(".git"), folder().join("away")).unwrap();
    let setting = format!("{{\"every\":300,\"top\":{:?}}}", r.top.display().to_string());
    git(&r.top, &["init", "-q", "-b", "main"]);
    r.running.own().remember("git-history", setting.as_bytes()).unwrap();
    let (keeper, hears) = told(&r);
    until(&hears, |s| s.last.is_some());
    keeper.close();
    r.stands("");
}

#[test]
fn a_file_takes_the_place_of_a_folder_and_back() {
    let r = Repo::new();
    r.put("assets/a/one", "1");
    r.save().unwrap().unwrap();
    fs::rename(r.graph.join("assets/a"), folder().join("away")).unwrap();
    r.put("assets/a", "a file");
    r.save().unwrap().unwrap();
    r.stands("");
    fs::rename(r.graph.join("assets/a"), folder().join("away")).unwrap();
    r.put("assets/a/two", "2");
    r.save().unwrap().unwrap();
    r.stands("");
}

/// What this thread has read and written since, and in how many calls.
#[cfg(target_os = "linux")]
fn cost<T>(of: impl FnOnce() -> T) -> [u64; 4] {
    let counted = || {
        let all = fs::read_to_string("/proc/thread-self/io").unwrap();
        let of = |name| all.lines().find_map(|l| l.strip_prefix(name)).unwrap().trim().parse::<u64>().unwrap();
        [of("rchar:"), of("syscr:"), of("wchar:"), of("syscw:")]
    };
    let before = counted();
    let _ = of();
    let after = counted();
    std::array::from_fn(|i| after[i] - before[i])
}

/// `GIT_PAGES=10000` for a large graph.
#[cfg(target_os = "linux")]
#[test]
fn a_commit_reads_only_what_has_changed() {
    let pages = std::env::var("GIT_PAGES").map_or(400, |n| n.parse().unwrap());
    let r = Repo::new();
    for i in 0..pages {
        r.put(
            &format!("pages/P{i}.md"),
            format!("- page {i}\n{}", "- some words that stand in every one of them\n".repeat(95)),
        );
    }
    let size = pages * 4_300;
    let saves = |what: &str| {
        let cost = cost(|| r.save().unwrap());
        println!("{what}: read {} bytes in {} calls, written {} in {}", cost[0], cost[1], cost[2], cost[3]);
        cost
    };
    let first = saves("the first");
    assert!(first[0] < 4 * size, "each file a few times at most");
    println!("packing: {:?}", cost(|| History::around(&r.graph).unwrap().pack(300).unwrap()));
    println!("packed already: {:?}", cost(|| History::around(&r.graph).unwrap().pack(300).unwrap()));
    std::thread::sleep(Duration::from_millis(20));
    saves("nothing new, and the list learns the times");
    let nothing = saves("nothing new");
    r.put("pages/P7.md", "- other\n");
    let one = saves("one page");
    for warm in [nothing, one] {
        assert!(warm[0] < size / 4 && warm[1] < 400, "{warm:?}"); // Git's list, and the trees on the way
    }
    assert_eq!(r.git(&["status", "--porcelain", "-uall"]), "");
    r.git(&["fsck", "--strict"]);
}
