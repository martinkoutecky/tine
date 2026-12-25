//! One block, one key, through the host: a move between pages whose two saves an outside change parts, and a rename.
use super::*;
use tine_index::model::BlockDto;

fn flat(blocks: &[BlockDto], out: &mut Vec<(String, String)>) {
    for b in blocks {
        out.push((b.raw.clone(), b.id.clone()));
        flat(&b.children, out);
    }
}
fn keys(dto: &PageDto) -> Vec<(String, String)> {
    let mut out = Vec::new();
    flat(&dto.blocks, &mut out);
    out
}
fn dto_of(page: &MailPage) -> PageDto {
    match &page.text {
        MailText::Page { dto } => (**dto).clone(),
        other => panic!("{other:?}"),
    }
}
fn read(live: &Live, rel: &str) -> Vec<(String, String)> {
    keys(&live.store.page(&PageId::from(rel)).unwrap().doc)
}
fn shared(live: &Live, pages: &[&str]) -> Vec<String> {
    let mut seen = std::collections::HashMap::new();
    let mut out = Vec::new();
    for rel in pages {
        for (raw, key) in read(live, rel) {
            if let Some(other) = seen.insert(key.clone(), format!("{rel} {raw:?}")) {
                out.push(format!("{key}: {other} and {rel} {raw:?}"));
            }
        }
    }
    out
}
fn send(live: &Live, key: &str, dto: &PageDto, version: u64) -> u64 {
    let id = live.id();
    (live.host)
        .submit(
            live.host.session(),
            id,
            key,
            dto,
            version,
            None,
            &[EditKind::MoveBlocks],
        )
        .unwrap();
    id
}

/// `b` goes from P to Q. Q is saved; another program changes P before P's own save comes.
#[test]
fn a_move_whose_first_page_changes_outside_before_its_save() {
    let (p, q) = ("pages/p.md", "pages/q.md");
    let live = Live::new(&[(p, "- a\n- b\n- c\n"), (q, "- q\n")]);
    let (_, from) = live.open(p);
    let (q_key, into) = live.open(q);
    let (mut from, mut target) = (dto_of(&from), dto_of(&into));
    target.blocks.push(from.blocks.remove(1));
    let id = send(&live, &q_key, &target, into.version);
    live.answer(&q_key, id);
    live.until_disk(q, "- q\n- b\n");
    live.until_indexed(q, "- q\n- b\n");
    let text = "- a\n- b\n- c\n- d\n";
    let mail = keys(&dto_of(&live.adopt_externally(p, text)));
    live.until_indexed(p, text);
    let wrong = shared(&live, &[p, q]);
    let moved = keys(&target)[1].1.clone();
    live.host.stop();
    assert!(
        wrong.is_empty() && mail.iter().all(|(_, key)| *key != moved),
        "read: {wrong:?}; mail of p: {mail:?}; moved: {moved}"
    );
}

/// The same with P's save in conflict, and the user takes the file's text.
#[test]
fn a_move_whose_first_page_is_in_conflict_and_the_file_wins() {
    let (p, q) = ("pages/p.md", "pages/q.md");
    let live = Live::new(&[(p, "- a\n- b\n- c\n"), (q, "- q\n")]);
    let (p_key, opened) = live.open(p);
    let (q_key, into) = live.open(q);
    let (mut from, mut target) = (dto_of(&opened), dto_of(&into));
    target.blocks.push(from.blocks.remove(1));
    let id = send(&live, &q_key, &target, into.version);
    live.answer(&q_key, id);
    live.until_disk(q, "- q\n- b\n");
    live.until_indexed(q, "- q\n- b\n");
    // P's own save waits until the other program has written.
    live.pause(true);
    send(&live, &p_key, &from, opened.version);
    let text = "- a\n- b\n- c\n- d\n";
    live.replace_externally(p, text);
    live.pause(false);
    let mail = live.wait(&p_key, "conflict", |mail| {
        mail.page.as_ref().is_some_and(|page| page.conflict)
    });
    let page = mail.page.unwrap();
    let id = live
        .submit(&p_key, text, page.version, Some(&token(text)))
        .unwrap();
    live.answer(&p_key, id);
    live.until_indexed(p, text);
    let wrong = shared(&live, &[p, q]);
    live.host.stop();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// An edited open page is renamed, and its old file comes back from outside.
#[test]
fn a_renamed_page_and_its_old_file_share_no_key() {
    let (old, new) = ("pages/Old.md", "pages/New.md");
    let live = Live::new(&[(old, "- a\n- b\n")]);
    let (key, opened) = live.open(old);
    let mut dto = dto_of(&opened);
    dto.blocks[0].raw = "a2".into();
    let id = send(&live, &key, &dto, opened.version);
    live.answer(&key, id);
    live.until_disk(old, "- a2\n- b\n");
    live.until_indexed(old, "- a2\n- b\n");
    let view = live.store.whole_graph().unwrap();
    let map = tine_names::rename::RenameMap::new([("Old", "New")], None);
    (live.host)
        .rename(&PageId::from(old), &PageId::from(new), &[], &map, &view)
        .unwrap();
    live.until_disk(new, "- a2\n- b\n");
    live.until_indexed(new, "- a2\n- b\n");
    fs::write(live.root.join(old), "- a2\n- b\n").unwrap();
    live.until_indexed(old, "- a2\n- b\n");
    let wrong = shared(&live, &[old, new]);
    live.host.stop();
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A rename rewrites many blocks of an open page, equal ones and blank ones between them: every block stays the block it
/// was, in the mail and in every later read.
#[test]
fn a_rename_in_tine_rewrites_blocks_in_their_place() {
    let (old, new, rel) = ("pages/Old.md", "pages/New.md", "pages/r.md");
    let text = "- a [[Old]]\n-\n- [[Old]]\n\t- kid\n- m\n- [[Old]]\n\t- kid\n-\n- z\n";
    let after = text.replace("[[Old]]", "[[New]]");
    let live = Live::new(&[(old, "- o\n"), (rel, text)]);
    let (key, opened) = live.open(rel);
    let was = keys(&dto_of(&opened));
    let view = live.store.whole_graph().unwrap();
    let map = tine_names::rename::RenameMap::new([("Old", "New")], None);
    (live.host)
        .rename(
            &PageId::from(old),
            &PageId::from(new),
            &[PageId::from(rel)],
            &map,
            &view,
        )
        .unwrap();
    let mail = live.wait(&key, "the rewritten text", |mail| {
        (mail.page.as_ref()).is_some_and(|page| matches!(page.text, MailText::Page { .. }))
    });
    live.until_disk(rel, &after);
    live.until_indexed(rel, &after);
    let (mailed, read) = (keys(&dto_of(&mail.page.unwrap())), read(&live, rel));
    live.host.stop();
    assert_eq!(mailed[0].0, "a [[New]]");
    let ids =
        |blocks: &[(String, String)]| -> Vec<_> { blocks.iter().map(|b| b.1.clone()).collect() };
    assert_eq!(ids(&mailed), ids(&was), "the mail");
    assert_eq!(ids(&read), ids(&was), "a read");
}

/// While a rename saves its rewritten pages another program swaps two blocks of one: the draft in conflict and the index
/// each name every block by its own key.
#[test]
fn a_rename_whose_page_another_program_reorders_before_its_save() {
    let (old, new, rel) = ("pages/Old.md", "pages/New.md", "pages/r.md");
    let live = Live::new(&[(old, "- o\n"), (rel, "- a [[Old]]\n- b [[Old]]\n- c\n")]);
    let (key, opened) = live.open(rel);
    let own = |blocks: Vec<(String, String)>| -> std::collections::BTreeMap<String, String> {
        blocks
            .into_iter()
            .map(|(raw, key)| (raw[..1].to_owned(), key))
            .collect()
    };
    let was = own(keys(&dto_of(&opened)));
    let view = live.store.whole_graph().unwrap();
    live.host.driver.shared.with_state_for_tests(|state| {
        let delays = &mut state.progress.host.fs.delays;
        delays.insert(super::super::io::Phase::PageTemp, Duration::from_secs(2));
    });
    let theirs = "- b [[Old]]\n- a [[Old]]\n- c\n";
    let mail = std::thread::scope(|scope| {
        scope.spawn(|| {
            let map = tine_names::rename::RenameMap::new([("Old", "New")], None);
            let (from, to) = (PageId::from(old), PageId::from(new));
            let _ = (live.host).rename(&from, &to, &[PageId::from(rel)], &map, &view);
        });
        live.wait(&key, "the rewritten text", |mail| {
            (mail.page.as_ref()).is_some_and(|page| page.version > opened.version)
        });
        live.replace_externally(rel, theirs);
        live.wait(&key, "conflict", |mail| {
            mail.page.as_ref().is_some_and(|page| page.conflict)
        })
    });
    live.until_indexed(rel, theirs);
    let (mailed, read) = (keys(&dto_of(&mail.page.unwrap())), read(&live, rel));
    live.host.stop();
    assert_eq!(mailed[0].0, "a [[New]]");
    assert_eq!(own(mailed), was, "the draft in conflict");
    assert_eq!(own(read), was, "the file");
}
