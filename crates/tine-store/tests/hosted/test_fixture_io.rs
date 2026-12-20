//! Host fixtures of the moved tests: renames and deletes as the page host runs them.
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tine_names::PageKind;
use tine_pagehost::{PageHost, PageOperation};
use tine_store::Store;

/// Renames and deletes are the page host's (STEP3 §7): each runs through a
/// host started for it under its own app data, as the app's graph binding
/// runs one.
pub(crate) fn hosted<T>(store: &Arc<Store>, run: impl FnOnce(&Store, &PageHost) -> T) -> T {
    let app_data = tempfile::tempdir().unwrap();
    let host = PageHost::start_for_tests(store, app_data.path()).unwrap();
    run(store, &host)
}

/// A running page host for `store`, the only writer of page files
/// (host-only-writer DESIGN §3.6), under its own app data; it derefs to the
/// host, so `&test_host(&store)` is a writer's `&PageHost`. Drop it before
/// removing the graph.
pub(crate) struct TestHost {
    host: PageHost,
    _app_data: tempfile::TempDir,
}

impl std::ops::Deref for TestHost {
    type Target = PageHost;
    fn deref(&self) -> &PageHost {
        &self.host
    }
}

pub(crate) fn test_host(store: &Arc<Store>) -> TestHost {
    let app_data = tempfile::tempdir().unwrap();
    let host = PageHost::start_for_tests(store, app_data.path()).unwrap();
    TestHost {
        host,
        _app_data: app_data,
    }
}

/// A page's deletion as the window runs it (STEP3 §7, §4.4, Q-P2b-5):
/// `page_delete` by name, kind and displayed path through the GH #620
/// identity checks, then `page_owed` and `page_wait` until it is published.
/// Returns the operation and whether the deletion was published (`None`
/// when it was not `Pending`); an identity refusal is the error.
pub(crate) fn delete(
    store: &Arc<Store>,
    name: &str,
    kind: PageKind,
    expected_path: Option<&str>,
) -> io::Result<(PageOperation, Option<bool>)> {
    hosted(store, |store, host| {
        let session = serde_json::to_value(host.window_reloaded()).unwrap()["session"]
            .as_u64()
            .unwrap();
        let address = match kind {
            PageKind::Page => tine_names::persisted_page(name),
            PageKind::Journal => tine_names::persisted_journal(name),
        };
        let file = store
            .whole_graph()
            .unwrap()
            .resolve(&address)
            .claimant()
            .map(|id| store.path_for_os_handoff(&id.file(), false).unwrap());
        let operation =
            tine_ops::pages::delete_page_expected(store, host, session, name, kind, expected_path)?;
        // Finding B: `Applied` once the deletion's own save published it;
        // `Pending` when it cannot publish without the user. The index
        // publication is the window's barrier, waited for here.
        if !matches!(operation, PageOperation::Applied | PageOperation::Pending) {
            return Ok((operation, None));
        }
        let needs: Vec<_> = host
            .owed(session, None)
            .unwrap()
            .into_iter()
            .map(|(key, version)| (key, version, None))
            .collect();
        let bound = std::time::Duration::from_secs(20);
        let published = host.wait_published(session, &needs, bound).0 == PageOperation::Applied;
        // Q-P2b-4: `Applied` vouches for the disk, at once.
        if let Some(file) = file.filter(|_| published) {
            assert!(
                !file.exists(),
                "page_wait vouched for {name} before its file moved"
            );
        }
        Ok((operation, Some(published)))
    })
}

pub(crate) fn atomic_write(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = path.as_ref();
    let root = path.parent().and_then(Path::parent).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "fixture path has no graph root",
        )
    })?;
    let temp = root.join(format!(
        ".fixture-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&temp, bytes)?;
    std::fs::rename(temp, path)
}
