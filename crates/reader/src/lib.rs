//! The core of a published site (chapter 15, N11), in a worker of the reader's browser: it holds the published pages and answers
//! the window as the app does (`FromWindow`, `ToWindow` in `doors`). Nobody writes here, so nothing changes while it runs.
use acts::{Answers, Hello, News, PageNews, Reason, Refused, Sender};
use facts::{AddressKind, Answer, Asked, Clock, Found, Lists, Material, Question, address_kind, answer, sign_of};
use page::{Directory, GivenId, Kept, ReadOnly, Settings, Snapshot, attachment, card_of, name_key, on_page};
use rules::{Block, BlockId, FileOf, Kind, Page, PageId, Pages, Stamps};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

#[cfg(target_arch = "wasm32")]
mod worker;

/// Of what a window says, all that has an answer here. Everything else is for a computer with the notes on it.
#[derive(Debug, Deserialize)]
pub enum Said {
    PageOf(String),
    NameOf(PageId),
    PageOfBlock(GivenId),
    Listen(Vec<PageId>),
    Ask {
        number: u64,
        question: Box<Question>,
        most: usize,
        instead_of: Option<u64>,
    },
    AskedNoMore(u64),
    DoAnswersStand(u64),
    FileShown(String),
    OpenAddress {
        address: String,
    },
    Submit {
        number: u64,
    },
    /// By the site's own page: where such an address of a plain page leads, and which address this place has there.
    Seek {
        way: String,
        sign: String,
    },
    AddressOf {
        page: String,
        block: Option<BlockId>,
    },
}

/// What a window is told, called as in `doors::ToWindow`.
#[derive(Debug, Serialize)]
pub enum Tells {
    News(News),
    Near(String),
    NearPage {
        page: PageId,
        news: String,
    },
    Answer {
        number: u64,
        answer: Option<Answer>,
    },
    AnswersStand(u64),
    File {
        file: String,
        version: Option<String>,
    },
    NotOpened(String),
    AllRead,
    /// For the page itself: this address, or a file of the site, is to be opened beside it.
    Opens(String),
    /// Nothing: no page lies there.
    Leads(Option<(String, Option<BlockId>)>),
    Address {
        way: String,
        sign: Option<String>,
    },
}

/// There is one window.
const SENDER: Sender = Sender { log: 0, count: 1 };

pub struct Reader {
    graph: Snapshot,
    /// Names that lead to no page: one sees an empty one, and no question finds it. By their keys.
    nowhere: BTreeMap<String, Arc<Page>>,
    files: BTreeMap<String, Option<String>>,
    /// Where each page lies among the plain ones.
    ways: BTreeMap<PageId, String>,
    lists: Lists,
    /// With how many rows are wanted: of names all are sought, as some are left out then.
    asked: BTreeMap<u64, (Asked, usize)>,
    stamps: Stamps,
    clock: fn() -> Clock,
}

impl Reader {
    pub fn new(material: Material, clock: fn() -> Clock) -> Self {
        let Material { settings, home, favourites, pages: given, files } = material;
        let called = |place: usize| given.get(place).map(|page| page.name.clone());
        let settings = Settings {
            home: home.and_then(called),
            favorites: favourites.into_iter().filter_map(called).map(Kept::Page).collect(),
            ..settings.into_settings()
        };
        let (mut directory, mut pages, mut stamps) = (Directory::new(&settings), Pages::default(), Stamps::of(0));
        let mut ways = BTreeMap::new();
        for page in given {
            let id = PageId(stamps.take(1).first);
            let rows = page.rows.into_iter().map(|(depth, text)| {
                let block = stamps.block();
                let first = stamps.take(text.len()).first;
                Arc::new(Block::new(block, depth, text, first))
            });
            let (kind, ending) = if page.is_org { (Kind::Org, "org") } else { (Kind::Markdown, "md") };
            let way = page.way;
            let file = format!("{}.{ending}", way.strip_suffix(".html").unwrap_or(&way));
            let page = Page::of(
                id,
                page.name,
                FileOf::from(file.as_str()),
                on_page(&rows.collect::<Vec<_>>(), kind, page::Quiet::USUAL),
            );
            directory.read(&page, card_of(&page));
            pages.put(Arc::new(page));
            ways.insert(id, way);
        }
        let graph = Snapshot {
            revision: 1,
            pages,
            directory: Arc::new(directory),
            settings: Arc::new(settings),
            settings_broken: false,
            reading: false,
            not_read: vec![],
        };
        let (nowhere, lists, asked) = Default::default();
        Reader { graph, nowhere, files, ways, lists, asked, stamps, clock }
    }

    pub fn hello(&self) -> Hello {
        Hello { sender: SENDER, writer: 1, settings: Settings::clone(&self.graph.settings), renames: 0 }
    }

    /// Questions of one call are answered together, as they share their walks.
    pub fn hear(&mut self, said: Vec<Said>, tell: &mut dyn FnMut(Tells)) {
        let (mut new, mut stand) = (vec![], vec![]);
        for one in said {
            match one {
                Said::PageOf(name) => {
                    let page = self.page_named(&name);
                    tell(Tells::News(News::Named { name, page }));
                }
                Said::NameOf(page) => {
                    let name = self.page(page).map(|page| page.name.clone()).unwrap_or_default();
                    tell(Tells::News(News::Named { name, page }));
                }
                Said::PageOfBlock(id) => {
                    let at = match self.graph.directory.who_has(&id, &self.graph.pages) {
                        page::Answer::Is(at) => at,
                        page::Answer::NotYet => None,
                    };
                    tell(Tells::News(News::BlockIs { id, at }));
                }
                Said::Listen(pages) => pages.into_iter().filter_map(|id| self.page(id)).for_each(|page| {
                    let (id, page) = (page.id, page.clone());
                    let news = PageNews { revision: 1, page, read_only: Some(ReadOnly::Published), unread: false };
                    tell(Tells::NearPage { page: id, news: as_json(&News::Page(news)) });
                }),
                Said::Ask { number, question, most, instead_of } => {
                    let before = instead_of.and_then(|old| self.asked.remove(&old));
                    let mut asked = match before.or_else(|| self.asked.remove(&number)) {
                        Some((mut asked, _)) if asked.question().same_source(&question) => {
                            asked.retarget(*question);
                            asked.is_told_anew();
                            asked
                        }
                        _ => Asked::new(*question, most),
                    };
                    let is_cut_here = matches!(asked.question(), Question::Names { .. } | Question::Pages { .. });
                    asked.most = if is_cut_here { usize::MAX } else { most };
                    self.asked.insert(number, (asked, most));
                    new.push(number);
                }
                Said::AskedNoMore(number) => drop(self.asked.remove(&number)),
                Said::DoAnswersStand(number) => stand.push(number),
                Said::FileShown(file) => {
                    // one that is drawn in the plain pages is no file here
                    let version = self.files.get(&file).map(|drawn| drawn.clone().unwrap_or_default());
                    tell(Tells::File { file, version });
                }
                Said::OpenAddress { address } => tell(match address_kind(&address) {
                    AddressKind::WebOrMail => Tells::Opens(address),
                    _ if self.has_file(&address) => Tells::Opens(attachment(&address).unwrap_or_default().0),
                    AddressKind::Other | AddressKind::Refused => Tells::NotOpened(address),
                }),
                Said::Seek { way, sign } => tell(Tells::Leads(self.sought(&way, &sign))),
                Said::AddressOf { page, block } => {
                    if let Some((way, sign)) = self.address_of(&page, block) {
                        tell(Tells::Address { way, sign });
                    }
                }
                // else the window asks again and again what became of it
                Said::Submit { number } => {
                    let answers = Answers::Wish { sender: SENDER, number };
                    tell(Tells::Near(as_json(&News::Refused(Refused { answers, reason: Reason::CalledOff }))));
                }
            }
        }
        let asked = self.asked.iter_mut().filter(|(number, _)| new.contains(number));
        let (numbers, mut asked): (Vec<_>, Vec<_>) =
            asked.map(|(number, (asked, most))| ((*number, *most), asked)).unzip();
        let (graph, clock) = (&self.graph, (self.clock)());
        let is_cut: Vec<_> = asked.iter().map(|one| one.most == usize::MAX).collect();
        answer(graph, clock, &mut self.lists, &mut asked, |i, mut answer| {
            let (number, most) = numbers[i];
            // a name that only links say leads nowhere, and is not offered
            if let Found::Names(names) = &mut answer.rows
                && is_cut[i]
            {
                names.retain(|name| name.page.is_some());
                answer.more = names.len().saturating_sub(most);
                names.truncate(most);
            }
            tell(Tells::Answer { number, answer: Some(answer) });
        });
        stand.into_iter().for_each(|number| tell(Tells::AnswersStand(number)));
    }

    /// A PDF, or whatever lies in the site as it is; a drawing that only stands in a page does not.
    fn has_file(&self, address: &str) -> bool {
        attachment(address).is_some_and(|(file, _)| self.files.get(&file).is_some_and(Option::is_none))
    }
    fn sought(&self, way: &str, sign: &str) -> Option<(String, Option<BlockId>)> {
        let (id, _) = self.ways.iter().find(|(_, one)| *one == way)?;
        let page = self.graph.pages.get(*id)?;
        let has_sign = |at: &usize| sign_of(&self.graph, page, *at) == sign;
        let at = if sign.is_empty() { None } else { (0..page.row().len()).find(has_sign) };
        Some((page.name.clone(), at.map(|at| page.row()[at].id)))
    }
    fn address_of(&self, name: &str, block: Option<BlockId>) -> Option<(String, Option<String>)> {
        let page::Answer::Is(Some(id)) = self.graph.directory.page_named(name) else { return None };
        let page = self.graph.pages.get(id)?;
        let sign = block.and_then(|block| page.position(block)).map(|at| sign_of(&self.graph, page, at));
        Some((self.ways.get(&id)?.clone(), sign))
    }

    fn page(&self, id: PageId) -> Option<&Arc<Page>> {
        self.graph.pages.get(id).or_else(|| self.nowhere.values().find(|page| page.id == id))
    }

    fn page_named(&mut self, name: &str) -> PageId {
        if let page::Answer::Is(Some(page)) = self.graph.directory.page_named(name) {
            return page;
        }
        let stamps = &mut self.stamps;
        let page = self.nowhere.entry(name_key(name)).or_insert_with(|| {
            let id = PageId(stamps.take(1).first);
            Arc::new(Page::new(id, name.to_owned(), Kind::Markdown, stamps.block()))
        });
        page.id
    }
}

fn as_json(what: &impl Serialize) -> String {
    serde_json::to_string(what).expect("it can be written as JSON")
}
