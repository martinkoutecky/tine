//! Shared command wires for page bodies and the journal feed. Each source
//! selects its own bytes; captured documents have no save revision or live
//! read provenance.

use serde::Serialize;
use tine_core::model::PageDto;
use tine_names::{PageId, PageKind};
#[cfg(not(target_arch = "wasm32"))]
use tine_store::Store;
use tine_store::{Day, PageRead, PageReadSource, StoreError, WholeGraph};

use crate::journals::{self, FeedPage};

#[derive(Clone, Copy)]
pub enum PageSource<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    Live(&'a Store),
    View(&'a WholeGraph),
}

#[derive(Serialize)]
pub struct PageWire {
    pub id: PageId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposed: Option<bool>,
    #[serde(flatten)]
    pub doc: PageDto,
}

impl From<PageRead> for PageWire {
    fn from(read: PageRead) -> Self {
        let mut doc = read.doc;
        doc.rev = Some(read.rev.into());
        Self {
            id: read.id,
            doc,
            day: read.day,
            proposed: None,
        }
    }
}

impl PageWire {
    pub(crate) fn from_view(view: &WholeGraph, id: PageId) -> Option<Self> {
        let mut doc = view.page(&id)?;
        doc.read_only = view.page_read_only(&id);
        let day = view.file_day(&id);
        Some(Self {
            id,
            doc,
            day,
            proposed: None,
        })
    }

    pub(crate) fn for_day(mut self, day: Day) -> Self {
        self.day = Some(day.0);
        self
    }
}

#[derive(Serialize)]
pub struct PagePathAnswer {
    pub page: Option<PageWire>,
    pub source: Option<PageReadSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal: Option<JournalDayRead>,
}

#[derive(Serialize)]
pub struct JournalDayRead {
    day: i64,
    proposed: bool,
    unreadable: Option<(PageId, String)>,
}

/// Read a physical journal day and retain its ordinal through a first edit.
pub fn get_journal_day(source: PageSource<'_>, day: Day) -> Result<PagePathAnswer, StoreError> {
    let answer = |page: Option<PageWire>, proposed, unreadable| PagePathAnswer {
        page: page.map(|page| page.for_day(day)),
        source: None,
        journal: Some(JournalDayRead {
            day: day.0,
            proposed,
            unreadable,
        }),
    };
    let proposal = |path, title, format| {
        answer(
            Some(journals::virtual_read(path, title, format)),
            true,
            None,
        )
    };
    Ok(match source {
        #[cfg(not(target_arch = "wasm32"))]
        PageSource::Live(store) => {
            use tine_store::store::JournalDestination;
            match store.journal_destination(day)? {
                JournalDestination::File(_, Ok(read)) => answer(Some(read.into()), false, None),
                JournalDestination::File(path, Err(reason)) => answer(
                    None,
                    false,
                    Some((path, tine_store::io_error::store_error(reason).to_string())),
                ),
                JournalDestination::Proposed(path) => {
                    let config = store.config();
                    let title = config
                        .journal_format()
                        .title(tine_config::date::JournalDate::from_ordinal(day.0));
                    proposal(path, title, config.preferred_format)
                }
                JournalDestination::Unavailable => answer(None, false, None),
            }
        }
        PageSource::View(view) => {
            let Some(id) = view.journal_file_id(day) else {
                let proposed = view.proposed_journal_file(day);
                return Ok(
                    if view.file_day(&proposed).is_some()
                        || view.unreadable_file_reason(proposed.as_str()).is_some()
                    {
                        answer(None, false, None)
                    } else {
                        proposal(
                            proposed,
                            view.journal_title(day),
                            view.config().preferred_format,
                        )
                    },
                );
            };
            let page = PageWire::from_view(view, id.clone());
            let unreadable = page.is_none().then(|| {
                let reason = view
                    .unreadable_file_reason(id.as_str())
                    .unwrap_or("file unavailable");
                (id.clone(), reason.to_owned())
            });
            answer(page, false, unreadable)
        }
    })
}

/// Resolve and read a name, including aliases. One owner query and one
/// page read; the live store can reconcile a newly delivered journal.
pub fn get_page(
    source: PageSource<'_>,
    name: &str,
    kind: PageKind,
) -> Result<Option<PageWire>, StoreError> {
    match source {
        #[cfg(not(target_arch = "wasm32"))]
        PageSource::Live(store) => Ok(store.page_named(name, kind)?.map(PageWire::from)),
        PageSource::View(view) => Ok(view
            .page_owner(name, kind)
            .and_then(|id| PageWire::from_view(view, id))),
    }
}

/// Read one exact physical path. Live absence preserves any selected read
/// source. The view needs one indexed lookup and O(page bytes + blocks).
pub fn get_page_by_path(source: PageSource<'_>, id: PageId) -> Result<PagePathAnswer, StoreError> {
    let (page, source) = match source {
        #[cfg(not(target_arch = "wasm32"))]
        PageSource::Live(store) => match store.page(&id) {
            Ok(read) => {
                let source = read.source;
                (Some(read.into()), Some(source))
            }
            Err(StoreError::NotFound(source)) => (None, Some(source)),
            Err(StoreError::InvalidTarget(_)) => (None, None),
            Err(error) => return Err(error),
        },
        PageSource::View(view) => (PageWire::from_view(view, id), None),
    };
    Ok(PagePathAnswer {
        page,
        source,
        journal: None,
    })
}

/// Descending journal page with an exclusive cursor and optional extension
/// through a displayed day. Reads each examined body at most once.
pub fn journal_feed_page(
    source: PageSource<'_>,
    limit: usize,
    before: Option<i64>,
    through: Option<i64>,
    include_references: bool,
) -> std::io::Result<FeedPage<PageWire>> {
    let mut feed = match source {
        #[cfg(not(target_arch = "wasm32"))]
        PageSource::Live(store) => {
            journals::feed_page_through(store, limit, before, through, include_references)
        }
        PageSource::View(view) => {
            journals::feed_page_from_view(view, limit, before, through, include_references)
        }
    }?;
    if limit > 0
        && before.is_none()
        && feed.pages.first().and_then(|page| page.day) != Some(feed.as_of_day)
    {
        match get_journal_day(source, Day(feed.as_of_day)) {
            Ok(PagePathAnswer {
                page: Some(page), ..
            }) => feed.today = Some(page),
            Ok(PagePathAnswer {
                journal:
                    Some(JournalDayRead {
                        unreadable: Some((path, reason)),
                        ..
                    }),
                ..
            }) => {
                let error = format!("{path}: {reason}");
                if !feed.unreadable.contains(&error) {
                    feed.unreadable.push(error);
                }
            }
            Ok(_) => {}
            Err(error) => return Err(std::io::Error::other(format!("{error:?}"))),
        }
    }
    Ok(feed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feed_keeps_the_physical_today_and_proposes_only_when_vacant() {
        let day = tine_config::date::JournalDate::today().ordinal_key();
        let (empty, _) = WholeGraph::from_files::<Vec<u8>>(Vec::new(), Vec::new(), true).unwrap();
        let feed = journal_feed_page(PageSource::View(&empty), 10, None, None, false).unwrap();
        assert!(feed.pages.is_empty());
        let proposal = feed.today.as_ref().unwrap();
        assert_eq!(proposal.day, Some(day));
        assert!(proposal.doc.blocks.is_empty());
        let path = proposal.id.to_string();
        let (filled, _) = WholeGraph::from_files(
            vec![(path.clone(), b"- today\n".to_vec())],
            Vec::new(),
            true,
        )
        .unwrap();
        let feed = journal_feed_page(PageSource::View(&filled), 10, None, None, false).unwrap();
        assert_eq!(feed.pages.len(), 1);
        assert!(feed.today.is_none());
        assert_eq!(feed.pages[0].id.as_str(), path);
        assert_eq!(feed.pages[0].doc.blocks[0].raw, "today");
    }

    #[test]
    fn ordinal_selects_the_physical_file_when_its_title_names_another_day() {
        let files = vec![
            ("logseq/config.edn".to_owned(), br#"{:journal/file-name-format "yyyy-dd-MM" :journal/page-title-format "yyyy-MM-dd"}"#.to_vec()),
            ("journals/2026-02-11.md".to_owned(), b"- November\n".to_vec()),
            ("journals/2026-11-02.md".to_owned(), b"- February\n".to_vec()),
            ("pages/Meeting.md".to_owned(), b"title:: 2026_11_09\n\n- meeting\n".to_vec()),
        ];
        let (view, _) = WholeGraph::from_files(files, Vec::new(), true).unwrap();
        let source = || PageSource::View(&view);
        let day = get_journal_day(source(), Day(20261102)).unwrap();
        assert!(!day.journal.unwrap().proposed);
        let page = day.page.expect("November 2 has a file");
        assert_eq!(page.id.as_str(), "journals/2026-02-11.md");
        assert_eq!(page.doc.blocks[0].raw, "November");
        let day = get_journal_day(source(), Day(20261109)).unwrap();
        assert!(!day.journal.unwrap().proposed);
        let page = day.page.expect("November 9 has a file in pages");
        assert_eq!(page.id.as_str(), "pages/Meeting.md");
        let day = get_journal_day(source(), Day(20261103)).unwrap();
        assert!(day.journal.unwrap().proposed);
        let page = day.page.expect("November 3 has a proposal");
        assert_eq!(page.id.as_str(), "journals/2026-03-11.md");
    }

    /// A view's page reads are read-only when the view is (a published
    /// export) or the page is (an Org file Tine cannot round-trip); an
    /// editable browser graph's other pages read writable.
    #[test]
    fn view_page_reads_follow_the_view_and_the_page() {
        let files = || {
            vec![
                ("pages/Plain.md".to_owned(), b"- text\n".to_vec()),
                ("pages/Skipped.org".to_owned(), b"* a\n*** c\n".to_vec()),
                ("journals/2000_01_01.md".to_owned(), b"- day\n".to_vec()),
            ]
        };
        let read_only = |view: &WholeGraph, path: &str| {
            let answer = get_page_by_path(PageSource::View(view), PageId::from(path)).unwrap();
            answer.page.expect(path).doc.read_only
        };
        let feed_read_only = |view: &WholeGraph| {
            let page = journal_feed_page(PageSource::View(view), 1, Some(20000102), None, false);
            page.unwrap().pages[0].doc.read_only
        };
        let (editable, _) = WholeGraph::from_files(files(), Vec::new(), true).unwrap();
        assert!(!read_only(&editable, "pages/Plain.md"));
        assert!(!feed_read_only(&editable));
        let plain = get_page(PageSource::View(&editable), "plain", PageKind::Page);
        assert!(!plain.unwrap().expect("by name").doc.read_only);
        assert!(read_only(&editable, "pages/Skipped.org"));

        let (published, _) = WholeGraph::from_files(files(), Vec::new(), false).unwrap();
        assert!(read_only(&published, "pages/Plain.md"));
        assert!(feed_read_only(&published));
        assert!(read_only(&published, "pages/Skipped.org"));
    }
}
