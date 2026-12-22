//! Tests of `store::memory_replace_tests` that need a page host or the write engine: they run over the
//! library build of the store, in the integration target, under the module path they had.
//! `WholeGraph::replace_files` (browser core slice 5a): an edit of a graph
//! built from files answers as `from_files` of the resulting files answers,
//! re-parses and re-captures only the changed pages, and a refused edit
//! leaves the view as it was. The page serializer it shares with the desktop
//! host gives the host's bytes.
use tine_names::PageId;
use tine_store::test_host_probes as probes;
use tine_store::{OpenOptions, Store, WatchMode, WholeGraph};

/// Slice 5a proof 5: the bytes a memory graph's submit writes are the
/// desktop page host's bytes for the same DTO over the same old text, on
/// Markdown and Org: both go through the store's one page serializer.
#[test]
fn submit_bytes_equal_the_desktop_hosts() {
    let _integration = crate::integration_lock();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let sources = [
        ("logseq/config.edn", "{}\n"),
        ("pages/Notes.md", "title:: Notes\n\n- first [[Org Page]]\n  id:: 6566c5a4-0000-4000-8000-000000000001\n- second\n  - child\n"),
        ("pages/Org Page.org", "#+title: Org Page\n* first heading\n** nested\n* second heading :tag:\n"),
    ];
    for (rel, text) in sources {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let options = OpenOptions {
        approved_external_assets: None,
        watch: WatchMode::Poll,
        launch_checkpoint: None,
    };
    let (store, _, _) = Store::open(root, options).unwrap();
    let files = sources
        .iter()
        .map(|(rel, text)| (rel.to_string(), text.as_bytes().to_vec()));
    let (mut memory, _) = WholeGraph::from_files(files.collect(), Vec::new(), true).unwrap();
    for (rel, old) in &sources[1..] {
        let id = PageId::from(*rel);
        let mut dto = memory.page(&id).unwrap();
        dto.blocks[0].raw.push_str(" edited");
        dto.blocks.remove(1);
        let (desktop, _) =
            tine_engine::serialize_host_input(&store, &id.file(), &dto, Some(old.as_bytes()), None)
                .unwrap();
        let rev = probes::rev_u64(memory.rev());
        let (browser, change, _) = memory.submit_page(&id, &dto, true).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&browser),
            String::from_utf8_lossy(&desktop)
        );
        assert!(
            String::from_utf8_lossy(&browser).contains("edited"),
            "{rel}"
        );
        // Written: the page reads as the submitted text, one revision on.
        assert_eq!(change.graph_rev, memory.rev());
        assert_eq!(probes::rev_u64(memory.rev()), rev + 1);
        assert_eq!(
            probes::view_memory_page_bytes(&memory, &id),
            Some(browser.clone())
        );
        assert!(memory.page(&id).unwrap().blocks[0].raw.ends_with(" edited"));
        // A creation: no old text on either side.
        let fresh = PageId::from(rel.replace("pages/", "pages/New "));
        let (desktop, _) =
            tine_engine::serialize_host_input(&store, &fresh.file(), &dto, None, None).unwrap();
        assert_eq!(memory.submit_page(&fresh, &dto, true).unwrap().0, desktop);
    }
    // Refusals are the host's and write nothing: a Guide DTO, a path that
    // is no page, a stale copy.
    let id = PageId::from("pages/Notes.md");
    let (rev, before) = (
        probes::rev_u64(memory.rev()),
        probes::view_memory_page_bytes(&memory, &id),
    );
    let mut guide = memory.page(&id).unwrap();
    guide.guide = true;
    assert!(matches!(
        memory.submit_page(&id, &guide, true),
        Err(tine_store::PageRefusal::InvalidTarget { .. })
    ));
    let dto = memory.page(&id).unwrap();
    let outside = PageId::from("logseq/custom.css");
    assert!(matches!(
        memory.submit_page(&outside, &dto, true),
        Err(tine_store::PageRefusal::InvalidTarget { .. })
    ));
    assert_eq!(
        memory.submit_page(&id, &dto, false).unwrap_err(),
        tine_store::PageRefusal::NotAdmitted
    );
    assert_eq!(
        (
            probes::rev_u64(memory.rev()),
            probes::view_memory_page_bytes(&memory, &id)
        ),
        (rev, before)
    );
    store.close();
}
