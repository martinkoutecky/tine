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

#[derive(Clone, Copy)]
enum Shift {
    Insert,
    Delete,
    Reorder,
    Split,
}

fn landing_rebuild(
    rel: &str,
    shift: Shift,
    reopen_first: bool,
    cold_save: bool,
    replacement: &str,
) {
    let mark = if rel.ends_with("org") { "*" } else { "-" };
    let body =
        format!("{mark} TODO alpha\n{mark} TODO beta\n{mark} TODO gamma\n{mark} TODO zeta\n");
    let live = Live::new(&[(rel, &body)]);
    let (key, page) = live.open(rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let before = match shift {
        Shift::Insert => {
            let mut new = window.blocks[0].clone();
            new.id = "f17c0000-0000-4000-8000-000000000001".into();
            new.raw = "TODO omega".into();
            window.blocks.insert(1, new);
            body.replace(
                &format!("{mark} TODO beta"),
                &format!("{mark} TODO omega\n{mark} TODO beta"),
            )
        }
        Shift::Delete => {
            window.blocks.remove(0);
            format!("{mark} TODO beta\n{mark} TODO gamma\n{mark} TODO zeta\n")
        }
        Shift::Reorder => {
            let moved = window.blocks.remove(2);
            window.blocks.insert(0, moved);
            format!("{mark} TODO gamma\n{mark} TODO alpha\n{mark} TODO beta\n{mark} TODO zeta\n")
        }
        Shift::Split => {
            let mut new = window.blocks[0].clone();
            new.id = "f17c0000-0000-4000-8000-000000000001".into();
            new.raw = "TODO omega\n* nested".into();
            window.blocks.insert(1, new);
            body.replace(
                &format!("{mark} TODO beta"),
                &format!("{mark} TODO omega\n* nested\n{mark} TODO beta"),
            )
        }
    };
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
    if cold_save {
        live.store.graph.invalidate_cache();
    }
    let reply = write(&window, page.version);
    if let MailText::Page { dto } = reply.text {
        window = *dto;
    }
    live.until_disk(&key, &before);
    if cold_save {
        // Wait until the owner's save publication settles in held state while the cache is cold.
        let deadline = Instant::now() + Duration::from_secs(20);
        while !matches!(live.store.graph.source(&live.root.join(rel)), crate::model::Source::Held(ref bytes) if bytes.as_ref() == before.as_bytes())
        {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        // Trigger initial cache build (`install_built(..., replace=false)`).
        live.store.graph.with_pages(|_| {});
    }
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
    if reopen_first {
        (window, version) = reopen();
    }
    if !cold_save {
        live.store.refresh(crate::Depth::Rebuild).unwrap();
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
    if matches!(shift, Shift::Split) && !window.blocks.iter().any(|b| b.id == id) {
        assert!(row()
            .iter()
            .all(|b| window.blocks.iter().all(|w| w.id != b.id || w.raw == b.raw)));
        assert_eq!(live.disk(&key), before);
        (window, version) = reopen();
        id = target();
    }
    let found = window.blocks.iter_mut().find(|b| b.id == id).unwrap();
    assert_eq!(found.raw, "TODO beta", "row key aliased another block");
    found.raw = replacement.into();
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
fn landing_rescan_insert_markdown_and_org() {
    for rel in ["pages/Note.md", "pages/Note.org"] {
        for reopen_first in [false, true] {
            for replacement in ["DONE beta", "TODO beta EDITED"] {
                landing_rebuild(rel, Shift::Insert, reopen_first, false, replacement);
            }
        }
    }
}

#[test]
fn landing_rescan_delete_and_reorder() {
    for rel in ["pages/Note.md", "pages/Note.org"] {
        for shift in [Shift::Delete, Shift::Reorder] {
            for replacement in ["DONE beta", "TODO beta EDITED"] {
                landing_rebuild(rel, shift, true, false, replacement);
            }
        }
    }
}

#[test]
fn landing_rescan_split_org() {
    for replacement in ["DONE beta", "TODO beta EDITED"] {
        landing_rebuild("pages/Note.org", Shift::Split, false, false, replacement);
    }
}

#[test]
fn landing_cold_cache_save_then_initial_build() {
    for rel in ["pages/Note.md", "pages/Note.org"] {
        landing_rebuild(rel, Shift::Insert, false, true, "DONE beta");
        landing_rebuild(rel, Shift::Insert, false, true, "TODO beta EDITED");
    }
    landing_rebuild("pages/Note.org", Shift::Split, false, true, "DONE beta");
    landing_rebuild(
        "pages/Note.org",
        Shift::Split,
        false,
        true,
        "TODO beta EDITED",
    );
}

#[test]
fn landing_rescan_descendant_shift() {
    for (rel, body, expected_before) in [
        (
            "pages/Note.md",
            "- parent\n\t- TODO alpha\n\t- TODO beta\n\t- TODO gamma\n",
            "- parent\n\t- TODO alpha\n\t- TODO omega\n\t- TODO beta\n\t- TODO gamma\n",
        ),
        (
            "pages/Note.org",
            "* parent\n** TODO alpha\n** TODO beta\n** TODO gamma\n",
            "* parent\n** TODO alpha\n** TODO omega\n** TODO beta\n** TODO gamma\n",
        ),
    ] {
        let live = Live::new(&[(rel, body)]);
        let (key, page) = live.open(rel);
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        let mut window = *dto;
        let mut new = window.blocks[0].children[0].clone();
        new.id = "f17c0000-0000-4000-8000-000000000002".into();
        new.raw = "TODO omega".into();
        window.blocks[0].children.insert(1, new);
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
        let _ = write(&window, page.version);
        live.until_disk(&key, expected_before);
        live.until_indexed(&key, expected_before);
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
        window = *dto;
        live.store.refresh(crate::Depth::Rebuild).unwrap();
        let beta_id = live.store.graph.with_pages(|pages| {
            let (_, doc) = pages
                .iter()
                .find(|(e, _)| e.path == live.root.join(rel))
                .unwrap();
            doc.roots[0]
                .children
                .iter()
                .map(tine_core::projection::block_to_dto)
                .find(|b| b.raw == "TODO beta")
                .unwrap()
                .id
        });
        let found = window.blocks[0]
            .children
            .iter_mut()
            .find(|b| b.id == beta_id)
            .unwrap();
        assert_eq!(
            found.raw, "TODO beta",
            "descendant row key aliased another block"
        );
        found.raw = "DONE beta".into();
        write(&window, page.version);
        let deadline = Instant::now() + Duration::from_secs(20);
        while live.disk(&key) == expected_before {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            live.disk(&key),
            expected_before.replace("TODO beta", "DONE beta")
        );
        live.host.stop();
    }
}

fn landing_failed_save_reload_rescan(rel: &str, shift: Shift) {
    let mark = if rel.ends_with("org") { "*" } else { "-" };
    let body = ["alpha", "beta", "gamma", "zeta"]
        .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
        .concat();
    let live = Live::new(&[(rel, &body), ("pages/Target.md", "- target\n")]);
    let (key, page) = live.open(rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let before = match shift {
        Shift::Insert => {
            let mut new = window.blocks[0].clone();
            new.id = "f17c0000-0000-4000-8000-000000000001".into();
            new.raw = "TODO omega".into();
            window.blocks.insert(1, new);
            body.replace(
                &format!("{mark} TODO beta"),
                &format!("{mark} TODO omega\n{mark} TODO beta"),
            )
        }
        Shift::Delete => {
            window.blocks.remove(0);
            ["beta", "gamma", "zeta"]
                .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
                .concat()
        }
        Shift::Reorder => {
            let moved = window.blocks.remove(2);
            window.blocks.insert(0, moved);
            ["gamma", "alpha", "beta", "zeta"]
                .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
                .concat()
        }
        Shift::Split => unreachable!(),
    };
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
    live.faults(Phase::PageTemp, 100);
    let _reply = write(&window, page.version);
    live.wait(&key, "failed save", |mail| mail.notice.save_error);
    assert_eq!(live.disk(&key), body);

    let reloaded = live.host.window_reloaded();
    live.id.set(reloaded.next_id - 1);
    let (_, reopened) = live.open(rel);
    let MailText::Page { dto } = reopened.text else {
        panic!()
    };
    let mut window = *dto;
    let version = reopened.version;

    live.host.driver.shared.with_state_for_tests(|state| {
        state.progress.host.fs.faults.clear();
    });
    live.until_published(&[(key.clone(), version, None)]);
    live.until_disk(&key, &before);
    live.until_indexed(&key, &before);

    let beta_query_id = || {
        let view = live.store.whole_graph().unwrap();
        let crate::QueryResult::Simple(groups) = view
            .query("(task TODO)", crate::QueryDialect::Simple)
            .unwrap()
        else {
            panic!()
        };
        groups
            .iter()
            .flat_map(|g| &g.blocks)
            .find(|b| b.raw.contains("beta"))
            .unwrap()
            .id
            .clone()
    };

    let pre_rescan_id = beta_query_id();
    let pre_rescan_raw = window
        .blocks
        .iter()
        .find(|b| b.id == pre_rescan_id)
        .map(|b| b.raw.clone());

    live.store.refresh(crate::Depth::Rebuild).unwrap();
    let post_rescan_id = beta_query_id();
    let slot = window
        .blocks
        .iter()
        .position(|b| b.id == post_rescan_id)
        .unwrap();
    window.blocks[slot].raw = window.blocks[slot].raw.replace("TODO", "DONE");
    let answer = write(&window, version);
    live.until_published(&[(key.clone(), answer.version, None)]);
    let actual = live.disk(&key);
    live.host.stop();
    assert_eq!(
        actual,
        before.replace("TODO beta", "DONE beta"),
        "post-rescan result toggle wrote wrong block"
    );
    assert_eq!(
        pre_rescan_raw.as_deref(),
        Some("TODO beta [[Target]]"),
        "pre-rescan result id aliased another block"
    );
}

#[test]
fn landing_failed_save_reload_rescan_md_insert() {
    landing_failed_save_reload_rescan("pages/Note.md", Shift::Insert);
}

#[test]
fn landing_failed_save_reload_rescan_org_insert() {
    landing_failed_save_reload_rescan("pages/Note.org", Shift::Insert);
}

#[test]
fn landing_failed_save_reload_rescan_md_delete() {
    landing_failed_save_reload_rescan("pages/Note.md", Shift::Delete);
}

#[test]
fn landing_failed_save_reload_rescan_md_move() {
    landing_failed_save_reload_rescan("pages/Note.md", Shift::Reorder);
}
