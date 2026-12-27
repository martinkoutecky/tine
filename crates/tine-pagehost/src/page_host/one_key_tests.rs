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
    let text = "- a\n- b changed\n- c\n";
    live.replace_externally(p, text);
    live.pause(false);
    let page = live.until_it_asks(&p_key);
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
    let both = "- b [[New]]\n- a [[New]]\n- c\n";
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
        live.until_disk(rel, both);
        live.wait(&key, "both changes", |mail| {
            let page = mail.page.as_ref();
            page.is_some_and(|page| !page.conflict && keys(&dto_of(page))[0].0 == "b [[New]]")
        })
    });
    live.until_indexed(rel, both);
    let (mailed, read) = (keys(&dto_of(&mail.page.unwrap())), read(&live, rel));
    live.host.stop();
    assert_eq!(own(mailed), was, "the page");
    assert_eq!(own(read), was, "the file");
}

/// Each block of `now` that `was` had, with its key there and here, where the two differ.
fn rekeyed(was: &[(String, String)], now: &[(String, String)]) -> Vec<String> {
    let old = |raw: &String| was.iter().find(|(text, _)| text == raw);
    now.iter()
        .filter_map(|(raw, key)| Some((raw, &old(raw)?.1, key)))
        .filter(|(_, was, key)| was != key)
        .map(|(raw, was, key)| format!("{raw:?}: {was} -> {key}"))
        .collect()
}

/// A start without a launch checkpoint, its index not there yet: `rel` as it is shown first, by a read or by
/// the host, and after `change` brought in each of `texts`, then as the index has it.
fn before_the_index(
    rel: &str,
    from: &str,
    texts: &[&str],
    first: impl Fn(&Live, &str) -> PageDto,
    change: impl Fn(&Live, &str, &str) -> PageDto,
) -> Vec<PageDto> {
    let live = Live::new(&[(rel, from), (".tine-test-pause-load", "")]);
    let mut shown = vec![first(&live, rel)];
    for text in texts {
        shown.push(change(&live, rel, text));
        shown.push(read_page(&live, rel));
    }
    assert!(!probes::cache_built(&live.store));
    fs::remove_file(live.root.join(".tine-test-pause-load")).unwrap();
    live.store.whole_graph().unwrap();
    live.until_indexed(rel, texts[texts.len() - 1]);
    shown.push(read_page(&live, rel));
    live.host.stop();
    shown
}

fn opened(live: &Live, rel: &str) -> PageDto {
    dto_of(&live.open(rel).1)
}

fn read_page(live: &Live, rel: &str) -> PageDto {
    live.store.page(&PageId::from(rel)).unwrap().doc
}

/// The window leaves the page, another program changes it, and the window opens it again.
fn left_and_opened(live: &Live, rel: &str, text: &str) -> PageDto {
    live.close(rel);
    let deadline = Instant::now() + Duration::from_secs(10);
    while live.held(rel) {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    live.replace_externally(rel, text);
    opened(live, rel)
}

/// Another program changes the page between two reads of it.
fn read_again(live: &Live, rel: &str, text: &str) -> PageDto {
    live.replace_externally(rel, text);
    read_page(live, rel)
}

/// Whatever shows the page before the index is there, a block still there after an outside change keeps its
/// key, also one that came with the change before, and the index has the same keys.
#[test]
fn a_page_changed_outside_before_the_index_keeps_its_blocks_keys() {
    let rel = "pages/p.md";
    let from = "- a\n- b\n\t- c\n";
    let texts = [
        "- a\n- b\n\t- c\n- d\n- e\n",
        "- top\n- a\n- b\n\t- c\n- d\n- e\n- end\n",
    ];
    let open_after_read = |live: &Live, rel: &str, text: &str| {
        live.replace_externally(rel, text);
        opened(live, rel)
    };
    // The user types in the block the other program changes too, and takes the file's text.
    let clash = [
        "- a one\n- b\n\t- c\n- d\n- e\n",
        "- top\n- a two\n- b\n\t- c\n- d\n- e\n- end\n",
    ];
    let typed_then_theirs = |live: &Live, rel: &str, text: &str| {
        let (_, page) = live.open(rel);
        live.replace_externally(rel, text);
        let mut dto = dto_of(&page);
        dto.blocks[0].raw = "typed".into();
        send(live, rel, &dto, page.version);
        live.wait(rel, "conflict", |mail| {
            mail.page.as_ref().is_some_and(|page| page.conflict)
        });
        live.discard(live.id(), rel);
        let settled = live.wait(rel, "the file's text", |mail| {
            mail.page.as_ref().is_some_and(|page| !page.conflict)
        });
        dto_of(&settled.page.unwrap())
    };
    let mut wrong = Vec::new();
    for (case, shown) in [
        (
            "opened, left, opened",
            before_the_index(rel, from, &texts, opened, left_and_opened),
        ),
        (
            "read, read",
            before_the_index(rel, from, &texts, read_page, read_again),
        ),
        (
            "read, opened",
            before_the_index(rel, from, &texts[..1], read_page, open_after_read),
        ),
        (
            "a conflict",
            before_the_index(rel, from, &clash, opened, typed_then_theirs),
        ),
    ] {
        for (at, pair) in shown.windows(2).enumerate() {
            let lines = rekeyed(&keys(&pair[0]), &keys(&pair[1]));
            wrong.extend(
                lines
                    .into_iter()
                    .map(|line| format!("{case}, step {at}: {line}")),
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What the window is given then is the file `src/outsideChange.test.tsx` shows with an open editor, a zoomed
/// view, a sidebar card and a menu.
#[test]
fn the_window_test_shows_what_a_store_without_an_index_gives() {
    let (from, to) = ("- a\n- b\n\t- c\n", "- top\n- a\n- b\n\t- c\n- end\n");
    let shown = before_the_index("pages/P.md", from, &[to], opened, left_and_opened);
    let given = serde_json::json!({ "before": shown[0], "after": shown[1] });
    let file = include_str!("../../../../tests/fixtures/changed-before-the-index.json");
    let file: serde_json::Value = serde_json::from_str(file).unwrap();
    assert_eq!(given, file, "given: {given:#}");
}

/// The index is built again in the session, on a page that another program changed and Tine never saved.
#[test]
fn a_page_changed_outside_while_the_index_is_rebuilt_keeps_its_blocks_keys() {
    let rel = "pages/p.md";
    let live = Live::new(&[(rel, "- a\n- b\n")]);
    let (_, opened) = live.open(rel);
    let opened = keys(&dto_of(&opened));
    let text = "- a\n- b\n\t- c\n";
    let shown = keys(&dto_of(&live.adopt_externally(rel, text)));
    live.until_indexed(rel, text);
    probes::invalidate_cache(&live.store);
    let one = keys(&dto_of(
        &live.adopt_externally(rel, "- a\n- b\n\t- c\n- d\n- e\n"),
    ));
    let last = "- top\n- a\n- b\n\t- c\n- d\n- e\n- end\n";
    probes::invalidate_cache(&live.store);
    let two = keys(&dto_of(&live.adopt_externally(rel, last)));
    live.store.whole_graph().unwrap();
    live.until_indexed(rel, last);
    let indexed = read(&live, rel);
    live.host.stop();
    let wrong = [
        rekeyed(&opened, &shown),
        rekeyed(&shown, &one),
        rekeyed(&one, &two),
        rekeyed(&two, &indexed),
    ];
    assert!(wrong.iter().all(Vec::is_empty), "{wrong:#?}");
}
