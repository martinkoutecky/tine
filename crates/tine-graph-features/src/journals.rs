//! Duplicate-journal conflict listing.

use std::io;
use tine_config::date::JournalDate;
use tine_core::model::{JournalConflict, JournalFile};
use tine_store::{Area, Store};

/// Duplicate-day files with first-line previews, the keeper first. The keeper
/// (`canonical`, one per day) is the file the day opens: the claimant order's
/// owner that `Store::page_named` reads (CM step 2 OW-2, PQ-1 2026-11-02, I-12),
/// so a merge keeps the page the user sees. Remaining paths use the shared
/// claimant order. When its owner could not be read, the first of that order
/// is the keeper. If an ordinary page owns the name, no journal is canonical;
/// the complete bucket appears in the name-conflict overview. A file
/// whose preview cannot be read stays listed with `preview_error` (one bad file
/// never hides the day, I-22); listing entries that cannot be read at all are
/// named by the conflict inventory and the journal feed. A failed area scan or
/// a closed store is an error. Cost O(J log J + bytes of duplicate files), plus
/// one page read per duplicate day.
pub fn journal_conflicts(store: &Store) -> io::Result<Vec<JournalConflict>> {
    Ok(journal_conflict_days(store)?
        .into_iter()
        .map(|(_, day)| day)
        .collect())
}

/// [`journal_conflicts`], each with a spelling that names its day even when
/// a short-year title is shared across centuries.
pub(crate) fn journal_conflict_days(store: &Store) -> io::Result<Vec<(String, JournalConflict)>> {
    let (files, _) = tine_store::parsed_text::area_listing(store, Area::Journals)?;
    let fmt = store.config().journal_format();
    let mut conflicts = Vec::new();
    for (day, entries) in tine_store::file_kind::journal_files_sharing_days(&files) {
        let mut journal_files = Vec::new();
        for entry in entries {
            let (preview, preview_error) = match crate::conflicts::preview(store, &entry.id) {
                Ok(preview) => (preview, None),
                Err(error) if crate::conflicts::store_failed(&error) => return Err(error),
                Err(error) => (String::new(), Some(error.to_string())),
            };
            journal_files.push(JournalFile {
                name: entry
                    .rel
                    .rsplit('/')
                    .next()
                    .unwrap_or(&entry.rel)
                    .to_owned(),
                path: entry.id.as_str().to_owned(),
                preview,
                canonical: false,
                preview_error,
            });
        }
        let date = JournalDate::from_ordinal(day.0);
        let title = fmt.title(date);
        let spelling = fmt.identifying_spelling(date);
        // A read error only loses the ranking. The listing order below still
        // names a keeper.
        let opened = store
            .page_named(tine_names::Request::legacy(
                &spelling,
                tine_names::PageKind::Journal,
            ))
            .ok()
            .flatten()
            .map(|read| read.id.as_str().to_owned());
        let journals_dir = store.config().config.journals_dir().to_owned();
        journal_files.sort_by(|a, b| {
            let opens = |file: &JournalFile| opened.as_deref() == Some(file.path.as_str());
            let claimant = |file: &JournalFile| tine_names::PageEntry {
                name: title.clone(),
                kind: tine_names::PageKind::Journal,
                date_key: Some(day.0),
                rel_path: Some(tine_names::PageId::from(file.path.as_str())),
                path: Default::default(),
            };
            opens(b).cmp(&opens(a)).then_with(|| {
                tine_names::compare_page_claimants(&journals_dir, &claimant(a), &claimant(b))
            })
        });
        for (i, file) in journal_files.iter_mut().enumerate() {
            file.canonical = opened.as_deref().map_or(i == 0, |path| path == file.path);
        }
        conflicts.push((
            spelling,
            JournalConflict {
                title,
                files: journal_files,
            },
        ));
    }
    Ok(conflicts)
}
