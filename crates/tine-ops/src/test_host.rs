//! Test fixture: a running page host for a test store, under its own app data.
/// A running page host for `store`, the only writer of page files
/// (host-only-writer DESIGN §3.6), under its own app data; it derefs to
/// the host, so `&test_host(&store)` is a writer's `&PageHost`. Drop it
/// before removing the graph.
pub(crate) struct TestHost {
    host: tine_pagehost::PageHost,
    _app_data: tempfile::TempDir,
}

impl std::ops::Deref for TestHost {
    type Target = tine_pagehost::PageHost;
    fn deref(&self) -> &tine_pagehost::PageHost {
        &self.host
    }
}

pub(crate) fn test_host(store: &std::sync::Arc<tine_store::Store>) -> TestHost {
    let app_data = tempfile::tempdir().unwrap();
    let host = tine_pagehost::PageHost::start_for_tests(store, app_data.path()).unwrap();
    host.files_are_old_for_tests();
    TestHost {
        host,
        _app_data: app_data,
    }
}
