//! What is typed on a text the page has left is joined with the one it has now
//! (`docs/storage-contract.md`), against a real Store.
use super::apply_tests::{bytes, op};
use super::*;
use std::io::Write as _;
use tine_engine::{HostEffect as Effect, HostExpected as Expected};

/// `text` (Markdown, LF) as a page of each format and line ending.
fn pages(text: &str) -> [(&'static str, String); 4] {
    let org: String = (text.split_inclusive('\n'))
        .map(|line| match line.trim_start_matches('\t') {
            block if block.starts_with("- ") => {
                format!(
                    "{}{}",
                    "*".repeat(line.len() - block.len() + 1),
                    &block[1..]
                )
            }
            _ => line.to_owned(),
        })
        .collect();
    let crlf = |text: &str| text.replace('\n', "\r\n");
    [
        ("pages/a.md", text.to_owned()),
        ("pages/a.md", crlf(text)),
        ("pages/a.org", org.clone()),
        ("pages/a.org", crlf(&org)),
    ]
}

/// Each format's page for each of `texts`.
fn each<const N: usize>(texts: [&str; N]) -> Vec<(&'static str, [String; N])> {
    let made = texts.map(pages);
    (0..4)
        .map(|i| (made[0][i].0, std::array::from_fn(|n| made[n][i].1.clone())))
        .collect()
}

/// Another writer of Tine's changes the page (a rename, `tine`): the window has not had the mail of it.
fn applied(live: &Live, key: &str, from: &str, to: &str) {
    let write = Effect::Write(bytes(to));
    let from = Expected::Bytes(bytes(from));
    let op = op(vec![(key, write, from)], Input::Flush);
    live.host.apply(op).unwrap();
}

/// The answer to `id`, which the window reads while it types on: it shows no other text.
fn answer(live: &Live, key: &str, id: u64) -> PageMail {
    live.next(false, key, "answer", |mail| {
        mail.answer.as_ref().is_some_and(|a| a.id == id)
    })
}

/// The text a mail brings, and the version it names.
fn brought(live: &Live, key: &str) -> MailPage {
    let mail = live.next(false, key, "the page's text", |mail| {
        (mail.page.as_ref()).is_some_and(|page| matches!(page.text, MailText::Page { .. }))
    });
    mail.page.unwrap()
}

#[test]
fn text_typed_on_an_older_version_is_joined_and_asks_nothing() {
    let texts = [
        "- see [[Old]]\n- typing\n\t- child\n",
        "- see [[New]]\n- typing\n\t- child\n",
        "- see [[Old]]\n- typing on\n\t- child\n- more\n",
        "- see [[New]]\n- typing on\n\t- child\n- more\n",
    ];
    for (rel, [before, renamed, typed, both]) in each(texts) {
        let live = Live::new(&[(rel, &before)]);
        let (key, opened) = live.open(rel);
        applied(&live, &key, &before, &renamed);
        let id = live.submit(&key, &typed, opened.version, None).unwrap();
        let mail = answer(&live, &key, id);
        let answer = mail.answer.unwrap();
        assert!(answer.took && mail.twice.is_empty(), "{both:?}");
        assert!(!mail.page.unwrap().conflict, "{both:?}");
        live.until_disk(&key, &both);
        live.host.stop();
    }
}

#[test]
fn a_version_names_one_text_until_the_window_shows_another() {
    let (first, other) = ("- one\n- two\n", "- one\n- two\n- theirs\n");
    let live = Live::new(&[("pages/a.md", first)]);
    let (key, opened) = live.open("pages/a.md");
    applied(&live, &key, first, other);
    // Three texts in a row, each typed on the one before; no mail was shown.
    let mut version = opened.version;
    let mut page = None;
    for typed in [
        "- one a\n- two\n",
        "- one ab\n- two\n",
        "- one ab\n- two c\n",
    ] {
        let id = live.submit(&key, typed, version, None).unwrap();
        let mail = answer(&live, &key, id);
        let answer = mail.answer.unwrap();
        assert!(answer.took && answer.version > version);
        version = answer.version;
        page = mail.page.filter(|page| page.version > version);
    }
    live.until_disk(&key, "- one ab\n- two c\n- theirs\n");
    // The window takes the page's text, and types on that.
    let page = page.expect("the joined page comes with the answer");
    live.host.shown(live.host.session(), &key, page.version);
    let id = (live.submit(&key, "- one ab\n- two c\n", page.version, None)).unwrap();
    assert!(answer(&live, &key, id).answer.unwrap().took);
    live.until_disk(&key, "- one ab\n- two c\n");
    live.host.stop();
}

/// A newer text waits in the host until the window shows the last one it was sent: only then can it type on either.
#[test]
fn a_window_is_sent_the_next_text_once_it_shows_the_last() {
    let live = Live::new(&[("pages/a.md", "- one\n")]);
    let (key, _) = live.open("pages/a.md");
    applied(&live, &key, "- one\n", "- two\n");
    let second = brought(&live, &key);
    applied(&live, &key, "- two\n", "- three\n");
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        (live.mail.try_iter()).all(|mail| mail.page.is_none_or(|p| p.version == second.version)),
        "no third text before the second is shown"
    );
    live.host.shown(live.host.session(), &key, second.version);
    let third = brought(&live, &key);
    let MailText::Page { dto } = third.text else {
        unreachable!()
    };
    assert_eq!(dto.blocks[0].raw, "three");
    live.host.stop();
}

#[test]
fn text_typed_before_the_first_answer_stands_with_the_files_equal_parts_once() {
    let texts = [
        "- one\n- two\n",
        "- one\n- two\n- theirs\n",
        "- one\n- two mine\n",
        "- one\n- two mine\n- two\n- theirs\n",
    ];
    for (rel, [before, other, typed, both]) in each(texts) {
        for changed in [false, true] {
            let live = Live::new(&[(rel, &before)]);
            let (key, _) = live.open(rel);
            if changed {
                applied(&live, &key, &before, &other);
            }
            let sent = if changed { &typed } else { &before };
            let id = live.submit(&key, sent, 0, None).unwrap();
            let mail = answer(&live, &key, id);
            assert!(!mail.page.unwrap().conflict);
            assert_eq!(mail.twice.len(), usize::from(changed), "{both:?}");
            live.until_disk(&key, if changed { &both } else { &before });
            live.host.stop();
        }
    }
}

#[test]
fn text_typed_on_a_page_whose_file_went_is_never_joined_over_nothing() {
    let live = Live::new(&[("pages/a.md", "- one\n")]);
    let (key, opened) = live.open("pages/a.md");
    fs::remove_file(live.root.join(&key)).unwrap();
    live.next(false, &key, "the file is gone", |mail| {
        (mail.page.as_ref()).is_some_and(|page| page.disk == Some(DiskToken::NoFile))
    });
    let id = (live.submit(&key, "- one\n- two\n", opened.version, None)).unwrap();
    let page = answer(&live, &key, id).page.unwrap();
    assert!(page.conflict, "a deleted page is asked about");
    settle();
    assert!(!live.root.join(&key).exists());
    live.host.stop();
}

/// A program that empties the file and writes the rest a second later: a save in between would rename the file away
/// from under it, and the rest would go where nobody sees it.
#[cfg(unix)]
#[test]
fn a_program_that_writes_a_page_in_two_parts_loses_nothing_and_neither_does_the_window() {
    let texts = [
        "- one\n- two\n- three\n",
        "- one\n",
        "- two\n- three theirs\n- four\n",
        "- one mine\n- two\n- three\n",
    ];
    for (rel, [before, begun, rest, typed]) in each(texts) {
        let live = Live::new(&[(rel, &before)]);
        let (key, opened) = live.open(rel);
        let mut file = fs::File::create(live.root.join(&key)).unwrap();
        file.write_all(begun.as_bytes()).unwrap();
        let half = token(&begun);
        live.next(false, &key, "the first part is read", |mail| {
            (mail.page.as_ref()).is_some_and(|page| page.disk == Some(half.clone()))
        });
        let id = live.submit(&key, &typed, opened.version, None).unwrap();
        let mail = answer(&live, &key, id);
        assert!(mail.answer.unwrap().took && !mail.page.unwrap().conflict);
        std::thread::sleep(Duration::from_millis(1000));
        file.write_all(rest.as_bytes()).unwrap();
        drop(file);
        // The file changed under unsaved text: that is asked about, and each side stands whole.
        let page = live.next(false, &key, "the rest is read", |mail| {
            mail.page.as_ref().is_some_and(|page| page.conflict)
        });
        assert_eq!(
            page.page.unwrap().disk,
            Some(token(&(begun.clone() + &rest)))
        );
        settle();
        assert_eq!(live.disk(&key), begun + &rest);
        (live.host.driver.shared).with_state_for_tests(move |state| {
            let held = state.progress.host.pages[&key].buf.clone().unwrap();
            assert!(String::from_utf8_lossy(&held).contains("one mine"));
        });
        live.host.stop();
    }
}

/// While its save waits for another program, a page's last words are in a draft: a kill in the wait, or while Tine
/// closes, finds them at the next start.
#[test]
fn a_page_that_waits_for_a_program_has_a_draft_also_while_tine_closes() {
    for closing in [false, true] {
        let live = Live::new(&[("pages/a.md", "- one\n")]);
        let (key, _) = live.open("pages/a.md");
        fs::write(live.root.join(&key), "- one\n- theirs\n").unwrap();
        let theirs = brought(&live, &key);
        live.host.shown(live.host.session(), &key, theirs.version);
        let typed = "- one mine\n- theirs\n";
        let started = Instant::now();
        let id = live.submit(&key, typed, theirs.version, None).unwrap();
        answer(&live, &key, id);
        if closing {
            assert!(live.host.stop_begin(id, StopMode::Switch));
        }
        let drafts = live.app().join("drafts-v2").join("test-graph");
        while !live.drafts().iter().any(|name| {
            let draft = fs::read(drafts.join(name)).unwrap_or_default();
            String::from_utf8_lossy(&draft).contains("one mine")
        }) {
            assert!(started.elapsed() < Duration::from_millis(1500), "no draft");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(live.disk(&key), "- one\n- theirs\n", "the save waits");
        if closing {
            assert_ne!(live.until_stop(), StopState::Waiting);
            assert_eq!(live.disk(&key), typed);
        } else {
            live.until_disk(&key, typed);
            assert!(started.elapsed() > Duration::from_millis(1500), "it waited");
        }
        live.host.stop();
    }
}

/// The window's blocks keep their keys through a join (its caret, folds, zoom and sidebar cards go by them), no key and
/// no `id::` is there twice, and the notice names blocks of the page it comes with.
#[test]
fn a_joined_page_keeps_the_windows_keys_and_has_each_once() {
    let id = "64f00000-0000-4000-8000-000000000001";
    let before = "- call Ann today\n\t- number\n- rent\n";
    let other = format!("- call Bob today\n\t- number\n- rent\n- other\n  id:: {id}\n");
    let live = Live::new(&[("pages/a.md", before)]);
    let (key, opened) = live.open("pages/a.md");
    let MailText::Page { dto } = opened.text else {
        unreachable!()
    };
    let mut typed = (*dto).clone();
    typed.blocks[0].raw = "call Eve today".into();
    let more = live.dto(&key, &format!("- mine\n  id:: {id}\n"));
    typed.blocks.extend(more.blocks);
    // A key of its own, as the window gives a new block.
    typed.blocks[2].id = "6f3b0c1e-2222-4222-8222-222222222222".into();
    let ids = |blocks: &[tine_index::model::BlockDto]| {
        let mut ids = Vec::new();
        let mut open: Vec<_> = blocks.iter().rev().collect();
        while let Some(block) = open.pop() {
            ids.push((block.id.clone(), block.raw.clone()));
            open.extend(block.children.iter().rev());
        }
        ids
    };
    applied(&live, &key, before, &other);
    let sent = live.id();
    let kinds = [EditKind::SaveBlock];
    (live.host)
        .submit(
            live.host.session(),
            sent,
            &key,
            &typed,
            opened.version,
            None,
            &kinds,
        )
        .unwrap();
    let mail = answer(&live, &key, sent);
    let MailText::Page { dto } = mail.page.unwrap().text else {
        unreachable!("the joined page comes with the answer")
    };
    let joined = ids(&dto.blocks);
    for (id, raw) in ids(&typed.blocks) {
        let now = joined.iter().find(|(now, _)| *now == id);
        assert_eq!(now.map(|(_, now)| now), Some(&raw), "{joined:?}");
    }
    let keys: std::collections::BTreeSet<_> = joined.iter().map(|(id, _)| id).collect();
    assert_eq!(keys.len(), joined.len(), "{joined:?}");
    let named = (joined.iter()).filter(|(_, raw)| raw.contains(id)).count();
    assert_eq!(named, 1, "{joined:?}");
    let [(mine, theirs)] = &mail.twice[..] else {
        panic!("{:?}", mail.twice)
    };
    let raw = |id: &String| {
        joined
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, raw)| raw.as_str())
    };
    assert_eq!(mine.as_ref().and_then(raw), Some("call Eve today"));
    assert_eq!(raw(theirs), Some("call Bob today"));
    live.host.stop();
}

/// The two texts of an open page are kept no longer than the window has it.
#[test]
fn the_texts_a_window_can_name_go_when_it_closes_the_page() {
    let live = Live::new(&[("pages/a.md", "- one\n")]);
    let (key, opened) = live.open("pages/a.md");
    let id = live
        .submit(&key, "- one mine\n", opened.version, None)
        .unwrap();
    live.answer(&key, id);
    let named =
        || (live.host.driver.shared).with_state_for_tests(|state| state.progress.host.named.len());
    assert_eq!(named(), 1);
    live.until_disk(&key, "- one mine\n");
    let id = live.id();
    live.host.close(live.host.session(), id, &key).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while named() > 0 {
        assert!(Instant::now() < deadline, "still kept");
        std::thread::sleep(Duration::from_millis(10));
    }
    live.host.stop();
}
