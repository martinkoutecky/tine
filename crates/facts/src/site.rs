//! A plain website (chapter 15): a first page, one file for each page that is published, and lists of them. Nothing in it runs, and
//! all of it is drawn from a `View`, so what isn't published isn't known here. Who writes it gets the files one after the other.
use crate::html::escape;
use crate::material::{Gathering, Material, Seen};
use crate::print::{PrintBuilder, PrintLabels, PrintPage};
use crate::publication::{Publication, View};
use crate::query::Clock;
use crate::walk::Stop;
use crate::{Found, Lists, Question, ask};
use page::{Answer, Filters, GivenId, Snapshot, name_key};
use rules::{BlockId, Page, PageId};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write;

/// What there is to read beside the pages, from `words/en`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteWords {
    pub print: PrintLabels,
    pub favourites: String,
    pub journals: String,
    pub pages: String,
    pub links_back: String,
    /// Above the query by which the pages were found.
    pub query: String,
    /// In the place of a page that brings in too much to be drawn.
    pub too_large: String,
    /// In the place of a query that the live site can't ask without telling something that the plain page doesn't.
    pub answer_there: String,
    /// Leads from each plain page to the same place in the live site.
    pub live: String,
    /// In the live site until it is there, which may be never, and the link to the plain pages behind it.
    pub live_waits: String,
    pub plain: String,
}

/// What becomes of a file that lies beside the notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attachment {
    /// It lies in the site.
    Copied,
    /// It stands in the page itself, as this address. So it is with pictures that could run something if they were opened alone.
    Drawn(String),
    Missing,
}

/// Tells of files in the graph's folder; each is asked for once.
pub trait Attachments {
    fn of(&self, file: &str) -> Attachment;
}

/// What he who publishes has to know, and has to do still.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    /// To be copied: where each lies in the graph, and where in the site.
    pub attachments: Vec<(String, String)>,
    /// The pages lead to them, and they are not there.
    pub missing: Vec<String>,
    /// Pages that bring in too much, and so have no text in the site.
    pub too_large: Vec<String>,
    /// The same again, for a program.
    pub material: Material,
    /// The site needs what `FORMULAS` holds.
    pub has_formulas: bool,
}

pub struct Site<'a> {
    pub publication: &'a Publication,
    /// What the site is called.
    pub name: &'a str,
    pub clock: Clock,
    pub words: &'a SiteWords,
    pub comments: bool,
    /// The query by which the pages were found, if its readers are to see it.
    pub query: Option<&'a str>,
    /// There is one of his own beside ours.
    pub has_own_style: bool,
    /// The page of the live site, from the top, if there is one.
    pub live: Option<&'a str>,
}

pub const STYLE: &str = "style.css";
pub const OWN_STYLE: &str = "export.css";
const FIRST: &str = "index.html";
const JOURNALS: &str = "journals.html";
const PAGES: &str = "pages.html";
/// No script (`file`), whatever a browser might find in a page; nor may one page stand in another, or send something anywhere.
const ONLY_TO_READ: &str = "object-src 'none'; frame-src 'none'; base-uri 'none'; form-action 'none'";

/// The one script of the plain pages, in those with formulas: it draws them with what lies in this folder of the site.
/// A browser runs it by its hash alone, and lets it bring in that; where none runs, one reads the TeX.
pub const FORMULAS: &str = "live/formulas/";
const DRAWS_FORMULAS: &str = include_str!("formulas.js");
/// As `html.rs` writes it, and no text of a page can.
const HAS_FORMULA: &str = "class=\"formula\" data-tex=\"";
const ITS_HASH: &str = "sha256-d3QEkyFzxoT5woWB+/3hCOa0FXi7bEKWc3cn4qt5eIU=";

/// Where things are in the site, as seen from one of its files.
pub(crate) struct Addresses<'a> {
    /// The way to the top, with its slash.
    up: &'static str,
    files: &'a HashMap<PageId, String>,
    attached: &'a RefCell<Gathered>,
    attachments: &'a dyn Attachments,
    /// The ways into the site, the same on every page.
    nav: String,
}

#[derive(Default)]
struct Gathered {
    names: Names,
    /// What the page that is being drawn shows of each of its own blocks.
    rows: HashMap<BlockId, Seen>,
    known: BTreeMap<String, Attached>,
}

/// Where a file beside the notes is found; from the top of the site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Attached {
    At(String),
    /// It has no file there; `way` is where a program finds it that has no page to read it from.
    Drawn {
        address: String,
        way: String,
    },
    Missing,
}

impl Addresses<'_> {
    /// `None`: no page of the site is called so.
    pub(crate) fn of_name(&self, graph: &Snapshot, name: &str) -> Option<String> {
        let Answer::Is(Some(page)) = graph.directory.page_named(name) else { return None };
        self.of_page(page)
    }

    fn of_page(&self, page: PageId) -> Option<String> {
        Some(self.up.to_owned() + &in_address(self.files.get(&page)?))
    }

    pub(crate) fn of_block(&self, graph: &Snapshot, id: &GivenId) -> Option<String> {
        let Answer::Is(Some((page, block))) = graph.directory.who_has(id, &graph.pages) else { return None };
        let row = graph.pages.get(page)?;
        let sign = sign_of(graph, row, row.position(block)?);
        Some(format!("{}#{}", self.of_page(page)?, in_address(&sign)))
    }

    pub(crate) fn of_file(&self, file: &str) -> Attached {
        let mut attached = self.attached.borrow_mut();
        let Gathered { names, known, .. } = &mut *attached;
        let name = file.rsplit('/').next().unwrap_or(file);
        let mut way = |name: &str| names.new_one("assets", name);
        let found = known.entry(file.to_owned()).or_insert_with(|| match self.attachments.of(file) {
            Attachment::Copied => Attached::At(way(name)),
            // who reads the plain page learns no name of it
            Attachment::Drawn(address) => Attached::Drawn {
                address,
                way: way(&format!("drawing.{}", name.rsplit('.').next().unwrap_or_default())),
            },
            Attachment::Missing => Attached::Missing,
        });
        self.as_seen(found)
    }

    /// Only what a plain page has asked for already; asking here brings no file into the site.
    pub(crate) fn of_known(&self, file: &str) -> Attached {
        self.attached.borrow().known.get(file).map_or(Attached::Missing, |found| self.as_seen(found))
    }

    fn as_seen(&self, found: &Attached) -> Attached {
        match found {
            Attached::At(way) => Attached::At(self.up.to_owned() + &in_address(way)),
            Attached::Drawn { address, way } => {
                Attached::Drawn { address: address.clone(), way: self.up.to_owned() + &in_address(way) }
            }
            Attached::Missing => Attached::Missing,
        }
    }

    pub(crate) fn drew(&self, block: BlockId, html: &str) {
        self.attached.borrow_mut().rows.entry(block).or_default().read(html);
    }
    /// Since it was asked last.
    pub(crate) fn rows_drawn(&self) -> HashMap<BlockId, Seen> {
        std::mem::take(&mut self.attached.borrow_mut().rows)
    }
}

/// By what a block is found on its page: its `id::` if links to that lead here, else the place where it stands.
pub fn sign_of(graph: &Snapshot, page: &Page, at: usize) -> String {
    let block = &page.row()[at];
    let given = page::meaning(block, page.kind()).id().filter(GivenId::is_usual);
    let leads_here = |id: &GivenId| graph.directory.who_has(id, &graph.pages) == Answer::Is(Some((page.id, block.id)));
    given.filter(leads_here).map_or_else(|| format!("b{at}"), |id| id.as_written().to_owned())
}

/// The addresses of all files beside the notes to which this page leads, or that it shows.
fn files_shown(html: &str, shown: &mut HashSet<String>) {
    for (at, _) in html.match_indices("assets/") {
        let before = html[..at].trim_end_matches("../");
        if before.ends_with("href=\"") || before.ends_with("src=\"") {
            let way = html[at..].split(['"', '#']).next().unwrap_or_default();
            shown.insert(way.to_owned());
        }
    }
}

/// As part of an address; slashes stay.
pub(crate) fn in_address(way: &str) -> String {
    let mut address = String::new();
    for byte in way.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => address.push(byte.into()),
            _ => _ = write!(address, "%{byte:02X}"),
        }
    }
    address
}

/// Names of files that every system and every host can have, no two alike in a folder, also where case doesn't count.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    fn new_one(&mut self, folder: &str, wanted: &str) -> String {
        let (stem, ending) = wanted.rsplit_once('.').unwrap_or((wanted, ""));
        let (stem, ending) = (plain(stem), plain(ending));
        let ending = if ending.is_empty() { ending } else { format!(".{ending}") };
        let way = |n: usize| match n {
            1 => format!("{folder}/{stem}{ending}"),
            _ => format!("{folder}/{stem}-{n}{ending}"),
        };
        let free = (1..).map(way).find(|way| self.0.insert(name_key(way)));
        free.expect("there is always another number")
    }
}

fn plain(name: &str) -> String {
    /// In bytes; most systems allow 255, and a number and an ending come to it.
    const LONGEST: usize = 180;
    /// Windows has no files of these names.
    const DEVICES: [&str; 6] = ["con", "prn", "aux", "nul", "com", "lpt"];
    let is_odd = |c: char| c.is_control() || "<>:\"/\\|?*%#".contains(c);
    let mut plain = String::new();
    for c in name.chars().map(|c| if is_odd(c) { '-' } else { c }) {
        if plain.len() + c.len_utf8() > LONGEST {
            break;
        }
        plain.push(c);
    }
    let plain = plain.trim_matches([' ', '.']);
    let without_number = plain.trim_end_matches(|c: char| c.is_ascii_digit()).to_ascii_lowercase();
    if DEVICES.contains(&&*without_number) { format!("{plain}-") } else { plain.to_owned() }
}

impl Publication {
    /// Where each of its pages lies in the site, in their order.
    pub fn ways(&self) -> impl Iterator<Item = String> {
        let mut names = Names::default();
        let name = |name: &str| if name.trim().is_empty() { "page".to_owned() } else { name.replace('.', "-") };
        self.pages.iter().map(move |(_, called)| names.new_one("pages", &(name(called) + ".html")))
    }
}

impl Site<'_> {
    /// `put` gets each file with its way in the site, and can stop it all.
    pub fn draw<E>(
        &self,
        attachments: &dyn Attachments,
        put: &mut dyn FnMut(&str, String) -> Result<(), E>,
    ) -> Result<Drawn, E> {
        let View(graph) = &self.publication.view;
        let pages = &self.publication.pages;
        // what is brought in as words alone was asked for its files as well, and shows none
        let mut shown = HashSet::new();
        let mut put = |way: &str, text: String| {
            files_shown(&text, &mut shown);
            put(way, text)
        };
        let files: HashMap<PageId, String> = pages.iter().map(|(page, _)| *page).zip(self.publication.ways()).collect();
        let attached = RefCell::default();
        let (days, others): (Vec<_>, Vec<_>) =
            pages.iter().partition(|(page, _)| graph.directory.day_of(*page).is_some());
        let seen_from = |up| {
            let mut addresses = Addresses { up, files: &files, attached: &attached, attachments, nav: String::new() };
            addresses.nav = self.nav(!days.is_empty(), !others.is_empty(), &addresses);
            addresses
        };
        let (top, below) = (seen_from(""), seen_from("../"));
        let mut lists = Lists::default();
        // the pages are drawn without being asked for, and queries may stand in them
        let nobody_stops = &Stop::when_all(std::iter::empty());
        lists.follow(graph, nobody_stops);
        lists.follow_heads(graph, nobody_stops, &mut |_| ());
        let (mut too_large, mut has_formulas) = (Vec::new(), false);
        let mut gathering = Gathering::new(graph, &below);

        for (id, called) in pages {
            let page = graph.pages.get(*id).expect("it is published");
            let text = self.page(page, &mut lists, &below);
            gathering.page(page, called, &files[id], text.as_deref());
            has_formulas |= text.as_ref().is_some_and(|text| text.contains(HAS_FORMULA));
            if text.is_none() {
                too_large.push(called.clone());
            }
            put(&files[id], self.file(called, &files[id], &below, &text.unwrap_or_else(|| self.not_drawn(called))))?;
        }
        if !days.is_empty() {
            put(
                JOURNALS,
                self.file(&self.words.journals, JOURNALS, &top, &self.list(&self.words.journals, &days, &top)),
            )?;
        }
        if !others.is_empty() {
            put(PAGES, self.file(&self.words.pages, PAGES, &top, &self.list(&self.words.pages, &others, &top)))?;
        }
        let home = self.publication.home.and_then(|home| graph.pages.get(home));
        // of one page alone there is no list to choose from
        let home = home.or_else(|| if let [(one, _)] = &pages[..] { graph.pages.get(*one) } else { None });
        let first = home.and_then(|home| self.page(home, &mut lists, &top)).unwrap_or_else(|| {
            let lists = [(&self.words.journals, &days), (&self.words.pages, &others)];
            lists
                .iter()
                .filter(|(_, those)| !those.is_empty())
                .map(|(title, those)| self.list(title, those, &top))
                .collect()
        });
        put(FIRST, self.file("", "", &top, &(self.asked() + &first)))?;

        let (mut material, drawings) = gathering.finish(!days.is_empty(), &self.words.answer_there);
        let place = |page: &PageId| pages.iter().position(|(one, _)| one == page);
        material.home = self.publication.home.as_ref().and_then(place);
        material.favourites = self.publication.favourites.iter().filter_map(place).collect();
        let mut drawn = Drawn { too_large, material, has_formulas, ..Drawn::default() };
        for (file, attached) in attached.into_inner().known {
            match attached {
                Attached::At(way) if !shown.contains(&in_address(&way)) => {}
                Attached::At(way) => {
                    drawn.material.files.insert(way.clone(), None);
                    drawn.attachments.push((file, way));
                }
                Attached::Missing => drawn.missing.push(file),
                Attached::Drawn { address, way } => {
                    if drawings.contains(&way) {
                        drawn.material.files.insert(way, Some(address));
                    }
                }
            }
        }
        Ok(drawn)
    }

    /// With what links to it. `None`: it brings in too much.
    fn page(&self, page: &Page, lists: &mut Lists, addresses: &Addresses<'_>) -> Option<String> {
        let View(graph) = &self.publication.view;
        let called = graph.directory.name_of(page.id).unwrap_or(&page.name).to_owned();
        let all = Question::LinksTo { page: called.clone(), words: String::new(), filters: Some(Filters::default()) };
        let linking = match ask(graph, self.clock, lists, &all, usize::MAX).rows {
            Found::Blocks(sections) => sections,
            _ => vec![],
        };
        let options = PrintPage {
            name: called,
            page: Some(page.id),
            expand_folded: true,
            comments: self.comments,
            short_names: false,
            shows_arrows: true,
            document_mode: false,
            labels: self.words.print.clone(),
        };
        let builder = || PrintBuilder::new(&options, graph, self.clock, lists, Some(addresses));
        let mut text = builder().page_of_site(page)?;
        if let Some(links) = builder().links_back(linking) {
            let title = escape(&self.words.links_back, false);
            _ = write!(text, "<section class=\"links-back\">\n<h2>{title}</h2>\n{links}</section>\n");
        }
        Some(text)
    }

    fn asked(&self) -> String {
        self.query.map_or_else(String::new, |query| {
            let (title, query) = (escape(&self.words.query, false), escape(query, false));
            format!(
                "<section class=\"asked\">\n<h2>{title}</h2>\n<pre class=\"code-block\">{query}</pre>\n</section>\n"
            )
        })
    }

    fn not_drawn(&self, called: &str) -> String {
        let (called, why) = (escape(called, false), escape(&self.words.too_large, false));
        format!("<h1 dir=\"auto\">{called}</h1>\n<p class=\"hint\">{why}</p>\n")
    }

    fn list(&self, title: &str, pages: &[&(PageId, String)], addresses: &Addresses<'_>) -> String {
        let mut list = format!("<h1>{}</h1>\n<ul class=\"pages\">\n", escape(title, false));
        for (page, called) in pages {
            list.push_str(&entry(*page, called, addresses));
        }
        list + "</ul>\n"
    }

    fn nav(&self, has_days: bool, has_others: bool, addresses: &Addresses<'_>) -> String {
        let View(graph) = &self.publication.view;
        let up = addresses.up;
        let mut nav = format!("<a class=\"name\" href=\"{up}{FIRST}\">{}</a>\n", escape(self.name, false));
        let lists = [(has_days, JOURNALS, &self.words.journals), (has_others, PAGES, &self.words.pages)];
        for (_, file, words) in lists.into_iter().filter(|(is_there, ..)| *is_there) {
            _ = writeln!(nav, "<a href=\"{up}{file}\">{}</a>", escape(words, false));
        }
        if !self.publication.favourites.is_empty() {
            _ = write!(nav, "<h2>{}</h2>\n<ul>\n", escape(&self.words.favourites, false));
            for page in &self.publication.favourites {
                nav.push_str(&entry(*page, graph.directory.name_of(*page).unwrap_or_default(), addresses));
            }
            nav.push_str("</ul>\n");
        }
        nav
    }

    /// The live site's page, as the window's build has made it, with the words of this site.
    pub fn live_page(&self, made: &str) -> String {
        let words = [("{title}", self.name), ("{waits}", &self.words.live_waits), ("{plain}", &self.words.plain)];
        words.iter().fold(made.to_owned(), |page, (place, words)| page.replacen(place, &escape(words, false), 1))
    }

    /// A whole file. `title` and `way`: nothing for the first page, which is called as the site.
    fn file(&self, title: &str, way: &str, addresses: &Addresses<'_>, text: &str) -> String {
        let site = escape(self.name, false);
        let Addresses { up, nav, .. } = addresses;
        let title = if title.is_empty() { site } else { format!("{} – {site}", escape(title, false)) };
        let live = self.live.map_or_else(String::new, |live| {
            let words = escape(&self.words.live, false);
            format!("<a class=\"live\" href=\"{up}{live}#{}\">{words}</a>\n", in_address(way))
        });
        let (runs, formulas) = if self.live.is_some() && text.contains(HAS_FORMULA) {
            let script = format!("<script data-from=\"{up}{FORMULAS}\">{DRAWS_FORMULAS}</script>\n");
            (format!("'{ITS_HASH}' 'strict-dynamic'"), script)
        } else {
            ("'none'".to_owned(), String::new())
        };
        // the last, so that it can change whatever ours says
        let own = if self.has_own_style {
            format!("<link rel=\"stylesheet\" href=\"{up}{OWN_STYLE}\">\n")
        } else {
            String::new()
        };
        format!(
            "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
             <meta http-equiv=\"Content-Security-Policy\" content=\"script-src {runs}; {ONLY_TO_READ}\">\n\
             <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
             <title>{title}</title>\n<link rel=\"stylesheet\" href=\"{up}{STYLE}\">\n{own}</head>\n\
             <body class=\"print-sheet site\">\n<nav>\n{nav}{live}</nav>\n<main>\n{text}</main>\n{formulas}</body>\n</html>\n"
        )
    }
}

fn entry(page: PageId, called: &str, addresses: &Addresses<'_>) -> String {
    let to = escape(&addresses.of_page(page).unwrap_or_default(), true);
    format!("<li dir=\"auto\"><a class=\"page\" href=\"{to}\">{}</a></li>\n", escape(called, false))
}
