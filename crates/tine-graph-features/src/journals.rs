//! The journal feed and the duplicate-day listing. All reads use the store's area
//! inventory.

use crate::page_read_wire::PageSource;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use tine_config::date::{JournalDate, JournalFormat};
use tine_core::model::{JournalConflict, JournalFile};
use tine_names::PageId;
use tine_store::io_error::store_error;
use tine_store::store::{DayDepth, DaySelection};
use tine_store::{Area, Day, FileEntry, InventoryScope, Store, StoreError, WholeGraph};

/// A day-based page of the journal feed. The cursor records the last examined
/// day, including a journal that disappeared between inventory and read.
#[derive(Serialize)]
pub struct FeedPage<T> {
    pub pages: Vec<T>,
    /// Today's physical read or editable proposal when outside the feed window.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub today: Option<T>,
    /// Referenced future days, nearest first, first request only.
    pub upcoming: Vec<T>,
    pub next_before_day: Option<i64>,
    pub done: bool,
    pub as_of_day: i64,
    /// File-backed days are usable; referenced-only days await the graph.
    pub references_pending: bool,
    /// `path: reason` for each journal this request skipped because it could
    /// not be listed or read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreadable: Vec<String>,
}

/// What one feed row load found.
enum Loaded<T> {
    Page(T),
    /// Deleted since the inventory: skipped silently, as before.
    Gone,
    /// This file cannot be read or parsed; skipped and reported with its reason.
    Unreadable(String),
}

#[cfg(test)]
fn collect_feed_page<T, F>(
    entries: Vec<(Day, PageId)>,
    limit: usize,
    before_day: Option<i64>,
    as_of_day: i64,
    mut load: F,
) -> Result<FeedPage<T>, io::Error>
where
    F: FnMut(&PageId) -> Result<Loaded<T>, io::Error>,
{
    collect_feed_iter(
        entries.into_iter(),
        limit,
        before_day,
        as_of_day,
        |_, id| load(id),
    )
}

fn collect_feed_iter<T>(
    entries: impl Iterator<Item = (Day, PageId)>,
    limit: usize,
    before_day: Option<i64>,
    as_of_day: i64,
    mut load: impl FnMut(Day, &PageId) -> Result<Loaded<T>, io::Error>,
) -> Result<FeedPage<T>, io::Error> {
    let mut candidates = entries
        .filter(|(day, _)| before_day.is_none_or(|before| day.0 < before))
        .peekable();
    if limit == 0 {
        let done = candidates.peek().is_none();
        return Ok(FeedPage {
            pages: Vec::new(),
            today: None,
            upcoming: Vec::new(),
            next_before_day: None,
            done,
            as_of_day,
            unreadable: Vec::new(),
            references_pending: false,
        });
    }
    let mut out = Vec::new();
    let mut unreadable = Vec::new();
    let mut last_examined = None;
    while let Some((day, id)) = candidates.next() {
        last_examined = Some(day.0);
        match load(day, &id)? {
            Loaded::Page(value) => out.push(value),
            Loaded::Gone => {}
            Loaded::Unreadable(reason) => {
                tine_base::diag_line::diagnostic_line(
                    "Tine unreadable file producer=journal-feed-read",
                );
                unreadable.push(format!("{}: {reason}", id.as_str()));
            }
        }
        if out.len() == limit {
            break;
        }
    }
    let done = candidates.peek().is_none();
    Ok(FeedPage {
        pages: out,
        today: None,
        upcoming: Vec::new(),
        next_before_day: if done { None } else { last_examined },
        done,
        as_of_day,
        unreadable,
        references_pending: false,
    })
}

/// One feed identity and body; `doc.rev` is absent for a virtual journal day.
pub use crate::page_read_wire::PageWire as FeedRead;

/// A creation proposal issued by physical day selection, serialized as `true`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayProposal(());

impl Serialize for DayProposal {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(true)
    }
}

/// A selected day and the answer that its direct read and feed can expose.
pub(crate) struct DayDestination {
    day: Day,
    page: Option<FeedRead>,
    unreadable: Option<(PageId, String)>,
}

impl DayDestination {
    pub(crate) fn into_parts(self) -> (Day, Option<FeedRead>, Option<(PageId, String)>) {
        (self.day, self.page, self.unreadable)
    }
}

/// Read the best indexed day claimant or prove a bounded creation proposal.
pub(crate) fn select_day(
    source: PageSource<'_>,
    day: Day,
    depth: DayDepth,
) -> Result<DayDestination, StoreError> {
    let row = |id: PageId, title: String, proposed: bool| FeedRead {
        day: Some(day.0),
        proposed: proposed.then_some(DayProposal(())),
        doc: tine_core::model::PageDto {
            name: title.clone(),
            title,
            kind: tine_names::PageKind::Journal,
            pre_block: None,
            blocks: Vec::new(),
            rev: None,
            format: tine_core::model::Format::from_path(id.as_str().as_ref()),
            read_only: false,
            guide: false,
        },
        id,
    };
    let (page, unreadable) = match source {
        PageSource::Live(store) => {
            let title = || format(store).title(JournalDate::from_ordinal(day.0));
            match store.journal_destination(day, depth)?.into_selection().1 {
                DaySelection::File(_, Ok(read)) => (Some(read.into()), None),
                DaySelection::File(path, Err(error)) => {
                    (None, Some((path, store_error(error).to_string())))
                }
                DaySelection::Claim(path) => (Some(row(path, title(), false)), None),
                DaySelection::Proposed(path) => (Some(row(path, title(), true)), None),
                DaySelection::Unavailable => (None, None),
            }
        }
        PageSource::View(view) => {
            if let Some(id) = view.journal_file_id(day) {
                if matches!(depth, DayDepth::Claim) {
                    return Ok(DayDestination {
                        day,
                        page: Some(row(id.clone(), view.journal_title(day), false)),
                        unreadable: None,
                    });
                }
                let page =
                    FeedRead::from_view(view, id.clone()).filter(|page| page.day == Some(day.0));
                let unreadable = view
                    .unreadable_file_reason(id.as_str())
                    .map(|reason| (id.clone(), reason.to_owned()));
                (page, unreadable)
            } else {
                let page = view
                    .vacant_journal_proposal(day)
                    .map(|path| row(path, view.journal_title(day), true));
                (page, None)
            }
        }
    };
    Ok(DayDestination {
        day,
        page,
        unreadable,
    })
}

fn feed_destination(destination: DayDestination, referenced: bool) -> Loaded<FeedRead> {
    match (destination.page, destination.unreadable) {
        (Some(page), _) if page.proposed.is_none() || referenced => Loaded::Page(page),
        (_, Some((_, reason))) => Loaded::Unreadable(reason),
        _ => Loaded::Gone,
    }
}

/// Page file-backed journal days immediately, always leaving graph-wide
/// additions pending for a separate completion request, even on a Ready graph.
/// Unreadable files are skipped and named; store/index failures fail the read.
/// First-page cost O((J + D) log(J + D) + R + returned page bytes), plus indexed
/// alias lookups for date-shaped names on completion. Loaded scroll steps seek
/// the day index and visit bounded windows; reference-name enumeration remains
/// O(R log D). J is journal files plus the days files outside the journals
/// directory hold (`Store::journal_days`), R reference names, D referenced dates.
/// No reference-content scan or graph file write.
/// A missing candidate can check bounded accepted paths without waiting for
/// graph parsing.
#[cfg(any(test, feature = "test-faults"))]
pub fn feed_page(
    store: &Store,
    limit: usize,
    before_day: Option<i64>,
) -> Result<FeedPage<FeedRead>, io::Error> {
    feed_page_through(store, limit, before_day, None, false)
}

/// As `feed_page`, extending the window through an already displayed day.
/// Late referenced days can be inserted without dropping the visible suffix.
/// `include_references` waits via the ordinary whole-graph read; false never
/// waits for that parse, using the available name indexes for active selection.
/// The first reference-inclusive request also checks the referenced future days.
pub fn feed_page_through(
    store: &Store,
    limit: usize,
    before_day: Option<i64>,
    through_day: Option<i64>,
    include_references: bool,
) -> Result<FeedPage<FeedRead>, io::Error> {
    let as_of_day = JournalDate::today().ordinal_key();
    let graph = if include_references {
        Some(
            store
                .whole_graph()
                .map_err(|error| io::Error::other(format!("graph load failed: {error:?}")))?,
        )
    } else {
        None
    };
    if let (Some(graph), Some(before)) = (&graph, before_day) {
        return indexed_feed_page(store, graph, limit, before, through_day, as_of_day);
    }
    // First-page and file-only requests retain listing failures and discover
    // files that no watcher publication has named yet.
    let (entries, listing_unreadable) = feed_days_through(store, Day(as_of_day))?;
    let referenced: std::collections::BTreeSet<_> = graph
        .as_ref()
        .map(|graph| {
            graph
                .inventory(tine_store::InventoryScope::ReferencedJournals)
                .0
                .iter()
                .filter_map(|entry| entry.day)
                .collect()
        })
        .unwrap_or_default();
    let mut days: BTreeMap<_, _> = entries.into_iter().collect();
    for day in referenced.iter().filter(|day| day.0 <= as_of_day) {
        if let Some(id) = active_journal_id(store, *day) {
            days.entry(*day).or_insert(id);
        }
    }
    let limit = through_day.map_or(limit, |through| {
        limit.max(
            days.iter()
                .filter(|(day, _)| {
                    day.0 >= through && before_day.is_none_or(|before| day.0 < before)
                })
                .count(),
        )
    });
    let mut page = collect_feed_iter(
        days.into_iter().rev(),
        limit,
        before_day,
        as_of_day,
        |day, _| {
            let destination =
                select_day(PageSource::Live(store), day, DayDepth::Read).map_err(store_error)?;
            Ok(feed_destination(destination, referenced.contains(&day)))
        },
    )?;
    page.references_pending = graph.is_none();
    // The listing's own unreadable entries are reported with the first page
    // only, so a paged feed names each one once per load.
    if before_day.is_none() {
        page.unreadable.splice(0..0, listing_unreadable);
        page.upcoming = upcoming_days(PageSource::Live(store), &referenced, as_of_day)?;
    }
    Ok(page)
}

fn upcoming_days(
    source: PageSource<'_>,
    referenced: &BTreeSet<Day>,
    as_of: i64,
) -> io::Result<Vec<FeedRead>> {
    let mut upcoming = Vec::new();
    for &day in referenced.range(Day(as_of.saturating_add(1))..) {
        if let Some(page) = select_day(source, day, DayDepth::Claim)
            .map_err(store_error)?
            .page
        {
            upcoming.push(page);
        }
    }
    Ok(upcoming)
}

/// Merge bounded file windows with the existing reference answer. No resident
/// state: both answers belong to this captured view. Missing/unreadable bodies
/// consume candidates, so the iterator continues until the page really fills.
fn indexed_feed_page(
    store: &Store,
    graph: &WholeGraph,
    limit: usize,
    before: i64,
    through: Option<i64>,
    as_of: i64,
) -> io::Result<FeedPage<FeedRead>> {
    let referenced = indexed_reference_days(graph);
    let references =
        indexed_reference_entries(&referenced, as_of, |day| active_journal_id(store, day));
    let entries = indexed_feed_entries(graph, limit, before, as_of, references);
    collect_indexed_feed(entries, limit, through, as_of, |day, _| {
        let destination =
            select_day(PageSource::Live(store), day, DayDepth::Read).map_err(store_error)?;
        Ok(feed_destination(destination, referenced.contains(&day)))
    })
}

fn indexed_reference_days(graph: &WholeGraph) -> BTreeSet<Day> {
    graph
        .inventory(InventoryScope::ReferencedJournals)
        .0
        .iter()
        .filter_map(|entry| entry.day)
        .collect()
}

fn indexed_reference_entries(
    days: &BTreeSet<Day>,
    as_of: i64,
    mut id: impl FnMut(Day) -> Option<PageId>,
) -> BTreeMap<Day, PageId> {
    days.range(..=Day(as_of))
        .filter_map(|&day| id(day).map(|id| (day, id)))
        .collect()
}

/// The cursor's ordered file and reference candidates. Reference IDs use
/// the caller's source, with file candidates taking precedence on a tie.
fn indexed_feed_entries(
    graph: &WholeGraph,
    limit: usize,
    before: i64,
    as_of: i64,
    references: BTreeMap<Day, PageId>,
) -> impl Iterator<Item = (Day, PageId)> + '_ {
    let mut references = references
        .into_iter()
        .rev()
        .filter(move |(day, _)| day.0 < before)
        .peekable();
    let mut cursor = before.min(as_of.saturating_add(1));
    let batch = limit.saturating_add(1).max(1);
    let mut buffer = Vec::new().into_iter();
    let mut exhausted = false;
    let mut files = std::iter::from_fn(move || loop {
        if let Some(entry) = buffer.next() {
            return Some(entry);
        }
        if exhausted {
            return None;
        }
        let inventory = graph.inventory(InventoryScope::JournalFilesBefore {
            before: Day(cursor),
            limit: batch,
        });
        exhausted = inventory.0.len() < batch;
        let entries: Vec<_> = inventory
            .0
            .iter()
            .filter_map(|entry| {
                let tine_names::Resolved::Existing { id, .. } = &entry.target else {
                    return None;
                };
                Some((entry.day?, id.clone()))
            })
            .collect();
        if let Some((day, _)) = entries.last() {
            cursor = day.0;
        }
        buffer = entries.into_iter();
    })
    .peekable();
    std::iter::from_fn(move || match (files.peek(), references.peek()) {
        (Some((file_day, _)), Some((ref_day, _))) if file_day >= ref_day => {
            if file_day == ref_day {
                references.next();
            }
            files.next()
        }
        (_, Some(_)) => references.next(),
        (Some(_), None) => files.next(),
        (None, None) => None,
    })
}

fn collect_indexed_feed<T>(
    entries: impl Iterator<Item = (Day, PageId)>,
    limit: usize,
    through: Option<i64>,
    as_of: i64,
    load: impl FnMut(Day, &PageId) -> io::Result<Loaded<T>>,
) -> io::Result<FeedPage<T>> {
    let mut entries = entries.peekable();
    // Preserve extension semantics: the old path raised the requested count
    // by the number of candidates through the displayed suffix, even when
    // some of those candidates subsequently fail to load.
    let mut prefix = Vec::new();
    if let Some(through) = through {
        while entries.peek().is_some_and(|(day, _)| day.0 >= through) {
            prefix.push(entries.next().unwrap());
        }
    }
    let limit = limit.max(prefix.len());
    collect_feed_iter(prefix.into_iter().chain(entries), limit, None, as_of, load)
}

pub(crate) fn feed_page_from_view(
    graph: &WholeGraph,
    limit: usize,
    before: Option<i64>,
    through: Option<i64>,
    include_references: bool,
) -> io::Result<FeedPage<FeedRead>> {
    let as_of = JournalDate::today().ordinal_key();
    let referenced = if include_references {
        indexed_reference_days(graph)
    } else {
        BTreeSet::new()
    };
    // The captured day index supplies the active ID and the indexed ID from
    // one publication. The live cursor can see these sources at different times.
    let reference_id = |day| {
        graph
            .journal_file_id(day)
            .cloned()
            .unwrap_or_else(|| graph.proposed_journal_file(day))
    };
    let references = indexed_reference_entries(&referenced, as_of, |day| Some(reference_id(day)));
    let entries = indexed_feed_entries(
        graph,
        limit,
        before.unwrap_or(as_of.saturating_add(1)),
        as_of,
        references,
    );
    let mut page = collect_indexed_feed(entries, limit, through, as_of, |day, _| {
        let destination =
            select_day(PageSource::View(graph), day, DayDepth::Read).map_err(store_error)?;
        Ok(feed_destination(destination, referenced.contains(&day)))
    })?;
    if before.is_none() {
        page.upcoming = upcoming_days(PageSource::View(graph), &referenced, as_of)?;
    }
    Ok(page)
}

#[cfg(test)]
#[path = "journals_ready_tests.rs"]
mod journals_ready_tests;

#[cfg(test)]
mod journal_feed_tests {
    use super::*;
    use tine_core::model::PageDto;

    fn entry(day: i64) -> (Day, PageId) {
        (Day(day), PageId::from(day.to_string()))
    }
    fn dto(id: &PageId) -> PageDto {
        serde_json::from_value(serde_json::json!({
            "name": id.as_str(), "kind": "journal", "title": id.as_str(),
            "pre_block": null, "blocks": []
        }))
        .unwrap()
    }

    #[test]
    fn deletion_stable_day_cursor_fills_then_continues_without_duplicates() {
        let entries = [5, 4, 3, 2, 1].into_iter().map(entry).collect();
        let first = collect_feed_page(entries, 3, None, 5, |id| {
            Ok(if id.as_str() == "5" {
                Loaded::Gone
            } else {
                Loaded::Page(dto(id))
            })
        })
        .unwrap();
        assert_eq!(
            first
                .pages
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["4", "3", "2"]
        );
        assert_eq!(first.next_before_day, Some(2));
        assert!(!first.done);
        let entries = [5, 4, 3, 2, 1].into_iter().map(entry).collect();
        let second = collect_feed_page(entries, 3, first.next_before_day, 5, |id| {
            Ok(Loaded::Page(dto(id)))
        })
        .unwrap();
        assert_eq!(
            second
                .pages
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["1"]
        );
        assert!(second.done);
        assert_eq!(second.next_before_day, None);
    }

    #[test]
    fn cursor_handles_second_page_loss_empty_suffix_exact_limit_zero_and_hard_errors() {
        let first = collect_feed_page(
            [5, 4, 3, 2, 1].into_iter().map(entry).collect(),
            3,
            None,
            5,
            |id| Ok(Loaded::Page(dto(id))),
        )
        .unwrap();
        assert_eq!(first.next_before_day, Some(3));
        let second = collect_feed_page(
            [5, 4, 3, 2, 1].into_iter().map(entry).collect(),
            3,
            first.next_before_day,
            5,
            |id| {
                Ok(if id.as_str() == "2" {
                    Loaded::Gone
                } else {
                    Loaded::Page(dto(id))
                })
            },
        )
        .unwrap();
        assert_eq!(
            second
                .pages
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["1"]
        );
        assert!(
            second.done,
            "a missing second-page row still exhausts the suffix"
        );
        let empty = collect_feed_page(
            [5, 4].into_iter().map(entry).collect(),
            3,
            Some(4),
            5,
            |id| Ok(Loaded::Page(dto(id))),
        )
        .unwrap();
        assert!(empty.pages.is_empty());
        assert!(empty.done);
        let exact = collect_feed_page(
            [3, 2, 1].into_iter().map(entry).collect(),
            3,
            None,
            3,
            |id| Ok(Loaded::Page(dto(id))),
        )
        .unwrap();
        assert!(exact.done, "an exactly-full final page is done");
        assert_eq!(exact.next_before_day, None);
        let mut loads = 0;
        let zero = collect_feed_page(
            [3, 2, 1].into_iter().map(entry).collect(),
            0,
            None,
            3,
            |_id| {
                loads += 1;
                Ok(Loaded::Page(dto(&PageId::from("0"))))
            },
        )
        .unwrap();
        assert_eq!(loads, 0, "zero limit loads no entries");
        assert!(!zero.done);
        let hard: Result<FeedPage<PageDto>, _> =
            collect_feed_page([3].into_iter().map(entry).collect(), 1, None, 3, |_id| {
                Err(io::Error::new(io::ErrorKind::PermissionDenied, "denied"))
            });
        assert!(matches!(hard, Err(err) if err.kind() == io::ErrorKind::PermissionDenied));
    }

    /// One unreadable journal is skipped and named; the page still fills to
    /// its limit from the readable days, and the cursor moves past it.
    #[test]
    fn an_unreadable_day_is_reported_and_the_page_still_fills() {
        let page = collect_feed_page(
            [4, 3, 2, 1].into_iter().map(entry).collect(),
            2,
            None,
            4,
            |id| {
                Ok(if id.as_str() == "3" {
                    Loaded::Unreadable("undecodable".into())
                } else {
                    Loaded::Page(dto(id))
                })
            },
        )
        .unwrap();
        assert_eq!(
            page.pages
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>(),
            ["4", "2"]
        );
        assert_eq!(page.unreadable, ["3: undecodable"]);
        assert_eq!(page.next_before_day, Some(2));
        assert!(!page.done);
    }
}

fn format(store: &Store) -> JournalFormat {
    let config = store.config();
    config.journal_format()
}

/// The journals listing: every listed file, plus `name: reason` for each entry
/// the scan could not read. A failed scan of the whole area is an error.
fn listing(store: &Store) -> io::Result<(Vec<FileEntry>, Vec<String>)> {
    #[cfg(test)]
    JOURNAL_LISTINGS.with(|count| count.set(count.get() + 1));
    tine_store::parsed_text::area_listing(store, Area::Journals)
}

#[cfg(test)]
thread_local! {
    /// Journals directory listings on this thread (cost audit row 8).
    static JOURNAL_LISTINGS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn journal_listings() -> usize {
    JOURNAL_LISTINGS.with(std::cell::Cell::get)
}

/// Dated journal ids newest first, once per day, through `cutoff`. Future days
/// stay addressable as pages. Listing entries that cannot be read are skipped.
/// Cost O(J log J), plus one title membership check per listed day (see
/// `Store::journal_feed_file`).
#[cfg(any(test, feature = "test-faults"))]
pub fn feed_journals_desc_through(store: &Store, cutoff: Day) -> io::Result<Vec<(Day, PageId)>> {
    Ok(feed_days_through(store, cutoff)?.0)
}

/// `feed_journals_desc_through` plus the listing's unreadable entries.
fn feed_days_through(store: &Store, cutoff: Day) -> io::Result<(Vec<(Day, PageId)>, Vec<String>)> {
    let (files, unreadable) = listing(store)?;
    let mut days = BTreeMap::new();
    for entry in files {
        if entry.page.is_some() {
            if let Some(day) = entry.day.filter(|day| *day <= cutoff) {
                days.entry(day).or_insert(());
            }
        }
    }
    // A day only a file outside the journals directory holds (CM SPEC §2.1,
    // D-20261111-CMR14 CM-DAYFILE) is in the day index, not this listing.
    for day in store
        .journal_days()
        .into_iter()
        .filter(|day| *day <= cutoff)
    {
        days.entry(day).or_insert(());
    }
    let days = days
        .into_keys()
        .rev()
        .filter_map(|day| store.journal_feed_file(day).map(|id| (day, id)))
        .collect();
    Ok((days, unreadable))
}

/// A referenced date can contribute a row when the live name and day indexes
/// agree on its candidate. The selected destination is read separately.
fn active_journal_id(store: &Store, day: Day) -> Option<PageId> {
    let active = store.journal_id(day, true);
    (active == store.journal_id(day, false)).then_some(active)
}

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
/// one bounded claim lookup per duplicate day.
pub fn journal_conflicts(store: &Store) -> io::Result<Vec<JournalConflict>> {
    Ok(journal_conflict_days(store)?
        .into_iter()
        .map(|(_, day)| day)
        .collect())
}

/// [`journal_conflicts`], each with a spelling that names its day even when
/// a short-year title is shared across centuries.
pub(crate) fn journal_conflict_days(store: &Store) -> io::Result<Vec<(String, JournalConflict)>> {
    let (files, _) = listing(store)?;
    let fmt = format(store);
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
        // A failed claim leaves the listing order to name the keeper.
        let opened = select_day(PageSource::Live(store), day, DayDepth::Claim)
            .ok()
            .and_then(|selected| selected.page)
            .filter(|page| {
                page.proposed.is_none()
                    && journal_files
                        .iter()
                        .any(|file| file.path == page.id.as_str())
            })
            .map(|page| page.id);
        let journals_dir = store.config().config.journals_dir.clone();
        journal_files.sort_by(|a, b| {
            let opens =
                |file: &JournalFile| opened.as_ref().is_some_and(|id| id.as_str() == file.path);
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
            file.canonical = opened
                .as_ref()
                .map_or(i == 0, |id| id.as_str() == file.path);
        }
        conflicts.push((
            spelling,
            JournalConflict {
                title,
                day: day.0,
                files: journal_files,
            },
        ));
    }
    Ok(conflicts)
}
