//! An answer in "Unsaved changes" for a text whose page has no file: it is for
//! the listed file, the listed version of its text, and no file on the disk.
use super::super::*;
use super::*;

const TYPED: &str = "- typed\n";
const OTHER_TEXT: &str = "- text of the other file\n";

/// A host in which each of `pages` was changed elsewhere while text was typed
/// on it, so both wait for the user; then the first one's file was deleted.
fn listed(pages: &[&str]) -> (Live, UnsavedPage) {
    let files: Vec<_> = pages.iter().map(|page| (*page, "- old\n")).collect();
    let live = Live::new(&files);
    for (page, text) in pages.iter().zip([TYPED, OTHER_TEXT]) {
        let (key, _) = live.open(page);
        let id = live.submit(&key, text, 0, None).unwrap();
        live.answer(&key, id);
    }
    fs::remove_file(live.root.join(pages[0])).unwrap();
    until("the text is listed without a file", || {
        entry(&live, pages[0]).is_some_and(|listed| listed.page.is_some())
    });
    let entry = entry(&live, pages[0]).unwrap();
    assert!(entry.conflict);
    (live, entry)
}

fn entry(live: &Live, page: &str) -> Option<UnsavedPage> {
    let bound = Duration::from_secs(5);
    let mut all = live.host.unsaved(live.host.session(), bound)?.into_iter();
    all.find(|entry| entry.path == page)
}

fn shown(entry: &UnsavedPage) -> &str {
    &entry.page.as_ref().unwrap().blocks[0].raw
}

fn sent(live: &Live, listed: &UnsavedPage, keep: bool) -> Result<u64, PageRefusal> {
    let (host, id) = (&live.host, live.id());
    host.discard(host.session(), id, &listed.key, listed.version, Some(keep))?;
    Ok(id)
}

fn answer(live: &Live, listed: &UnsavedPage, keep: bool) -> PageMail {
    let id = sent(live, listed, keep).unwrap();
    live.answer(&listed.key, id)
}

fn is_stale(mail: &PageMail) -> bool {
    let refused = AnswerOutcome::Refused {
        reason: Refusal::Stale,
    };
    mail.answer.as_ref().unwrap().outcome == refused
}

#[test]
fn an_answer_makes_the_listed_text_the_page_or_gives_it_up() {
    for keep in [true, false] {
        let (live, listed) = listed(&["pages/X.md"]);
        assert_eq!(shown(&listed), "typed");
        assert!(!is_stale(&answer(&live, &listed, keep)));
        until("nothing waits", || entry(&live, "pages/X.md").is_none());
        let now = fs::read_to_string(live.root.join("pages/X.md")).ok();
        assert_eq!(now.as_deref(), keep.then_some(TYPED));
        live.host.stop();
    }
}

/// Two files of one name, and two files of one day: the answer never reaches
/// the other one, and Tine makes no second file of a name.
#[test]
fn an_answer_is_for_the_listed_file_not_for_another_one_of_its_name() {
    for pages in [
        ["pages/X.md", "pages/X.org"],
        ["journals/2026_01_05.md", "journals/2026_01_05.org"],
    ] {
        for keep in [true, false] {
            let (live, listed) = listed(&pages);
            assert_eq!(shown(&listed), "typed");
            let other = entry(&live, pages[1]).unwrap();
            match sent(&live, &listed, keep) {
                Ok(id) => assert!(!keep && !is_stale(&live.answer(&listed.key, id))),
                Err(PageRefusal::Twin { existing }) => assert!(keep && existing == pages[1]),
                Err(other) => panic!("{other:?}"),
            }
            assert_eq!(entry(&live, pages[0]), keep.then(|| listed.clone()));
            assert_eq!(entry(&live, pages[1]), Some(other));
            assert_eq!(live.disk(pages[1]), "- old\n");
            assert!(!live.root.join(pages[0]).exists());
            live.host.stop();
        }
    }
}

/// Sync brings the file back after the list was shown, whether or not Tine has
/// seen that yet.
#[test]
fn an_answer_decides_nothing_once_the_page_has_a_file() {
    for keep in [true, false] {
        for seen in [true, false] {
            let (live, listed) = listed(&["pages/X.md"]);
            fs::write(live.root.join("pages/X.md"), OTHER_TEXT).unwrap();
            if seen {
                until("Tine sees the file", || {
                    entry(&live, "pages/X.md").unwrap().page.is_none()
                });
            }
            assert!(is_stale(&answer(&live, &listed, keep)));
            assert_eq!(live.disk("pages/X.md"), OTHER_TEXT);
            // The list shows an ordinary conflict now; the text is still held.
            let now = entry(&live, "pages/X.md").unwrap();
            assert!(now.conflict && now.page.is_none() && now.version == listed.version);
            live.host.stop();
        }
    }
}

/// More was typed on the page while the question was open.
#[test]
fn an_answer_decides_nothing_about_a_newer_text() {
    for keep in [true, false] {
        let (live, listed) = listed(&["pages/X.md"]);
        let id = (live.submit(&listed.key, "- typed and more\n", listed.version, None)).unwrap();
        live.answer(&listed.key, id);
        assert!(is_stale(&answer(&live, &listed, keep)));
        let now = entry(&live, "pages/X.md").unwrap();
        assert_eq!(shown(&now), "typed and more");
        assert!(!live.root.join("pages/X.md").exists());
        // The answer for what the list shows now is taken.
        assert!(!is_stale(&answer(&live, &now, keep)));
        live.host.stop();
    }
}

/// More input for the page is on its way, at a window reload and when its graph
/// opens again on the host that stayed: the page is still named with its text,
/// so the window holds it, and no key typed too early takes the text's place.
#[test]
fn a_text_without_a_file_is_named_while_more_input_is_on_its_way() {
    for input in ["edit", "move", "recording"] {
        let (live, listed) = listed(&["pages/X.md", "pages/Y.md"]);
        let (y, _) = live.open("pages/Y.md");
        let version = |key: &str| {
            (live.host.driver.shared)
                .with_state_for_tests(|state| state.progress.host.pages[key].version)
        };
        let (x_at, y_at) = (listed.version, version(&y));
        // Nothing admitted is applied, and no record is written.
        live.pause(true);
        let (host, session) = (&live.host, live.host.session());
        if input == "edit" {
            let more = live.submit(&listed.key, "- typed and more\n", x_at, None);
            more.unwrap();
        } else {
            let dto = |page: &str, text: &str| {
                let id = PageId::from(page);
                let seam = live.store.host_seam();
                (seam.page_dto_for_bytes(&id, text.as_bytes(), None).unwrap()).unwrap()
            };
            let from = (listed.key.as_str(), &dto("pages/X.md", TYPED), x_at);
            let to = (y.as_str(), &dto("pages/Y.md", "- moved\n"), y_at);
            let kinds = [EditKind::MoveBlocks];
            host.move_blocks(session, live.id(), from, to, &kinds)
                .unwrap();
        }
        if input == "recording" {
            live.host.driver.shared.with_state_for_tests(|state| {
                state.progress.with_host(|host| {
                    let held = host.held.take(); // each step takes its own path locks
                    host.test.paused = false;
                    if host.applying.is_none() {
                        assert_eq!(host.dequeue(), Disposition::Pending);
                    }
                    assert_eq!(host.apply_request(), Disposition::Pending);
                    host.test.paused = true;
                    host.held = held;
                    assert!(host.recording("pages/X.md"));
                });
            });
        }
        let named = |when: &str| {
            let now = entry(&live, "pages/X.md").unwrap();
            let page = now
                .page
                .as_ref()
                .unwrap_or_else(|| panic!("{input}, {when}: no name"));
            assert_eq!(page.name, "X", "{input}, {when}");
            let status = live.host.draft_status();
            let mut held = status
                .unsaved
                .iter()
                .filter(|held| held.path == "pages/X.md");
            assert!(
                held.next().unwrap().page.is_some(),
                "{input}, {when}: at a binding"
            );
        };
        named("typed");
        live.host.window_reloaded();
        named("reloaded");
        live.pause(false);
        until("the input is taken", || {
            entry(&live, "pages/X.md").is_none_or(|now| now.version > x_at)
        });
        named("taken");
        live.host.stop();
    }
}
