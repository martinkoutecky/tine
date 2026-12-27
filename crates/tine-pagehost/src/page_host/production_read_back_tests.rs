//! A save is done only when the bytes it reads back are the bytes it wrote.
//! Another program's version put there first, in place or as a new file, leaves
//! the save undone: the text stays until that version is read, which was
//! written over Tine's own and stands; what was typed since is joined with it.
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

/// The save is not done, and once the file is read `theirs` stands, in the
/// file and on the page.
pub(super) fn assert_undone(mut f: Fixture, way: Way, when: When, theirs: &'static str) -> Fixture {
    let case = format!("{way:?} {when:?} {theirs}");
    f.edit("a.md", "mine");
    let (outcome, step) = save_with_delivery(&mut f, way, when, theirs);
    assert_eq!(outcome, Outcome::Uncertain, "{case}");
    assert!(step.is_some(), "{case}: the notice names the check");
    assert_eq!(published_events(&f), 0, "{case}");
    assert!(f.host.pages["a.md"].risk, "{case}: owes a recovery copy");
    assert_the_file_stands(&mut f, theirs);
    f
}

/// Scenario: an external editor or a sync client puts its version of the page
/// there while Tine reads its own save back; then the watcher.
#[test]
fn a_version_landing_in_the_read_back_leaves_the_text_unsaved_until_it_is_read() {
    // The same size as "mine", and another one.
    for theirs in ["text", "theirs, longer"] {
        for (way, when) in deliveries() {
            assert_undone(Fixture::new(), way, when, theirs);
        }
    }
}

/// The folder's sync fails after a save, and a power cut brings the old file
/// back: the text is offered at the next start.
#[test]
fn a_power_cut_after_an_unconfirmed_save_loses_no_text() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    f.host
        .fs
        .faults
        .insert(Phase::PageSync, vec![io::ErrorKind::Other].into());
    let outcome = f.save("a.md");
    let f = drafted_after_uncertain(f, outcome);
    fs::write(f.graph.join("a.md"), "A").unwrap();
    let mut f = f.cold_reopen();
    f.host.observe("a.md");
    assert_eq!(f.host.pages["a.md"].buf, text("mine"));
    assert!(f.host.asks("a.md"));
}

/// Typing goes on after a save that another program's version met: it is
/// typed on Tine's own text, so both texts are in the file, and Tine asks
/// nothing.
#[test]
fn typing_on_after_an_undone_save_keeps_both_texts_and_asks_nothing() {
    let plain = ["- mine\n- last\n", "- mine, typed on\n- last\n"];
    // A block the user emptied, and two that say the same.
    let blank = [
        "- mine\n-\n- same\n- same\n- last\n",
        "- mine\n-\n- same, typed on\n- same\n- last\n",
    ];
    for ([saved, typed_on], theirs) in [
        (plain, "- mine\n- last\n- theirs\n"),
        (blank, "- mine\n-\n- same\n- same\n- last\n- theirs\n"),
    ] {
        for (way, when) in deliveries() {
            let mut f = Fixture::new();
            f.edit("a.md", saved);
            let (outcome, _) = save_with_delivery(&mut f, way, when, theirs);
            assert_eq!(outcome, Outcome::Uncertain, "{way:?} {when:?}");
            type_on(&mut f, typed_on);
            f.host.observe("a.md");
            assert!(!f.host.asks("a.md"), "{way:?} {when:?}");
            assert_eq!(f.save("a.md"), Outcome::Published);
            let disk = fs::read_to_string(f.graph.join("a.md")).unwrap();
            assert_eq!(disk, format!("{typed_on}- theirs\n"));
        }
    }
}

/// The next save attempt finds the other version too, where no watcher
/// reports it, and writes nothing over it.
#[test]
fn the_retry_of_an_undone_save_finds_the_other_version_without_a_watcher() {
    for (way, when) in deliveries() {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        save_with_delivery(&mut f, way, when, "theirs");
        assert_eq!(f.host.start_save("a.md"), Disposition::Pending);
        while f.host.job.is_some() {
            f.host.advance_save();
        }
        assert_the_file_stands(&mut f, "theirs");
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
        assert!(f.host.asks("a.md"), "{case}");
        assert_eq!(fs::read(f.graph.join("a.md")).unwrap(), b"theirs", "{case}");
    }
}

/// Another program puts back what the page held before: it stands, as when it
/// comes back at any other moment after the save.
#[test]
fn the_text_the_page_held_before_stands_when_another_program_puts_it_back() {
    for (way, when) in deliveries() {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let (outcome, _) = save_with_delivery(&mut f, way, when, "A");
        assert_eq!(outcome, Outcome::Uncertain, "{way:?} {when:?}");
        assert_the_file_stands(&mut f, "A");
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

/// Save `page` "mine" while each of the two reads back meets a disturbance:
/// `first` at the first one's first byte, and what `between` arms.
fn save_with_two_disturbed_reads(
    f: &mut Fixture,
    first: impl FnOnce(&Path) + 'static,
    between: impl FnOnce(&Path) + 'static,
) -> Outcome {
    let path = f.graph.join("a.md");
    PUBLICATION_READ_HOOK.set(Some(Box::new(move || between(&path))));
    let arm = |run| tine_store::test_host_probes::set_read_parse_bytes_hook(Some(run));
    save_with_read_hook(f, "a.md", arm, first).0
}

fn at_the_next_reads_first_byte(path: &Path, run: impl FnOnce(&Path) + 'static) {
    let path = path.to_path_buf();
    let run = Box::new(move || run(&path));
    tine_store::test_host_probes::set_read_parse_bytes_hook(Some(run));
}

fn type_on(f: &mut Fixture, bytes: &str) {
    let version = f.host.pages["a.md"].version;
    let kind = RequestKind::Submit {
        bytes: text(bytes),
        version,
        resolve: None,
        from: None,
    };
    f.send("a.md", kind);
}

/// The save is done, and text typed after it is saved without a question.
fn assert_done_and_typing_on_asks_nothing(mut f: Fixture, outcome: Outcome) {
    assert_eq!(outcome, Outcome::Published);
    assert!(f.host.pages["a.md"].clean());
    type_on(&mut f, "mine, typed on");
    f.host.observe("a.md");
    assert!(!f.host.pages["a.md"].conflict, "against Tine's own text");
    assert_eq!(f.save("a.md"), Outcome::Published);
    let disk = fs::read(f.graph.join("a.md")).unwrap();
    assert_eq!(disk, b"mine, typed on");
}

/// Another program empties the page and writes the very same text into it, and
/// the read back falls between the two: what it read is no version of anyone.
/// Scenario: an external editor or a sync client rewrites the page in place.
#[test]
fn the_same_text_rewritten_in_place_under_the_read_is_a_save() {
    for half in ["", "mi"] {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        let outcome = save_with_two_disturbed_reads(
            &mut f,
            move |path| deliver(path, Way::InPlace, half),
            |path| deliver(path, Way::InPlace, "mine"),
        );
        assert_done_and_typing_on_asks_nothing(f, outcome);
    }
}

/// A file system that moves the modification time in every read says nothing
/// about the text: the save ends.
/// Scenario: a file system whose reads move a file's times.
#[test]
fn times_that_move_in_every_read_do_not_keep_a_save_from_ending() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let outcome = save_with_two_disturbed_reads(&mut f, touch_times, |path| {
        at_the_next_reads_first_byte(path, touch_times)
    });
    assert_done_and_typing_on_asks_nothing(f, outcome);
}

/// Another program's version under the second read is found as under the first,
/// also when that read had its bytes already and the version has their length:
/// the stamp taken after those bytes is then the other version's.
/// Scenario: a sync client sets the page's times, then writes its version.
#[test]
fn a_version_landing_in_the_second_read_leaves_the_text_unsaved() {
    for theirs in ["text", "mine, and theirs"] {
        for when in [When::BeforeFirstByte, When::AfterLastByte] {
            assert_found_in_the_second_read(theirs, when);
        }
    }
}

/// Scenario: the same, on a Windows disk and on a WSL folder.
#[cfg(unix)]
#[test]
fn a_version_landing_in_the_second_read_on_windows_leaves_the_text_unsaved() {
    for wsl in [false, true] {
        tine_files::stamp::windows_stamps::enable(wsl);
        assert_found_in_the_second_read("text", When::AfterLastByte);
    }
}

fn assert_found_in_the_second_read(theirs: &'static str, when: When) {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let outcome = save_with_two_disturbed_reads(&mut f, touch_times, move |path| {
        let act = move |path: &Path| deliver(path, Way::InPlace, theirs);
        if when == When::BeforeFirstByte {
            return at_the_next_reads_first_byte(path, act);
        }
        let path = path.to_path_buf();
        PUBLICATION_READ_HOOK.set(Some(Box::new(move || act(&path))));
    });
    assert_eq!(outcome, Outcome::Uncertain, "{when:?} {theirs}");
    assert_the_file_stands(&mut f, theirs);
}

/// Write `bytes` in place with the modification time the file has had.
#[cfg(target_os = "linux")]
fn write_keeping_the_time(path: &Path, bytes: &str) {
    let modified = fs::metadata(path).unwrap().modified().unwrap();
    fs::write(path, bytes).unwrap();
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(modified).unwrap();
}

/// Another program empties the page, writes the saved text back and empties it
/// again, all with one modification time: the bytes read are the saved ones, no
/// time moved, and the file is empty. The page is not saved, and keeps its text.
/// Scenario: an external editor or a sync client that sets the page's times.
#[cfg(target_os = "linux")]
#[test]
fn a_page_emptied_around_the_read_with_one_time_is_not_saved() {
    let mut f = Fixture::new();
    f.edit("a.md", "mine");
    let path = f.graph.join("a.md");
    tine_files::atomic_file::on_step(&path.clone(), "inspect", move || {
        write_keeping_the_time(&path, "");
        at_the_next_reads_first_byte(&path, |path| write_keeping_the_time(path, "mine"));
        Ok(())
    });
    let arm = |run| PUBLICATION_READ_HOOK.set(Some(run));
    let empty = |path: &Path| write_keeping_the_time(path, "");
    let (outcome, _) = save_with_read_hook(&mut f, "a.md", arm, empty);
    assert_eq!(outcome, Outcome::Uncertain);
    assert_the_file_stands(&mut f, "");
}

/// A file cut short or grown (here past what Tine reads of a page) after the
/// second read had the saved bytes: nothing vouches for it, so the save is not
/// done, and the file is not read again to find that out.
/// Scenario: a sync client sets the page's times, then writes its version.
#[test]
fn a_file_of_another_length_after_the_second_read_is_not_read_for_the_proof() {
    use tine_files::stamp::STILL_AT_CHECKS;
    for len in [3, 5, 1 << 30] {
        let mut f = Fixture::new();
        f.edit("a.md", "mine");
        STILL_AT_CHECKS.with(|count| count.set((0, 0)));
        let outcome = save_with_two_disturbed_reads(&mut f, touch_times, move |path| {
            let path = path.to_path_buf();
            PUBLICATION_READ_HOOK.set(Some(Box::new(move || {
                let file = fs::OpenOptions::new().write(true).open(path).unwrap();
                file.set_len(len).unwrap();
            })));
        });
        assert_eq!(outcome, Outcome::Uncertain, "{len}");
        assert_eq!(f.host.pages["a.md"].buf, text("mine"), "{len}");
        let reads = STILL_AT_CHECKS.with(|count| count.get()).1;
        assert_eq!(reads, 0, "{len}");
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
