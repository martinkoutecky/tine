//! Test-only probes into the write engine, for tests running against its
//! `test-faults` build. The store's own probes are `tine_store::test_host_probes`.
#![allow(missing_docs)]
use std::path::Path;

use tine_names::{FileId, PageId};

use crate::{HostOp, RenameMap, Store, Why, WriteEngine};

pub fn host_op(
    pages: Vec<(PageId, crate::HostEffect, crate::HostExpected)>,
    kinds: Vec<crate::EditKind>,
    policy: crate::Input,
) -> HostOp {
    HostOp {
        separate_case_entries: false,
        unsent: Default::default(),
        creation_checks: Vec::new(),
        journal_create: None,
        pages,
        kinds,
        policy,
        moves: Vec::new(),
        publications: None,
        view: tine_store::host_seam::HostView::unplanned(),
        saved: Vec::new(),
    }
}

pub fn page_create_checks(store: &Store, file: &FileId, name: &str) -> Result<(), Why> {
    store.page_plan(None).page_create_checks(file, name)
}

pub fn respell_entry(
    store: &Store,
    from: &FileId,
    to: &FileId,
    bytes: &[u8],
) -> (bool, Result<(), Why>) {
    store.page_plan(None).respell_entry(from, to, bytes)
}

pub fn rewrite_for_rename(
    old: &[u8],
    path: &Path,
    map: &RenameMap,
    format: tine_names::refs::RenameFormat<'_>,
) -> Result<Vec<u8>, Why> {
    crate::transaction::validation::rewrite(old, path, map, format).map(|(bytes, _)| bytes)
}

pub fn plan_create_unique<'a, 'b>(
    tx: &'a mut crate::PagePlan<'b>,
    area: crate::Area,
    stem: &str,
    ext: &str,
    content: crate::Content,
) -> &'a mut crate::PagePlan<'b> {
    tx.create_unique(area, stem, ext, content)
}

pub fn serialize_host_input_for_test(
    store: &Store,
    file: &FileId,
    doc: &tine_index::model::PageDto,
    on_disk: Option<&[u8]>,
) -> Result<Vec<u8>, Why> {
    crate::serialize_host_input(store, file, doc, on_disk, None).map(|(bytes, _)| bytes)
}

pub fn push_creation_check(
    op: &mut HostOp,
    page: PageId,
    name: Option<String>,
    source: Option<FileId>,
) {
    op.creation_checks.push((page, name, source));
}
