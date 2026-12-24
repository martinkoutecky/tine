//! A save is done only when the bytes it reads back are the bytes it wrote.
//! Another program's version put there first, in place or as a new file, leaves
//! the save undone: the text stays, and meets that version as a conflict.
use super::*;

/// How another program puts its version on the page's path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    InPlace,
    NewFile,
}

/// When it does: before the read back opens the page, or in the read, before
/// its first byte or after its last.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum When {
    BeforeOpen,
    BeforeFirstByte,
    AfterLastByte,
}

fn deliver(path: &Path, way: Way, bytes: &str) {
    // Past the clock tick of the save's own write: a change in the same tick
    // that keeps the size can't be told from none (storage contract, L1).
    std::thread::sleep(std::time::Duration::from_millis(20));
    if way == Way::InPlace {
        return fs::write(path, bytes).unwrap();
    }
    let side = path.with_file_name(".delivered.tmp");
    fs::write(&side, bytes).unwrap();
    rename_over(&side, path).unwrap();
}

/// Save `page`, which holds unsaved text, while another program delivers
/// `theirs`: the save's outcome and the failed step it names.
fn save_with_delivery(
    f: &mut Fixture,
    way: Way,
    when: When,
    theirs: &'static str,
) -> (Outcome, Option<&'static str>) {
    let act = move |path: &Path| deliver(path, way, theirs);
    match when {
        When::BeforeOpen => {
            let path = f.graph.join("a.md");
            tine_files::atomic_file::on_step(&path.clone(), "inspect", move || {
                act(&path);
                Ok(())
            });
            save_around_directory_sync(f, "a.md", |_| {})
        }
        When::BeforeFirstByte => save_with_publication_read(f, "a.md", act),
        When::AfterLastByte => {
            let arm = |run| PUBLICATION_READ_HOOK.set(Some(run));
            save_with_read_hook(f, "a.md", arm, act)
        }
    }
}

/// Every way and moment this platform's test hooks reach.
pub(super) fn deliveries() -> impl Iterator<Item = (Way, When)> {
    let ways = [Way::InPlace, Way::NewFile];
    ways.into_iter()
        .flat_map(|way| {
            [When::BeforeOpen, When::BeforeFirstByte, When::AfterLastByte].map(|when| (way, when))
        })
        // The step before the open belongs to the exchange.
        .filter(|(_, when)| cfg!(target_os = "linux") || *when != When::BeforeOpen)
}

fn published_events(f: &Fixture) -> usize {
    let published = |event: &&Event| matches!(event, Event::Published { .. });
    f.host.events.iter().filter(published).count()
}

/// The save is not done, and once the file is read the page holds "mine"
/// against `theirs`, which is untouched.
pub(super) fn assert_undone_and_a_conflict(
    mut f: Fixture,
    way: Way,
    when: When,
    theirs: &'static str,
) -> Fixture {
    let case = format!("{way:?} {when:?} {theirs}");
    f.edit("a.md", "mine");
    let (outcome, step) = save_with_delivery(&mut f, way, when, theirs);
    assert_eq!(outcome, Outcome::Uncertain, "{case}");
    assert!(step.is_some(), "{case}: the notice names the check");
    assert_eq!(published_events(&f), 0, "{case}");
    assert!(f.host.pages["a.md"].risk, "{case}: owes a recovery copy");
    f.host.observe("a.md");
    let page = &f.host.pages["a.md"];
    assert!(page.conflict, "{case}");
    assert_eq!(page.buf, text("mine"), "{case}");
    assert_eq!(page.obs, Some(text(theirs)), "{case}: the other side");
    let disk = fs::read(f.graph.join("a.md")).unwrap();
    assert_eq!(disk, theirs.as_bytes(), "{case}");
    f
}

/// Scenario: an external editor or a sync client puts its version of the page
/// there while Tine reads its own save back; then the watcher.
#[test]
fn a_version_landing_in_the_read_back_leaves_the_text_unsaved_and_is_a_conflict() {
    // The same size as "mine", and another one.
    for theirs in ["text", "theirs, longer"] {
        for (way, when) in deliveries() {
            assert_undone_and_a_conflict(Fixture::new(), way, when, theirs);
        }
    }
}

/// The next save attempt finds the conflict too, where no watcher reports the
/// other version, and writes nothing over it.
#[test]
fn the_retry_of_an_undone_save_finds_the_conflict_without_a_watcher() {
    for (way, when) in deliveries() {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        save_with_delivery(&mut f, way, when, "theirs");
        assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
        while f.host.job.is_some() {
            f.host.advance_save();
        }
        assert!(f.host.pages["a.md"].conflict, "{way:?} {when:?}");
        assert_eq!(f.host.pages["a.md"].buf, text("mine"));
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"theirs");
        assert_eq!(f.host.start_save("a.md"), Disposition::Disabled);
    }
}

/// Scenario: the same, and Tine dies once the text is drafted.
#[test]
fn a_version_landing_in_the_read_back_is_offered_against_the_text_after_a_restart() {
    for (way, when) in deliveries() {
        let case = format!("{way:?} {when:?}");
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let (outcome, _) = save_with_delivery(&mut f, way, when, "theirs");
        let mut f = drafted_after_uncertain(f, outcome).cold_reopen();
        f.host.observe("a.md");
        let page = &f.host.pages["a.md"];
        assert_eq!(page.buf, text("mine"), "{case}");
        assert!(page.conflict, "{case}");
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"theirs", "{case}");
    }
}

/// Another program puts back what the page held before: nothing the text was
/// not typed on, so the text is saved again without a question, as when it
/// comes back at any other moment.
#[test]
fn the_text_the_page_held_before_is_no_conflict_and_the_save_runs_again() {
    for (way, when) in deliveries() {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let (outcome, _) = save_with_delivery(&mut f, way, when, "A");
        assert_eq!(outcome, Outcome::Uncertain, "{way:?} {when:?}");
        f.host.observe("a.md");
        assert!(!f.host.pages["a.md"].conflict, "{way:?} {when:?}");
        assert_eq!(f.save("a.md"), Outcome::Published);
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    }
}

/// Another program writes exactly the saved bytes: the save is done.
#[test]
fn the_same_bytes_written_by_another_program_are_no_conflict() {
    for (way, when) in deliveries() {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let (outcome, _) = save_with_delivery(&mut f, way, when, "mine");
        if way == Way::InPlace || when == When::BeforeOpen {
            assert_eq!(outcome, Outcome::Published, "{way:?} {when:?}");
        } else {
            // The read's file no longer has the page's name: its own check
            // fails and the retry saves the page, as before.
            assert_eq!(outcome, Outcome::Uncertain, "{way:?} {when:?}");
            f.host.observe("a.md");
            assert!(!f.host.pages["a.md"].conflict, "{way:?} {when:?}");
            assert_eq!(f.save("a.md"), Outcome::Published);
        }
        assert!(f.host.pages["a.md"].clean(), "{way:?} {when:?}");
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"mine");
    }
}

/// An ordinary save reads its text back once, writes one file, and syncs that
/// file and its folder.
#[test]
fn an_ordinary_save_reads_writes_and_syncs_as_often_as_before() {
    use tine_files::{atomic_file, stamp};
    use tine_store::test_host_probes as probes;
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    atomic_file::FILE_SYNCS.with(|count| count.set(0));
    atomic_file::TEMP_WRITES.with(|count| count.set((0, 0)));
    super::super::production::DIR_SYNCS.with(|count| count.set(0));
    stamp::STILL_AT_CHECKS.with(|count| count.set((0, 0)));
    // Armed after the first read back: a second one would take it.
    PUBLICATION_READ_HOOK.set(Some(Box::new(|| {
        probes::set_read_parse_bytes_hook(Some(Box::new(|| {})));
    })));
    assert_eq!(f.save("a.md"), Outcome::Published);
    assert!(PUBLICATION_READ_HOOK.take().is_none(), "one read back");
    assert!(!probes::read_parse_bytes_hook_is_none(), "and no second");
    probes::set_read_parse_bytes_hook(None);
    assert_eq!(
        (
            atomic_file::TEMP_WRITES.with(|count| count.get()),
            atomic_file::FILE_SYNCS.with(|count| count.get()),
            super::super::production::DIR_SYNCS.with(|count| count.get()),
            stamp::STILL_AT_CHECKS.with(|count| count.get()).0,
        ),
        ((1, 4), 1, 1, 1)
    );
}
