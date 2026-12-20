use super::*;
use crate::{Depth, QueryDialect, QueryResult, WatchMode};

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

fn run(case: &str, ext: &str, link: bool, toggle: bool) -> bool {
    let mark = if ext == "org" { "*" } else { "-" };
    let rel = format!("pages/Note.{ext}");
    let body = ["alpha", "beta", "gamma", "zeta"]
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
        body.replace(
            &format!("{mark} TODO beta"),
            &format!("{mark} TODO omega\n{mark} TODO beta"),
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
    if released || case == "D1reopen" {
        live.close(&key);
        let deadline = Instant::now() + Duration::from_secs(10);
        while live.held(&key) {
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
        if !released {
            let (_, page) = live.open(&rel);
            version = page.version;
            let MailText::Page { dto } = page.text else {
                panic!()
            };
            window = *dto;
        }
    }
    let start = Instant::now();
    if race {
        // Release removes the key before completing watcher reconciliation.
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
            drop(live.store.writer.lock().unwrap());
            assert!(live.store.graph.rebuild_cache_cancellable(|| false));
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
                Some(crate::CheckpointWrite::Written { .. })
            ));
        }
        live.host.stop();
        live.store.close();
        live = Live::resume(live._dir, warm, WatchMode::Poll);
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
    let elapsed = start.elapsed().as_micros();
    live.until_indexed(&key, &before);
    let id = result(&live, link);
    if (released && !race) || warm || case == "cold" {
        let (_, page) = live.open(&rel);
        version = page.version;
        let MailText::Page { dto } = page.text else {
            panic!()
        };
        if !released {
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
        before.replace("TODO beta", replacement)
    } else {
        before.replace("beta [[Target]]", "beta [[Target]] EDITED")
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
    match change {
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
    let row = || {
        live.store.graph.with_pages(|pages| {
            let (_, doc) = pages
                .iter()
                .find(|(e, _)| e.path == live.root.join(&rel))
                .unwrap();
            doc.roots
                .iter()
                .map(tine_core::projection::block_to_dto)
                .collect::<Vec<_>>()
        })
    };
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
    if gap {
        for _ in 0..2 {
            live.store.graph.invalidate_cache();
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
