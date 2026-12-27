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
    let before_keys: Vec<_> = window.blocks.iter().map(|b| b.id.clone()).collect();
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
    let row = || probes::with_page_block_dtos(&live.store, &live.root.join(rel));
    let target = || row().into_iter().find(|b| b.raw == "TODO beta").unwrap().id;
    let id = target();
    if split {
        // Every block the save wrote on its own line keeps its key; the new one has none of them.
        let kept: Vec<_> = (row().iter().filter(|b| b.raw != "nested"))
            .map(|b| b.id.clone())
            .collect();
        assert_eq!(
            kept, before_keys,
            "a picker, a drag and a cut still find their block"
        );
        assert!(row()
            .iter()
            .all(|b| b.raw != "nested" || !before_keys.contains(&b.id)));
        assert_eq!(
            row().iter().map(|b| &b.id).collect::<Vec<_>>(),
            window.blocks.iter().map(|b| &b.id).collect::<Vec<_>>()
        );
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

#[test]
fn reshape_conflict_and_reviewed_submit() {
    let rel = "pages/Note.org";
    let live = Live::new(&[(rel, "* first\n* last\n")]);
    let (key, page) = live.open(rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let (typed_on, mut window) = (dto.clone(), *dto);
    window.blocks[0].raw = "first, mine\n* nested".into();
    let outside = "* outside\n* last\n";
    let external = live.external(&key, outside);
    let submit = |v, resolve| {
        let id = live.id();
        live.host
            .submit(
                live.host.session(),
                id,
                &key,
                &window,
                v,
                resolve,
                &[EditKind::SaveBlock],
            )
            .unwrap();
        let reply = live.answer(&key, id);
        assert!(reply.answer.unwrap().took);
        reply.page.unwrap()
    };
    assert!(external.version > page.version);
    let id = live.submit_dto_from(&key, &window, &typed_on);
    let stale = live.answer(&key, id).page.unwrap();
    let asks = live.until_it_asks(&key);
    assert_eq!(live.disk(&key), outside);
    let reviewed = submit(asks.version, external.disk.as_ref());
    assert!(!reviewed.conflict);
    let merged = "* first, mine\n* nested\n* last\n";
    live.until_disk(&key, merged);
    live.until_indexed(&key, merged);
    for answer in [stale, reviewed] {
        let MailText::Page { dto } = answer.text else {
            panic!("no parsed answer")
        };
        let row = probes::with_page_block_dtos(&live.store, &live.root.join(rel));
        assert_eq!(row.len(), 3);
        for b in &row {
            let actual = dto.blocks.iter().find(|w| w.id == b.id).unwrap();
            assert_eq!(actual.raw, b.raw);
        }
    }
    live.host.stop();
}

#[test]
fn reshape_waits_for_the_previous_save_job() {
    let mut u = Unit::new();
    u.submit("- before\n- insert\n- end\n", u.version(), None, "v3");
    let id = u.progress.host.last_admitted + 1;
    let version = u.version();
    let reshaped = text("- before\n  - nested\n- end\n");
    u.book.pending.insert(
        ("a.md".into(), id),
        Handoff {
            typed_on: None,
            session: Some(u.book.session),
            bytes: reshaped.clone(),
            document: Arc::default(),
            exact: false,
            kinds: vec![EditKind::SaveBlock],
        },
    );
    u.progress.with_host(|h| {
        assert_eq!(h.start_save("a.md"), Disposition::Pending);
        assert_eq!(h.job.as_ref().unwrap().phase, SavePhase::Temp);
        assert_eq!(
            h.admit(Request {
                id,
                generation: h.generation,
                page: "a.md".into(),
                kind: RequestKind::Submit {
                    bytes: reshaped.clone(),
                    version,
                    resolve: None,
                    from: None,
                }
            }),
            Disposition::Applied
        );
        assert_eq!(h.dequeue(), Disposition::Waiting);
        for _ in 0..10 {
            if h.job.is_none() {
                break;
            }
            h.advance_save_at(h.fs.epochs.get("a.md").copied().unwrap_or(0));
        }
        assert_eq!(h.dequeue(), Disposition::Pending);
        assert_eq!(h.apply_request(), Disposition::Applied);
    });
    let d = u.collect();
    assert_eq!(own(&d)[0].own.as_ref().unwrap().0, version);
    let (_, mail, facts) = &d.mail[0];
    assert!(facts.content);
    assert_eq!(mail.page.as_ref().unwrap().buf, reshaped);
    assert!(mail.answer.as_ref().unwrap().took);
}
