use super::*;

fn landing(rel: &str, split: bool, replacement: &str) {
    let mark = if rel.ends_with("org") { "*" } else { "-" };
    let body =
        format!("{mark} TODO alpha\n{mark} TODO beta\n{mark} TODO gamma\n{mark} TODO zeta\n");
    let live = Live::new(&[(rel, &body)]);
    let (key, page) = live.open(rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let mut new = window.blocks[0].clone();
    new.id = "f17c0000-0000-4000-8000-000000000001".into();
    new.raw = if split {
        "TODO omega\n* nested"
    } else {
        "TODO omega"
    }
    .into();
    window.blocks.insert(1, new);
    let write = |dto: &PageDto, v| {
        let id = live.id();
        live.host
            .submit(
                live.host.session(),
                id,
                &key,
                dto,
                v,
                None,
                &[EditKind::SaveBlock],
            )
            .unwrap();
        let reply = live.answer(&key, id);
        assert!(reply.answer.unwrap().took);
        reply.page.unwrap()
    };
    let reply = write(&window, page.version);
    if let MailText::Page { dto } = reply.text {
        window = *dto;
    }
    let before = body.replace(
        &format!("{mark} TODO beta"),
        &format!(
            "{mark} TODO omega\n{}{mark} TODO beta",
            if split { "* nested\n" } else { "" }
        ),
    );
    live.until_disk(&key, &before);
    live.until_indexed(&key, &before);
    let reopen = || {
        live.close(&key);
        let deadline = Instant::now() + Duration::from_secs(20);
        while live.held(rel) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        let (_, page) = live.open(rel);
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        (*dto, page.version)
    };
    let mut version = reply.version;
    if !split {
        (window, version) = reopen();
    }
    let row = || {
        live.store.graph.with_pages(|pages| {
            let (_, doc) = pages
                .iter()
                .find(|(e, _)| e.path == live.root.join(rel))
                .unwrap();
            doc.roots
                .iter()
                .map(tine_core::projection::block_to_dto)
                .collect::<Vec<_>>()
        })
    };
    let target = || row().into_iter().find(|b| b.raw == "TODO beta").unwrap().id;
    let mut id = target();
    if split && !window.blocks.iter().any(|b| b.id == id) {
        assert!(row()
            .iter()
            .all(|b| window.blocks.iter().all(|w| w.id != b.id || w.raw == b.raw)));
        assert_eq!(live.disk(&key), before);
        (window, version) = reopen();
        id = target();
    }
    window.blocks.iter_mut().find(|b| b.id == id).unwrap().raw = replacement.into();
    write(&window, version);
    let deadline = Instant::now() + Duration::from_secs(20);
    while live.disk(&key) == before {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    assert_eq!(live.disk(&key), before.replace("TODO beta", replacement));
    live.host.stop();
}

#[test]
fn landing_reopen_checkbox() {
    landing("pages/Note.md", false, "DONE beta");
}
#[test]
fn landing_reopen_inline() {
    landing("pages/Note.org", false, "TODO beta EDITED");
}
#[test]
fn landing_split_inline() {
    landing("pages/Note.org", true, "TODO beta EDITED");
}
#[test]
fn landing_split_checkbox() {
    landing("pages/Note.org", true, "DONE beta");
}
