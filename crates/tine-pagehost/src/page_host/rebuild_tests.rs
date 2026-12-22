use super::*;
use tine_store::{Depth, QueryDialect, QueryResult, WatchMode};

fn result(live: &Live, link: bool) -> String {
    let view = live.store.whole_graph().unwrap();
    let groups = if link {
        view.backlinks("Target").unwrap()
    } else {
        let QueryResult::Simple(groups) = view.query("(task TODO)", QueryDialect::Simple).unwrap()
        else {
            panic!()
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

/// An outside writer that replaces the file whole. `fs::write` empties it
/// first, and the live watcher can read that empty page as real contents.
fn write_whole(path: &Path, bytes: &[u8]) {
    let next = path.with_extension("next");
    fs::write(&next, bytes).unwrap();
    fs::rename(&next, path).unwrap();
}

fn run(case: &str, ext: &str, link: bool, toggle: bool) -> bool {
    let mark = if ext == "org" { "*" } else { "-" };
    let rel = if case.contains("journal") {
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
    let mut window = *dto;
    let swap = case.contains("swap");
    if swap {
        window.blocks.swap(0, 1);
    } else {
        let mut new = window.blocks[0].clone();
        new.id = "f17c0000-0000-4000-8000-000000000001".into();
        new.raw = "TODO omega".into();
        window.blocks.insert(1, new);
    }
    let write = |live: &Live, dto: &PageDto, v| {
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
    let reply = write(&live, &window, page.version);
    if let MailText::Page { dto } = reply.text {
        window = *dto;
    }
    let before = if swap {
        body.replace("alpha", "first")
            .replace("beta", "alpha")
            .replace("first", "beta")
    } else {
        body.replacen(
            &format!("{mark} TODO beta"),
            &format!("{mark} TODO omega\n{mark} TODO beta"),
            1,
        )
    };
    live.until_disk(&key, &before);
    live.until_published(&[(key.clone(), reply.version, None)]);
    let mut version = reply.version;
    if !loading {
        live.until_indexed(&key, &before);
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
        let deadline = Instant::now() + Duration::from_secs(10);
        while live.held(&key) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        if !released && case != "Xdelete" && case != "Xunreadable" {
            let (_, page) = live.open(&rel);
            version = page.version;
            let MailText::Page { dto } = page.text else {
                panic!()
            };
            window = *dto;
        }
    }
    let start = Instant::now();
    if case == "Xdelete" || case == "Xunreadable" {
        drop(live.store.host_seam().writing(false));
        let abs = live.root.join(&rel);
        let saved_bytes = fs::read(&abs).unwrap();
        if case == "Xdelete" {
            fs::remove_file(&abs).unwrap();
        } else {
            write_whole(&abs, &[0xff, 0xfe, 0x00]);
        }
        live.store.refresh(Depth::Stamps).unwrap();
        if case == "Xunreadable" {
            live.store.refresh(Depth::Rebuild).unwrap();
        }
        write_whole(&abs, &saved_bytes);
        live.store.refresh(Depth::Stamps).unwrap();
        if case == "Xunreadable" {
            live.store.refresh(Depth::Rebuild).unwrap();
        }
    } else if case.starts_with("F1") || case.starts_with("X") {
        exclude(&live, &rel, case, || {
            if case == "Xwrite" {
                let mut moved = window.clone();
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
            }
        });
    } else if race {
        // Release removes the key before completing watcher reconciliation.
        drop(live.store.host_seam().writing(false));
        if !loading {
            probes::invalidate_cache(&live.store);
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
            assert!(probes::rebuild_cache(&live.store));
        }
        assert!(probes::cache_built(&live.store));
        assert!(live.indexed(&key).is_none());
        if case.contains("repeat") {
            assert!(probes::rebuild_cache(&live.store));
            probes::invalidate_cache(&live.store);
        }
        live.pause(false);
        let page = live.answer(&key, id).page.unwrap();
        version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        // Same content keeps the working set, including its undo entries.
        assert_eq!(dto.blocks.len(), window.blocks.len());
        for (incoming, retained) in dto.blocks.iter().zip(&window.blocks) {
            assert_eq!(incoming.raw, retained.raw);
        }
        let same = dto
            .blocks
            .iter()
            .zip(&window.blocks)
            .all(|(a, b)| a.id == b.id);
        eprintln!("MAIL\t{case}/{ext}/{link}/{toggle}\t{same}");
        if case.contains("repeat") {
            live.close(&key);
            let deadline = Instant::now() + Duration::from_secs(10);
            while live.held(&key) {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            drop(live.store.host_seam().writing(false));
            assert!(probes::rebuild_cache(&live.store));
            version = live.open(&rel).1.version;
        }
    } else if loading {
        assert!(live.indexed(&key).is_none());
        fs::remove_file(live.root.join(".tine-test-pause-load")).unwrap();
        live.store.whole_graph().unwrap();
    } else if case.starts_with("D1") {
        live.store.refresh(Depth::Rebuild).unwrap();
    } else if case.starts_with("D2") {
        fs::create_dir_all(live.root.join("logseq")).unwrap();
        fs::write(
            live.root.join("logseq/config.edn"),
            "{:preferred-format :org}\n",
        )
        .unwrap();
        live.store.refresh(Depth::Stamps).unwrap();
    } else if warm || case == "cold" {
        result(&live, link);
        if warm {
            let view = live.store.whole_graph().unwrap();
            assert!(!view.backlinks("Unaffected").unwrap().is_empty());
            view.query("[[Unaffected]]", QueryDialect::Simple).unwrap();
            drop(view);
            assert!(matches!(
                live.store.write_checkpoint_now(),
                Some(tine_store::CheckpointWrite::Written { .. })
            ));
        }
        live.host.stop();
        live.store.close();
        live = Live::resume(live._dir, warm, WatchMode::Poll, DraftOwnership::Owned);
        if warm {
            assert_eq!(
                live.store.diagnostics()["checkpoint"]["load"]["outcome"],
                "loaded"
            );
            assert_eq!(live.store.diagnostics()["launch"]["loadPassesTotal"], 0);
            let (_, _, _, bl, q) = probes::view_warm_parts(&live.store.whole_graph().unwrap());
            assert!(bl > 0 && q > 0);
        }
    }
    let elapsed = start.elapsed().as_micros();
    live.until_indexed(&key, &before);
    let id = result(&live, link);
    if (released && !race) || case == "Xdelete" || case == "Xunreadable" || warm || case == "cold" {
        let (_, page) = live.open(&rel);
        version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        if !released && case != "Xdelete" && case != "Xunreadable" {
            window = *dto;
        }
    }
    let slot = window.blocks.iter().position(|b| b.id == id).unwrap();
    let replacement = if toggle {
        "DONE beta"
    } else {
        "TODO beta EDITED"
    };
    window.blocks[slot].raw = window.blocks[slot]
        .raw
        .replace("TODO", if toggle { "DONE" } else { "TODO" });
    if !toggle {
        window.blocks[slot].raw.push_str(" EDITED");
    }
    let want = if toggle {
        before.replacen("TODO beta", replacement, 1)
    } else {
        before.replacen("beta [[Target]]", "beta [[Target]] EDITED", 1)
    };
    let answer = write(&live, &window, version);
    live.until_published(&[(key.clone(), answer.version, None)]);
    let actual = live.disk(&key);
    live.host.stop();
    let ok = actual == want;
    eprintln!("CELL\t{case}/{ext}/{link}/{toggle}\t{slot}\t{ok}\t{elapsed}\t{actual:?}");
    ok
}

fn matrix(case: &str) {
    let mut passed = 0;
    for ext in ["md", "org"] {
        for link in [false, true] {
            for toggle in [true, false] {
                passed += usize::from(run(case, ext, link, toggle));
            }
        }
    }
    assert_eq!(passed, 8, "{case}");
}

#[test]
fn rescan() {
    matrix("D1");
}
#[test]
fn rescan_released() {
    matrix("D1released");
}
#[test]
fn rescan_reopen() {
    matrix("D1reopen");
}
#[test]
fn config() {
    matrix("D2");
}
#[test]
fn config_released() {
    matrix("D2released");
}
#[test]
fn loading() {
    matrix("D3");
}
#[test]
fn loading_released() {
    matrix("D3released");
}
#[test]
fn checkpoint() {
    matrix("D4");
}
#[test]
fn cold() {
    matrix("cold");
}
#[test]
fn unchanged() {
    matrix("unchanged");
}

fn check_shift(ext: &str, change: &str, gap: bool) {
    let mark = if ext == "org" { "*" } else { "-" };
    let child = if ext == "org" { "**" } else { "  -" };
    let rel = format!("pages/Note.{ext}");
    let body = format!("{mark} TODO alpha\n{mark} TODO beta\n{child} TODO inner\n{mark} TODO gamma\n{mark} TODO zeta\n");
    let live = Live::new(&[(&rel, &body)]);
    let (key, page) = live.open(&rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    match change.trim_start_matches("exclude") {
        "delete" => {
            window.blocks.remove(0);
        }
        "swap" => window.blocks.swap(0, 1),
        "split" => window.blocks[0].raw.push_str("\n* TODO added"),
        _ => unreachable!(),
    }
    let id = live.id();
    live.host
        .submit(
            live.host.session(),
            id,
            &key,
            &window,
            page.version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
    let reply = live.answer(&key, id);
    assert!(reply.answer.unwrap().took);
    live.until_published(&[(key.clone(), reply.page.unwrap().version, None)]);
    let disk = live.disk(&key);
    assert_ne!(body, disk);
    live.until_indexed(&key, &disk);
    let row = || probes::with_page_block_dtos(&live.store, &live.root.join(&rel));
    let identity = || {
        row()
            .into_iter()
            .flat_map(|b| {
                std::iter::once((b.raw, b.id)).chain(b.children.into_iter().map(|c| (c.raw, c.id)))
            })
            .collect::<Vec<_>>()
    };
    let before = identity();
    assert!(before.iter().any(|(raw, _)| raw.contains("inner")));
    if change == "split" {
        assert!(before.iter().any(|(raw, _)| raw == "TODO added"));
    }
    if change.starts_with("exclude") {
        exclude(&live, &rel, "F1file", || {});
    } else if gap {
        for _ in 0..2 {
            probes::invalidate_cache(&live.store);
        }
    } else {
        live.store.refresh(Depth::Rebuild).unwrap();
    }
    let after = identity();
    assert_eq!(live.disk(&key), disk);
    live.host.stop();
    assert_eq!(before, after, "{rel} {change} {gap}");
}
macro_rules! shift {
    ($name:ident,$ext:literal,$change:literal,$gap:literal) => {
        #[test]
        fn $name() {
            check_shift($ext, $change, $gap);
        }
    };
}
shift!(shift_md_delete, "md", "delete", false);
shift!(shift_md_swap, "md", "swap", false);
shift!(shift_org_delete, "org", "delete", false);
shift!(shift_org_swap, "org", "swap", false);
shift!(shift_org_split, "org", "split", false);
shift!(shift_md_gap_delete, "md", "delete", true);
shift!(shift_md_gap_swap, "md", "swap", true);
shift!(shift_org_gap_delete, "org", "delete", true);
shift!(shift_org_gap_swap, "org", "swap", true);
shift!(shift_org_gap_split, "org", "split", true);

#[test]
fn unpublished_insert() {
    matrix("D3hold");
}
#[test]
fn unpublished_swap() {
    matrix("D3holdswap");
}
#[test]
fn unpublished_invalidated_insert() {
    matrix("D2hold");
}
#[test]
fn unpublished_invalidated_swap() {
    matrix("D2holdswap");
}
#[test]
fn unpublished_repeated_install_and_cold_release() {
    matrix("D2holdrepeat");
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
    live.store.refresh(Depth::Rebuild).unwrap();
    during();
    if case == "Xmidreleased" {
        live.close(rel);
        let deadline = Instant::now() + Duration::from_secs(10);
        while live.held(rel) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        drop(live.store.host_seam().writing(false));
        live.store.refresh(Depth::Rebuild).unwrap();
    }
    if case.contains("journal") {
        fs::remove_file(canonical).unwrap();
    } else {
        assert!(live.indexed(rel).is_none());
        fs::write(config, "{}\n").unwrap();
    }
    live.store.refresh(Depth::Stamps).unwrap();
    live.store.refresh(Depth::Rebuild).unwrap();
}

#[test]
fn excluded_file() {
    matrix("F1file");
}
#[test]
fn excluded_directory() {
    matrix("F1dir");
}
#[test]
fn excluded_invalid_config() {
    matrix("F1broken");
}
#[test]
fn excluded_journal() {
    matrix("F1journal");
}
#[test]
fn excluded_original_window() {
    matrix("Xoriginal");
}
#[test]
fn excluded_permutation() {
    matrix("F1swap");
}
#[test]
fn excluded_released() {
    matrix("Xreleased");
}
#[test]
fn excluded_duplicates() {
    matrix("F1twins");
}
#[test]
fn excluded_release_in_gap() {
    matrix("Xmidreleased");
}
#[test]
fn excluded_refuses_submit_in_gap() {
    matrix("Xwrite");
}
#[test]
fn excluded_journal_after_release() {
    matrix("Xjournalreleased");
}
#[test]
fn transient_delete_recreate() {
    matrix("Xdelete");
}
#[test]
fn transient_unreadable_restore() {
    matrix("Xunreadable");
}
shift!(excluded_delete_md, "md", "excludedelete", false);
shift!(excluded_delete_org, "org", "excludedelete", false);
shift!(excluded_split_org, "org", "excludesplit", false);

fn setup_shifted_note(ext: &str) -> (Live, String, String, PageDto, u64, String) {
    let mark = if ext == "org" { "*" } else { "-" };
    let rel = format!("pages/Note.{ext}");
    let body = ["alpha", "beta", "gamma", "zeta"]
        .map(|s| format!("{mark} TODO {s} [[Target]]\n"))
        .concat();
    let files = vec![
        (rel.as_str(), body.as_str()),
        ("pages/Target.md", "- target\n"),
    ];
    let live = Live::build(&files, false, WatchMode::Poll);
    let (key, page) = live.open(&rel);
    let MailText::Page { dto } = page.text else {
        panic!()
    };
    let mut window = *dto;
    let mut new = window.blocks[0].clone();
    new.id = "f17c0000-0000-4000-8000-000000000001".into();
    new.raw = "TODO omega".into();
    window.blocks.insert(1, new);
    let id = live.id();
    live.host
        .submit(
            live.host.session(),
            id,
            &key,
            &window,
            page.version,
            None,
            &[EditKind::SaveBlock],
        )
        .unwrap();
    let reply = live.answer(&key, id);
    assert!(reply.answer.unwrap().took);
    let saved = reply.page.unwrap();
    if let MailText::Page { dto } = saved.text {
        window = *dto;
    }
    let before = body.replacen(
        &format!("{mark} TODO beta"),
        &format!("{mark} TODO omega\n{mark} TODO beta"),
        1,
    );
    live.until_disk(&key, &before);
    live.until_published(&[(key.clone(), saved.version, None)]);
    live.until_indexed(&key, &before);
    (live, rel, key, window, saved.version, before)
}

#[test]
fn cold_window_open_after_config_restore_keeps_shifted_ids() {
    for mode in ["hidden_file", "hidden_dir", "broken_config"] {
        for ext in ["md", "org"] {
            for link in [false, true] {
                for toggle in [true, false] {
                    let (live, rel, key, mut window, version, before) = setup_shifted_note(ext);
                    let shifted_beta_id = window.blocks[2].id.clone();
                    let config = live.root.join("logseq/config.edn");
                    fs::create_dir_all(config.parent().unwrap()).unwrap();
                    let hidden = match mode {
                        "hidden_dir" => r#"{:hidden ["pages/"]}"#.to_string(),
                        "broken_config" => r#"{:hidden ["archive" "unterminated"#.to_string(),
                        _ => format!(r#"{{:hidden ["{rel}"]}}"#),
                    };
                    fs::write(&config, hidden).unwrap();
                    live.store.refresh(Depth::Stamps).unwrap();
                    live.store.refresh(Depth::Rebuild).unwrap();
                    assert!(live.indexed(&key).is_none());

                    // Restore config.edn and pause the rebuild right before install_built so
                    // guard.pages is None, ids.previous is the excluded Pages, and ids.retained is empty.
                    let pause = std::sync::Arc::new((
                        std::sync::Mutex::new((false, false)),
                        std::sync::Condvar::new(),
                    ));
                    probes::set_install_lock_pause(
                        &live.store,
                        Some(std::sync::Arc::clone(&pause)),
                    );
                    fs::write(&config, "{}\n").unwrap();
                    let store = std::sync::Arc::clone(&live.store);
                    let refresh = std::thread::spawn(move || {
                        store.refresh(Depth::Stamps).unwrap();
                        store.refresh(Depth::Rebuild).unwrap();
                    });
                    {
                        let (lock, cvar) = &*pause;
                        let mut state = lock.lock().unwrap();
                        while !state.0 {
                            state = cvar.wait(state).unwrap();
                        }
                    }
                    assert!(!probes::cache_built(&live.store));
                    assert!(live.held(&key));

                    // Bridge::deliver -> page_mail -> page_dto_for_bytes -> kept_row runs without
                    // store.writer during the cold rebuild window and must keep shifted keys.
                    window = live
                        .store
                        .host_seam()
                        .page_dto_for_bytes(&PageId::from(rel.as_str()), before.as_bytes(), None)
                        .unwrap()
                        .unwrap();
                    assert_eq!(
                        window.blocks[2].id, shifted_beta_id,
                        "cold-window Open mail must keep shifted beta id ({mode}/{ext}/{link}/{toggle})"
                    );

                    probes::set_install_lock_pause(&live.store, None);
                    {
                        let (lock, cvar) = &*pause;
                        lock.lock().unwrap().1 = true;
                        cvar.notify_all();
                    }
                    refresh.join().unwrap();
                    live.until_indexed(&key, &before);

                    let id = result(&live, link);
                    let slot = window.blocks.iter().position(|b| b.id == id).unwrap();
                    assert_eq!(slot, 2, "{mode}/{ext}/{link}/{toggle}");
                    let replacement = if toggle {
                        "DONE beta"
                    } else {
                        "TODO beta EDITED"
                    };
                    window.blocks[slot].raw = window.blocks[slot]
                        .raw
                        .replace("TODO", if toggle { "DONE" } else { "TODO" });
                    if !toggle {
                        window.blocks[slot].raw.push_str(" EDITED");
                    }
                    let want = if toggle {
                        before.replacen("TODO beta", replacement, 1)
                    } else {
                        before.replacen("beta [[Target]]", "beta [[Target]] EDITED", 1)
                    };
                    let req = live.id();
                    live.host
                        .submit(
                            live.host.session(),
                            req,
                            &key,
                            &window,
                            version,
                            None,
                            &[EditKind::SaveBlock],
                        )
                        .unwrap();
                    let answer = live.answer(&key, req);
                    assert!(answer.answer.unwrap().took);
                    live.until_published(&[(key.clone(), answer.page.unwrap().version, None)]);
                    let actual = live.disk(&key);
                    live.host.stop();
                    assert_eq!(actual, want, "{mode}/{ext}/{link}/{toggle}");
                }
            }
        }
    }
}

#[test]
fn held_unpublished_store_page_after_intervening_rebuild_keeps_shifted_ids() {
    for ext in ["md", "org"] {
        let (live, rel, key, window, _version, before) = setup_shifted_note(ext);
        let shifted_beta_id = window.blocks[2].id.clone();

        live.close(&key);
        let deadline = Instant::now() + Duration::from_secs(10);
        while live.held(&key) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        drop(live.store.host_seam().writing(false));
        probes::invalidate_cache(&live.store);

        live.pause(true);
        let req = live.id();
        let held = live
            .host
            .open(
                live.host.session(),
                req,
                &PageId::from(rel.as_str()),
                "Note",
            )
            .unwrap();
        assert_eq!(held.key, key);
        assert!(live.held(&key));
        assert!(live.indexed(&key).is_none());

        assert!(probes::rebuild_cache(&live.store));
        assert!(probes::cache_built(&live.store));
        assert!(live.indexed(&key).is_none());

        // Store::page hits Source::HeldUnindexed -> dto_of -> kept_row with warm Pages missing the row.
        let read = live.store.page(&PageId::from(rel.as_str())).unwrap();
        assert_eq!(
            read.doc.blocks[2].id, shifted_beta_id,
            "held-unpublished Store::page must keep shifted beta id ({ext})"
        );

        live.pause(false);
        let page = live.answer(&key, req).page.unwrap();
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        assert_eq!(dto.blocks[2].id, shifted_beta_id);
        live.until_indexed(&key, &before);
        assert_eq!(result(&live, false), shifted_beta_id);
        assert_eq!(result(&live, true), shifted_beta_id);
        live.host.stop();
    }
}

#[test]
fn deleted_excluded_and_cold_pages_clear_retired_ids() {
    for ext in ["md", "org"] {
        // F2a: warm deletion of an omitted (:hidden) held page clears retired identity evidence.
        {
            let (live, rel, key, window, _version, before) = setup_shifted_note(ext);
            let shifted_beta_id = window.blocks[2].id.clone();
            let config = live.root.join("logseq/config.edn");
            fs::create_dir_all(config.parent().unwrap()).unwrap();
            fs::write(&config, format!(r#"{{:hidden ["{rel}"]}}"#)).unwrap();
            live.store.refresh(Depth::Stamps).unwrap();
            live.store.refresh(Depth::Rebuild).unwrap();
            assert!(live.indexed(&key).is_none());

            // Remove the hidden file and let the held owner observe NoFile -> publish_owned(None).
            fs::remove_file(live.root.join(&rel)).unwrap();
            live.store.refresh(Depth::Stamps).unwrap();
            let gone = live.wait(&key, "nofile", |mail| {
                mail.page
                    .as_ref()
                    .is_some_and(|p| matches!(p.text, MailText::NoFile))
            });
            live.until_published(&[(key.clone(), gone.page.unwrap().version, None)]);
            live.close(&key);
            let deadline = Instant::now() + Duration::from_secs(10);
            while live.held(&key) {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            drop(live.store.host_seam().writing(false));

            fs::write(&config, "{}\n").unwrap();
            write_whole(&live.root.join(&rel), before.as_bytes());
            live.store.refresh(Depth::Stamps).unwrap();
            live.store.refresh(Depth::Rebuild).unwrap();
            live.until_indexed(&key, &before);
            let recreated_beta_id = result(&live, false);
            live.host.stop();
            assert_ne!(
                recreated_beta_id, shifted_beta_id,
                "F2a warm-excluded deletion must not reuse retired shifted id ({ext})"
            );
        }

        // F2b: cold deletion with ids.previous populated clears retired identity evidence.
        {
            let (live, rel, key, window, _version, before) = setup_shifted_note(ext);
            let shifted_beta_id = window.blocks[2].id.clone();
            probes::invalidate_cache(&live.store);
            assert!(!probes::cache_built(&live.store));

            let deleted = live.host.delete(
                live.host.session(),
                &PageId::from(rel.as_str()),
                Some(before.as_bytes()),
            );
            assert!(
                matches!(deleted, PageOperation::Applied),
                "cold delete page ({ext}): {deleted:?}"
            );
            assert!(!live.root.join(&rel).exists());
            let (_, gone) = live.open(&rel);
            assert!(
                matches!(gone.text, MailText::NoFile),
                "cold delete must be observed as NoFile ({ext}): {:?}",
                gone.text
            );
            live.until_published(&[(key.clone(), gone.version, None)]);
            live.close(&key);
            let deadline = Instant::now() + Duration::from_secs(10);
            while live.held(&key) {
                assert!(Instant::now() < deadline);
                std::thread::yield_now();
            }
            drop(live.store.host_seam().writing(false));

            write_whole(&live.root.join(&rel), before.as_bytes());
            live.store.refresh(Depth::Stamps).unwrap();
            live.store.refresh(Depth::Rebuild).unwrap();
            live.until_indexed(&key, &before);
            let recreated_beta_id = result(&live, false);
            live.host.stop();
            assert_ne!(
                recreated_beta_id, shifted_beta_id,
                "F2b cold deletion must not reuse retired shifted id ({ext})"
            );
        }
    }
}
