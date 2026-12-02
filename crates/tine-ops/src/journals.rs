//! Journal operations: the file a day no file claims ([`absent_journal_id`]), the filename
//! migration, and reading or trashing one journal file. Reads use the store's area inventory;
//! writes are guarded transactions or host operations.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::io;
use tine_config::date::JournalFormat;
use tine_names::{FileId, PageId};
use tine_store::io_error::{
    commit_retry, retry_on_conflict, store_error, tx_error, why_error, ConfigUnreadable,
};
use tine_store::{Area, Day, FileEntry, Input, PageHost, Store, StoreError, WholeGraph, Why};

/// The file a journal day no file claims would be created as, answered
/// without the graph-wide parse (BqbeQ: saving an empty today's daily
/// template opened the page through `resolve_page`, which waited for it).
/// A journal is claimed by its files alone and no alias resolves a journal, so
/// such a day resolves to `Resolved::Absent` at its configured id, the id the
/// feed gives the same virtual day (`Store::journal_id`). `None` when `name` is
/// not a day under the current title or file-name format, or a file claims it:
/// the graph answers then, with every claimant. Cost: one `page_named` lookup
/// (a file-name listing check before Ready; one file read if a file claims the
/// day) and O(path bytes). No write.
pub fn absent_journal_id(store: &Store, name: &str) -> Result<Option<PageId>, StoreError> {
    let fmt = format(store);
    let Some(date) = fmt.parse(name) else {
        return Ok(None);
    };
    if store
        .page_named(name, tine_names::PageKind::Journal)?
        .is_some()
    {
        return Ok(None);
    }
    Ok(Some(store.journal_id(Day(date.ordinal_key()), false)))
}

fn format(store: &Store) -> JournalFormat {
    let config = store.config();
    config.journal_format()
}

/// The complete journals listing, for the filename migration, which renames
/// beside the entries it sees: an unlisted entry (a disk error, or a sync
/// service delivering a non-UTF-8 name) could be a same-day twin that the
/// rename would turn into a duplicate journal day, so a partial listing
/// refuses. Read-only listings (the feed's) report instead.
fn complete_files(store: &Store) -> io::Result<Vec<FileEntry>> {
    let (files, unreadable) = tine_store::parsed_text::area_listing(store, Area::Journals)?;
    if let Some(first) = unreadable.first() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("journal inventory is partial ({first})"),
        ));
    }
    Ok(files)
}

fn stem(entry: &FileEntry) -> Option<&str> {
    if !tine_store::is_graph_text(&entry.id) {
        return None;
    }
    entry
        .rel
        .rsplit('/')
        .next()?
        .rsplit_once('.')
        .map(|(stem, _)| stem)
}

fn migration_target(entry: &FileEntry, fmt: &JournalFormat) -> Option<String> {
    let source_stem = stem(entry)?;
    if fmt.is_canonical_stem(source_stem) {
        return None;
    }
    let date = fmt.parse(source_stem)?;
    let wanted = fmt.file_stem(date);
    let ext = entry.rel.rsplit_once('.')?.1;
    let target = format!("{wanted}.{ext}");
    Some(target)
}

/// One title-named journal that could not be renamed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MigrationSkip {
    /// Existing journal filename.
    pub file: String,
    /// Human-readable refusal or read failure.
    pub reason: String,
}

/// Result of a best-effort journal filename migration.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct MigrationResult {
    /// Number of files renamed.
    pub migrated: usize,
    /// Every eligible title-named file left in place, with its reason.
    pub skipped: Vec<MigrationSkip>,
}

/// A title-named journal file and the date name it would get. Both are file
/// names inside the journals directory, extension included (never a `/`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalFilenameMigration {
    pub from: String,
    pub to: String,
}

/// The journals listing indexed for [`migration_plan`]. Cost O(J) to build.
struct Listing {
    entries: Vec<FileEntry>,
    rels: HashSet<String>,
    days: BTreeMap<Day, usize>,
}

impl Listing {
    fn new(store: &Store) -> io::Result<Self> {
        let entries = complete_files(store)?;
        let rels = entries.iter().map(|entry| entry.rel.clone()).collect();
        let mut days = BTreeMap::new();
        for day in entries.iter().filter_map(|entry| entry.day) {
            *days.entry(day).or_insert(0) += 1;
        }
        Ok(Self {
            entries,
            rels,
            days,
        })
    }
}

/// The one answer to "may this journal file be renamed to its date name now?"
/// for [`journal_filename_migrations`] and [`migrate_journal_filenames`]: a
/// top-level journal whose stem parses as a `:journal/page-title-format` title
/// gets `to` from `:journal/file-name-format`, unless that file exists,
/// another journal file (any extension, including a second title) has the
/// same day, or `to` is not a valid journal file name. `Err` is the reason;
/// `None` means the file is not a title-named journal. Cost O(log J).
fn migration_plan(
    entry: &FileEntry,
    listing: &Listing,
    fmt: &JournalFormat,
    store: &Store,
) -> Option<Result<String, String>> {
    if entry.rel.contains('/') {
        return None;
    }
    let target = migration_target(entry, fmt)?;
    let same_day = entry
        .day
        .is_some_and(|day| listing.days.get(&day).copied().unwrap_or(0) > 1);
    Some(if listing.rels.contains(&target) {
        Err(format!("target {target} already exists"))
    } else if same_day {
        Err("another same-day journal file exists (see duplicate journal days)".to_owned())
    } else if store.file_id(Area::Journals, &target).is_err() {
        Err("target filename is invalid".to_owned())
    } else {
        Ok(target)
    })
}

/// Exactly the renames [`migrate_journal_filenames`] would perform now, given
/// this list back (see `migration_plan`). Read-only; the Settings panel lists
/// them and graph open never calls this (master e6f9b6e1ceae). Sorted by
/// `from`; an incomplete listing returns an error. Cost
/// O(J log J) over one directory listing; no file contents are read.
pub fn journal_filename_migrations(store: &Store) -> io::Result<Vec<JournalFilenameMigration>> {
    let listing = Listing::new(store)?;
    let fmt = format(store);
    Ok(listing
        .entries
        .iter()
        .filter_map(|entry| {
            let to = migration_plan(entry, &listing, &fmt, store)?.ok()?;
            Some(JournalFilenameMigration {
                from: entry.rel.clone(),
                to,
            })
        })
        .collect())
}

/// Best-effort one-file transactions over exactly the `confirmed` proposals
/// the user saw (from [`journal_filename_migrations`]). Each proposal renames
/// only when `migration_plan` still gives the same `to` for its `from`;
/// otherwise it is reported as skipped with the reason. A file not in
/// `confirmed` is never renamed. References are not rewritten (the name stays
/// the journal's title). Caller takes the pre-migration backup. With a
/// host, each still-eligible proposal is its own host operation (DESIGN
/// §3.1, A-R3) of its source and target: their unsaved input is saved
/// first, and a proposal whose page cannot be saved is skipped with that
/// reason, never blocking the others. Cost O(J log J + confirmed × J +
/// migrated file bytes).
pub fn migrate_journal_filenames(
    store: &Store,
    host: &PageHost,
    confirmed: &[JournalFilenameMigration],
) -> io::Result<MigrationResult> {
    let fmt = format(store);
    let mut listing = Listing::new(store)?;
    let mut result = MigrationResult::default();
    for proposal in confirmed {
        let skip = |reason: String| MigrationSkip {
            file: proposal.from.clone(),
            reason,
        };
        let plan = listing
            .entries
            .iter()
            .find(|entry| entry.rel == proposal.from)
            .map(|entry| {
                (
                    entry.id.clone(),
                    migration_plan(entry, &listing, &fmt, store),
                )
            });
        let entry = match plan {
            Some((id, Some(Ok(to)))) if to == proposal.to => id,
            Some((_, Some(Err(reason)))) => {
                result.skipped.push(skip(reason));
                continue;
            }
            _ => {
                result
                    .skipped
                    .push(skip("changed since it was listed".to_owned()));
                continue;
            }
        };
        let target = proposal.to.clone();
        let Ok(to) = store.file_id(Area::Journals, &target) else {
            continue; // `migration_plan` already refused an invalid name.
        };
        let moved = match (store.as_page(&entry), store.as_page(&to)) {
            (Some(from), Some(page)) => {
                migrate_hosted(store, host, (&entry, from), (&to, page), &target)
            }
            // Not a page (Store::as_page): the plain move, no host fence.
            _ => migrate_one(store, &entry, &to),
        };
        match moved {
            Ok(()) => {
                // The day count is unchanged: the moved file keeps its day.
                listing.rels.remove(&proposal.from);
                listing.rels.insert(target);
                result.migrated += 1;
            }
            Err(reason) => result.skipped.push(skip(reason.to_string())),
        }
    }
    Ok(result)
}

/// Move one eligible journal file to `to` as its own transaction; the
/// error is the reason the proposal is skipped.
fn migrate_one(store: &Store, entry: &FileId, to: &FileId) -> io::Result<()> {
    let (_, rev) = migration_source(store, entry)?;
    let mut tx = store.transaction(Some(tine_store::EditKind::RenamePage));
    tx.move_file(entry, rev, to, None);
    tx_error(tx.commit()).map(drop).map_err(migration_error)
}

fn migration_error(error: io::Error) -> io::Error {
    // A read-only graph (config.edn unreadable) keeps its wire family: the
    // window words it, so a prefix here would hide it.
    if error
        .get_ref()
        .is_some_and(|cause| cause.is::<ConfigUnreadable>())
    {
        error
    } else if error.kind() == io::ErrorKind::AlreadyExists {
        io::Error::other("same-day .md/.org twin would be created")
    } else {
        io::Error::other(format!("move refused: {error}"))
    }
}

fn migration_plan_error(why: Why) -> io::Error {
    let busy = matches!(&why, Why::Failed(error) if error.kind == io::ErrorKind::WouldBlock);
    let error = why_error(why);
    if busy {
        error
    } else {
        migration_error(error)
    }
}

#[cfg(test)]
#[test]
fn planning_busy_migration_keeps_retryable_kind_and_message() {
    let message = "Tine is still finishing another change to these pages. Try again in a moment.";
    let error = migration_plan_error(Why::Failed(tine_store::IoError {
        kind: io::ErrorKind::WouldBlock,
        message: message.into(),
    }));
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
    assert_eq!(error.to_string(), message);
    // A revision conflict keeps the migration's existing classification.
    let conflict = migration_plan_error(Why::Conflict {
        file: FileId::from("journals/old.md".to_owned()),
        disk: None,
    });
    assert_eq!(conflict.kind(), io::ErrorKind::Other);
    assert_eq!(conflict.to_string(), "move refused: concurrent graph write");
    // Card HVgII: a graph read-only for an unreadable config.edn keeps its wire
    // family, so the window can word the skip reason from its catalog.
    let read_only = migration_plan_error(Why::Refused(tine_store::Refusal::ConfigUnreadable(
        tine_store::IoError {
            kind: io::ErrorKind::InvalidData,
            message: "invalid utf-8 sequence of 1 bytes from index 35".into(),
        },
    )));
    assert_eq!(
        read_only.to_string(),
        "config-unreadable: invalid utf-8 sequence of 1 bytes from index 35"
    );
}

/// One eligible journal file's move to `to` as one host operation (DESIGN
/// §3.1): its bytes unchanged, `to` written over no file, then the source
/// deleted from the bytes the move was planned from. A target that appeared
/// since the listing refuses, never overwritten; the error is the reason
/// the proposal is skipped.
fn migrate_hosted(
    store: &Store,
    host: &PageHost,
    (entry, from): (&FileId, PageId),
    (to, page): (&FileId, PageId),
    _target: &str,
) -> io::Result<()> {
    let plan = || {
        let (_, rev) = migration_source(store, entry)?;
        let mut tx = store.page_plan(Some(tine_store::EditKind::RenamePage));
        tx.move_file(entry, rev, to, None);
        tx.plan().map(Some).map_err(migration_plan_error)
    };
    tine_store::host_write::operation(
        host,
        Input::Flush,
        &[from.clone(), page.clone()],
        "renaming the journal file",
        "journal changed repeatedly during migration",
        tine_store::host_write::unsaved,
        plan,
    )
}

/// A migrating journal's bytes and revision, or the reason it is skipped.
fn migration_source(store: &Store, entry: &FileId) -> io::Result<(Vec<u8>, tine_store::FileRev)> {
    store
        .read(entry, Some(tine_store::PARSE_INPUT_MAX_BYTES))
        .map_err(|error| io::Error::other(format!("source could not be read: {error:?}")))
}

fn journal_name(name: &str) -> io::Result<()> {
    if name.is_empty() || name.contains('/') || name.contains('\\') {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "bad journal file name",
        ))
    } else {
        Ok(())
    }
}

/// Read exactly one top-level journal filename, capped by the shared parse
/// input byte limit. Cost O(file bytes).
pub fn read_journal_file(store: &Store, name: &str) -> io::Result<String> {
    journal_name(name)?;
    let id = store.file_id(Area::Journals, name).map_err(store_error)?;
    let (bytes, _) = store
        .read(&id, Some(tine_store::PARSE_INPUT_MAX_BYTES))
        .map_err(store_error)?;
    String::from_utf8(bytes).map_err(|_| tine_store::not_utf8())
}

/// [`read_journal_file`] over a view built editable from files (the browser
/// preview's graph): the same name check, byte cap and UTF-8 refusal, from
/// the bytes the view holds. Cost O(file bytes).
pub fn read_view_journal_file(view: &WholeGraph, name: &str) -> io::Result<String> {
    journal_name(name)?;
    let rel = format!("{}/{name}", view.config().config.journals_dir);
    let bytes = view.file_bytes(&rel, Some(tine_store::PARSE_INPUT_MAX_BYTES))?;
    String::from_utf8(bytes).map_err(|_| tine_store::not_utf8())
}

pub(crate) fn trash_current(
    store: &Store,
    id: &FileId,
    max_bytes: Option<u64>,
    missing: &'static str,
) -> io::Result<Option<()>> {
    let rev = match store.read(id, max_bytes) {
        Ok((_, rev)) => rev,
        Err(StoreError::NotFound(_)) => {
            return Err(io::Error::new(io::ErrorKind::NotFound, missing))
        }
        Err(error) => return Err(store_error(error)),
    };
    // Only called for a file that is not a page (`Store::as_page`); a page
    // is trashed through a host operation.
    let mut tx = store.transaction(None);
    tx.trash(id, rev, tine_store::TrashIf::Any);
    Ok(commit_retry(tx.commit())?.then_some(()))
}

/// Trash one top-level journal with a revision guard, retrying an external
/// conflict four times. Cost O(file bytes) per attempt.
/// One host operation deletes the page (DESIGN §3.1); the host
/// keeps the deleted bytes in graph trash. The page's unsaved input is saved
/// first (`Input::Flush`).
pub fn trash_journal_file(store: &Store, host: &PageHost, name: &str) -> io::Result<()> {
    journal_name(name)?;
    let id = store.file_id(Area::Journals, name).map_err(store_error)?;
    let max = Some(tine_store::PARSE_INPUT_MAX_BYTES);
    let Some(page) = store.as_page(&id) else {
        // Not a page (Store::as_page): the guarded trash, no host fence.
        return retry_on_conflict("journal changed repeatedly during trash", || {
            trash_current(store, &id, max, "no such journal file")
        });
    };
    let plan = || {
        let rev = match store.read(&id, max) {
            Ok((_, rev)) => rev,
            Err(StoreError::NotFound(_)) => {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "no such journal file",
                ))
            }
            Err(error) => return Err(store_error(error)),
        };
        let mut tx = store.page_plan(Some(tine_store::EditKind::DeletePage));
        tx.trash(&id, rev, tine_store::TrashIf::Any);
        tine_store::host_write::plan(tx).map(Some)
    };
    tine_store::host_write::operation(
        host,
        Input::Flush,
        std::slice::from_ref(&page),
        "moving the journal to trash at logseq/.tine-trash/pages",
        "journal changed repeatedly during trash",
        tine_store::host_write::unsaved,
        plan,
    )
}

/// The browser preview's raw journal read answers the file's exact bytes from
/// an editable view (also an Org file that does not round-trip), refuses what
/// the desktop read refuses, and refuses in a read-only view (a published
/// export), which keeps no files.
#[cfg(test)]
#[test]
fn view_journal_read_answers_the_held_bytes() {
    let files = || {
        vec![
            ("journals/2026_06_26.org".to_owned(), b"* day\n".to_vec()),
            (
                "journals/Friday, 26-06-2026.org".to_owned(),
                b"* a\n*** c\n".to_vec(),
            ),
            ("pages/p.md".to_owned(), b"- p\n".to_vec()),
        ]
    };
    let (editable, _) = WholeGraph::from_files(files(), Vec::new(), true).unwrap();
    let read = |name: &str| read_view_journal_file(&editable, name);
    assert_eq!(read("Friday, 26-06-2026.org").unwrap(), "* a\n*** c\n");
    assert_eq!(read("2026_06_26.org").unwrap(), "* day\n");
    assert_eq!(
        read("absent.md").unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    assert_eq!(
        read("../pages/p.md").unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(read("").unwrap_err().kind(), io::ErrorKind::InvalidInput);
    let (published, _) = WholeGraph::from_files(files(), Vec::new(), false).unwrap();
    let refused = read_view_journal_file(&published, "2026_06_26.org").unwrap_err();
    assert_eq!(refused.kind(), io::ErrorKind::Unsupported);
}
