//! GH #905: an external move must retire the checkpoint's old path.
use super::*;

#[test]
fn a_late_publication_for_a_missing_path_does_not_create_a_file_claimant() {
    let root = graph();
    fs::create_dir_all(root.path().join("pages/sub")).unwrap();
    fs::rename(
        root.path().join("pages/A.md"),
        root.path().join("pages/sub/A.md"),
    )
    .unwrap();
    let store = open_cp(root.path(), &root.path().join("launch.bin"));
    store.view(crate::Purpose::Lookup).unwrap();
    {
        let _writer = store.writer.lock().unwrap();
        // Retired/late paths are named at publication time. Such a notice is
        // not evidence that the old file still exists (GH #905).
        store.changes.publish(
            Origin::External,
            vec![(
                FileId::from("pages/A.md".to_owned()),
                ChangeKind::Modified,
                None,
            )],
            false,
        );
    }
    {
        let view = store.whole_graph().unwrap();
        let target = view.resolve(&tine_names::persisted("A", tine_names::PageKind::Page));
        assert_eq!(
            target.claimant().map(PageId::as_str),
            Some("pages/sub/A.md")
        );
        assert!(target.alternates().is_empty());
    }
    store.close();
}

#[test]
fn an_external_move_while_closed_retires_every_old_path() {
    let root = graph();
    let cp = root.path().join("launch.bin");
    let old_path = "pages/Survey test.md";
    let new_path = "pages/shared-elias/Survey test.md";
    let block = "aaaaaaaa-0000-4000-8000-000000000905";
    fs::write(
        root.path().join(old_path),
        format!("- real content\n  id:: {block}\n"),
    )
    .unwrap();
    let store = open_cp(root.path(), &cp);
    store.view(crate::Purpose::Lookup).unwrap();
    let read = store
        .page_named(&tine_names::persisted(
            "Survey test",
            tine_names::PageKind::Page,
        ))
        .unwrap()
        .unwrap();
    assert_eq!(read.id.as_str(), old_path);
    assert!(matches!(
        store.write_checkpoint_now(),
        Some(CheckpointWrite::Written { .. })
    ));
    store.close();
    fs::create_dir_all(root.path().join("pages/shared-elias")).unwrap();
    fs::rename(root.path().join(old_path), root.path().join(new_path)).unwrap();
    let store = open_cp(root.path(), &cp);
    let view = store.view(crate::Purpose::Lookup).unwrap();
    assert_eq!(load_outcome(&store), "loaded");
    {
        let target = view.resolve(&tine_names::persisted(
            "Survey test",
            tine_names::PageKind::Page,
        ));
        assert_eq!(target.claimant().map(PageId::as_str), Some(new_path));
        assert!(
            target.alternates().is_empty(),
            "stale claimant: {:?}",
            target.alternates()
        );
    }
    assert_eq!(
        store
            .page_named(&tine_names::persisted(
                "Survey test",
                tine_names::PageKind::Page
            ))
            .unwrap()
            .unwrap()
            .id
            .as_str(),
        new_path
    );
    assert_eq!(
        view.graph
            .block_owner_page(block, true)
            .unwrap()
            .1
             .0
            .rel_path_str(),
        new_path
    );
    let entries = view.inventory(tine_names::inventory::InventoryScope::All);
    assert!(!entries.0.iter().any(|entry| {
        entry.target.is_existing()
            && entry
                .target
                .all_claimants()
                .iter()
                .any(|id| id.as_str() == old_path)
    }));
    store.close();
}

#[test]
fn a_checkpoint_path_without_a_stamp_cannot_outlive_an_external_move() {
    let root = graph();
    let cp = root.path().join("launch.bin");
    write_checkpoint(root.path(), &cp);
    // A disposable checkpoint can carry a page whose watcher baseline has
    // already forgotten the old location. Missing coverage must force recovery.
    let key = tine_config::Config::default().build_key();
    let mut loaded = load(&cp, &stored_root(root.path()), &key, &|| None).unwrap();
    let missing = stored_path(root.path(), "pages/A.md");
    loaded.body.stamps.retain(|(path, _)| *path != missing);
    let body = loaded.body;
    let body = Body {
        graph: body
            .graph
            .map_pages(|pages| PagesOut(pages.into_pages(&stored_root(root.path())))),
        claimants: body.claimants,
        name_by_path: body.name_by_path,
        stamps: body.stamps,
        racy: body.racy,
    };
    fs::write(
        &cp,
        encode(&stored_root(root.path()), key, &body).unwrap().0,
    )
    .unwrap();
    fs::create_dir_all(root.path().join("pages/sub")).unwrap();
    fs::rename(&missing, root.path().join("pages/sub/A.md")).unwrap();
    let store = open_cp(root.path(), &cp);
    let view = store.view(crate::Purpose::Lookup).unwrap();
    assert_eq!(load_outcome(&store), "decode");
    {
        let target = view.resolve(&tine_names::persisted("A", tine_names::PageKind::Page));
        assert_eq!(
            target.claimant().map(PageId::as_str),
            Some("pages/sub/A.md")
        );
        assert!(
            target.alternates().is_empty(),
            "the absent cache row is not a physical twin"
        );
    }
    assert_eq!(
        store
            .page_named(&tine_names::persisted("A", tine_names::PageKind::Page))
            .unwrap()
            .unwrap()
            .id
            .as_str(),
        "pages/sub/A.md"
    );
    store.close();
}

#[test]
fn a_stale_checkpoint_claimant_or_name_map_recovers_without_touching_the_real_file() {
    for site in ["claimant", "name-map"] {
        let root = graph();
        let cp = root.path().join("launch.bin");
        write_checkpoint(root.path(), &cp);
        let key = tine_config::Config::default().build_key();
        let old = load(&cp, &stored_root(root.path()), &key, &|| None).unwrap();
        let ghost = old.body.claimants.get(&(false, "a".into())).unwrap()[0].clone();
        fs::create_dir_all(root.path().join("pages/sub")).unwrap();
        let real = root.path().join("pages/sub/A.md");
        fs::rename(root.path().join("pages/A.md"), &real).unwrap();
        let bytes = fs::read(&real).unwrap();
        write_checkpoint(root.path(), &cp);
        let mut body = load(&cp, &stored_root(root.path()), &key, &|| None)
            .unwrap()
            .body;
        // Older checkpoints could retain a claimant after its removal left
        // the baseline. It need not have a corresponding parsed page row.
        if site == "claimant" {
            Arc::make_mut(&mut body.claimants)
                .get_mut(&(false, "a".into()))
                .unwrap()
                .push(ghost);
        } else {
            Arc::make_mut(&mut body.name_by_path).insert(
                stored_path(root.path(), "pages/A.md"),
                (PageKind::Page, "A".into()),
            );
        }
        let body = Body {
            graph: body
                .graph
                .map_pages(|pages| PagesOut(pages.into_pages(&stored_root(root.path())))),
            claimants: body.claimants,
            name_by_path: body.name_by_path,
            stamps: body.stamps,
            racy: body.racy,
        };
        fs::write(
            &cp,
            encode(&stored_root(root.path()), key, &body).unwrap().0,
        )
        .unwrap();
        let store = open_cp(root.path(), &cp);
        let view = store.view(crate::Purpose::Lookup).unwrap();
        assert_eq!(load_outcome(&store), "decode", "{site}");
        {
            let target = view.resolve(&tine_names::persisted("A", tine_names::PageKind::Page));
            assert_eq!(
                target.claimant().map(PageId::as_str),
                Some("pages/sub/A.md")
            );
            assert!(target.alternates().is_empty());
        }
        assert_eq!(fs::read(&real).unwrap(), bytes);
        assert!(!root.path().join("pages/A.md").exists());
        assert!(matches!(
            store.write_checkpoint_now(),
            Some(CheckpointWrite::Written { .. })
        ));
        store.close();
        let store = open_cp(root.path(), &cp);
        store.view(crate::Purpose::Lookup).unwrap();
        assert_eq!(
            load_outcome(&store),
            "loaded",
            "recovery writes a usable cache"
        );
        store.close();
    }
}

#[test]
fn a_sync_style_move_while_running_retires_the_old_path() {
    let root = graph();
    let store = open_cp(root.path(), &root.path().join("launch.bin"));
    store.view(crate::Purpose::Lookup).unwrap();
    fs::create_dir_all(root.path().join("pages/sub")).unwrap();
    fs::copy(
        root.path().join("pages/A.md"),
        root.path().join("pages/sub/A.md"),
    )
    .unwrap();
    store.refresh(Depth::Stamps).unwrap();
    assert_eq!(
        store
            .whole_graph()
            .unwrap()
            .resolve(&tine_names::persisted("A", tine_names::PageKind::Page))
            .alternates()
            .len(),
        1
    );
    fs::remove_file(root.path().join("pages/A.md")).unwrap();
    store.refresh(Depth::Stamps).unwrap();
    {
        let view = store.whole_graph().unwrap();
        let target = view.resolve(&tine_names::persisted("A", tine_names::PageKind::Page));
        assert_eq!(
            target.claimant().map(PageId::as_str),
            Some("pages/sub/A.md")
        );
        assert!(target.alternates().is_empty());
    }
    store.close();
}

/// The root as a checkpoint header records it: `Store::open` canonicalizes it
/// (on Windows a `\\?\` path), so `load`/`encode` must be given the same form.
fn stored_root(root: &Path) -> PathBuf {
    fs::canonicalize(root).unwrap()
}
