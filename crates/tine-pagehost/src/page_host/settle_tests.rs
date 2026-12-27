//! A start decides about a rename or merge a crash cut off: it runs again to
//! its end, or stops with the old page and its links standing (`settle.rs`).
use super::tests::gives_up;
use super::*;

#[path = "settle_loss_tests.rs"]
mod settle_loss_tests;

#[path = "old_page_tests.rs"]
mod old_page_tests;

const OLD: &str = "- old\n";
const LINK: &str = "- see [[A]]\n";
const RELINKED: &str = "- see [[C]]\n";

fn text(s: &str) -> Text {
    Some(Arc::from(s.as_bytes()))
}

fn fixture() -> Fixture {
    let f = Fixture::new();
    fs::write(f.graph.join("a.md"), OLD).unwrap();
    fs::write(f.graph.join("b.md"), LINK).unwrap();
    f
}

/// The rename A to C over B, durable and applied in memory; no page saved.
fn renaming() -> Fixture {
    let mut f = fixture();
    let refs = BTreeSet::from(["b.md".into()]);
    assert_eq!(
        f.host.rename("a.md", "c.md", &refs, "A", "C"),
        Disposition::Pending
    );
    f.drain();
    f
}

/// A process death and a cold start whose launch meets `faults`.
fn start_with(f: Fixture, faults: &[(Phase, usize)]) -> Fixture {
    let Fixture {
        graph,
        app,
        trash,
        host,
        root,
    } = f;
    drop(host);
    let mut io = ProductionIo::attach(&graph, &app, "test-graph", &trash);
    for (phase, n) in faults {
        io.faults
            .insert(*phase, vec![io::ErrorKind::Other; *n].into());
    }
    let locks =
        ["a.md", "b.md", "c.md", "d.md", "e.md"].map(|key| (key.into(), Arc::new(Mutex::new(()))));
    let mut host = shared_counters(Host::new(io, locks.into()));
    host.stop();
    let done = host.launch();
    assert!(matches!(done, Disposition::Applied | Disposition::Pending));
    let mut f = Fixture {
        graph,
        app,
        trash,
        host,
        root,
    };
    // A record that cannot leave now is tried again: it holds up no save.
    for _ in 0..80 {
        f.host.advance_draft();
    }
    assert!(f.host.worker.as_ref().is_none_or(DraftWorker::tidies));
    // The binding reads each recovered page's file before any save.
    for key in f.host.pages.keys().cloned().collect::<Vec<_>>() {
        f.host.observe(&key);
    }
    f
}

fn start(f: Fixture) -> Fixture {
    start_with(f, &[])
}

/// At most `cuts` steps of what the running host does next.
fn run(f: &mut Fixture, mut cuts: usize) -> bool {
    while f.host.worker.is_some() {
        if cuts == 0 {
            return false;
        }
        cuts -= 1;
        f.host.advance_draft();
    }
    for _ in 0..5 {
        let keys = ["c.md", "d.md", "e.md", "b.md", "a.md"];
        for key in keys
            .into_iter()
            .filter(|key| f.host.keys.contains(key))
            .collect::<Vec<_>>()
        {
            // Or go on with the save an earlier run was cut off in.
            f.host.start_save(key);
            while f.host.job.is_some() {
                if cuts == 0 {
                    return false;
                }
                cuts -= 1;
                f.host.advance_save();
            }
        }
        for key in keys
            .into_iter()
            .filter(|key| f.host.keys.contains(key))
            .collect::<Vec<_>>()
        {
            if f.host.begin_draft_retiring(key) == Disposition::Pending {
                while f.host.worker.is_some() {
                    if cuts == 0 {
                        return false;
                    }
                    cuts -= 1;
                    f.host.advance_draft();
                }
            }
        }
    }
    true
}

fn at(f: &Fixture, key: &str) -> Option<String> {
    fs::read_to_string(f.graph.join(key)).ok()
}

fn trashed(f: &Fixture) -> Vec<String> {
    let files = fs::read_dir(&f.trash).unwrap();
    files
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect()
}

fn records(f: &Fixture) -> usize {
    f.host.fs.draft_files(true).len()
}

/// [a, b, c] on disk, once the host has nothing left to do and forgot it all.
fn ends(f: &mut Fixture, a: Option<&str>, b: &str, c: Option<&str>) {
    assert!(run(f, usize::MAX));
    let now = [at(f, "a.md"), at(f, "b.md"), at(f, "c.md")];
    assert_eq!(now, [a, Some(b), c].map(|t| t.map(String::from)));
    assert_eq!(records(f), 0, "nothing of the operation lives on");
    assert!(f.host.pages.values().all(|p| !p.risk && !p.conflict));
}

/// `key`'s text is in no file: it is held and recorded as unsaved text.
fn waits(f: &Fixture, key: &str, text: &str) {
    let page = &f.host.pages[key];
    assert!(page.conflict && page.risk, "{key} asks");
    assert_eq!(page.buf.as_deref(), Some(text.as_bytes()));
    let files = f.host.fs.draft_files(true);
    let mut records = files.iter().flat_map(|(_, b)| drafts::decode(b).unwrap());
    assert!(records.any(|r| r.page == key && r.bytes == page.buf));
}

/// `key` was changed by another program while its rename ran, so Tine asks;
/// "Use disk" ends the rename with [a, b, c] on disk.
fn asks_then(f: &mut Fixture, key: &str, a: Option<&str>, b: &str, c: Option<&str>) {
    assert!(run(f, usize::MAX));
    let asks: Vec<_> = f.host.pages.iter().filter(|(_, p)| p.conflict).collect();
    assert_eq!(asks.iter().map(|(k, _)| *k).collect::<Vec<_>>(), [key]);
    let give_up = gives_up(&f.host, key);
    f.send(key, give_up);
    ends(f, a, b, c);
}

#[test]
fn a_crash_at_every_step_of_a_rename_finishes_it_at_the_start() {
    let mut cuts = 0;
    loop {
        let mut f = renaming();
        let done = run(&mut f, cuts);
        let left = [at(&f, "a.md"), at(&f, "b.md"), at(&f, "c.md")];
        let mut f = start(f);
        let now = [at(&f, "a.md"), at(&f, "b.md"), at(&f, "c.md")];
        assert_eq!(now, left, "cut {cuts}: a start writes no page");
        ends(&mut f, None, RELINKED, Some(OLD));
        assert_eq!(trashed(&f), [OLD], "cut {cuts}");
        // Nothing is left for a later start.
        let mut f = start(f);
        assert!(f.host.pages.is_empty(), "cut {cuts}");
        ends(&mut f, None, RELINKED, Some(OLD));
        if done {
            break;
        }
        cuts += 1;
    }
    assert!(cuts > 10, "{cuts}");
}

/// Reviews 8f6eb45a9 F11 and F12, 9ddbe65c4 F9, 81aa28d35 F7: no link names
/// a page that is not the renamed one, however often Tine restarts.
#[test]
fn a_taken_or_changed_place_leaves_the_old_page_and_its_links() {
    // The old page changed and the new one never written: both pages.
    let f = renaming();
    fs::write(f.graph.join("a.md"), "- changed\n").unwrap();
    let mut f = start(start(f));
    asks_then(&mut f, "a.md", Some("- changed\n"), RELINKED, Some(OLD));
    // An unrelated file at the new name.
    let f = renaming();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    let mut f = start(start(f));
    ends(&mut f, Some(OLD), LINK, Some("- other\n"));
    assert!(trashed(&f).is_empty());
    // The old page changed too: the renamed text is on no page, so it waits.
    let f = renaming();
    fs::write(f.graph.join("a.md"), "- changed\n").unwrap();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    let mut f = start(start(f));
    assert!(run(&mut f, usize::MAX));
    waits(&f, "c.md", OLD);
    assert_eq!(at(&f, "a.md").as_deref(), Some("- changed\n"));
    assert_eq!(at(&f, "b.md").as_deref(), Some(LINK));
    assert_eq!(at(&f, "c.md").as_deref(), Some("- other\n"));
}

/// Another program changes a page with a rewritten link before its save. What
/// the rename made of it is joined with that, and is still the rename's: giving
/// up the new page takes the link back too, now or after a restart.
#[test]
fn a_joined_link_goes_back_with_its_rename() {
    let theirs = format!("{LINK}- theirs\n");
    // A merge nobody finished: the new page asks about it.
    let taken = "<<<<<<< a\n- one\n=======\n- two\n>>>>>>> b\n";
    for restarts in [false, true] {
        let mut f = renaming();
        fs::write(f.graph.join("c.md"), taken).unwrap();
        f.host.observe("c.md");
        f.host.start_save("c.md");
        assert!(f.host.pages["c.md"].conflict);
        fs::write(f.graph.join("b.md"), &theirs).unwrap();
        f.host.observe("b.md");
        f.host.start_save("b.md");
        let joined = f.host.pages["b.md"].buf.clone();
        assert_eq!(joined, text(&format!("{RELINKED}- theirs\n")));
        if restarts {
            for key in ["b.md", "c.md"] {
                f.host.begin_draft(key);
                f.drain();
            }
            f = start(f);
        } else {
            // It holds the rename up no less than before, and is let go with it.
            assert!(f.host.order.gated("b.md"));
            let give_up = gives_up(&f.host, "c.md");
            f.send("c.md", give_up);
        }
        ends(&mut f, Some(OLD), &theirs, Some(taken));
    }
}

/// Another program writes the new link itself, in its own layout or with more:
/// the page needs no save of Tine's, and the rename goes on to its end.
#[test]
fn a_link_another_program_rewrote_holds_no_rename_up() {
    for theirs in ["- see [[C]]\r\n", "- see [[C]]\n- theirs\n"] {
        let mut f = renaming();
        fs::write(f.graph.join("b.md"), theirs).unwrap();
        f.host.observe("b.md");
        ends(&mut f, None, theirs, Some(OLD));
        assert!(f.host.order.view().next().is_none());
    }
}

/// The new page was written, then something changed before the start.
#[test]
fn a_change_after_the_new_page_was_written_keeps_every_text() {
    let written = || {
        let mut f = renaming();
        assert_eq!(f.save("c.md"), Outcome::Published);
        f
    };
    // The old page changed: it stays beside the finished new one, and Tine asks.
    let f = written();
    fs::write(f.graph.join("a.md"), "- changed\n").unwrap();
    let mut f = start(f);
    asks_then(&mut f, "a.md", Some("- changed\n"), RELINKED, Some(OLD));
    // The new page changed: nothing more is done.
    let f = written();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    ends(&mut start(f), Some(OLD), LINK, Some("- other\n"));
    // A link page changed: Tine asks, and the old page waits for the answer.
    let f = written();
    fs::write(f.graph.join("b.md"), "- other [[A]]\n").unwrap();
    let mut f = start(f);
    assert!(run(&mut f, usize::MAX));
    assert_eq!(at(&f, "a.md").as_deref(), Some(OLD));
    asks_then(&mut f, "b.md", None, "- other [[A]]\n", Some(OLD));
    // The new page deleted, the old one too: the text comes back.
    let f = written();
    fs::remove_file(f.graph.join("c.md")).unwrap();
    fs::remove_file(f.graph.join("a.md")).unwrap();
    ends(&mut start(f), None, RELINKED, Some(OLD));
}

/// The old page is gone and something else stands at the new name: the text
/// is on no page, so the start asks.
#[test]
fn a_text_on_no_page_is_unsaved_text() {
    let f = renaming();
    fs::remove_file(f.graph.join("a.md")).unwrap();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    for f in [start(f)].map(start) {
        let page = &f.host.pages["c.md"];
        assert!(page.conflict && page.buf == text(OLD));
        assert_eq!(at(&f, "c.md").as_deref(), Some("- other\n"));
        assert_eq!(at(&f, "b.md").as_deref(), Some(LINK));
        assert_eq!(records(&f), 1);
    }
}

/// A removal that failed at a start is tried again, and like every removal
/// only beside its new page (reviews 9ddbe65c4 F5 and 81aa28d35 F4).
#[test]
fn an_old_page_not_removed_at_a_start_stays_when_the_new_one_is_deleted() {
    let mut f = start_with(renaming(), &[(Phase::TrashMove, 9)]);
    assert!(run(&mut f, usize::MAX));
    assert_eq!(at(&f, "a.md").as_deref(), Some(OLD));
    fs::remove_file(f.graph.join("c.md")).unwrap();
    f.host.fs.faults.clear();
    ends(&mut f, Some(OLD), RELINKED, None);
    assert!(trashed(&f).is_empty());
}

/// Text typed while the rename ran is the newest text of its page.
#[test]
fn text_typed_on_either_page_meanwhile_survives() {
    for saved in [false, true] {
        let mut f = renaming();
        assert_eq!(f.save("c.md"), Outcome::Published);
        f.edit("c.md", "- old and new\n");
        // A page with a record has it renewed before its save.
        assert_eq!(f.host.record_first("c.md"), Disposition::Pending);
        f.drain();
        if saved {
            assert_eq!(f.save("c.md"), Outcome::Published);
        }
        ends(&mut start(f), None, RELINKED, Some("- old and new\n"));
    }
    let mut f = renaming();
    f.edit("a.md", "- typed under the old name\n");
    assert_eq!(f.host.record_first("a.md"), Disposition::Pending);
    f.drain();
    ends(
        &mut start(f),
        Some("- typed under the old name\n"),
        RELINKED,
        Some(OLD),
    );
}

/// Typed on the new page before it was ever written. When the rename stops
/// it is in no file, so it waits; the old page and its link stand. When only
/// a write fails, it goes with the rename once that works.
#[test]
fn text_typed_on_a_new_page_never_written_survives_a_stopped_rename() {
    const TYPED: &str = "- old and new\n";
    let typed = || {
        let mut f = renaming();
        f.edit("c.md", TYPED);
        assert_eq!(f.host.record_first("c.md"), Disposition::Pending);
        f.drain();
        f
    };
    ends(&mut start(typed()), None, RELINKED, Some(TYPED));
    for phase in [Phase::PageTemp, Phase::PageRename] {
        let mut f = typed();
        for _ in 0..3 {
            f = start_with(f, &[(phase, 90)]);
            assert!(run(&mut f, usize::MAX));
            assert_eq!(f.host.pages["c.md"].buf, text(TYPED));
        }
        f.host.fs.faults.clear();
        ends(&mut f, None, RELINKED, Some(TYPED));
    }
    let f = typed();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    let mut f = start(f);
    for _ in 0..3 {
        assert!(run(&mut f, usize::MAX));
        waits(&f, "c.md", TYPED);
        let now = [at(&f, "a.md"), at(&f, "b.md"), at(&f, "c.md")];
        let stand = [OLD, LINK, "- other\n"];
        assert_eq!(now, stand.map(|t| Some(t.into())));
        f = start(f);
    }
}

/// A file made again under the old name after the rename was recorded is not
/// the one the rename removes, though it holds the same text.
#[test]
fn an_old_page_made_again_with_the_same_text_stays() {
    for written in [false, true] {
        let mut f = renaming();
        if written {
            assert_eq!(f.save("c.md"), Outcome::Published);
        }
        fs::remove_file(f.graph.join("a.md")).unwrap();
        fs::write(f.graph.join("a.md"), OLD).unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        let file = fs::File::options().append(true).open(f.graph.join("a.md"));
        file.unwrap().set_modified(later).unwrap();
        let mut f = start(start(f));
        asks_then(&mut f, "a.md", Some(OLD), RELINKED, Some(OLD));
        assert!(trashed(&f).is_empty());
    }
}

/// Each operation that removes a page, with the recovery folder broken. Text
/// typed under a renamed or merged page's old name is saved, and no start
/// removes it. On a deleted page it is asked about, and the file keeps the
/// deleted text until a start moves it to the trash.
#[test]
fn text_typed_on_a_page_an_operation_removes_is_saved_without_a_record() {
    const TYPED: &str = "- typed under the old name\n";
    for case in ["rename", "merge", "delete"] {
        for broken_starts in 0..3 {
            let mut f = fixture();
            let target = (case == "merge").then_some("- target\n");
            match case {
                "delete" => {
                    f.send("a.md", RequestKind::Open);
                    assert_eq!(f.host.delete("a.md"), Disposition::Pending);
                }
                _ => {
                    if let Some(target) = target {
                        fs::write(f.graph.join("c.md"), target).unwrap();
                    }
                    let new = format!("{}{OLD}", target.unwrap_or(""));
                    let effects = BTreeMap::from([
                        ("a.md".into(), (None, text(OLD))),
                        ("c.md".into(), (text(&new), target.and_then(text))),
                        ("b.md".into(), (text(RELINKED), text(LINK))),
                    ]);
                    let moves = [("c.md".to_string(), "a.md".to_string())];
                    assert_eq!(f.host.apply(&effects, &moves), Disposition::Pending);
                }
            }
            f.drain();
            let broken = [Phase::DraftTemp, Phase::DraftUnlink];
            for phase in broken {
                (f.host.fs.faults).insert(phase, vec![io::ErrorKind::Other; 9].into());
            }
            let c = target.map_or(OLD.to_string(), |t| format!("{t}{OLD}"));
            if case != "delete" {
                assert_eq!(f.save("c.md"), Outcome::Published);
            }
            f.edit("a.md", TYPED);
            // The host tries the record first, and saves when that fails.
            f.host.record_first("a.md");
            f.drain();
            if case == "delete" {
                assert!(f.host.pages["a.md"].conflict);
                assert_eq!(at(&f, "a.md").as_deref(), Some(OLD));
            } else {
                assert_eq!(f.save("a.md"), Outcome::Published, "{case}");
            }
            for broken in (0..4).map(|n| n < broken_starts) {
                let faults = [Phase::DraftTemp, Phase::DraftUnlink].map(|phase| (phase, 9));
                f = start_with(f, if broken { &faults } else { &[] });
                assert!(run(&mut f, usize::MAX));
                if case != "delete" {
                    assert_eq!(at(&f, "a.md").as_deref(), Some(TYPED), "{case}");
                } else if let Some(left) = at(&f, "a.md") {
                    assert_eq!(left, OLD);
                } else {
                    assert_eq!(trashed(&f), [OLD]);
                }
                let page = f.host.pages.get("a.md");
                assert!(page.is_none_or(|p| p.clean() || p.conflict), "{case}");
                if case != "delete" {
                    assert_eq!(at(&f, "c.md").as_ref(), Some(&c), "{case}");
                }
            }
        }
    }
}

/// While Tine runs the same check guards the removal: another program's text
/// at the new name, or none, keeps the old page; the user's own does not.
#[test]
fn a_running_rename_removes_the_old_page_only_beside_its_new_one() {
    for (typed, other) in [(true, None), (false, Some("- other\n")), (false, None)] {
        let mut f = renaming();
        assert_eq!(f.save("c.md"), Outcome::Published);
        assert_eq!(f.save("b.md"), Outcome::Published);
        if typed {
            f.edit("c.md", "- old and new\n");
            assert_eq!(f.save("c.md"), Outcome::Published);
            ends(&mut f, None, RELINKED, Some("- old and new\n"));
        } else {
            match other {
                Some(other) => fs::write(f.graph.join("c.md"), other).unwrap(),
                None => fs::remove_file(f.graph.join("c.md")).unwrap(),
            }
            ends(&mut f, Some(OLD), RELINKED, other);
            assert!(trashed(&f).is_empty());
        }
    }
}

fn seal(body: Vec<u8>) -> Vec<u8> {
    use sha2::{Digest, Sha256};
    let mut bytes = [b"TINEDRF2".as_slice(), &[2], &body].concat();
    bytes.extend_from_slice(&Sha256::digest(&bytes));
    bytes
}

fn record(page: &str, wseq: u64, base: &str, bytes: Option<&str>) -> Record {
    Record {
        page: page.into(),
        wseq,
        version: wseq,
        base: Base::Known((!base.is_empty()).then(|| Arc::from(base.as_bytes()))),
        bytes: bytes.map(|b| Arc::from(b.as_bytes())),
    }
}

fn plant(f: &Fixture, name: &str, bytes: &[u8]) {
    let dir = f.app.join("drafts-v2/test-graph");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join(name), bytes).unwrap();
}

/// An operation over several pages is one thing. With one place taken
/// nothing of it is done, so no link in a new page names a page that was
/// never made; an old page changed elsewhere stays, and Tine asks.
#[test]
fn a_namespace_rename_is_finished_whole_or_not_at_all() {
    let old = "- to [[A/x]]\n";
    let planted = |child: &str, taken: Option<&str>| {
        let f = fixture();
        fs::write(f.graph.join("a.md"), old).unwrap();
        fs::write(f.graph.join("d.md"), child).unwrap();
        if let Some(other) = taken {
            fs::write(f.graph.join("e.md"), other).unwrap();
        }
        let records = [
            record("c.md", 1, "", Some("- to [[C/x]]\n")),
            record("a.md", 2, old, None),
            record("e.md", 3, "", Some("- child\n")),
            record("d.md", 4, "- child\n", None),
        ];
        let name = drafts::op_name();
        plant(
            &f,
            &name,
            &drafts::encode_operation(&records, &[(0, 1), (2, 3)]),
        );
        start(f)
    };
    let mut f = planted("- child\n", None);
    ends(&mut f, None, LINK, Some("- to [[C/x]]\n"));
    assert_eq!(
        (at(&f, "d.md"), at(&f, "e.md").as_deref()),
        (None, Some("- child\n"))
    );
    let mut f = planted("- changed\n", None);
    asks_then(&mut f, "d.md", None, LINK, Some("- to [[C/x]]\n"));
    assert_eq!(
        (at(&f, "d.md").as_deref(), at(&f, "e.md").as_deref()),
        (Some("- changed\n"), Some("- child\n"))
    );
    // Both old pages still have their texts, the relinked one too.
    let mut f = planted("- child\n", Some("- other\n"));
    assert!(f.host.pages.is_empty());
    ends(&mut f, Some(old), LINK, None);
    assert_eq!(
        (at(&f, "d.md").as_deref(), at(&f, "e.md").as_deref()),
        (Some("- child\n"), Some("- other\n"))
    );
}

/// Files written by Tine up to 2 December: a "Use disk" ended its rename;
/// text typed over an endpoint is that page's text.
#[test]
fn an_older_tines_decision_ends_its_rename_and_keeps_its_text() {
    for typed in [None, Some("- typed\n")] {
        let f = renaming();
        let name = f.host.fs.draft_files(true)[0].0.clone();
        let records = drafts::decode(&f.host.fs.draft_files(true)[0].1).unwrap();
        let member = records.iter().position(|r| r.page == "a.md").unwrap();
        let id = name
            .strip_prefix("op-")
            .unwrap()
            .strip_suffix(".draft")
            .unwrap();
        let mut body = vec![0u8, 1];
        body.extend(uuid::Uuid::parse_str(id).unwrap().into_bytes());
        body.extend(postcard::to_stdvec(&(member as u32, 99u64)).unwrap());
        match typed {
            None => body.push(0),
            Some(t) => {
                body.push(2);
                let own = record("a.md", 9, OLD, Some(t));
                body.extend(postcard::to_stdvec(&(9u64, own.base, own.bytes)).unwrap());
            }
        }
        let page = drafts::page_name("a.md");
        let file = format!(
            "{}-{id}-{member}.draft",
            page.strip_suffix(".draft").unwrap()
        );
        plant(&f, &file, &seal(body));
        let mut f = start(f);
        if typed.is_none() {
            ends(&mut f, Some(OLD), LINK, None);
            continue;
        }
        // The typed text replaces the old page's, so the renamed text waits.
        assert!(run(&mut f, usize::MAX));
        assert_eq!((at(&f, "a.md").as_deref(), at(&f, "c.md")), (typed, None));
        waits(&f, "c.md", OLD);
    }
}

/// A decision file that cannot be read still ends its rename, whose old page
/// and links stand; the renamed text is the old page's.
#[test]
fn a_damaged_decision_ends_its_rename() {
    let f = renaming();
    let name = f.host.fs.draft_files(true)[0].0.clone();
    let id = &name["op-".len()..name.len() - ".draft".len()];
    let page = drafts::page_name("c.md");
    let page = page.strip_suffix(".draft").unwrap();
    plant(&f, &format!("{page}-{id}-0.draft"), b"TINEDRF2\x02 damaged");
    let mut f = start(f);
    ends(&mut f, Some(OLD), LINK, None);
    ends(&mut start(f), Some(OLD), LINK, None);
}

/// A record of several pages that names no moved page, as an earlier Tine left
/// it too: each page is saved by itself. The new page is written, since its
/// place is as the operation found it.
#[test]
fn a_record_without_moves_is_saved_page_by_page() {
    let f = fixture();
    let records = [
        record("b.md", 1, LINK, Some(RELINKED)),
        record("c.md", 2, "", Some("- new\n")),
    ];
    plant(&f, &drafts::op_name(), &drafts::encode(&records));
    let mut f = start(start(f));
    assert!(run(&mut f, usize::MAX));
    assert_eq!(at(&f, "b.md").as_deref(), Some(RELINKED));
    assert_eq!(
        (at(&f, "a.md").as_deref(), at(&f, "c.md").as_deref()),
        (Some(OLD), Some("- new\n"))
    );
    assert!(f.host.fs.draft_files(true).is_empty());
}

/// A text the user typed for a page without a file waits, however often Tine
/// starts: the first text of a new page, a page deleted elsewhere, and both
/// pages of a block move. So does the text of a page an operation made whose
/// place was taken, also when the place is free again later. No such text
/// is ever taken for one still to be written.
#[test]
fn text_without_a_file_waits_at_every_later_start() {
    let f = fixture();
    let typed = [
        record("c.md", 1, "", Some("- first\n")),
        record("d.md", 2, "- was here\n", Some("- was here, moved away\n")),
        record("e.md", 3, "", Some("- moved here\n")),
    ];
    for r in &typed {
        plant(
            &f,
            &drafts::page_name(&r.page),
            &drafts::encode(std::slice::from_ref(r)),
        );
    }
    let mut f = start(f);
    for _ in 0..3 {
        assert!(run(&mut f, usize::MAX));
        for r in &typed {
            assert_eq!(at(&f, &r.page), None, "{}", r.page);
            let text = String::from_utf8(r.bytes.as_deref().unwrap().to_vec()).unwrap();
            waits(&f, &r.page, &text);
        }
        f = start(f);
    }

    let f = fixture();
    let made = [
        record("c.md", 1, "", Some("- new\n")),
        record("d.md", 2, "", Some("- also new\n")),
    ];
    plant(&f, &drafts::op_name(), &drafts::encode(&made));
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    let mut f = start(f);
    for _ in 0..3 {
        assert!(run(&mut f, usize::MAX));
        assert_eq!(at(&f, "d.md").as_deref(), Some("- also new\n"));
        waits(&f, "c.md", "- new\n");
        let _ = fs::rename(f.graph.join("c.md"), f.root.path().join("gone.md"));
        f = start(f);
        assert_eq!(at(&f, "c.md"), None);
    }
}

/// "Use disk" on the text a stopped rename left: no later start has it again.
#[test]
fn a_waiting_new_page_given_up_stays_given_up() {
    let mut f = renaming();
    f.edit("c.md", "- old and new\n");
    assert_eq!(f.host.record_first("c.md"), Disposition::Pending);
    f.drain();
    fs::write(f.graph.join("c.md"), "- other\n").unwrap();
    let mut f = start(f);
    assert!(run(&mut f, usize::MAX));
    waits(&f, "c.md", "- old and new\n");
    f.send("c.md", gives_up(&f.host, "c.md"));
    f.drain();
    for _ in 0..3 {
        ends(&mut f, Some(OLD), LINK, Some("- other\n"));
        f = start(f);
    }
}

/// The recovery folder cannot be synced at the start, then works again in
/// the same run: the settled rename does not run a second time.
#[test]
fn a_recovery_folder_that_works_again_replays_nothing() {
    let mut f = start_with(renaming(), &[(Phase::DraftSync, 9)]);
    assert!(run(&mut f, usize::MAX));
    assert!(f.host.fs.draft_status().unavailable.is_some());
    assert_eq!(
        (at(&f, "a.md"), at(&f, "c.md").as_deref()),
        (None, Some(OLD))
    );
    // Another program makes the old page again and changes the new one.
    fs::write(f.graph.join("a.md"), OLD).unwrap();
    fs::write(f.graph.join("c.md"), "- newer\n").unwrap();
    f.host.fs.faults.clear();
    f.host.drafts_retry().unwrap();
    f.drain();
    ends(&mut f, Some(OLD), RELINKED, Some("- newer\n"));
    let mut f = start(f);
    ends(&mut f, Some(OLD), RELINKED, Some("- newer\n"));
}

/// The record's bytes are those of the versions out since 0.10.0-beta.2,
/// which so read what this one writes, and this one what they wrote.
#[test]
fn an_operations_record_keeps_its_bytes() {
    let records = [
        record("c.md", 7, "", Some(OLD)),
        record("a.md", 8, OLD, None),
    ];
    let hex = |bytes: Vec<u8>| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let moved = hex(drafts::encode_operation(&records, &[(0, 1)]));
    let plain = hex(drafts::encode(&records));
    let body = "632e6d640707000001062d206f6c640a04612e6d6408080001062d206f6c640a00";
    let sum = "d365496ce6b8c3b62d728f59026bfa79b792eb5e38325ba2d76402a902c31174";
    assert_eq!(
        moved,
        format!("54494e45445246320200000204{}010001{sum}", body)
    );
    let sum = "93cd5b908dfcfd9f7f7e524ca6eced3a108b83b17eeaa9c89bc92ee8a7232d33";
    assert_eq!(plain, format!("54494e4544524632020204{}{sum}", body));
}

/// The start of a rename over 2,000 link pages (run by hand: `--ignored`).
#[test]
#[ignore]
fn cost_of_a_start_with_two_thousand_links() {
    let f = Fixture::new();
    fs::write(f.graph.join("a.md"), OLD).unwrap();
    let mut all = vec![
        record("c.md", 1, "", Some(OLD)),
        record("a.md", 2, OLD, None),
    ];
    let mut locks = BTreeMap::new();
    for n in 0..2000u64 {
        let key = format!("r{n}.md");
        fs::write(f.graph.join(&key), LINK).unwrap();
        all.push(record(&key, n + 3, LINK, Some(RELINKED)));
        locks.insert(key, Arc::new(Mutex::new(())));
    }
    for key in ["a.md", "b.md", "c.md"] {
        locks.insert(key.into(), Arc::new(Mutex::new(())));
    }
    plant(
        &f,
        &drafts::op_name(),
        &drafts::encode_operation(&all, &[(0, 1)]),
    );
    let io = ProductionIo::attach(&f.graph, &f.app, "test-graph", &f.trash);
    let mut host = shared_counters(Host::new(io, locks));
    host.stop();
    let began = std::time::Instant::now();
    host.launch();
    let launched = began.elapsed();
    assert_eq!(host.fs.draft_files(true).len(), 1);
    let began = std::time::Instant::now();
    let links = (0..200).map(|n| format!("r{n}.md"));
    for key in ["c.md".into()].into_iter().chain(links) {
        host.observe(&key);
        assert_eq!(host.start_save(&key), Disposition::Pending);
        while host.job.is_some() {
            host.advance_save();
        }
    }
    eprintln!("launch {launched:?}; 200 link saves {:?}", began.elapsed());
}
