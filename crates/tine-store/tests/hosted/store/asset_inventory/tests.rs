//! Tests of `store::asset_inventory::tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
use std::fs;
use tine_engine::transaction::WriteEngine;
use tine_store::test_host_probes as probes;
use tine_store::{Area, Store};

#[test]
fn a_replaced_stray_cannot_authorize_listing_or_trash() {
    let _integration = crate::integration_lock();
    let mut observations = Vec::new();
    for (trash, delivery) in [false, true].into_iter().flat_map(|trash| {
        ["replace", "truncate", "grow", "rewrite"].map(|delivery| (trash, delivery))
    }) {
        let root = tempfile::tempdir().unwrap();
        for dir in ["journals", "assets", "logseq"] {
            fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        fs::write(root.path().join("journals/2026-10-02.md"), "- day\n").unwrap();
        let stray = root.path().join("journals/2026_10_02.md");
        let referenced = "- ![photo](../assets/photo.png)\n";
        fs::write(&stray, " ".repeat(referenced.len())).unwrap();
        let asset = root.path().join("assets/photo.png");
        fs::write(&asset, b"png").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.view(tine_store::Purpose::Lookup).unwrap();
        store.stop_watcher_for_tests();
        assert!(store.referenced_assets().unwrap().is_empty());
        let id = store.file_id(Area::Assets, "photo.png").unwrap();
        let (_, rev) = store.read(&id, None).unwrap();
        // The trash's walk comes first, as in `assets::trash_asset`: the
        // change below lands during the commit's own inventory read.
        let plan = store.plan_view().unwrap();

        // Sync changes the file after the inventory opened it, before it
        // reads that descriptor. Replacements/rewrites keep length + mtime.
        let modified = fs::metadata(&stray).unwrap().modified().unwrap();
        let replacement = root.path().join("replacement.md");
        fs::write(&replacement, referenced).unwrap();
        // Windows sets file times only through a handle opened for writing.
        fs::File::options()
            .write(true)
            .open(&replacement)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        probes::set_read_parse_bytes_hook(Some(Box::new(move || match delivery {
            "replace" => fs::rename(&replacement, &stray).unwrap(),
            "truncate" => fs::write(&stray, b"").unwrap(),
            "grow" => fs::write(&stray, format!("{referenced}- another block\n")).unwrap(),
            "rewrite" => {
                fs::write(&stray, referenced).unwrap();
                fs::File::options()
                    .write(true)
                    .open(&stray)
                    .unwrap()
                    .set_modified(modified)
                    .unwrap();
            }
            _ => unreachable!(),
        })));
        let result = if trash {
            let tx = store.transaction(None).trash(
                &id,
                rev,
                tine_engine::TrashIf::UnreferencedAsset(&plan),
            );
            match tx.commit() {
                tine_engine::TxOutcome::NotCommitted {
                    why: tine_store::Why::Failed(error),
                    ..
                } => Err(format!("{error:?}")),
                other => Ok(format!("{other:?}")),
            }
        } else {
            store
                .referenced_assets()
                .map(|refs| format!("{refs:?}"))
                .map_err(|error| error.to_string())
        };
        observations.push((trash, delivery, result, asset.exists()));
        if delivery != "truncate" {
            assert!(store.referenced_assets().unwrap().contains("photo.png"));
        }
    }
    for (trash, delivery, result, kept) in &observations {
        // Some platforms cannot observe an in-place same-stamp rewrite.
        // This hook completes it before the read, so those platforms may
        // safely count the new reference instead of refusing uncertainty.
        let counted_rewrite = *delivery == "rewrite"
            && result.as_ref().is_ok_and(|value| {
                if *trash {
                    value.contains("AssetReferenced")
                } else {
                    value.contains("photo.png")
                }
            });
        assert!(
            (result.as_ref().is_err_and(|error| error.contains("journals/2026_10_02.md")) || counted_rewrite) && *kept,
            "trash={trash}, {delivery}: a changing stray read authorized an orphan decision: {observations:?}"
        );
    }
}
