//! The old page of a running rename: its file goes, by the trash or under text
//! typed on it, only while the new page's file holds its text. And a record of
//! several pages stays readable when its first write fails.
use super::*;

const TYPED: &str = "- typed under the old name\n";
const OTHER: &str = "- other\n";
const CHILD: &str = "- child\n";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Rename,
    Merge,
    Nested,
}
use Shape::*;

impl Shape {
    /// The new page's text.
    fn new_text(self) -> &'static str {
        [OLD, "- target\n- old\n", OLD][self as usize]
    }
}

/// The operation recorded and applied; no page is saved yet.
fn moving(shape: Shape) -> Fixture {
    let f = fixture();
    if shape == Merge {
        fs::write(f.graph.join("c.md"), "- target\n").unwrap();
    }
    if shape == Nested {
        fs::write(f.graph.join("d.md"), CHILD).unwrap();
    }
    let mut f = start(f);
    let target = (shape == Merge).then_some("- target\n");
    let mut effects = BTreeMap::from([
        ("a.md".into(), (None, text(OLD))),
        (
            "c.md".into(),
            (text(shape.new_text()), target.and_then(text)),
        ),
        ("b.md".into(), (text(RELINKED), text(LINK))),
    ]);
    let mut moves = vec![("c.md".to_string(), "a.md".to_string())];
    if shape == Nested {
        effects.insert("d.md".into(), (None, text(CHILD)));
        effects.insert("e.md".into(), (text(CHILD), None));
        moves.push(("e.md".into(), "d.md".into()));
    }
    assert_eq!(f.host.apply(&effects, &moves), Disposition::Pending);
    f.drain();
    f
}

/// The new pages are written, the link page is not; then text is typed under
/// the old name and another program deletes the new page or puts `other` there.
fn typed_then_new_page_gone(shape: Shape, other: Option<&str>) -> Fixture {
    let mut f = moving(shape);
    assert_eq!(f.save("c.md"), Outcome::Published);
    if shape == Nested {
        assert_eq!(f.save("e.md"), Outcome::Published);
    }
    f.edit("a.md", TYPED);
    assert_eq!(f.host.record_first("a.md"), Disposition::Pending);
    f.drain();
    match other {
        Some(other) => fs::write(f.graph.join("c.md"), other).unwrap(),
        None => fs::remove_file(f.graph.join("c.md")).unwrap(),
    }
    f
}

/// Every text Tine still has: in a page's file, held unsaved, or in the trash.
fn texts(f: &Fixture) -> Vec<String> {
    let files = ["a.md", "b.md", "c.md", "d.md", "e.md"].iter();
    let held = f.host.pages.values().filter(|page| page.risk);
    let held =
        held.filter_map(|page| Some(String::from_utf8(page.buf.as_ref()?.to_vec()).unwrap()));
    (files.filter_map(|key| at(f, key)))
        .chain(held)
        .chain(trashed(f))
        .collect()
}

#[test]
fn text_typed_on_an_old_page_asks_when_the_new_page_is_gone() {
    for shape in [Rename, Merge, Nested] {
        for other in [None, Some(OTHER)] {
            let mut f = typed_then_new_page_gone(shape, other);
            assert!(run(&mut f, usize::MAX));
            let case = format!("{shape:?} {other:?}");
            assert_eq!(at(&f, "a.md").as_deref(), Some(OLD), "{case}");
            assert_eq!(at(&f, "b.md").as_deref(), Some(RELINKED), "{case}");
            waits(&f, "a.md", TYPED);
            // The rename is over, and the question stands at later starts.
            for _ in 0..2 {
                assert_eq!(records(&f), 1, "{case}");
                f = start(f);
                assert!(run(&mut f, usize::MAX));
                waits(&f, "a.md", TYPED);
                assert_eq!(at(&f, "a.md").as_deref(), Some(OLD), "{case}");
            }
            // One answer ends it, although the new page still is not there.
            f.send(
                "a.md",
                RequestKind::Submit {
                    bytes: text(TYPED),
                    version: f.host.pages["a.md"].version,
                    resolve: Some(text(OLD)),
                },
            );
            ends(&mut f, Some(TYPED), RELINKED, other);
        }
    }
}

/// The same with Tine killed at each step, and once more in the next session.
#[test]
fn no_kill_loses_the_old_text_or_the_one_typed_over_it() {
    for shape in [Rename, Merge, Nested] {
        for other in [None, Some(OTHER)] {
            for cuts in 0.. {
                let mut f = typed_then_new_page_gone(shape, other);
                let done = run(&mut f, cuts);
                for again in [cuts, 3, usize::MAX] {
                    f = start(f);
                    run(&mut f, again);
                }
                let (left, case) = (texts(&f), format!("{shape:?} {other:?} cut {cuts}"));
                assert!(left.iter().any(|t| t == TYPED), "{case}: {left:?}");
                let old = |t: &String| t == OLD || t == shape.new_text();
                assert!(left.iter().any(old), "{case}: {left:?}");
                if let Some(other) = other {
                    assert_eq!(at(&f, "c.md").as_deref(), Some(other), "{case}");
                }
                if done {
                    break;
                }
            }
        }
    }
}

/// The new page is as Tine wrote it: text typed under the old name is saved
/// without a question, and before the new page is written it waits for nothing.
#[test]
fn text_typed_on_an_old_page_is_saved_beside_its_new_page() {
    for shape in [Rename, Merge, Nested] {
        for written in [false, true] {
            let mut f = moving(shape);
            if written {
                assert_eq!(f.save("c.md"), Outcome::Published);
            }
            f.edit("a.md", TYPED);
            assert_eq!(f.save("a.md"), Outcome::Published, "{shape:?} {written}");
            assert_eq!(at(&f, "a.md").as_deref(), Some(TYPED));
            ends(&mut f, Some(TYPED), RELINKED, Some(shape.new_text()));
        }
    }
}

/// The first save under the old name failed until the new page was written:
/// it replaces the old text all the same, so it looks at the new page too.
#[test]
fn text_typed_before_the_new_page_was_written_looks_at_it_too() {
    let mut f = moving(Rename);
    f.edit("a.md", TYPED);
    f.host
        .fs
        .faults
        .insert(Phase::PageTemp, vec![io::ErrorKind::Other].into());
    assert_eq!(f.save("a.md"), Outcome::Failed);
    assert_eq!(f.save("c.md"), Outcome::Published);
    fs::remove_file(f.graph.join("c.md")).unwrap();
    assert!(run(&mut f, usize::MAX));
    waits(&f, "a.md", TYPED);
    assert_eq!(at(&f, "a.md").as_deref(), Some(OLD));
}

/// Another program removed the old page of one new page; the user gives up the
/// other new page. The first new page's text is on no page, so it is written.
#[test]
fn a_rename_given_up_keeps_the_new_page_whose_old_page_is_gone() {
    let mut f = moving(Nested);
    fs::remove_file(f.graph.join("d.md")).unwrap();
    f.host.observe("d.md");
    fs::write(f.graph.join("c.md"), OTHER).unwrap();
    f.host.observe("c.md");
    let give_up = gives_up(&f.host, "c.md");
    f.send("c.md", give_up);
    ends(&mut f, Some(OLD), LINK, Some(OTHER));
    assert_eq!(at(&f, "e.md").as_deref(), Some(CHILD));
    assert_eq!(at(&f, "d.md"), None);
}

/// A pull's pages d and e are not written yet when a rename takes its page c:
/// their copy fails once, in this session or at the next start.
#[test]
fn a_copy_of_several_pages_is_read_again_after_its_first_write_failed() {
    let faults = [(Phase::DraftTemp, 1)];
    for at_a_start in [false, true] {
        let f = fixture();
        fs::remove_file(f.graph.join("a.md")).unwrap();
        let mut f = start(f);
        let pulled = ["c.md", "d.md", "e.md"];
        let effects = pulled.map(|key| (key.to_string(), (text(key), None)));
        assert_eq!(f.host.apply(&effects.into(), &[]), Disposition::Pending);
        f.drain();
        assert_eq!(f.save("c.md"), Outcome::Published);
        let effects = BTreeMap::from([
            ("a.md".into(), (text("c.md"), None)),
            ("c.md".into(), (None, text("c.md"))),
        ]);
        let moves = [("a.md".to_string(), "c.md".to_string())];
        assert_eq!(f.host.apply(&effects, &moves), Disposition::Pending);
        while f.host.pages["c.md"].buf.is_some() {
            f.host.advance_draft();
        }
        if at_a_start {
            f = start_with(f, &faults);
        } else {
            let once = vec![io::ErrorKind::Other];
            f.host.fs.faults.insert(Phase::DraftTemp, once.into());
        }
        f.drain();
        assert!(f.host.fs.faults.values().all(|left| left.is_empty()));
        let scan = drafts::scan(f.host.fs.draft_files(true));
        assert_eq!(scan.unreadable, BTreeSet::new());
        assert_eq!(scan.made, BTreeSet::from(["d.md".into(), "e.md".into()]));
        let mut f = start(f);
        assert!(run(&mut f, usize::MAX));
        let now = ["a.md", "c.md", "d.md", "e.md"].map(|key| at(&f, key));
        assert_eq!(
            now,
            [Some("c.md"), None, Some("d.md"), Some("e.md")].map(|t| t.map(String::from))
        );
        assert!(f.host.pages.values().all(|page| !page.conflict));
        assert_eq!(records(&f), 0);
    }
}

/// "Use disk" on the unwritten new page gives the rename up for good, whatever
/// is typed under the old name or on a new page, and however long no save works.
#[test]
fn a_rename_given_up_stays_given_up_over_every_start() {
    for shape in [Rename, Merge, Nested] {
        for typed_on in ["a.md", "c.md", "e.md"] {
            if typed_on == "e.md" && shape != Nested {
                continue;
            }
            // Typed before the answer, or after it.
            for before in [true, false] {
                if before && typed_on == "c.md" {
                    continue; // that text is what the answer gives up
                }
                for starts in 1..=3 {
                    let case = format!("{shape:?} {typed_on} {before} {starts}");
                    let mut f = moving(shape);
                    let stood = at(&f, "c.md");
                    let no_save = |f: &mut Fixture| {
                        let faults = vec![io::ErrorKind::Other; 1000];
                        f.host.fs.faults.insert(Phase::PageTemp, faults.into());
                    };
                    no_save(&mut f);
                    let typed = |f: &mut Fixture| {
                        f.edit(typed_on, TYPED);
                        f.host.record_first(typed_on);
                        f.drain();
                    };
                    if before {
                        typed(&mut f);
                    }
                    fs::write(f.graph.join("c.md"), OTHER).unwrap();
                    f.host.observe("c.md");
                    let give_up = gives_up(&f.host, "c.md");
                    f.send("c.md", give_up);
                    if !before {
                        typed(&mut f);
                    }
                    assert!(run(&mut f, usize::MAX));
                    // What was in the way is gone again.
                    match &stood {
                        Some(text) => fs::write(f.graph.join("c.md"), text).unwrap(),
                        None => fs::remove_file(f.graph.join("c.md")).unwrap(),
                    }
                    for _ in 0..starts {
                        f = start(f);
                        no_save(&mut f);
                        assert!(run(&mut f, usize::MAX));
                    }
                    f.host.fs.faults.clear();
                    assert!(run(&mut f, usize::MAX));
                    assert_eq!(at(&f, "c.md"), stood, "{case}: it does not come back");
                    assert_eq!(at(&f, "b.md").as_deref(), Some(LINK), "{case}");
                    if typed_on != "a.md" {
                        assert_eq!(at(&f, "a.md").as_deref(), Some(OLD), "{case}");
                    }
                    let left = texts(&f);
                    assert!(left.iter().any(|t| t == TYPED), "{case}: {left:?}");
                }
            }
        }
    }
}

/// The rename is done but for text typed again under the old name: its record
/// goes, so a later start asks nothing about the new page typed on since.
#[test]
fn a_rename_that_is_done_is_not_kept_by_more_typing_under_the_old_name() {
    let mut f = moving(Rename);
    assert_eq!(f.save("c.md"), Outcome::Published);
    f.edit("a.md", TYPED);
    assert_eq!(f.save("a.md"), Outcome::Published);
    f.edit("a.md", "- typed again\n");
    let faults = vec![io::ErrorKind::Other; 1000];
    f.host.fs.faults.insert(Phase::PageTemp, faults.into());
    assert_eq!(f.host.record_first("a.md"), Disposition::Pending);
    f.drain();
    f.host.fs.faults.clear();
    assert_eq!(f.save("b.md"), Outcome::Published);
    let faults = vec![io::ErrorKind::Other; 1000];
    f.host.fs.faults.insert(Phase::PageTemp, faults.into());
    assert!(run(&mut f, usize::MAX));
    fs::write(f.graph.join("c.md"), OTHER).unwrap();
    let mut f = start(f);
    ends(&mut f, Some("- typed again\n"), RELINKED, Some(OTHER));
}
