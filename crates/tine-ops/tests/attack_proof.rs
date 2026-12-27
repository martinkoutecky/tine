//! Tine killed (SIGKILL, or an abort before a named disk step) in a process of
//! its own, started again, and what three later starts then show.
//! `cargo test -p tine-ops --test integration attack_proof -- --test-threads=1`
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use tine_engine::test_host_probes::host_op;
use tine_engine::{HostEffect as Effect, HostExpected as Expected, Input};
use tine_names::PageId;
use tine_ops::pages::{merge_pages, rename_page_expected};
use tine_pagehost::host_faults::{abort_before, fail, Phase};
use tine_pagehost::{DiskToken, DraftOwnership, PageHost};
use tine_store::{EditKind, Store};

const DAY: &str = "journals/2026_01_02.md";
type Mail = mpsc::Receiver<serde_json::Value>;

fn start(root: &Path) -> (Arc<Store>, PageHost, Mail) {
    let store = Arc::new(
        Store::open(&root.join("graph"), Default::default())
            .unwrap()
            .0,
    );
    let (sender, mail) = mpsc::channel();
    let send = move |m| drop(sender.send(serde_json::to_value(m).unwrap()));
    let (app, owned) = (root.join("app"), DraftOwnership::Owned);
    let host = PageHost::start(&store, &app, "g", owned, |_, _| {}, send).unwrap();
    (store, host, mail)
}

/// One page open in this window: its key, the next request id, and what it shows.
struct Window<'a> {
    store: &'a Store,
    host: &'a PageHost,
    mail: &'a Mail,
    page: PageId,
    key: String,
    session: u64,
    id: u64,
    held: serde_json::Value,
}

impl<'a> Window<'a> {
    fn open(store: &'a Store, host: &'a PageHost, mail: &'a Mail, page: &str) -> Self {
        let window = serde_json::to_value(host.window_reloaded()).unwrap();
        let (session, id) = (
            window["session"].as_u64().unwrap(),
            window["nextId"].as_u64().unwrap(),
        );
        let page = PageId::from(page);
        let opened = host.open(session, id, &page).unwrap();
        let key = serde_json::to_value(&opened).unwrap()["key"]
            .as_str()
            .unwrap()
            .to_owned();
        let held = answer(mail, &key, id);
        Self {
            store,
            host,
            mail,
            page,
            key,
            session,
            id: id + 1,
            held,
        }
    }

    /// The page's blocks, as lines of its file.
    fn text(&self) -> String {
        let blocks = self.held["page"]["text"]["dto"]["blocks"].as_array();
        (blocks.into_iter().flatten())
            .map(|block| format!("{}{}\n", self.bullet(), block["raw"].as_str().unwrap()))
            .collect()
    }

    fn bullet(&self) -> &'static str {
        match self.page.as_str().ends_with(".org") {
            true => "* ",
            false => "- ",
        }
    }

    fn version(&self) -> u64 {
        self.held["page"]["version"].as_u64().unwrap()
    }

    fn dto(&self, body: &str) -> tine_index::model::PageDto {
        let seam = self.store.host_seam();
        let dto = seam.page_dto_for_bytes(&self.page, body.as_bytes(), None);
        dto.unwrap().unwrap()
    }

    /// Send `body` as the page's text; with `resolve`, as Keep mine.
    fn send(&mut self, body: &str, resolve: Option<&DiskToken>) -> Result<(), String> {
        let (dto, version) = (self.dto(body), self.version());
        let kinds = [EditKind::SaveBlock];
        let (session, id) = (self.session, self.id);
        self.host
            .submit(session, id, &self.key, &dto, version, resolve, &kinds)
            .map_err(|refused| format!("{refused:?}"))?;
        self.held = answer(self.mail, &self.key, id);
        assert_eq!(self.held["answer"]["took"], true);
        self.id += 1;
        Ok(())
    }

    /// The last mail about the page within `wait` ms.
    fn settled(&mut self, wait: u64) -> &serde_json::Value {
        let wait = Duration::from_millis(wait);
        while let Ok(mail) = self.mail.recv_timeout(wait) {
            if mail["key"] == self.key.as_str() && !mail["page"].is_null() {
                self.held = mail;
            }
        }
        &self.held["page"]
    }
}

fn answer(mail: &Mail, key: &str, id: u64) -> serde_json::Value {
    loop {
        let m = mail
            .recv_timeout(Duration::from_secs(20))
            .expect("an answer");
        if m["key"] == key && m["answer"]["id"] == id {
            return m;
        }
    }
}

/// Append a line to the page as the editor does.
fn type_on(store: &Store, host: &PageHost, mail: &Mail, page: &str, line: &str) {
    let mut window = Window::open(store, host, mail, page);
    let body = format!("{}{}{line}\n", window.text(), window.bullet());
    window.send(&body, None).unwrap();
}

/// Blocks holding `line` move from `from` onto `onto`, as a drag does.
fn move_onto(store: &Store, host: &PageHost, mail: &Mail, from: &str, onto: &str, line: &str) {
    let source = Window::open(store, host, mail, from);
    let receiver = Window::open(store, host, mail, onto);
    // The second open replaced the window session of the first.
    let source = Window::open(store, host, mail, source.page.as_str());
    let left = source.dto(&format!("{}\n", source.bullet().trim()));
    let body = format!("{}{}{line}\n", receiver.text(), receiver.bullet());
    let got = receiver.dto(&body);
    host.move_blocks(
        source.session,
        source.id,
        (&source.key, &left, source.version()),
        (&receiver.key, &got, receiver.version()),
        &[EditKind::SaveBlock],
    )
    .unwrap();
    assert_eq!(
        answer(mail, &receiver.key, source.id)["answer"]["took"],
        true
    );
}

/// The user's one answer: the page as it is on the disk is the right one.
fn use_disk(host: &PageHost, mail: &Mail, page: &str) {
    let window = serde_json::to_value(host.window_reloaded()).unwrap();
    let session = window["session"].as_u64().unwrap();
    let id = window["nextId"].as_u64().unwrap();
    let opened = host.open(session, id, &PageId::from(page)).unwrap();
    let key = serde_json::to_value(&opened).unwrap();
    let wait = Duration::from_secs(20);
    let version = loop {
        let mail = mail.recv_timeout(wait).expect("an answer");
        if mail["answer"]["id"] == id {
            break mail["page"]["version"].as_u64().unwrap();
        }
    };
    host.discard(session, id + 1, key["key"].as_str().unwrap(), version, None)
        .unwrap();
    while mail.recv_timeout(wait).expect("an answer")["answer"]["id"] != id + 1 {}
}

/// One operation without a moved page, as a Git pull makes it.
fn pull(root: &Path, host: &PageHost, pages: &[&str]) {
    let pages = (pages.iter())
        .map(|page| {
            let old = fs::read(root.join("graph").join(page)).ok();
            let old = old.map_or(Expected::Absent, |old| Expected::Bytes(Arc::from(old)));
            (
                PageId::from(*page),
                Effect::Write(Arc::from(&b"- pulled\n"[..])),
                old,
            )
        })
        .collect();
    let done = host.apply(host_op(pages, vec![EditKind::SaveBlock], Input::Flush));
    eprintln!("    pull: {done:?}");
}

fn settle(host: &PageHost) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !host.quiescent_for_tests() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn proof_worker() {
    let _guard = crate::integration_lock();
    let Some(root) = std::env::var_os("PROOF_ROOT").map(PathBuf::from) else {
        return;
    };
    let script = std::env::var("PROOF_SCRIPT").unwrap();
    let phase = |name: &str| match name {
        "DraftUnlink" => Phase::DraftUnlink,
        "DraftTemp" => Phase::DraftTemp,
        "PageRename" => Phase::PageRename,
        "TrashMove" => Phase::TrashMove,
        _ => panic!("{name}"),
    };
    let steps: Vec<Vec<&str>> = script.split("; ").map(|s| s.split(' ').collect()).collect();
    // Faults are set before the start: `fail P 1` fails the next P once.
    for step in &steps {
        match step[..] {
            ["fail", at, n] => fail(phase(at), std::io::ErrorKind::Other, n.parse().unwrap()),
            ["cut", at, n] => abort_before(phase(at), n.parse().unwrap()),
            _ => {}
        }
    }
    let (store, host, mail) = start(&root);
    for step in &steps {
        match step[..] {
            ["fail", ..] | ["cut", ..] | ["start"] => {}
            ["rename", from, to] => {
                let done = rename_page_expected(&store, &host, from, to, None);
                eprintln!("    rename: {done:?}");
            }
            // The rename and the merge are refused while an operation has a page of theirs.
            ["busy", from, to] => {
                let renamed = rename_page_expected(&store, &host, from, to, None);
                let page = |name: &str| format!("pages/{name}.md");
                let merged = merge_pages(&store, &host, &page(from), &page("e"));
                let refused = [format!("{renamed:?}"), format!("{merged:?}")];
                for refused in refused {
                    let busy = refused.contains("RenameUnsaved") || refused.contains("Busy");
                    assert!(busy, "{refused}");
                }
            }
            ["merge", from, to] => merge_pages(&store, &host, from, to).unwrap(),
            ["delete", page] => {
                let bytes = fs::read(root.join("graph").join(page)).unwrap();
                eprintln!(
                    "    delete: {:?}",
                    host.delete(None, &PageId::from(page), Some(&bytes))
                );
            }
            ["pull", ref pages @ ..] => pull(&root, &host, pages),
            // A pull or an agent's run that deletes the page.
            ["gone", page] => {
                let old = fs::read(root.join("graph").join(page)).unwrap();
                let gone = (
                    PageId::from(page),
                    Effect::Delete,
                    Expected::Bytes(Arc::from(old)),
                );
                let kinds = vec![EditKind::DeletePage];
                let done = host.apply(host_op(vec![gone], kinds, Input::Flush));
                eprintln!("    gone: {done:?}");
            }
            ["move", from, onto, line] => move_onto(&store, &host, &mail, from, onto, line),
            ["type", page, line] => type_on(&store, &host, &mail, page, line),
            ["wait", ms] => std::thread::sleep(Duration::from_millis(ms.parse().unwrap())),
            ["done"] => {
                fs::write(root.join("done"), "").unwrap();
                std::thread::sleep(Duration::from_secs(60));
            }
            _ => panic!("{step:?}"),
        }
    }
    settle(&host);
}

struct Graph(tempfile::TempDir);

impl Graph {
    fn new(files: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        for at in ["graph/pages", "graph/journals", "graph/logseq", "app"] {
            fs::create_dir_all(dir.path().join(at)).unwrap();
        }
        let config = "{:file/name-format :triple-lowbar}\n";
        fs::write(dir.path().join("graph/logseq/config.edn"), config).unwrap();
        // The user's files are older than anything a session writes.
        let old = std::time::SystemTime::now() - Duration::from_secs(3600);
        for (name, text) in files {
            let path = dir.path().join("graph").join(name);
            fs::write(&path, text).unwrap();
            let file = fs::File::options().append(true).open(&path).unwrap();
            file.set_modified(old).unwrap();
        }
        Self(dir)
    }

    fn writable(&self, folder: &str, on: bool) {
        let mode = fs::Permissions::from_mode(if on { 0o755 } else { 0o555 });
        fs::set_permissions(self.0.path().join("graph").join(folder), mode).unwrap();
    }

    /// A session in its own process: until its `done` (then SIGKILL), its cut,
    /// or its end.
    fn session(&self, script: &str) {
        let root = self.0.path();
        let _ = fs::remove_file(root.join("done"));
        let mut child = Command::new(tine_store::test_binary::own_test_binary())
            .args(["--exact", "attack_proof::proof_worker", "--nocapture"])
            .env("PROOF_ROOT", root)
            .env("PROOF_SCRIPT", script)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(50);
        while !root.join("done").exists() && child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < deadline, "{script} never ends");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = child.kill();
        let code = child.wait().unwrap().code();
        assert_ne!(code, Some(101), "the session panicked");
        eprintln!("  after `{script}` (exit {code:?}): {}", self.show());
    }

    fn texts(&self, at: &str) -> Vec<(String, String)> {
        let mut all = vec![];
        let mut folders = vec![self.0.path().join(at)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let name = entry.file_name().into_string().unwrap();
                match fs::read(entry.path()) {
                    Ok(b) => all.push((name, String::from_utf8_lossy(&b).into_owned())),
                    Err(_) => folders.push(entry.path()),
                }
            }
        }
        all.sort();
        all
    }

    fn show(&self) -> String {
        let (pages, days) = (self.texts("graph/pages"), self.texts("graph/journals"));
        let records = self.texts("app/drafts-v2/g").len();
        let trash = self.texts("graph/logseq");
        format!("pages {pages:?} journals {days:?} trash {trash:?}, {records} recovery files")
    }

    /// Three clean starts; the pages, and the unsaved pages of the last.
    fn end(&self) -> (Vec<(String, String)>, Vec<String>) {
        let mut unsaved = vec![];
        for n in 1..=3 {
            let (_store, host, _mail) = start(self.0.path());
            settle(&host);
            let status = serde_json::to_value(host.draft_status()).unwrap();
            unsaved = (status["unsaved"].as_array().unwrap().iter())
                .map(|p| format!("{} conflict={}", p["path"].as_str().unwrap(), p["conflict"]))
                .collect();
            eprintln!("  start {n}: {}, UNSAVED {unsaved:?}", self.show());
        }
        let mut pages = self.texts("graph/pages");
        pages.extend(self.texts("graph/journals"));
        (pages, unsaved)
    }
}

fn is(end: (Vec<(String, String)>, Vec<String>), pages: &[(&str, &str)]) {
    let pages = pages
        .iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    assert_eq!(end, (pages, vec![]));
}

/// A finished record could not be removed: Tine asks about the page at every
/// start until the one answer, no text is lost, and then it asks no more.
fn asks_until_answered(graph: &Graph, page: &str, pages: &[(&str, &str)]) {
    let (before, unsaved) = graph.end();
    assert_eq!(unsaved, [format!("{page} conflict=true")]);
    let (_store, host, mail) = start(graph.0.path());
    use_disk(&host, &mail, page);
    settle(&host);
    drop((mail, host));
    let after = graph.end();
    assert_eq!(after.0, before);
    is(after, pages);
}

// A. A pull still owes one page; the user renames or merges another of it.

fn pulled(act: &str, files: &[(&str, &str)]) -> Graph {
    let graph = Graph::new(files);
    graph.writable("journals", false);
    graph.session(&format!("pull pages/c.md {DAY}; {act}; wait 1500; done"));
    graph.writable("journals", true);
    graph
}

#[test]
fn a_made_page_stays_renamed() {
    let _guard = crate::integration_lock();
    let end = pulled("rename c n", &[]).end();
    is(
        end,
        &[("n.md", "- pulled\n"), ("2026_01_02.md", "- pulled\n")],
    );
}

#[test]
fn a_made_page_stays_merged() {
    let _guard = crate::integration_lock();
    let end = pulled("merge pages/c.md pages/e.md", &[("pages/e.md", "- e\n")]).end();
    is(
        end,
        &[("e.md", "- e\n- pulled\n"), ("2026_01_02.md", "- pulled\n")],
    );
}

#[test]
fn a_changed_page_stays_renamed() {
    let _guard = crate::integration_lock();
    let end = pulled("rename c n", &[("pages/c.md", "- old\n")]).end();
    is(
        end,
        &[("n.md", "- pulled\n"), ("2026_01_02.md", "- pulled\n")],
    );
}

#[test]
fn a_changed_page_stays_merged() {
    let _guard = crate::integration_lock();
    let files = [("pages/c.md", "- old\n"), ("pages/e.md", "- e\n")];
    let end = pulled("merge pages/c.md pages/e.md", &files).end();
    is(
        end,
        &[("e.md", "- e\n- pulled\n"), ("2026_01_02.md", "- pulled\n")],
    );
}

// C. A deletion whose record cannot be removed at once; the page typed again.

#[test]
fn c_page_typed_again_after_its_deletion_asks_until_answered() {
    let _guard = crate::integration_lock();
    let graph = Graph::new(&[("pages/b.md", "- old\n")]);
    graph.session(
        "fail DraftUnlink 1; cut DraftUnlink 1; delete pages/b.md; type pages/b.md new; wait 9000",
    );
    asks_until_answered(&graph, "pages/b.md", &[("b.md", "- new\n")]);
    assert!(
        graph.show().contains("- old"),
        "the deleted text is nowhere"
    );
}

// D. A rename cut off before its last link page; the next start meets one
// passing write error; every later start finds a healthy disk.

const LINKS: [(&str, &str); 3] = [
    ("pages/a.md", "- old\n"),
    ("pages/b.md", "- [[a]]\n"),
    (DAY, "- [[a]]\n"),
];
const RENAMED: [(&str, &str); 3] = [
    ("b.md", "- [[c]]\n"),
    ("c.md", "- old\n"),
    ("2026_01_02.md", "- [[c]]\n"),
];

fn cut_off_rename() -> Graph {
    let graph = Graph::new(&LINKS);
    graph.writable("journals", false);
    graph.session("rename a c; done");
    graph
}

#[test]
fn d_rename_ends_after_one_failed_trash_move_at_a_start() {
    let _guard = crate::integration_lock();
    let graph = cut_off_rename();
    graph.writable("journals", true);
    graph.session("fail TrashMove 1; start; wait 3000");
    is(graph.end(), &RENAMED);
}

#[test]
fn d_rename_ends_after_one_failed_page_write_at_a_start() {
    let _guard = crate::integration_lock();
    let graph = cut_off_rename();
    graph.writable("journals", true);
    graph.session("fail PageRename 1; start; wait 3000");
    is(graph.end(), &RENAMED);
}

#[test]
fn d_rename_ends_after_a_start_on_read_only_pages() {
    let _guard = crate::integration_lock();
    let graph = cut_off_rename();
    graph.writable("journals", true);
    graph.writable("pages", false);
    graph.session("start; wait 1500");
    graph.writable("pages", true);
    is(graph.end(), &RENAMED);
}

// D2. A start wrote the new page and moved the old one to the trash, and was
// killed before it wrote its record anew; the next start finds the pages read-only.

#[test]
fn d2_links_of_a_removed_old_page_follow_after_a_start_on_read_only_pages() {
    let _guard = crate::integration_lock();
    let graph = Graph::new(&LINKS);
    graph.session("cut PageRename 0; rename a c");
    graph.session("cut DraftTemp 0; start; wait 3000");
    graph.writable("pages", false);
    graph.session("start; wait 1500");
    graph.writable("pages", true);
    is(graph.end(), &RENAMED);
}

// E. The start goes on with the rename; the user types on the new page; the
// last link page cannot be written yet; SIGKILL again.

#[test]
fn e_text_typed_while_a_start_finishes_a_rename_asks_nothing() {
    let _guard = crate::integration_lock();
    let graph = cut_off_rename();
    graph.session("start; wait 700; type pages/c.md typed; wait 1500; done");
    graph.writable("journals", true);
    is(
        graph.end(),
        &[RENAMED[0], ("c.md", "- old\n- typed\n"), RENAMED[2]],
    );
}

// G. The start goes on with the rename, whose last link page cannot be written
// yet: another rename or merge of its pages is refused from the first moment,
// and what the user types on any of its pages is there after another SIGKILL.

fn typed_while_a_start_goes_on(page: &str, pages: &[(&str, &str)]) {
    let mut files = LINKS.to_vec();
    files.push(("pages/e.md", "- e\n"));
    let graph = Graph::new(&files);
    graph.writable("journals", false);
    graph.session("rename a c; busy c n; done");
    graph.session(&format!(
        "start; busy c n; type {page} typed; busy c n; wait 1500; busy c n; done"
    ));
    graph.writable("journals", true);
    is(graph.end(), pages);
}

#[test]
fn g_text_typed_on_the_old_page_stays_beside_the_new_one() {
    // It was shown empty: its text stands on the new page.
    let _guard = crate::integration_lock();
    let pages = [("a.md", "- typed\n"), RENAMED[0], RENAMED[1]];
    let more = [("e.md", "- e\n"), RENAMED[2]];
    typed_while_a_start_goes_on("pages/a.md", &[&pages[..], &more[..]].concat());
}

/// The start that leaves an old page standing names it, once. One that another
/// program changed is not the start's to leave: Tine asks about it, each time.
#[test]
fn g_a_start_names_the_old_page_it_leaves() {
    let _guard = crate::integration_lock();
    let old = "pages/a.md";
    let cases: [(&[&str], &[&str], &[&str]); 3] = [
        (&[], &[], &[]),
        (&["a.md"], &[], &[old]),
        (&["c.md"], &[old], &[]),
    ];
    for (changed, left, asked) in cases {
        let graph = cut_off_rename();
        graph.writable("journals", true);
        for page in changed {
            fs::write(graph.0.path().join("graph/pages").join(page), "- theirs\n").unwrap();
        }
        for named in [left, &[]] {
            let (_store, host, _mail) = start(graph.0.path());
            let status = serde_json::to_value(host.draft_status()).unwrap();
            settle(&host);
            assert_eq!(status["left"], serde_json::json!(named), "{changed:?}");
            let status = serde_json::to_value(host.draft_status()).unwrap();
            let asks = |page: &&serde_json::Value| page["conflict"] == true;
            let unsaved = status["unsaved"].as_array().unwrap().iter();
            let asks: Vec<_> = unsaved.filter(asks).map(|page| &page["path"]).collect();
            assert_eq!(asks, asked, "{changed:?}");
        }
    }
}

#[test]
fn g_text_typed_on_the_new_page_goes_with_the_rename() {
    let _guard = crate::integration_lock();
    let typed = ("c.md", "- old\n- typed\n");
    let pages = [RENAMED[0], typed, ("e.md", "- e\n"), RENAMED[2]];
    typed_while_a_start_goes_on("pages/c.md", &pages);
}

#[test]
fn g_text_typed_on_a_link_page_goes_with_the_rename() {
    let _guard = crate::integration_lock();
    let typed = ("2026_01_02.md", "- [[c]]\n- typed\n");
    let pages = [RENAMED[0], RENAMED[1], ("e.md", "- e\n"), typed];
    typed_while_a_start_goes_on(DAY, &pages);
}

// F. A merge whose record cannot be removed at once; typing on its page. All
// the record has is in the file already, once.

fn f(n: usize) {
    let graph = Graph::new(&[("pages/a.md", "- a\n"), ("pages/d.md", "- d\n")]);
    graph.session(&format!(
        "fail DraftUnlink {n}; cut DraftUnlink {n}; merge pages/d.md pages/a.md; type pages/a.md typed; wait 9000"
    ));
    let pages = [("a.md", "- a\n- d\n- typed\n")];
    is(graph.end(), &pages);
}

#[test]
fn f_typing_after_a_merge_asks_nothing_1() {
    let _guard = crate::integration_lock();
    f(1);
}

#[test]
fn f_typing_after_a_merge_asks_nothing_2() {
    let _guard = crate::integration_lock();
    f(2);
}

// H. A deletion that is not finished, and the page typed on: the deleted text is
// in the page's file or in the trash, and what was typed is in the file or waits
// for the user. A page and a journal day, Markdown and Org.

const PAGES: [(&str, &str); 4] = [
    ("pages/b.md", "- old\n"),
    (DAY, "- old\n"),
    ("pages/b.org", "* old\n"),
    ("journals/2026_01_02.org", "* old\n"),
];

impl Graph {
    /// The files under `graph/logseq`, where the trash is.
    fn trashed(&self, text: &str) -> usize {
        let holds = |(_, t): &&(String, String)| t == text;
        self.texts("graph/logseq").iter().filter(holds).count()
    }

    fn read(&self, page: &str) -> Option<String> {
        fs::read_to_string(self.0.path().join("graph").join(page)).ok()
    }

    /// The deleted text is in its file, and Tine asks about the typed one, which
    /// the page shows. A further start still does.
    fn asks(&self, page: &str, old: &str, typed: &str) {
        assert_eq!(
            self.read(page).as_deref(),
            Some(old),
            "{page}: {}",
            self.show()
        );
        let (store, host, mail) = start(self.0.path());
        let mut window = Window::open(&store, &host, &mail, page);
        let shown = window.settled(1000).clone();
        assert_eq!(shown["conflict"], true, "{page}: {shown}");
        assert_eq!(window.text(), typed, "{page}");
        assert_eq!(self.read(page).as_deref(), Some(old), "{page}");
    }
}

fn typed_line(page: &str) -> &'static str {
    match page.ends_with(".org") {
        true => "* new\n",
        false => "- new\n",
    }
}

#[test]
fn h_text_of_a_deleted_page_is_in_the_trash() {
    let _guard = crate::integration_lock();
    let graph = Graph::new(&[("pages/b.md", "- old\n")]);
    graph.session("cut TrashMove 0; delete pages/b.md; wait 3000");
    graph.session("start; type pages/b.md new; wait 2000");
    graph.end();
    let all = graph.show();
    assert!(all.contains("- old"), "the deleted text is nowhere: {all}");
}

// The same without a kill: the move to the trash fails once.
#[test]
fn h_text_of_a_deleted_page_is_in_the_trash_without_a_kill() {
    let _guard = crate::integration_lock();
    let graph = Graph::new(&[("pages/b.md", "- old\n")]);
    graph.session("fail TrashMove 1; delete pages/b.md; type pages/b.md new; wait 2000");
    graph.end();
    let all = graph.show();
    assert!(all.contains("- old"), "the deleted text is nowhere: {all}");
}

/// The move fails on and on: an injected error, a trash folder and a page
/// folder that cannot be written.
#[test]
fn h_typed_on_a_page_that_cannot_be_moved() {
    let _guard = crate::integration_lock();
    for (page, old) in PAGES {
        for locked in [None, Some("logseq"), Some(page.split('/').next().unwrap())] {
            let graph = Graph::new(&[(page, old)]);
            if let Some(folder) = locked {
                graph.writable(folder, false);
            }
            let fault = if locked.is_none() {
                "fail TrashMove 1000; "
            } else {
                ""
            };
            graph.session(&format!(
                "{fault}delete {page}; type {page} new; wait 1500; done"
            ));
            if let Some(folder) = locked {
                graph.writable(folder, true);
            }
            graph.asks(page, old, typed_line(page));
        }
    }
}

#[test]
fn h_typed_at_once_after_a_crash() {
    let _guard = crate::integration_lock();
    for (page, old) in PAGES {
        for wait in [0, 1, 10, 100, 500] {
            let graph = Graph::new(&[(page, old)]);
            graph.session(&format!("cut TrashMove 0; delete {page}; wait 3000"));
            graph.session(&format!(
                "start; wait {wait}; type {page} new; wait 1500; done"
            ));
            // Before the start moved it, or after: the file asks, or the trash has it.
            if graph.trashed(old) == 0 {
                graph.asks(page, old, typed_line(page));
            } else {
                assert_eq!(
                    graph.read(page).as_deref(),
                    Some(typed_line(page)),
                    "{wait}"
                );
            }
        }
    }
}

/// A second kill at each write after the typing, then clean starts: the deleted
/// text is still there, and so is typed text that had reached the disk.
#[test]
fn h_typed_and_killed_again() {
    let _guard = crate::integration_lock();
    let (page, old) = PAGES[0];
    for at in ["DraftTemp", "PageRename", "TrashMove", "DraftUnlink"] {
        for n in 0..3 {
            let graph = Graph::new(&[(page, old)]);
            graph.session(&format!("cut TrashMove 0; delete {page}; wait 3000"));
            graph.session(&format!(
                "cut {at} {n}; fail TrashMove 1; start; type {page} new; wait 1500; done"
            ));
            let records = graph.texts("app/drafts-v2/g");
            let reached = records.iter().any(|(_, text)| text.contains("new"));
            let (_, unsaved) = graph.end();
            let all = graph.show();
            assert!(all.contains("- old"), "{at} {n}: {all}");
            let kept = graph.trashed("- new\n") > 0
                || graph.read(page).as_deref() == Some("- new\n")
                || unsaved == [format!("{page} conflict=true")];
            assert!(!reached || kept, "{at} {n}: {all} {unsaved:?}");
        }
    }
}

/// A pull or an agent's run deleted the page, or a block is moved onto it.
#[test]
fn h_a_pulled_deletion_and_a_moved_block() {
    let _guard = crate::integration_lock();
    for act in [
        "gone pages/b.md; type pages/b.md new",
        "gone pages/b.md; move pages/e.md pages/b.md new",
        "delete pages/b.md; move pages/e.md pages/b.md new",
    ] {
        let graph = Graph::new(&[("pages/b.md", "- old\n"), ("pages/e.md", "- new\n")]);
        graph.writable("logseq", false);
        graph.session(&format!("{act}; wait 1500; done"));
        graph.writable("logseq", true);
        graph.asks("pages/b.md", "- old\n", "- new\n");
    }
}

/// The question says the page could not be moved; Keep mine waits for the trash
/// and then puts the deleted text there; the other answer leaves the file.
#[test]
fn h_the_two_answers_about_a_deleted_page() {
    let _guard = crate::integration_lock();
    for (page, old) in PAGES {
        for keep in [true, false] {
            let graph = Graph::new(&[(page, old)]);
            graph.writable("logseq", false);
            let (store, host, mail) = start(graph.0.path());
            let bytes = old.as_bytes();
            host.delete(None, &PageId::from(page), Some(bytes));
            let mut window = Window::open(&store, &host, &mail, page);
            window.send(typed_line(page), None).unwrap();
            let shown = window.settled(500).clone();
            assert_eq!(shown["conflict"], true, "{page}: {shown}");
            assert_eq!(shown["unremoved"], true, "{page}: {shown}");
            // Typing goes on without an answer.
            window.send(typed_line(page), None).unwrap();
            assert_eq!(window.settled(500)["unremoved"], true, "{page}");
            let disk: DiskToken =
                serde_json::from_value(window.held["page"]["disk"].clone()).unwrap();
            assert!(
                window.send(typed_line(page), Some(&disk)).is_err(),
                "no trash"
            );
            assert_eq!(graph.read(page).as_deref(), Some(old));
            graph.writable("logseq", true);
            if keep {
                window.send(typed_line(page), Some(&disk)).unwrap();
                window.settled(1500);
                assert_eq!(graph.read(page).as_deref(), Some(typed_line(page)));
                assert_eq!(graph.trashed(old), 1, "{page}: {}", graph.show());
            } else {
                drop(window);
                drop((mail, host));
                let (_store, host, mail) = start(graph.0.path());
                use_disk(&host, &mail, page);
                settle(&host);
                assert_eq!(graph.read(page).as_deref(), Some(old), "{page}");
                drop((mail, host));
                assert!(graph.end().1.is_empty());
            }
        }
    }
}

/// The typed text was not edited from the deleted file, so its header properties
/// do not make "Keep mine" refuse a block property.
#[test]
fn h_keep_mine_is_not_compared_with_the_deleted_file() {
    let _guard = crate::integration_lock();
    for (page, old, typed) in [
        (
            "pages/b.md",
            "tags:: x\n\n- old\n",
            "- new\n- more\n  status:: active\n",
        ),
        (
            "pages/b.org",
            "#+TAGS: x\n* old\n",
            "* new\n* more\n:PROPERTIES:\n:status: active\n:END:\n",
        ),
    ] {
        let graph = Graph::new(&[(page, old)]);
        graph.writable("logseq", false);
        let (store, host, mail) = start(graph.0.path());
        host.delete(None, &PageId::from(page), Some(old.as_bytes()));
        let mut window = Window::open(&store, &host, &mail, page);
        window.send(typed, None).unwrap();
        assert_eq!(window.settled(500)["conflict"], true, "{page}");
        graph.writable("logseq", true);
        let disk: DiskToken = serde_json::from_value(window.held["page"]["disk"].clone()).unwrap();
        window.send(typed, Some(&disk)).unwrap();
        window.settled(1500);
        assert_eq!(graph.read(page).as_deref(), Some(typed), "{page}");
        assert_eq!(graph.trashed(old), 1, "{page}: {}", graph.show());
    }
}

/// Nobody typed: the page goes to the trash by itself, once.
#[test]
fn h_an_untouched_page_is_moved_once_its_folder_can_be_written() {
    let _guard = crate::integration_lock();
    for (page, old) in PAGES {
        let graph = Graph::new(&[(page, old)]);
        graph.writable("logseq", false);
        graph.session(&format!("delete {page}; wait 500; done"));
        graph.writable("logseq", true);
        assert!(graph.end().1.is_empty(), "{page}");
        assert_eq!((graph.read(page), graph.trashed(old)), (None, 1), "{page}");
    }
}

// I. A start goes on with a rename a -> c; the user renames c soon after it.

fn i(files: &[(&str, &str)]) {
    let mut left = vec![];
    for wait in [0, 0, 0, 10, 40, 160, 1500] {
        let graph = Graph::new(files);
        graph.writable("journals", false);
        graph.session("rename a c; done");
        graph.writable("journals", true);
        graph.session(&format!("start; wait {wait}; rename c n; wait 2000"));
        let (pages, unsaved) = graph.end();
        // Refused: page c and every link to it stay. Done: n and its links.
        let kept = pages.iter().any(|(name, _)| name == "c.md");
        let wrong = if kept { "[[n]]" } else { "[[c]]" };
        if pages.iter().any(|(_, text)| text.contains(wrong)) || !unsaved.is_empty() {
            left.push(format!("after {wait} ms: {pages:?} {unsaved:?}"));
        }
    }
    assert!(left.is_empty(), "{left:#?}");
}

#[test]
fn i_a_second_rename_soon_after_the_start_takes_every_link() {
    let _guard = crate::integration_lock();
    i(&LINKS);
}

#[test]
fn i_a_second_rename_soon_after_the_start_takes_every_link_beneath() {
    let _guard = crate::integration_lock();
    i(&[
        LINKS[0],
        ("pages/a___s.md", "- s [[a]]\n"),
        LINKS[1],
        LINKS[2],
    ]);
}

#[test]
fn i_a_second_rename_soon_after_the_start_takes_every_link_of_five_pages() {
    let _guard = crate::integration_lock();
    i(&[
        ("pages/a.md", "- old [[b]] [[a/s]]\n"),
        ("pages/a___s.md", "- s [[a]]\n"),
        ("pages/b.md", "- [[a]] [[a/s]]\n"),
        ("pages/d.md", "- [[a]] [[b]]\n"),
        (DAY, "- [[a]] [[d]]\n"),
    ]);
}

// The same while the link page still cannot be written: no hurry is needed.
#[test]
fn i_a_second_rename_takes_a_link_page_that_waits_for_its_disk() {
    let _guard = crate::integration_lock();
    let graph = Graph::new(&[
        LINKS[0],
        ("pages/a___s.md", "- s [[a]]\n"),
        LINKS[1],
        LINKS[2],
    ]);
    graph.writable("journals", false);
    graph.session("rename a c; done");
    graph.session("start; wait 5000; rename c n; wait 1000");
    graph.writable("journals", true);
    let (pages, unsaved) = graph.end();
    let kept = pages.iter().any(|(name, _)| name == "c.md");
    let wrong = if kept { "[[n]]" } else { "[[c]]" };
    let clean = !pages.iter().any(|(_, text)| text.contains(wrong));
    assert!(clean && unsaved.is_empty(), "{pages:?} {unsaved:?}");
}
