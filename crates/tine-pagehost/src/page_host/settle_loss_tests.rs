//! What a start leaves of a cut-off rename, merge, rename with a page beneath
//! it and Git pull, for all that can have happened to their pages since: on real
//! files with the starting process killed again and again, and in the file
//! model with the power cut at every disk call of the first start and of the
//! second.
use super::*;
use crate::page_host::model_fs::{ModelFs, Planted};
use std::process::Command;

const TARGET: &str = "- target\n";
const MERGED: &str = "- target\n- old\n";
const PARENT: &str = "- to [[C/x]]\n";
const PARENT_OLD: &str = "- to [[A/x]]\n";
const CHILD: &str = "- child\n";
const CHANGED: &str = "- changed\n";
const OTHER_NEW: &str = "- new\n";
const OTHER: &str = "- other\n";
const PULLED: &str = "- old\n- pulled\n";
const KEYS: [&str; 5] = ["a.md", "b.md", "c.md", "d.md", "e.md"];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Shape {
    Rename,
    Merge,
    Nested,
    /// Two new pages (c, d) and a changed one (a): no old page.
    Pull,
}
use Shape::*;

impl Shape {
    /// What the old page held, what stood at the new name, the new text.
    fn texts(self) -> (&'static str, Option<&'static str>, &'static str) {
        match self {
            Rename => (OLD, None, OLD),
            Merge => (OLD, Some(TARGET), MERGED),
            Nested => (PARENT_OLD, None, PARENT),
            Pull => (OLD, None, OTHER_NEW),
        }
    }

    fn end(self, row: &Row) -> End {
        *row.4.get(self as usize).unwrap_or(&Done)
    }

    fn before(self) -> Vec<(&'static str, &'static str)> {
        let (old, target, _) = self.texts();
        let mut pages = vec![("a.md", old), ("b.md", LINK)];
        pages.extend(target.map(|text| ("c.md", text)));
        pages.extend((self == Nested).then_some(("d.md", CHILD)));
        pages
    }

    fn operation(self) -> Vec<u8> {
        let (old, target, new) = self.texts();
        if self == Pull {
            return drafts::encode(&[
                record("a.md", 1, old, Some(PULLED)),
                record("c.md", 2, "", Some(new)),
                record("d.md", 3, "", Some(CHILD)),
            ]);
        }
        let mut records = vec![
            record("c.md", 1, target.unwrap_or(""), Some(new)),
            record("a.md", 2, old, None),
            record("b.md", 3, LINK, Some(RELINKED)),
        ];
        let mut pairs = vec![(0, 1)];
        if self == Nested {
            records.push(record("e.md", 4, "", Some(CHILD)));
            records.push(record("d.md", 5, CHILD, None));
            pairs.push((3, 4));
        }
        drafts::encode_operation(&records, &pairs)
    }
}

/// How a row ends: finished; finished beside an old page another program
/// changed, about which Tine asks; or stopped, with the new page's text beside
/// (it waits as unsaved text, or is [`joined`] with what another program wrote
/// into its file) or not (the old page still has its text).
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Done,
    Asks,
    Waits,
    Stands,
}
use End::*;

/// Since the crash: whether the new page had been written, what another
/// program then made of the old and of the new page (`None`: nothing,
/// `Some("")`: deleted), and the end for a rename, a merge and a rename with
/// a page beneath it.
type Row = (
    &'static str,
    bool,
    Option<&'static str>,
    Option<&'static str>,
    [End; 3],
);
const TABLE: [Row; 14] = [
    ("nothing changed", false, None, None, [Done; 3]),
    ("old deleted", false, Some(""), None, [Done; 3]),
    ("old replaced", false, Some(CHANGED), None, [Asks; 3]),
    ("written", true, None, None, [Done; 3]),
    ("written, old deleted", true, Some(""), None, [Done; 3]),
    (
        "written, old replaced",
        true,
        Some(CHANGED),
        None,
        [Asks; 3],
    ),
    // A new page that is missing was not written yet. A merge's target that
    // is missing is not what the merge was typed on.
    (
        "written, new deleted",
        true,
        None,
        Some(""),
        [Done, Stands, Done],
    ),
    (
        "written, both deleted",
        true,
        Some(""),
        Some(""),
        [Done, Waits, Done],
    ),
    (
        "written, new replaced",
        true,
        None,
        Some(OTHER),
        [Stands; 3],
    ),
    ("place taken", false, None, Some(OTHER), [Stands; 3]),
    (
        "place taken, old deleted",
        false,
        Some(""),
        Some(OTHER),
        [Waits; 3],
    ),
    (
        "place taken, old replaced",
        false,
        Some(CHANGED),
        Some(OTHER),
        [Waits; 3],
    ),
    (
        "written, both replaced",
        true,
        Some(CHANGED),
        Some(OTHER),
        [Waits; 3],
    ),
    (
        "target deleted",
        false,
        None,
        Some(""),
        [Done, Stands, Done],
    ),
];

type Pages = BTreeMap<String, String>;

/// The pages as the crash and the other program left them.
fn left(shape: Shape, row: &Row) -> Vec<(&'static str, Option<&'static str>)> {
    let (_, written, old, new, _) = *row;
    let mut writes = vec![];
    writes.extend(written.then_some(("c.md", Some(shape.texts().2))));
    let made = |text: &'static str| (!text.is_empty()).then_some(text);
    writes.extend(old.map(|text| ("a.md", made(text))));
    writes.extend(new.map(|text| ("c.md", made(text))));
    writes
}

/// The page of an operation that is over, made from a file another program has
/// rewritten since: both changes are in it, as in any page.
fn joined(shape: Shape, row: &Row) -> Option<(&'static str, &'static str)> {
    let waits = shape.end(row) == Waits && row.3 == Some(OTHER);
    match shape {
        Merge if waits => Some(("c.md", "- old\n- other\n")),
        Pull if row.2 == Some(CHANGED) => Some(("a.md", "- pulled\n- changed\n")),
        _ => None,
    }
}

/// How many pages Tine asks about at the row's end.
fn questions(shape: Shape, row: &Row, waits: &Pages) -> usize {
    waits.len() + usize::from(shape != Pull && shape.end(row) == Asks)
}

/// The pages at the row's end, and the texts that wait.
fn expected(shape: Shape, row: &Row) -> (Pages, Pages) {
    let mut pages: Pages = (shape.before().into_iter())
        .map(|(key, text)| (key.into(), text.into()))
        .collect();
    for (key, text) in left(shape, row) {
        match text {
            Some(text) => pages.insert(key.into(), text.into()),
            None => pages.remove(key),
        };
    }
    let (old, _, new) = shape.texts();
    let mut waits = Pages::new();
    if shape == Pull {
        // Page by page: written where nobody else wrote, else it waits.
        for (key, theirs, text) in [
            ("a.md", row.2.is_some(), PULLED),
            ("c.md", row.3 == Some(OTHER), new),
            ("d.md", false, CHILD),
        ] {
            let kept = if theirs { &mut waits } else { &mut pages };
            kept.insert(key.into(), text.into());
        }
        if let Some((key, text)) = joined(shape, row) {
            waits.remove(key);
            pages.insert(key.into(), text.into());
        }
        return (pages, waits);
    }
    match shape.end(row) {
        Done | Asks => {
            for (key, text) in [("a.md", old), ("d.md", CHILD)] {
                if pages.get(key).is_some_and(|now| now == text) {
                    pages.remove(key);
                }
            }
            pages.insert("b.md".into(), RELINKED.into());
            pages.insert("c.md".into(), new.into());
            if shape == Nested {
                pages.insert("e.md".into(), CHILD.into());
            }
        }
        Waits => match joined(shape, row) {
            Some((key, text)) => _ = pages.insert(key.into(), text.into()),
            None => _ = waits.insert("c.md".into(), new.into()),
        },
        Stands => assert_eq!(pages["a.md"], old),
    }
    (pages, waits)
}

/// What an operation adds to the text `was`.
fn adds(new: &str, was: &str) -> String {
    let added = new.split_inclusive('\n').filter(|line| !was.contains(line));
    added.collect()
}

/// `now` is `text`, or it joined with another program's.
fn holds(now: &str, text: &str) -> bool {
    text.lines().all(|line| now.lines().any(|l| l == line))
}

/// No text is gone: the new page's is a page's, waits or is still recorded;
/// the old page's stands, or was moved beside a page or text holding the new
/// one; and what another program wrote stands.
fn nothing_lost(shape: Shape, row: &Row, pages: &Pages, held: &Pages, trash: &[String]) {
    let (old, target, new) = shape.texts();
    let (new, pulled) = (&adds(new, target.unwrap_or("")), &adds(PULLED, old));
    let anywhere = |text: &str| {
        let mut texts = pages.values().chain(held.values());
        texts.any(|now| holds(now, text))
    };
    assert!(
        anywhere(new) || shape != Pull && anywhere(old),
        "{shape:?} {row:?}: {pages:?} {held:?}"
    );
    if shape == Pull {
        assert!(anywhere(pulled) && anywhere(CHILD), "{row:?}: {held:?}");
    } else if row.2.is_none() {
        assert!(anywhere(old) || trash.iter().any(|t| t == old), "{row:?}");
    }
    if row.2 == Some("") || row.2 == Some(CHANGED) {
        assert!(anywhere(new), "{shape:?} {row:?}: {pages:?} {held:?}");
    }
    for (key, text) in [("a.md", row.2), ("c.md", row.3)] {
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            let now = pages.get(key);
            assert!(now.is_some_and(|now| holds(now, text)), "{row:?}: {now:?}");
        }
    }
}

// Real files.

fn left_on_disk(shape: Shape, row: &Row) -> Fixture {
    let f = Fixture::new();
    for (key, text) in shape.before() {
        fs::write(f.graph.join(key), text).unwrap();
    }
    plant(&f, &drafts::op_name(), &shape.operation());
    for (key, text) in left(shape, row) {
        match text {
            Some(text) => fs::write(f.graph.join(key), text).unwrap(),
            None if f.graph.join(key).exists() => fs::remove_file(f.graph.join(key)).unwrap(),
            None => {}
        }
    }
    f
}

fn pages_of(f: &Fixture) -> Pages {
    (KEYS.iter())
        .filter_map(|key| Some((key.to_string(), at(f, key)?)))
        .collect()
}

fn held_of<F: HostIo>(host: &Host<F>) -> Pages {
    let text = |page: &Page| String::from_utf8(page.buf.as_ref()?.to_vec()).ok();
    (host.pages.iter())
        .filter(|(_, page)| page.risk)
        .filter_map(|(key, page)| Some((key.clone(), text(page)?)))
        .collect()
}

fn asks<F: HostIo>(host: &Host<F>) -> Vec<&str> {
    let pages = host.pages.iter().filter(|(_, page)| page.conflict);
    pages.map(|(key, _)| key.as_str()).collect()
}

/// The end of the table's row, now and after two more starts.
fn check(shape: Shape, row: &Row, mut f: Fixture, case: &str) {
    let (pages, waits) = expected(shape, row);
    for start_no in 1..=3 {
        assert!(run(&mut f, usize::MAX));
        let case = format!("{shape:?}, {}, {case}, start {start_no}", row.0);
        assert_eq!(pages_of(&f), pages, "{case}");
        assert_eq!(held_of(&f.host), waits, "{case}");
        let asked = questions(shape, row, &waits);
        assert_eq!(asks(&f.host).len(), asked, "{case}");
        // Two texts that wait share the start's record, or have one each.
        let files = records(&f);
        assert!((asked.min(1)..=asked).contains(&files), "{case}: {files}");
        nothing_lost(shape, row, &pages, &waits, &trashed(&f));
        f = start(f);
    }
}

#[test]
fn every_change_before_the_start_ends_as_the_table_says() {
    for shape in [Rename, Merge, Nested, Pull] {
        for row in &TABLE {
            check(shape, row, start(left_on_disk(shape, row)), "no cut");
        }
    }
}

/// A full and a read-only disk at the start: no text goes, and neither does
/// one at a later start with the disk working again.
#[test]
fn a_start_on_a_full_or_read_only_disk_loses_no_text() {
    for shape in [Rename, Merge, Nested, Pull] {
        for row in &TABLE {
            for faults in [
                vec![(Phase::PageTemp, 90)],
                vec![(Phase::PageTemp, 90), (Phase::TrashMove, 90)],
                vec![(Phase::TrashMove, 90)],
                vec![(Phase::PageRename, 90)],
                vec![(Phase::PageSync, 90)],
                vec![(Phase::TrashSync, 90)],
                vec![(Phase::DraftTemp, 90)],
                vec![(Phase::DraftUnlink, 90)],
                vec![(Phase::DraftSync, 90)],
            ] {
                let mut f = start_with(left_on_disk(shape, row), &faults);
                for _ in 0..3 {
                    nothing_lost(shape, row, &pages_of(&f), &held_of(&f.host), &trashed(&f));
                    f = start(f);
                    assert!(run(&mut f, usize::MAX));
                }
                // No link names a page that is not there.
                let pages = pages_of(&f);
                if pages["b.md"] == RELINKED {
                    assert!(pages.contains_key("c.md"), "{shape:?} {row:?} {faults:?}");
                }
            }
        }
    }
}

/// A write that fails at one start or at three, whichever it is, ends
/// nothing: once it works the operation ends as the table says, in the same
/// run or after another start.
#[test]
fn a_write_that_fails_at_the_starts_is_tried_again() {
    for shape in [Rename, Merge, Nested, Pull] {
        for row in &TABLE {
            let (pages, waits) = expected(shape, row);
            for phase in [
                Phase::PageTemp,
                Phase::PageRename,
                Phase::PageSync,
                Phase::TrashMove,
                Phase::TrashSync,
                Phase::DraftTemp,
                Phase::DraftUnlink,
            ] {
                for (starts, again) in [(1, false), (3, false), (3, true)] {
                    let mut f = left_on_disk(shape, row);
                    for _ in 0..starts {
                        f = start_with(f, &[(phase, 90)]);
                        run(&mut f, 200);
                    }
                    f.host.fs.faults.clear();
                    if again {
                        f = start(f);
                    }
                    assert!(run(&mut f, usize::MAX));
                    let case = format!("{shape:?}, {}, {phase:?} {starts} {again}", row.0);
                    assert_eq!(pages_of(&f), pages, "{case}");
                    assert_eq!(held_of(&f.host), waits, "{case}");
                    let asked = questions(shape, row, &waits);
                    assert_eq!(asks(&f.host).len(), asked, "{case}");
                }
            }
        }
    }
}

const WORKER: &str =
    "page_host::production_tests::settle_tests::settle_loss_tests::a_start_that_is_killed";

/// The steps a start is killed before, in the order it takes them.
const CUTS: [(Phase, usize); 14] = [
    (Phase::DraftSync, 0),
    (Phase::PageTemp, 0),
    (Phase::PageRename, 0),
    (Phase::PageSync, 0),
    (Phase::PageTemp, 1),
    (Phase::PageRename, 1),
    (Phase::PageSync, 1),
    (Phase::TrashMove, 0),
    (Phase::TrashSync, 0),
    (Phase::TrashMove, 1),
    (Phase::DraftTemp, 0),
    (Phase::DraftRename, 0),
    (Phase::DraftUnlink, 0),
    (Phase::DraftSync, 1),
];

#[test]
fn a_start_that_is_killed() {
    let Some(root) = std::env::var_os("TINE_SETTLE_ROOT").map(PathBuf::from) else {
        return;
    };
    let cut: usize = std::env::var("TINE_SETTLE_CUT").unwrap().parse().unwrap();
    crate::page_host::production::ATTACH_ABORT.with(|at| at.set(Some(CUTS[cut])));
    let (graph, app) = (root.join("graph"), root.join("app"));
    let io = ProductionIo::attach(&graph, &app, "test-graph", &graph.join("logseq/.recycle"));
    let locks = KEYS.map(|key| (key.into(), Arc::new(Mutex::new(()))));
    let mut host = Host::new(io, locks.into());
    host.stop();
    host.launch();
    while host.worker.is_some() {
        host.advance_draft();
    }
    if std::env::var_os("TINE_SETTLE_PULL").is_some() {
        let text = super::text;
        let effects = BTreeMap::from([
            ("a.md".to_string(), (text(PULLED), text(OLD))),
            ("c.md".to_string(), (text(OTHER_NEW), None)),
            ("d.md".to_string(), (text(CHILD), None)),
        ]);
        assert_eq!(host.apply(&effects, &[]), Disposition::Pending);
        while host.worker.is_some() {
            host.advance_draft();
        }
    }
    saves(&mut host);
}

/// Each page's file read, the pages saved in the order they wait for each
/// other, and the records they leave.
fn saves<F: HostIo>(host: &mut Host<F>) {
    let keys = host.pages.keys().cloned().collect::<Vec<_>>();
    for key in &keys {
        host.observe(key);
    }
    for key in keys.iter().cycle().take(3 * keys.len()) {
        if host.start_save(key) == Disposition::Pending {
            turns(host, |host| {
                host.job.is_some() && host.advance_save() != Disposition::Disabled
            });
        }
    }
    // With the recovery folder out of order, records stay until the next start.
    let down = host.fs.draft_status().unavailable.is_some();
    for key in keys.iter().filter(|_| !down) {
        if host.begin_draft_retiring(key) == Disposition::Pending {
            turns(host, |host| {
                host.worker.is_some() && host.advance_draft() != Disposition::Disabled
            });
        }
    }
}

/// `step` until it has nothing more to do, which must come.
fn turns<F: HostIo>(host: &mut Host<F>, step: impl Fn(&mut Host<F>) -> bool) {
    for _ in 0..500 {
        if !step(host) {
            return;
        }
    }
    let worker = host
        .worker
        .as_ref()
        .map(|w| (&w.task, &w.effect, w.remaining.len()));
    panic!("no end: job {}, worker {worker:?}", host.job.is_some());
}

/// The starting process killed at `CUTS[cut]`; whether it got there.
fn killed(f: &Fixture, cut: usize) -> bool {
    killed_in(f, cut, &[])
}

/// The same of a process that pulls once it has started.
fn killed_in(f: &Fixture, cut: usize, pulling: &[(&str, &str)]) -> bool {
    let output = Command::new(tine_store::test_binary::own_test_binary())
        .args(["--exact", WORKER, "--nocapture"])
        .envs(pulling.iter().copied())
        .env("TINE_SETTLE_ROOT", f.root.path())
        .env("TINE_SETTLE_CUT", cut.to_string())
        .output()
        .unwrap();
    // A panic exits with 101: it is no kill.
    let log = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.code() != Some(101), "cut {cut}: {log}");
    !output.status.success()
}

/// Every row: a first start killed at one step, the next at a later one, and
/// so on to the last; then a start nobody kills.
fn kills(shape: Shape) {
    let mut deaths = 0;
    for row in &TABLE {
        let f = left_on_disk(shape, row);
        for cut in 0..CUTS.len() {
            deaths += usize::from(killed(&f, cut));
        }
        check(shape, row, start(f), "killed at every step in turn");
    }
    eprintln!("{shape:?}: {deaths} starts killed");
    assert!(deaths >= 2 * TABLE.len(), "{deaths}");
}

#[test]
fn starts_killed_one_after_the_other_settle_a_rename() {
    kills(Rename);
}

#[test]
fn starts_killed_one_after_the_other_settle_a_merge() {
    kills(Merge);
}

#[test]
fn starts_killed_one_after_the_other_settle_a_nested_rename() {
    kills(Nested);
}

#[test]
fn starts_killed_one_after_the_other_settle_a_pull() {
    kills(Pull);
}

/// A pull killed at each of its writes, then starts killed at each of theirs:
/// all of its pages, or none when its record had not reached the disk, and
/// nothing left that would hold up the next pull.
#[test]
fn a_pull_killed_at_each_write_ends_with_all_of_its_pages() {
    let (before, mut recorded) = (Pages::from([("a.md".into(), OLD.into())]), 0);
    let whole = Pages::from(
        [("a.md", PULLED), ("c.md", OTHER_NEW), ("d.md", CHILD)]
            .map(|(key, text)| (key.into(), text.into())),
    );
    for cut in 0..CUTS.len() {
        let f = Fixture::new();
        fs::remove_file(f.graph.join("b.md")).unwrap();
        fs::write(f.graph.join("a.md"), OLD).unwrap();
        let died = killed_in(&f, cut, &[("TINE_SETTLE_PULL", "1")]);
        let left = fs::read_dir(f.app.join("drafts-v2/test-graph")).unwrap();
        let mut left = left.map(|file| file.unwrap().file_name());
        let record = left.any(|name| name.to_string_lossy().ends_with(".draft"));
        let started = record || pages_of(&f) != before;
        recorded += usize::from(record);
        for again in 0..CUTS.len() {
            killed(&f, again);
        }
        let mut f = f;
        for start_no in 1..=3 {
            f = start(f);
            assert!(run(&mut f, usize::MAX));
            let case = format!("cut {cut} ({died}), start {start_no}");
            assert_eq!(
                pages_of(&f),
                if started { &whole } else { &before }.clone(),
                "{case}"
            );
            assert!(
                held_of(&f.host).is_empty() && asks(&f.host).is_empty(),
                "{case}"
            );
            assert_eq!(records(&f), 0, "{case}");
        }
    }
    assert!(recorded >= 8, "{recorded}");
}

// The file model.

fn left_in_model(shape: Shape, row: &Row) -> ModelFs {
    let mut fs = ModelFs::default();
    for (key, text) in shape.before() {
        fs.external(key, super::text(text), true);
    }
    let mut vehicle = Vehicle::write(drafts::op_name(), &[]);
    vehicle.bytes = Some(shape.operation());
    while !matches!(vehicle.stage, Stage::Present | Stage::Absent) {
        vehicle.advance(&mut fs);
    }
    assert_eq!(vehicle.stage, Stage::Present);
    for (key, now) in left(shape, row) {
        fs.external(key, now.and_then(super::text), true);
    }
    fs.calls.clear();
    fs
}

/// A start over `fs` and the saves after it, the process dying at `call`.
fn started(mut fs: ModelFs, call: Option<usize>) -> (Host<ModelFs>, bool) {
    fs.calls.clear();
    fs.planted.extend(call.map(|call| (call, Planted::Death)));
    let locks = KEYS.map(|key| (key.into(), Arc::new(Mutex::new(()))));
    let mut host = Host::new(fs, locks.into());
    host.stop();
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        host.launch();
        while host.worker.is_some() {
            host.advance_draft();
        }
        saves(&mut host);
        host.fs.planted.clear();
    }));
    (host, end.is_err())
}

fn model_pages(fs: &ModelFs) -> Pages {
    let text = |bytes: &Arc<[u8]>| String::from_utf8(bytes.to_vec()).unwrap();
    (fs.files.iter())
        .filter_map(|(key, bytes)| Some((key.strip_prefix("graph/")?.to_string(), text(bytes))))
        .filter(|(key, _)| KEYS.contains(&key.as_str()))
        .collect()
}

/// The power goes: the unsynced pages of `mask` survive as they are.
fn cut_power(host: &Host<ModelFs>, mask: usize) -> ModelFs {
    let mut fs = host.fs.clone();
    let keep = KEYS.iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1);
    fs.power(&keep.map(|(_, key)| key.to_string()).collect(), false);
    fs
}

fn power_cuts(shape: Shape) {
    let mut cuts = 0;
    for row in &TABLE {
        let (pages, waits) = expected(shape, row);
        let first = left_in_model(shape, row);
        let ends = |fs: ModelFs, case: &dyn Fn() -> String| {
            let (host, _) = started(fs, None);
            assert_eq!(model_pages(&host.fs), pages, "{}", case());
            assert_eq!(held_of(&host), waits, "{}", case());
            assert_eq!(
                asks(&host).len(),
                questions(shape, row, &waits),
                "{}",
                case()
            );
        };
        ends(first.clone(), &|| format!("{shape:?}, {}, no cut", row.0));
        for call in 1.. {
            let (died, mut seen) = (started(first.clone(), Some(call)), BTreeSet::new());
            for mask in 0..32 {
                let second = cut_power(&died.0, mask);
                // Masks that keep the same files are one outcome.
                if !seen.insert(format!("{:?}", second.files)) {
                    continue;
                }
                cuts += 1;
                let case = || format!("{shape:?}, {}, call {call}, mask {mask}", row.0);
                ends(second.clone(), &case);
                for again in 1.. {
                    let (host, died) = started(second.clone(), Some(again));
                    for mask in [0, 31] {
                        let third = cut_power(&host, mask);
                        cuts += 1;
                        // A third start dies at the same step, then a fourth.
                        let (host, _) = started(third, Some(again));
                        ends(cut_power(&host, mask), &|| {
                            format!("{}, again at {again}, mask {mask}", case())
                        });
                    }
                    if !died {
                        break;
                    }
                }
            }
            if !died.1 {
                break;
            }
        }
    }
    eprintln!("{shape:?}: {cuts} power cuts");
}

#[test]
fn the_power_cut_at_every_call_of_the_starts_settles_a_rename() {
    power_cuts(Rename);
}

#[test]
fn the_power_cut_at_every_call_of_the_starts_settles_a_merge() {
    power_cuts(Merge);
}

#[test]
fn the_power_cut_at_every_call_of_the_starts_settles_a_nested_rename() {
    power_cuts(Nested);
}

#[test]
fn the_power_cut_at_every_call_of_the_starts_settles_a_pull() {
    power_cuts(Pull);
}

/// A disk call that fails at the start, whichever it is, loses no text.
#[test]
fn a_failure_at_every_call_of_the_start_loses_no_text() {
    std::thread::scope(|threads| {
        for shape in [Rename, Merge, Nested, Pull] {
            threads.spawn(move || failures(shape));
        }
    });
}

fn failures(shape: Shape) {
    for row in &TABLE {
        for call in 1.. {
            let mut fs = left_in_model(shape, row);
            fs.planted.insert(call, Planted::Failure);
            let (host, died) = started(fs, None);
            assert!(!died);
            let reached = host.fs.calls.len() >= call;
            let mut fs = host.fs.clone();
            fs.crash();
            let (last, _) = started(fs, None);
            for host in [&host, &last] {
                let trash: Vec<_> = (host.fs.files.iter())
                    .filter(|(key, _)| key.starts_with("trash/"))
                    .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
                    .collect();
                nothing_lost(shape, row, &model_pages(&host.fs), &held_of(host), &trash);
            }
            if !reached {
                break;
            }
        }
    }
}

/// Another program writes one of the pages before any disk call of the
/// start: that text is not replaced, and none of the operation's goes. An
/// old page written in the instant before its removal is in the trash; one
/// that writes over the new page after Tine wrote it, or over the old page a
/// stopped rename leaves alone, has replaced the text itself.
#[test]
fn a_page_written_at_any_call_of_the_start_is_not_replaced() {
    const THEIRS: &str = "- written during the start\n";
    for shape in [Rename, Merge, Nested, Pull] {
        for row in &TABLE {
            let calls = started(left_in_model(shape, row), None).0.fs.calls;
            // The new page's own write: a pull's changed page is saved first.
            let first = usize::from(shape == Pull && row.2.is_none());
            let mut renames = (0..)
                .zip(&calls)
                .filter(|(_, call)| **call == Phase::PageRename);
            let written = renames.nth(first).map(|(n, _)| n);
            for key in KEYS {
                for call in 1.. {
                    let mut fs = left_in_model(shape, row);
                    let write = Planted::Write(key.into(), super::text(THEIRS));
                    fs.planted.insert(call, write);
                    let (host, died) = started(fs, None);
                    assert!(!died);
                    if host.fs.calls.len() < call {
                        break;
                    }
                    let (pages, held) = (model_pages(&host.fs), held_of(&host));
                    let trash = |text: &str| {
                        let mut files = host.fs.files.iter();
                        files.any(|(k, b)| k.starts_with("trash/") && **b == *text.as_bytes())
                    };
                    let case = format!("{shape:?}, {}, {key} at {call}: {pages:?}", row.0);
                    // Alone, or joined with the operation's text.
                    let theirs = pages.get(key).is_some_and(|text| holds(text, THEIRS));
                    let removed = shape != Pull && ["a.md", "d.md"].contains(&key) && trash(THEIRS);
                    assert!(theirs || removed, "{case}");
                    let ours = row.1 || written.is_some_and(|n: usize| call > n + 1);
                    let stands = shape.end(row) == Stands;
                    if key == "c.md" && ours || key == "a.md" && stands {
                        continue;
                    }
                    let (old, target, new) = shape.texts();
                    let new = &adds(new, target.unwrap_or(""));
                    let mut texts = pages.values().chain(held.values());
                    // Taken before the start's look: the old page has its own text.
                    let links_stand = key == "b.md" || pages["b.md"] == LINK;
                    let stopped = shape != Pull && links_stand;
                    let kept = stopped && pages.get("a.md").is_some_and(|text| text == old);
                    assert!(
                        texts.any(|text| holds(text, new)) || trash(new) || kept,
                        "{case} {held:?}"
                    );
                }
            }
        }
    }
}
