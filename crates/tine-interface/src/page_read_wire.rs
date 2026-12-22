//! Shared command wires for page bodies and the journal feed. Each source
//! selects its own bytes; captured documents have no save revision or live
//! read provenance.

use serde::Serialize;
use tine_index::model::PageDto;
use tine_names::{Day, PageId, PageKind};
use tine_store::store::DayDepth;
use tine_store::Store;
use tine_store::{PageRead, PageReadSource, StoreError, WholeGraph};

use crate::journals::{self, DayProposal, FeedPage};

#[derive(Clone, Copy)]
pub enum PageSource<'a> {
    Live(&'a Store),
    View(&'a WholeGraph),
}

#[derive(Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PageWire {
    pub id: PageId,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional, type = "true"))]
    pub proposed: Option<DayProposal>,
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
    pub fn from_proposal(id: PageId, day: Option<Day>, doc: PageDto) -> Self {
        Self {
            id,
            day: day.map(Day::ordinal),
            proposed: Some(DayProposal(())),
            doc,
        }
    }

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
}

#[derive(Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PagePathAnswer {
    pub page: Option<PageWire>,
    pub source: Option<PageReadSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub journal: Option<JournalDayRead>,
}

#[derive(Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct JournalDayRead {
    day: i64,
    proposed: bool,
    unreadable: Option<(PageId, String)>,
}

/// Read a physical journal day and retain its ordinal through a first edit.
pub fn get_journal_day(source: PageSource<'_>, day: Day) -> Result<PagePathAnswer, StoreError> {
    let (day, page, unreadable) = journals::select_day(source, day, DayDepth::Read)?.into_parts();
    Ok(PagePathAnswer {
        source: None,
        journal: Some(JournalDayRead {
            day: day.ordinal(),
            proposed: page.as_ref().is_some_and(|page| page.proposed.is_some()),
            unreadable,
        }),
        page,
    })
}

/// Resolve and read a name, including aliases: written text when `kind` is
/// `None` (the owner reads it with no kind), else develop's typed request.
/// One owner query and one page read; the live store can reconcile a newly
/// delivered journal.
pub fn get_page(
    source: PageSource<'_>,
    name: &str,
    kind: Option<PageKind>,
) -> Result<Option<PageWire>, StoreError> {
    let address = match kind {
        None => tine_names::written(name),
        Some(PageKind::Page) => tine_names::persisted_page(name),
        Some(PageKind::Journal) => tine_names::persisted_journal(name),
    };
    match source {
        PageSource::Live(store) => Ok(store.page_named(&address)?.map(PageWire::from)),
        PageSource::View(view) => Ok(view
            .resolve(&address)
            .file()
            .cloned()
            .and_then(|id| PageWire::from_view(view, id))),
    }
}

/// Read one exact physical path. Live absence preserves any selected read
/// source. The view needs one indexed lookup and O(page bytes + blocks).
pub fn get_page_by_path(source: PageSource<'_>, id: PageId) -> Result<PagePathAnswer, StoreError> {
    let (page, source) = match source {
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
        PageSource::Live(store) => {
            journals::feed_page_through(store, limit, before, through, include_references)
        }
        PageSource::View(view) => {
            journals::feed_from_index(source, view, limit, before, through, include_references)
        }
    }?;
    let first = feed.pages.first().and_then(|page| page.day);
    if let Some(day) =
        Day::missing_feed_head(feed.as_of_day, first).filter(|_| limit > 0 && before.is_none())
    {
        let as_of = Day::from_ordinal(day)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e.to_string()))?;
        match get_journal_day(source, as_of) {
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
    fn title_round_trip() {
        let files = vec![
            ("logseq/config.edn".to_owned(), br#"{:journal/file-name-format "yyyy-dd-MM" :journal/page-title-format "yyyy-MM-dd"}"#.to_vec()),
            ("journals/2026-02-11.md".to_owned(), b"- November\n".to_vec()),
            ("journals/2026-11-02.md".to_owned(), b"- February\n".to_vec()),
            ("pages/Meeting.md".to_owned(), b"title:: 2026_11_09\n\n- meeting\n".to_vec()),
        ];
        let (view, _) = WholeGraph::from_files(files, Vec::new(), true).unwrap();
        let source = || PageSource::View(&view);
        let day = get_journal_day(source(), Day::from_ordinal(20261102).unwrap()).unwrap();
        assert!(!day.journal.unwrap().proposed);
        let page = day.page.expect("November 2 has a file");
        assert_eq!(page.id.as_str(), "journals/2026-02-11.md");
        assert_eq!(page.doc.blocks[0].raw, "November");
        let day = get_journal_day(source(), Day::from_ordinal(20261109).unwrap()).unwrap();
        assert!(!day.journal.unwrap().proposed);
        let page = day.page.expect("November 9 has a file in pages");
        assert_eq!(page.id.as_str(), "pages/Meeting.md");
        let day = get_journal_day(source(), Day::from_ordinal(20261103).unwrap()).unwrap();
        assert!(day.journal.unwrap().proposed);
        let page = day.page.expect("November 3 has a proposal");
        assert_eq!(page.id.as_str(), "journals/2026-03-11.md");
    }

    #[test]
    fn wire_substitutes_day() {
        use std::fs;

        for after in ["title:: 2026-11-10\n\n- retitled\n", "- no date\n"] {
            for feed in [false, true] {
                let root = tempfile::tempdir().unwrap();
                fs::create_dir(root.path().join("pages")).unwrap();
                let path = root.path().join("pages/Notes.md");
                fs::write(&path, "title:: 2026-11-09\n\n- original\n").unwrap();
                let store = Store::open(root.path(), Default::default()).unwrap().0;
                store.stop_watcher_for_tests();
                store.whole_graph().unwrap();
                fs::write(&path, after).unwrap();

                let day = Day::from_ordinal(20261109).unwrap();
                let source = PageSource::Live(&store);
                if feed {
                    let answer = journal_feed_page(source, 2, Some(20261110), None, true).unwrap();
                    assert!(answer.pages.is_empty());
                } else {
                    let answer = get_journal_day(source, day).unwrap();
                    assert!(answer.page.is_none());
                    assert!(!answer.journal.unwrap().proposed);
                }
                let actual = get_page_by_path(source, PageId::from("pages/Notes.md"))
                    .unwrap()
                    .page
                    .unwrap();
                assert_eq!(actual.day, after.starts_with("title::").then_some(20261110));
                assert_eq!(fs::read_to_string(path).unwrap(), after);
                store.close();
            }
        }
    }

    #[test]
    fn virtual_on_missing() {
        use std::fs;

        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("journals")).unwrap();
        fs::create_dir(root.path().join("pages")).unwrap();
        let missing = root.path().join("journals/2026_11_09.md");
        let alternate = root.path().join("pages/2026-11-09.md");
        fs::write(&missing, "- indexed claimant\n").unwrap();
        fs::write(root.path().join("pages/Plan.md"), "- [[2026-11-09]]\n").unwrap();
        let store = Store::open(root.path(), Default::default()).unwrap().0;
        store.stop_watcher_for_tests();
        store.whole_graph().unwrap();
        fs::remove_file(&missing).unwrap();
        fs::write(&alternate, "- delivered alternate\n").unwrap();

        let source = PageSource::Live(&store);
        let answer = get_journal_day(source, Day::from_ordinal(20261109).unwrap()).unwrap();
        assert!(answer.page.is_none());
        assert!(!answer.journal.unwrap().proposed);
        let feed = journal_feed_page(source, 2, Some(20261110), None, true).unwrap();
        assert!(feed.pages.is_empty());
        assert!(!missing.exists());
        assert_eq!(
            fs::read_to_string(alternate).unwrap(),
            "- delivered alternate\n"
        );
        store.close();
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
        let plain = get_page(PageSource::View(&editable), "plain", Some(PageKind::Page));
        assert!(!plain.unwrap().expect("by name").doc.read_only);
        assert!(read_only(&editable, "pages/Skipped.org"));

        let (published, _) = WholeGraph::from_files(files(), Vec::new(), false).unwrap();
        assert!(read_only(&published, "pages/Plain.md"));
        assert!(feed_read_only(&published));
        assert!(read_only(&published, "pages/Skipped.org"));
    }
}
