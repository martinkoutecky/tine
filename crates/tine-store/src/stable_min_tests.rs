#![cfg(test)]
use super::*;
use crate::{Depth, QueryDialect, QueryResult, WatchMode};
use tine_core::model::BlockDto;

fn blocks_content_match(a: &[BlockDto], b: &[BlockDto]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.raw == y.raw && blocks_content_match(&x.children, &y.children))
}

fn page_content_matches(incoming: &PageDto, existing: &PageDto) -> bool {
    incoming.pre_block == existing.pre_block
        && blocks_content_match(&incoming.blocks, &existing.blocks)
}

fn window_accept(window: &mut Option<PageDto>, incoming: PageDto, reconcile_ids: bool) {
    if let Some(cur) = window.as_ref() {
        if page_content_matches(&incoming, cur) && !reconcile_ids {
            return;
        }
    }
    *window = Some(incoming);
}

fn query_beta_id(live: &Live, link: bool) -> String {
    let view = live.store.whole_graph().unwrap();
    let groups = if link {
        view.backlinks("Target").unwrap()
    } else {
        let QueryResult::Simple(groups) = view.query("(task TODO)", QueryDialect::Simple).unwrap()
        else {
            panic!("expected Simple query result")
        };
        groups
    };
    groups
        .iter()
        .flat_map(|g| &g.blocks)
        .find(|b| b.raw.contains("beta"))
        .unwrap()
        .id
        .clone()
}

fn classify_write(before: &str, actual: &str, want: &str) -> String {
    if actual == want {
        return "OK".into();
    }
    if actual == before {
        return "UNCHANGED".into();
    }
    for name in ["alpha", "omega", "nested", "beta", "gamma", "zeta"] {
        let bl = before.lines().find(|l| l.contains(name));
        let al = actual.lines().find(|l| l.contains(name));
        if bl != al {
            return format!("WRONG:{name}");
        }
    }
    "WRONG:other".into()
}

fn wait_released(live: &Live, key: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while live.held(key) {
        assert!(Instant::now() < deadline, "release timed out for {key}");
        std::thread::yield_now();
    }
}

fn submit_doc(live: &Live, key: &str, dto: &PageDto, version: u64) -> MailPage {
    let id = live.id();
    live.host
        .submit(
            live.host.session(),
            id,
            key,
            dto,
            version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
    let reply = live.answer(key, id);
    assert!(reply.answer.unwrap().took, "submit was not taken");
    reply.page.unwrap()
}

fn beta_matches(dto: &PageDto, expected_id: &str) -> bool {
    dto.blocks
        .iter()
        .find(|b| b.raw.contains("beta"))
        .is_some_and(|b| b.id == expected_id)
}

/// Wait for the PageHost rebuild push matching `expected_id` (proves the host
/// actually pushes a fresh positional DTO to clean held pages after `id_epoch` moves).
fn wait_rebuild_push(
    live: &Live,
    key: &str,
    window: &mut Option<PageDto>,
    version: &mut u64,
    expected_id: &str,
) {
    if window
        .as_ref()
        .is_some_and(|w| beta_matches(w, expected_id))
    {
        return;
    }
    let mail = live.wait(key, "rebuild push mail", |m| {
        m.answer.is_none()
            && m.page.as_ref().is_some_and(|p| match &p.text {
                MailText::Page { dto } => beta_matches(dto, expected_id),
                _ => false,
            })
    });
    let p = mail.page.unwrap();
    *version = p.version;
    if let MailText::Page { dto } = p.text {
        window_accept(window, *dto, true);
    }
}

fn act_on_beta(
    live: &Live,
    key: &str,
    rel: &str,
    window: &mut Option<PageDto>,
    version: &mut u64,
    before: &str,
    link: bool,
    toggle: bool,
    open_if_released: bool,
    expect_rebuild_push: bool,
) -> String {
    let id = query_beta_id(live, link);
    if open_if_released || window.is_none() {
        let (_, page) = live.open(rel);
        *version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!("expected Page mail on open")
        };
        window_accept(window, *dto, true);
    } else if expect_rebuild_push && live.held(key) {
        wait_rebuild_push(live, key, window, version, &id);
    }
    // Drain any remaining push mail.
    while let Ok(mail) = live.mail.try_recv() {
        if mail.key == key && mail.answer.is_none() {
            if let Some(p) = mail.page {
                *version = p.version;
                if let MailText::Page { dto } = p.text {
                    window_accept(window, *dto, true);
                }
            }
        }
    }
    let w = window.as_mut().unwrap();
    let Some(slot) = w.blocks.iter().position(|b| b.id == id) else {
        return "REFUSED".into();
    };
    if toggle {
        w.blocks[slot].raw = w.blocks[slot].raw.replacen("TODO", "DONE", 1);
    } else {
        w.blocks[slot].raw.push_str(" EDITED");
    }
    let want = if toggle {
        before.replacen("TODO beta", "DONE beta", 1)
    } else {
        before.replacen("beta [[Target]]", "beta [[Target]] EDITED", 1)
    };
    let ans = submit_doc(live, key, w, *version);
    live.until_published(&[(key.to_string(), ans.version, None)]);
    let actual = live.disk(key);
    classify_write(before, &actual, &want)
}

fn exclude(live: &Live, rel: &str, case: &str, during: impl FnOnce()) {
    let canonical = live.root.join("journals/2026_06_27.md");
    let config = live.root.join("logseq/config.edn");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    if case.contains("journal") {
        fs::write(&canonical, "- canonical\n").unwrap();
    } else {
        let hidden = match case {
            "F1dir" => r#"{:hidden ["pages/"]}"#.to_string(),
            "F1broken" => r#"{:hidden ["archive" "unterminated"#.to_string(),
            _ => format!(r#"{{:hidden ["{rel}"]}}"#),
        };
        fs::write(&config, hidden).unwrap();
    }
    live.store.refresh(Depth::Stamps).unwrap();
    if case != "F1journal_stamps" {
        live.store.refresh(Depth::Rebuild).unwrap();
    }
    during();
    if case == "Xmidreleased" {
        live.close(rel);
        wait_released(live, rel);
        drop(live.store.writer.lock().unwrap());
        live.store.refresh(Depth::Rebuild).unwrap();
    }
    if case.contains("journal") {
        fs::remove_file(canonical).unwrap();
    } else {
        assert!(live.indexed(rel).is_none());
        fs::write(config, "{}\n").unwrap();
    }
    live.store.refresh(Depth::Stamps).unwrap();
    if case != "F1journal_stamps" {
        live.store.refresh(Depth::Rebuild).unwrap();
    }
}

fn run_case(case: &str, ext: &str, link: bool, toggle: bool) -> String {
    let mark = if ext == "org" { "*" } else { "-" };
    let rel = if case.contains("journal") || case.starts_with("R590") {
        format!("journals/Jun 27th, 2026.{ext}")
    } else {
        format!("pages/Note.{ext}")
    };
    let third = if case == "F1twins" { "beta" } else { "gamma" };
    let body = ["alpha", "beta", third, "zeta"]
        .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
        .concat();
    let mut files = vec![
        (rel.as_str(), body.as_str()),
        ("pages/Target.md", "- target\n"),
        ("pages/Other.md", "- other [[Unaffected]]\n"),
    ];
    let loading = case.starts_with("D3");
    if loading {
        files.push((".tine-test-pause-load", ""));
    }
    let warm = case == "D4";
    let mut live = Live::build(&files, warm, WatchMode::Poll);
    let (key, page) = live.open(&rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = Some(*dto);
    let swap = case.contains("swap");
    let split = case == "KH2-3" || case == "D1split";
    let delete_first = case == "S1del";
    let move_gamma = case == "S1move";
    {
        let w = window.as_mut().unwrap();
        if swap {
            w.blocks.swap(0, 1);
        } else if split {
            let mut new = w.blocks[0].clone();
            new.id = "f17c0000-0000-4000-8000-000000000001".into();
            new.raw = "TODO omega\n* nested".into();
            w.blocks.insert(1, new);
        } else if delete_first {
            w.blocks.remove(0);
        } else if move_gamma {
            let g = w.blocks.remove(2);
            w.blocks.insert(0, g);
        } else {
            let mut new = w.blocks[0].clone();
            new.id = "f17c0000-0000-4000-8000-000000000001".into();
            new.raw = "TODO omega".into();
            w.blocks.insert(1, new);
        }
    }

    let mut before = if swap {
        body.replace("alpha", "first")
            .replace("beta", "alpha")
            .replace("first", "beta")
    } else if split {
        body.replacen(
            &format!("{mark} TODO beta"),
            &format!("{mark} TODO omega\n* nested\n{mark} TODO beta"),
            1,
        )
    } else if delete_first {
        body.replacen(&format!("{mark} TODO alpha [[Target]]\n"), "", 1)
    } else if move_gamma {
        ["gamma", "alpha", "beta", "zeta"]
            .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
            .concat()
    } else {
        body.replacen(
            &format!("{mark} TODO beta"),
            &format!("{mark} TODO omega\n{mark} TODO beta"),
            1,
        )
    };

    // Special S1 failed PageTemp save flow.
    if case.starts_with("S1") {
        live.faults(super::io::Phase::PageTemp, 100);
        let id = live.id();
        live.host
            .submit(
                live.host.session(),
                id,
                &key,
                window.as_ref().unwrap(),
                page.version,
                None,
                &[EditKind::SaveBlock],
            )
            .unwrap();
        let reply = live.answer(&key, id);
        assert!(reply.answer.unwrap().took);
        live.wait(&key, "failed save", |m| m.notice.save_error);
        let _ = live.host.window_reloaded();
        window = None;
        let (_, reopened) = live.open(&rel);
        let mut version = reopened.version;
        let MailText::Page { dto } = reopened.text else {
            panic!()
        };
        window = Some(*dto);
        if case == "S1mid" {
            live.store.refresh(Depth::Rebuild).unwrap();
        }
        live.host
            .driver
            .shared
            .with_state_for_tests(|s| s.progress.host.fs.faults.clear());
        live.host.save_now(live.host.session(), &[key.clone()]);
        live.until_disk(&key, &before);
        live.until_indexed(&key, &before);
        let epoch_before = live.store.graph.id_epoch();
        if case == "S1post" || case == "S1del" || case == "S1move" {
            live.store.refresh(Depth::Rebuild).unwrap();
            live.until_indexed(&key, &before);
        }
        let epoch_moved = live.store.graph.id_epoch() != epoch_before;
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            false,
            epoch_moved,
        );
        live.host.stop();
        return outcome;
    }

    let reply = submit_doc(&live, &key, window.as_ref().unwrap(), page.version);
    if let MailText::Page { dto } = reply.text {
        window = Some(*dto);
    }
    live.until_disk(&key, &before);
    live.until_published(&[(key.clone(), reply.version, None)]);
    let mut version = reply.version;
    if !loading {
        live.until_indexed(&key, &before);
    }

    if case == "KH2-1" {
        live.close(&key);
        wait_released(&live, &key);
        window = None;
        let (_, page) = live.open(&rel);
        version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        window = Some(*dto);
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            false,
            false,
        );
        live.host.stop();
        return outcome;
    }

    if case == "KH2-2" {
        let crlf = before.replace('\n', "\r\n");
        live.rewrite_externally(&key, &crlf);
        live.store.refresh(Depth::Stamps).unwrap();
        let tok = token(&crlf);
        let obs = live
            .wait(&key, "crlf observation", |m| {
                m.page.as_ref().is_some_and(|p| p.disk == Some(tok.clone()))
            })
            .page
            .unwrap();
        version = obs.version;
        if let MailText::Page { dto } = obs.text {
            window_accept(&mut window, *dto, true);
        }
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &crlf,
            link,
            toggle,
            false,
            false,
        );
        live.host.stop();
        return outcome;
    }

    if case == "KH2-3" {
        // Without reopen or rescan, Org heading split refuses (no collision with shifted roots!).
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            false,
            false,
        );
        assert_eq!(
            outcome, "REFUSED",
            "KH2-3 must refuse before reopen, never write wrong block"
        );
        assert_eq!(live.disk(&key), before);
        // After reopen, it writes exact beta!
        live.close(&key);
        wait_released(&live, &key);
        window = None;
        let after = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            true,
            false,
        );
        live.host.stop();
        return if after == "OK" {
            "REFUSED_THEN_OK".into()
        } else {
            after
        };
    }

    if case == "R590-F1" {
        live.close(&key);
        wait_released(&live, &key);
        let canonical = live.root.join("journals/2026_06_27.md");
        fs::write(&canonical, "- canonical\n").unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
        live.store.refresh(Depth::Rebuild).unwrap();
        live.pause(true);
        let id = live.id();
        live.host
            .open(
                live.host.session(),
                id,
                &PageId::from(rel.as_str()),
                "Jun 27th, 2026",
            )
            .unwrap();
        assert!(live.held(&key));
        drop(live.store.writer.lock().unwrap());
        assert!(live.store.graph.rebuild_cache_cancellable(|| false));
        live.pause(false);
        let p = live.answer(&key, id).page.unwrap();
        version = p.version;
        let MailText::Page { dto } = p.text else {
            panic!()
        };
        window_accept(&mut window, *dto, true);
        let epoch_before = live.store.graph.id_epoch();
        fs::remove_file(&canonical).unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
        live.store.refresh(Depth::Rebuild).unwrap();
        live.until_indexed(&key, &before);
        let epoch_moved = live.store.graph.id_epoch() != epoch_before;
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            false,
            epoch_moved,
        );
        live.host.stop();
        return outcome;
    }

    if case == "R590-F2" {
        let canonical = live.root.join("journals/2026_06_27.md");
        fs::write(&canonical, "- canonical\n").unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
        live.store.refresh(Depth::Rebuild).unwrap();
        let op = live.host.delete(
            live.host.session(),
            &PageId::from(rel.as_str()),
            Some(before.as_bytes()),
        );
        assert!(matches!(op, PageOperation::Applied), "delete op: {op:?}");
        live.close(&key);
        wait_released(&live, &key);
        fs::remove_file(&canonical).unwrap();
        fs::write(live.root.join(&rel), &before).unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
        live.store.refresh(Depth::Rebuild).unwrap();
        live.until_indexed(&key, &before);
        window = None;
        // Verify recreated page gets fresh positional ids (no retired key reuse!).
        let fresh_beta = query_beta_id(&live, link);
        assert_ne!(
            fresh_beta, "f17c0000-0000-4000-8000-000000000001",
            "R590-F2 must not reuse deleted page's shifted ids"
        );
        let outcome = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            link,
            toggle,
            true,
            false,
        );
        live.host.stop();
        return outcome;
    }

    let race = case.contains("hold");
    let released = race || case.ends_with("released");
    if (released && case != "Xmidreleased")
        || case == "D1reopen"
        || case.starts_with("F1")
        || case == "Xdelete"
        || case == "Xunreadable"
    {
        live.close(&key);
        wait_released(&live, &key);
        if !released && case != "Xdelete" && case != "Xunreadable" {
            window = None;
            let (_, page) = live.open(&rel);
            version = page.version;
            let MailText::Page { dto } = page.text else {
                panic!()
            };
            window = Some(*dto);
        }
    }

    let epoch_before = live.store.graph.id_epoch();
    if case == "Xdelete" || case == "Xunreadable" {
        drop(live.store.writer.lock().unwrap());
        let abs = live.root.join(&rel);
        let saved_bytes = fs::read(&abs).unwrap();
        if case == "Xdelete" {
            fs::remove_file(&abs).unwrap();
        } else {
            fs::write(&abs, [0xffu8, 0xfe, 0x00]).unwrap();
        }
        live.store.refresh(Depth::Stamps).unwrap();
        if case == "Xunreadable" {
            live.store.refresh(Depth::Rebuild).unwrap();
        }
        fs::write(&abs, &saved_bytes).unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
        if case == "Xunreadable" {
            live.store.refresh(Depth::Rebuild).unwrap();
        }
    } else if case.starts_with("F1") || case.starts_with("X") {
        exclude(&live, &rel, case, || {
            if case == "Xwrite" {
                let mut moved = window.clone().unwrap();
                moved.blocks.swap(0, 2);
                let id = live.id();
                let res = live.host.submit(
                    live.host.session(),
                    id,
                    &key,
                    &moved,
                    version,
                    None,
                    &[EditKind::SaveBlock],
                );
                assert!(res.is_err(), "submit to hidden file must be refused");
            } else if case == "Xjournalwrite" {
                let w = window.as_mut().unwrap();
                w.blocks.swap(0, 2);
                before = before
                    .replacen("alpha", "temp", 1)
                    .replacen("beta", "alpha", 1)
                    .replacen("temp", "beta", 1);
                let ack = submit_doc(&live, &key, w, version);
                version = ack.version;
                live.until_published(&[(key.clone(), version, None)]);
                live.until_disk(&key, &before);
            }
        });
    } else if race {
        drop(live.store.writer.lock().unwrap());
        if !loading {
            live.store.graph.invalidate_cache();
        }
        live.pause(true);
        let id = live.id();
        let held = live
            .host
            .open(live.host.session(), id, &PageId::from(rel.as_str()), "Note")
            .unwrap();
        assert_eq!(held.key, key);
        assert!(live.held(&key));
        assert!(live.indexed(&key).is_none());
        if loading {
            fs::remove_file(live.root.join(".tine-test-pause-load")).unwrap();
            live.store.whole_graph().unwrap();
        } else {
            assert!(live.store.graph.rebuild_cache_cancellable(|| false));
        }
        assert!(live.store.graph.cache_built());
        assert!(live.indexed(&key).is_none());
        if case.contains("repeat") {
            assert!(live.store.graph.rebuild_cache_cancellable(|| false));
            live.store.graph.invalidate_cache();
        }
        live.pause(false);
        let page = live.answer(&key, id).page.unwrap();
        version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        window_accept(&mut window, *dto, true);
        if case.contains("repeat") {
            live.close(&key);
            wait_released(&live, &key);
            drop(live.store.writer.lock().unwrap());
            assert!(live.store.graph.rebuild_cache_cancellable(|| false));
            let (_, p2) = live.open(&rel);
            version = p2.version;
            let MailText::Page { dto } = p2.text else {
                panic!()
            };
            window_accept(&mut window, *dto, true);
        }
        // Review a176673c1 F4: verify 3-way agreement of returned DTO, window, and index!
        live.until_indexed(&key, &before);
        let idx_beta = query_beta_id(&live, link);
        assert!(
            window
                .as_ref()
                .unwrap()
                .blocks
                .iter()
                .any(|b| b.id == idx_beta && b.raw.contains("beta")),
            "F4: Open DTO, window, and index must all agree on beta's id in {case}"
        );
    } else if loading {
        assert!(live.indexed(&key).is_none());
        fs::remove_file(live.root.join(".tine-test-pause-load")).unwrap();
        live.store.whole_graph().unwrap();
    } else if case.starts_with("D1") {
        live.store.refresh(Depth::Rebuild).unwrap();
    } else if case == "D2forget" {
        let _w = live.store.writer.lock().unwrap();
        live.store.graph.invalidate_cache();
        live.store.graph.with_pages(|_| ());
        drop(_w);
        live.store.refresh(Depth::Stamps).unwrap();
    } else if case.starts_with("D2") {
        fs::create_dir_all(live.root.join("logseq")).unwrap();
        fs::write(
            live.root.join("logseq/config.edn"),
            "{:preferred-format :org}\n",
        )
        .unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
    } else if warm || case == "cold" {
        query_beta_id(&live, link);
        if warm {
            let view = live.store.whole_graph().unwrap();
            assert!(!view.backlinks("Unaffected").unwrap().is_empty());
            view.query("[[Unaffected]]", QueryDialect::Simple).unwrap();
            drop(view);
            assert!(matches!(
                live.store.write_checkpoint_now(),
                Some(crate::CheckpointWrite::Written { .. })
            ));
        }
        live.host.stop();
        live.store.close();
        live = Live::resume(live._dir, warm, WatchMode::Poll);
        window = None;
        if warm {
            assert_eq!(
                live.store.diagnostics()["checkpoint"]["load"]["outcome"],
                "loaded"
            );
            assert_eq!(live.store.diagnostics()["launch"]["loadPassesTotal"], 0);
            let (_, _, _, bl, q) = live.store.whole_graph().unwrap().graph.warm_parts();
            assert!(bl > 0 && q > 0);
        }
    }

    live.until_indexed(&key, &before);
    let epoch_moved = live.store.graph.id_epoch() != epoch_before;
    let open_after =
        (released && !race) || case == "Xdelete" || case == "Xunreadable" || warm || case == "cold";
    let outcome = act_on_beta(
        &live,
        &key,
        &rel,
        &mut window,
        &mut version,
        &before,
        link,
        toggle,
        open_after,
        epoch_moved && !race,
    );
    live.host.stop();
    outcome
}

#[test]
fn proto_full_matrix() {
    let cases_8 = [
        "KH2-1",
        "KH2-2",
        "D1",
        "D1released",
        "D1reopen",
        "D2",
        "D2released",
        "D2forget",
        "D3",
        "D3released",
        "D4",
        "D3hold",
        "D3holdswap",
        "D2hold",
        "D2holdswap",
        "D2holdrepeat",
        "S1pre",
        "S1post",
        "F1file",
        "F1dir",
        "F1broken",
        "F1journal",
        "F1journal_stamps",
        "F1swap",
        "F1twins",
        "Xoriginal",
        "Xreleased",
        "Xmidreleased",
        "Xwrite",
        "Xjournalwrite",
        "Xjournalreleased",
        "Xdelete",
        "Xunreadable",
        "R590-F1",
        "R590-F2",
        "cold",
        "unchanged",
    ];
    let cases_org_4 = ["KH2-3", "D1split"];
    let cases_s1_extra = [
        ("S1del", "md"),
        ("S1move", "md"),
        ("S1mid", "md"),
        ("S1mid", "org"),
    ];

    let mut total = 0usize;
    let mut ok = 0usize;
    let mut bad = Vec::new();

    eprintln!();
    for case in cases_8 {
        for ext in ["md", "org"] {
            for link in [false, true] {
                for toggle in [true, false] {
                    let res = run_case(case, ext, link, toggle);
                    eprintln!("CELL\t{case}/{ext}/{link}/{toggle}\t{res}");
                    total += 1;
                    if res == "OK" {
                        ok += 1;
                    } else {
                        bad.push(format!("{case}/{ext}/{link}/{toggle}={res}"));
                    }
                }
            }
        }
    }
    for case in cases_org_4 {
        for link in [false, true] {
            for toggle in [true, false] {
                let res = run_case(case, "org", link, toggle);
                eprintln!("CELL\t{case}/org/{link}/{toggle}\t{res}");
                total += 1;
                if res == "OK" || (case == "KH2-3" && res == "REFUSED_THEN_OK") {
                    ok += 1;
                } else {
                    bad.push(format!("{case}/org/{link}/{toggle}={res}"));
                }
            }
        }
    }
    for (case, ext) in cases_s1_extra {
        for link in [false, true] {
            for toggle in [true, false] {
                let res = run_case(case, ext, link, toggle);
                eprintln!("CELL\t{case}/{ext}/{link}/{toggle}\t{res}");
                total += 1;
                if res == "OK" {
                    ok += 1;
                } else {
                    bad.push(format!("{case}/{ext}/{link}/{toggle}={res}"));
                }
            }
        }
    }
    eprintln!("SUMMARY\ttotal={total}\tok={ok}\tbad={}", bad.len());
    assert!(bad.is_empty(), "failing cells: {bad:?}");
}

/// Review a176673c1 F2: a shifted page whose normalized title equals another
/// page's physical path must NOT evict unaffected page-only query memos.
#[test]
fn d4_page_only_memo_survives_path_title_collision() {
    let files = [
        (
            "pages/Shifted.md",
            "title:: pages/target.md\n- TODO alpha\n- TODO beta\n",
        ),
        (
            "pages/target.md",
            "title:: Target\ntags:: Target\n- target body\n",
        ),
    ];
    let mut live = Live::build(&files, true, WatchMode::Poll);
    let (key, page) = live.open("pages/Shifted.md");
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let mut new = window.blocks[0].clone();
    new.id = "f17c0000-0000-4000-8000-000000000099".into();
    new.raw = "TODO omega".into();
    window.blocks.insert(0, new);
    let ans = submit_doc(&live, &key, &window, page.version);
    live.until_published(&[(key.clone(), ans.version, None)]);
    let view = live.store.whole_graph().unwrap();
    let res = view
        .query_ir(
            crate::IrRequest::TaggedPages { name: "Target" },
            &crate::Cancel::default(),
        )
        .unwrap()
        .unwrap();
    let crate::IrAnswer::Result(res) = res else {
        panic!("expected query result")
    };
    assert!(matches!(
        res.rows,
        tine_core::query::ir::QueryRows::Page { .. }
    ));
    drop(view);
    assert!(matches!(
        live.store.write_checkpoint_now(),
        Some(crate::CheckpointWrite::Written { .. })
    ));
    live.host.stop();
    live.store.close();
    live = Live::resume(live._dir, true, WatchMode::Poll);
    assert_eq!(
        live.store.diagnostics()["checkpoint"]["load"]["outcome"],
        "loaded"
    );
    let (_, _, _, _, queries) = live.store.whole_graph().unwrap().graph.warm_parts();
    assert_eq!(
        queries, 1,
        "F2: page-only query memo must stay warm across checkpoint"
    );
    live.host.stop();
}

/// Review 590bfcc5b F3: releasing a large shifted page does O(1) work (no block walk).
#[test]
fn release_large_shifted_page_is_o1() {
    let body: String = (0..500).map(|i| format!("- TODO item {i}\n")).collect();
    let live = Live::build(&[("pages/Big.md", &body)], false, WatchMode::Poll);
    let (key, page) = live.open("pages/Big.md");
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let mut new = window.blocks[0].clone();
    new.id = "f17c0000-0000-4000-8000-000000000077".into();
    new.raw = "TODO inserted".into();
    window.blocks.insert(0, new);
    let ans = submit_doc(&live, &key, &window, page.version);
    live.until_published(&[(key.clone(), ans.version, None)]);
    let t0 = Instant::now();
    live.close(&key);
    wait_released(&live, &key);
    let elapsed = t0.elapsed();
    eprintln!("RELEASE_500_US\t{}", elapsed.as_micros());
    assert!(elapsed < Duration::from_secs(2), "release took {elapsed:?}");
    live.host.stop();
}

/// Excluded delete and split across `:hidden` gap (MD and Org).
#[test]
fn excluded_delete_and_split() {
    for (ext, edit) in [
        ("md", "delete"),
        ("md", "split"),
        ("org", "delete"),
        ("org", "split"),
    ] {
        let mark = if ext == "org" { "*" } else { "-" };
        let rel = format!("pages/Note.{ext}");
        let body = ["alpha", "beta", "gamma", "zeta"]
            .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
            .concat();
        let live = Live::build(
            &[
                (rel.as_str(), body.as_str()),
                ("pages/Target.md", "- target\n"),
            ],
            false,
            WatchMode::Poll,
        );
        let (key, page) = live.open(&rel);
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        let mut window = Some(*dto);
        {
            let w = window.as_mut().unwrap();
            if edit == "delete" {
                w.blocks.remove(0);
            } else {
                w.blocks[0].raw = "TODO alpha-left [[Target]]".into();
                let mut right = w.blocks[0].clone();
                right.id = "f17c0000-0000-4000-8000-000000000002".into();
                right.raw = "TODO alpha-right [[Target]]".into();
                w.blocks.insert(1, right);
            }
        }
        let reply = submit_doc(&live, &key, window.as_ref().unwrap(), page.version);
        if let MailText::Page { dto } = reply.text {
            window = Some(*dto);
        }
        let mut version = reply.version;
        let before = if edit == "delete" {
            body.replacen(&format!("{mark} TODO alpha [[Target]]\n"), "", 1)
        } else {
            body.replacen(
                &format!("{mark} TODO alpha [[Target]]\n"),
                &format!("{mark} TODO alpha-left [[Target]]\n{mark} TODO alpha-right [[Target]]\n"),
                1,
            )
        };
        live.until_disk(&key, &before);
        live.until_indexed(&key, &before);
        let epoch_before = live.store.graph.id_epoch();
        exclude(&live, &rel, "F1file", || {});
        live.until_indexed(&key, &before);
        let epoch_moved = live.store.graph.id_epoch() != epoch_before;
        let res = act_on_beta(
            &live,
            &key,
            &rel,
            &mut window,
            &mut version,
            &before,
            false,
            true,
            false,
            epoch_moved,
        );
        assert_eq!(res, "OK", "excluded_delete_and_split {ext}/{edit}");
        live.host.stop();
    }
}
