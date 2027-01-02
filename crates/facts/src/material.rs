//! What the live site is made of (chapter 15): of each block what the plain page shows of it, and nothing else. The rule is by what
//! may go: a word goes if the plain page drew it for the same block, a hidden line if it is of a kind that is known here and says
//! nothing that isn't seen, a query if whatever it names can be read somewhere in the site. Everything else, whatever it is, stays at home.
use crate::brought::{Inner, brought};
use crate::own_html::harmless;
use crate::site::{Addresses, Attached, in_address};
use crate::take::{AddressKind, address_kind};
use page::{
    Answer, GivenId, MarkKind, Property, PropertyLinks, PropertyName, Settings, Size, SlotKind, Snapshot, Source,
    attachment, in_file, key_words_in, meaning, paint_with, slots, words_in, written_html,
};
use rules::{Block, Kind, Page};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Material {
    pub settings: OfSettings,
    /// By their places in `pages`.
    pub home: Option<usize>,
    pub favourites: Vec<usize>,
    pub pages: Vec<MaterialPage>,
    /// Its files, from the top of the site; with a drawing that is no file there, as the plain pages have it.
    pub files: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaterialPage {
    pub name: String,
    /// The plain page; but for its ending also what the reader takes for the page's file.
    pub way: String,
    pub is_org: bool,
    /// Each block with its depth, first what stands before them.
    pub rows: Vec<(u16, String)>,
}

/// Those of the settings by which a reader sees what the writer does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OfSettings {
    day_title: String,
    later_now: bool,
    title_collapse: bool,
    references_fold_from: usize,
    references_levels: usize,
    first_weekday: u8,
    journals: bool,
    dated_with_today: bool,
    days_ahead: usize,
    properties: PropertyLinks,
}

impl OfSettings {
    /// `has_days`: else nobody sees how he writes them.
    fn of(settings: &Settings, has_days: bool, is_seen: &dyn Fn(&PropertyName) -> bool) -> Self {
        let names = |all: &[PropertyName]| all.iter().filter(|name| is_seen(name)).cloned().collect();
        let Settings { properties, .. } = settings;
        OfSettings {
            day_title: if has_days { settings.day_title.clone() } else { Settings::default().day_title },
            later_now: settings.later_now,
            title_collapse: settings.title_collapse,
            references_fold_from: settings.references_fold_from,
            references_levels: settings.references_levels,
            first_weekday: settings.first_weekday,
            journals: settings.journals,
            dated_with_today: settings.dated_with_today,
            days_ahead: settings.days_ahead,
            properties: PropertyLinks {
                by_name: properties.by_name,
                not_by_name: names(&properties.not_by_name),
                lists: names(&properties.lists),
                without_links: names(&properties.without_links),
            },
        }
    }

    pub fn into_settings(self) -> Settings {
        Settings {
            day_title: self.day_title,
            later_now: self.later_now,
            title_collapse: self.title_collapse,
            references_fold_from: self.references_fold_from,
            references_levels: self.references_levels,
            first_weekday: self.first_weekday,
            journals: self.journals,
            dated_with_today: self.dated_with_today,
            days_ahead: self.days_ahead,
            properties: self.properties,
            ..Settings::default()
        }
    }
}

impl Default for OfSettings {
    fn default() -> Self {
        OfSettings::of(&Settings::default(), false, &|_| true)
    }
}

/// Signs of the markup and values of Tine's own that are words: they say nothing of who wrote them.
const SIGNS: &str = "begin end src quote note tip important caution warning pinned center verse example export query embed \
    namespace cloze renderer page block ref todo doing done now later waiting wait canceled cancelled in progress scheduled \
    deadline closed width height true false number properties html calc title asc desc table board list grid cards excerpts \
    pages blocks count sum average min max median checked unchecked ltr rtl auto";
/// Languages of code: the plain page doesn't name them, but draws by them.
const LANGUAGES: &str = "bash c clojure cpp cs csharp css diff dockerfile elixir go graphql haskell html java javascript js json \
    jsx julia kotlin latex less lisp lua make makefile markdown mermaid nix ocaml org perl php plain powershell python py r \
    ruby rust sass scala scheme scss sh shell sql svelte swift tex text toml ts tsx typescript vue xml yaml yml zig";
fn is_among(words: &str, word: &str) -> bool {
    words.split_ascii_whitespace().any(|one| one.eq_ignore_ascii_case(word))
}

/// The places of its words, letters and digits in a row.
const ESCAPED: [(&str, &str); 7] =
    [("&#10;", "\n"), ("&#9;", "\t"), ("&quot;", "\""), ("&#39;", "'"), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")];

fn hash_of(said: &(&str, &str)) -> u64 {
    let mut hasher = DefaultHasher::new();
    said.hash(&mut hasher);
    hasher.finish()
}

/// The words that a reader finds in a piece of a plain page: in its text, and in what its elements say, but for how they look.
#[derive(Clone, Debug, Default)]
pub(crate) struct Seen {
    words: HashSet<String>,
    /// Those in what its elements say of how they look.
    looks: HashSet<String>,
    /// What its elements say, `name="value`, by its hash, as a drawing is long.
    elements: HashSet<u64>,
}

impl Seen {
    pub(crate) fn read(&mut self, html: &str) {
        let mut rest = html;
        while let Some(at) = rest.find('<') {
            self.say(&rest[..at]);
            // in what was written by `html.rs`, a `>` in an element is always its end
            let (element, behind) = rest[at..].split_once('>').unwrap_or((&rest[at..], ""));
            let mut said = element.split('"');
            while let (Some(name), Some(value)) = (said.next(), said.next()) {
                let name = name.rsplit(' ').next().unwrap_or_default();
                self.elements.insert(hash_of(&(name, value)));
                match name {
                    _ if value.starts_with("data:") => {}
                    "href=" | "src=" | "alt=" | "title=" | "data-tex=" => self.say(value),
                    "id=" if GivenId::from(value).is_usual() => self.say(value),
                    "class=" => {}
                    _ => self.looks.extend(words_in(value).map(|word| value[word].to_owned())),
                }
            }
            rest = behind;
        }
        self.say(rest);
    }

    /// Of an address also what it is written for.
    fn say(&mut self, text: &str) {
        let mut plain = text.to_owned();
        for (sign, letter) in ESCAPED {
            if plain.contains('&') {
                plain = plain.replace(sign, letter);
            }
        }
        self.words.extend(words_in(&plain).map(|word| plain[word].to_owned()));
        if plain.contains('%') {
            let plain = page::from_url(&plain);
            self.words.extend(words_in(&plain).map(|word| plain[word].to_owned()));
        }
    }

    fn has(&self, word: &str) -> bool {
        self.words.contains(word)
    }
    fn has_all(&self, text: &str) -> bool {
        words_in(text).all(|word| self.has(&text[word]))
    }
}

/// Which of these a reader finds as they are, word behind word, in the texts.
fn found<'a>(wanted: &HashSet<String>, texts: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let longest = wanted.iter().map(|said| said.split(' ').count()).max().unwrap_or(0);
    let mut found = HashSet::new();
    for text in texts.filter(|_| longest > 0) {
        let words = key_words_in(text);
        for from in 0..words.len() {
            let mut said = String::new();
            for word in words[from..].iter().take(longest) {
                said.push_str(if said.is_empty() { "" } else { " " });
                said.push_str(word);
                if wanted.contains(&said) && !found.contains(&said) {
                    found.insert(said.clone());
                }
            }
        }
    }
    found
}

/// What becomes of a part of the text; the rest is asked word by word.
enum Part {
    /// It stands there for the reader as well.
    Goes,
    Is(String),
    /// A query, of which nobody knows before the whole site is drawn.
    Asks,
}

/// A text as it goes out, but for its queries.
#[derive(Default)]
struct Made {
    text: String,
    asks: Vec<Range<usize>>,
}

/// A page, but for its queries.
pub(crate) struct Begun {
    page: MaterialPage,
    rows: Vec<Made>,
}

/// No block has it.
const NO_ID: &str = "00000000-0000-0000-0000-000000000000";
const AWAY: &str = "…";

pub(crate) struct Gathering<'a> {
    graph: &'a Snapshot,
    /// As seen from a page.
    addresses: &'a Addresses<'a>,
    pages: Vec<Begun>,
    /// Every word of the plain pages.
    plain: HashSet<String>,
    /// The ways of the drawings that they show.
    drawings: RefCell<HashSet<String>>,
}

impl<'a> Gathering<'a> {
    pub(crate) fn new(graph: &'a Snapshot, addresses: &'a Addresses<'a>) -> Self {
        Gathering { graph, addresses, pages: vec![], plain: HashSet::new(), drawings: RefCell::default() }
    }

    /// The next page, just drawn: `whole` is its plain page. What was drawn for each block the addresses were told.
    pub(crate) fn page(&mut self, page: &Page, called: &str, way: &str, whole: Option<&str>) {
        let drawn = self.addresses.rows_drawn();
        let mut of_page = Seen::default();
        of_page.say(called);
        of_page.read(whole.unwrap_or_default());
        self.plain.extend(of_page.words.iter().flat_map(|word| key_words_in(word)));
        let row = |block: &Block| {
            // what stands before the first one is drawn in several pieces; one that stands only in a table of its parent, or that shows nothing but the answer of its query
            let seen = drawn.get(&block.id).unwrap_or(&of_page);
            self.text_of(block, page.kind(), seen, &of_page)
        };
        // a page that is too large to be drawn has only its name
        let rows: Vec<_> = match whole {
            Some(_) => in_file(page).iter().map(|block| (block.depth, row(block))).collect(),
            None => vec![(0, Made::default())],
        };
        let (depths, rows): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        let page = MaterialPage {
            name: called.to_owned(),
            way: way.to_owned(),
            is_org: page.kind() == Kind::Org,
            rows: depths.into_iter().map(|depth| (depth, String::new())).collect(),
        };
        self.pages.push(Begun { page, rows });
    }

    /// And the ways of the drawings that are shown. `instead`: the words for a query that only the plain page answers.
    pub(crate) fn finish(self, has_days: bool, instead: &str) -> (Material, HashSet<String>) {
        let Gathering { graph, pages, plain, drawings, .. } = self;
        let of_settings = |name: &PropertyName| key_words_in(name.as_page()).join(" ");
        let PropertyLinks { not_by_name, lists, without_links, .. } = &graph.settings.properties;
        let asked = pages
            .iter()
            .flat_map(|page| &page.rows)
            .flat_map(|made| made.asks.iter().map(|part| &made.text[part.clone()]));
        let mut wanted: HashSet<String> = asked.flat_map(queries::said).collect();
        wanted.extend(not_by_name.iter().chain(lists).chain(without_links).map(of_settings));
        // what only another query says is not seen
        let read = |made: &'_ Made| {
            let mut text = made.text.clone();
            made.asks.iter().rev().for_each(|part| text.replace_range(part.clone(), "\n"));
            text
        };
        let texts: Vec<_> =
            pages.iter().flat_map(|page| page.rows.iter().map(read).chain([page.page.name.clone()])).collect();
        let mut seen = found(&wanted, texts.iter().map(String::as_str));
        // a word may be only a sign there, for which a reader sees something else, or nothing
        seen.retain(|said| said.split(' ').all(|word| plain.contains(word)));
        let whole = |Begun { mut page, rows }: Begun| {
            for ((_, text), made) in page.rows.iter_mut().zip(rows) {
                *text = made.text;
                for part in made.asks.into_iter().rev() {
                    if !queries::said(&text[part.clone()]).iter().all(|said| seen.contains(said)) {
                        let there = format!("../{}", in_address(&page.way));
                        let link = match page.is_org {
                            true => format!("[[{there}][{instead}]]"),
                            false => format!("[{instead}]({there})"),
                        };
                        text.replace_range(part, &link);
                    }
                }
            }
            page
        };
        let settings = OfSettings::of(&graph.settings, has_days, &|name| seen.contains(&of_settings(name)));
        let material = Material { settings, pages: pages.into_iter().map(whole).collect(), ..Material::default() };
        (material, drawings.into_inner())
    }

    /// The page's own name, which its title shows, unless this other one is seen. `None`: it leads nowhere.
    fn name<'n>(&'n self, name: &'n str, seen: &Seen) -> Option<&'n str> {
        let Answer::Is(Some(page)) = self.graph.directory.page_named(name) else { return None };
        if seen.has_all(name) { Some(name) } else { self.graph.directory.name_of(page) }
    }
    fn is_there(&self, id: &GivenId) -> bool {
        id.is_usual() && matches!(self.graph.directory.who_has(id, &self.graph.pages), Answer::Is(Some(_)))
    }
    /// As one writes it in a page, if the plain one leads to this file or shows it.
    fn file(&self, file: &str, seen: &Seen) -> Option<String> {
        match self.addresses.of_known(file) {
            Attached::At(way) => Some(way).filter(|way| seen.has_all(way)),
            Attached::Drawn { address, way } if seen.elements.contains(&hash_of(&("src=", &*address))) => {
                self.drawings.borrow_mut().insert(way.trim_start_matches("../").to_owned());
                Some(way)
            }
            Attached::Drawn { .. } | Attached::Missing => None,
        }
    }

    /// Of somebody's own HTML, as `harmless` wrote it, what the plain page says as well.
    fn as_shown(&self, html: &str, seen: &Seen) -> String {
        let is_drawing = |said: &str| self.drawings.borrow().contains(said.trim_start_matches("../"));
        let mut out = String::new();
        for (i, piece) in html.split('<').enumerate() {
            let words = if i == 0 {
                piece
            } else {
                let (element, behind) = piece.split_once('>').unwrap_or((piece, ""));
                out.push('<');
                // each value stands between these signs, and has none in it
                let mut name = "";
                for (i, said) in element.split('"').enumerate() {
                    let is_shown = i % 2 == 0 || seen.elements.contains(&hash_of(&(name, said))) || is_drawing(said);
                    name = said.rsplit(' ').next().unwrap_or_default();
                    out.push_str(if i == 0 { "" } else { "\"" });
                    out.push_str(if is_shown { said } else { "" });
                }
                out.push('>');
                behind
            };
            // `&lt;` is a sign and not a word
            for (i, part) in words.split('&').enumerate() {
                let sign = ESCAPED.iter().find_map(|(sign, _)| part.starts_with(&sign[1..]).then_some(sign.len() - 1));
                let (sign, rest) = part.split_at(sign.filter(|_| i > 0).unwrap_or(0));
                out.push_str(if i == 0 { "" } else { "&" });
                out.push_str(sign);
                only_seen(rest, seen, &mut out);
            }
        }
        out
    }

    /// May this line go, which the block doesn't show, or shows as its own?
    fn is_line(property: &Property, of_page: &Seen) -> bool {
        let Property { name, value, .. } = property;
        let is_said = || {
            words_in(value).all(|word| {
                let word = &value[word];
                of_page.has(word) || of_page.looks.contains(word) || is_among(SIGNS, word)
            })
        };
        match () {
            () if *name == PropertyName::PUBLIC => false,
            // it is seen, and asked word by word
            () if !name.is_bookkeeping() => true,
            () => name.is_drawn_by() && is_said(),
        }
    }

    fn text_of(&self, block: &Block, kind: Kind, seen: &Seen, of_page: &Seen) -> Made {
        let block = &self.without_macros(block, kind);
        let text = block.text();
        let mut parts: Vec<(Range<usize>, Part)> = vec![];
        let said = meaning(block, kind);
        let is_quiet = |p: &Property| !Self::is_line(p, of_page);
        parts.extend(said.hidden_with(text, is_quiet).into_iter().map(|line| (line, Part::Is(String::new()))));
        let lines = said.property_lines().iter().filter(|p| p.name.is_bookkeeping() && !is_quiet(p));
        parts.extend(lines.map(|p| (p.line.clone(), Part::Goes)));

        for own in written_html(block, kind) {
            let file = |address: &str| self.file(&attachment(address)?.0, seen);
            // what is meant for a site is a piece of Org only between signs, and there the window doesn't show it
            let html = if own.is_meant && kind == Kind::Org {
                String::new()
            } else {
                self.as_shown(&harmless(&own.html, false, false, &file), seen)
            };
            parts.push((own.part, Part::Is(html)));
        }
        for (part, what) in brought(block, kind).parts {
            let part = part.start..part.end;
            let becomes = match what {
                Inner::Query(_) => Part::Asks,
                Inner::Embed(Source::Page(name)) => {
                    Part::Is(format!("{{{{embed [[{}]]}}}}", self.name(&name, seen).unwrap_or(AWAY)))
                }
                Inner::Embed(Source::Block(id)) if !self.is_there(&id) => {
                    Part::Is(format!("{{{{embed (({NO_ID}))}}}}"))
                }
                Inner::Tree(under) if !of_page.has_all(&under) => Part::Is(format!("{{{{namespace {AWAY}}}}}")),
                Inner::Embed(_) | Inner::Tree(_) => Part::Goes,
            };
            parts.push((part, becomes));
        }
        for slot in slots(block, kind) {
            let part = slot.from..slot.to;
            match slot.what {
                SlotKind::Picture { file, .. } | SlotKind::Media { file, .. } => {
                    let Some(written) = written_file(&text[part.clone()], &file) else { continue };
                    let way = self.file(&file, seen).unwrap_or_else(|| AWAY.to_owned());
                    parts.push((part.start + written.start..part.start + written.end, Part::Is(way)));
                }
                SlotKind::Reference(id) if !self.is_there(&id) => parts.push((part, Part::Is(format!("(({NO_ID}))")))),
                // else it is asked word by word
                SlotKind::Formula { .. } | SlotKind::Moment(_) if !seen.has_all(&text[part.clone()]) => {}
                // Org gives it words of its own, which nobody sees
                SlotKind::Reference(id)
                    if words_in(&text[part.clone()].replacen(id.as_written(), "", 1)).next().is_some() =>
                {
                    parts.push((part, Part::Is(format!("(({}))", id.as_written()))));
                }
                SlotKind::Reference(_) | SlotKind::Formula { .. } | SlotKind::Moment(_) if !part.is_empty() => {
                    parts.push((part, Part::Goes));
                }
                _ => {}
            }
        }
        self.signs(block, kind, seen, &mut parts);
        parts.retain(|(part, _)| !part.is_empty());
        parts.sort_by_key(|(part, _)| (part.start, std::cmp::Reverse(part.end)));

        let (mut made, mut at) = (Made::default(), 0);
        for (part, becomes) in parts {
            // what stands in a part that is decided is decided with it
            if part.start < at {
                continue;
            }
            only_seen(&text[at..part.start], seen, &mut made.text);
            match becomes {
                Part::Goes => made.text.push_str(&text[part.clone()]),
                Part::Is(other) => made.text.push_str(&other),
                Part::Asks => {
                    let from = made.text.len();
                    made.text.push_str(&text[part.clone()]);
                    made.asks.push(from..made.text.len());
                }
            }
            at = part.end;
        }
        only_seen(&text[at..], seen, &mut made.text);
        made
    }

    /// The plain page shows what they become, and what they are stays at home.
    fn without_macros(&self, block: &Block, kind: Kind) -> Block {
        /// They may stand in each other.
        const DEEPEST: usize = 5;
        let mut block = block.clone();
        for _ in 0..DEEPEST {
            let marks = paint_with(&block, kind, &self.graph.settings.macros);
            let (mut text, mut at) = (String::new(), 0);
            for mark in &marks {
                if let MarkKind::Becomes { text: becomes, .. } = &mark.kind
                    && mark.from >= at
                {
                    text += &block.text()[at..mark.from];
                    text += becomes;
                    at = mark.to;
                }
            }
            if at == 0 {
                break;
            }
            text += &block.text()[at..];
            block = block.saying(text);
        }
        block
    }

    /// Signs with words in them: where a link leads, a comment, the first line of code.
    fn signs(&self, block: &Block, kind: Kind, seen: &Seen, parts: &mut Vec<(Range<usize>, Part)>) {
        let (text, marks) = (block.text(), paint_with(block, kind, &[]));
        let pictures = slots(block, kind).into_iter().filter_map(|slot| match slot.what {
            SlotKind::Picture { size, .. } | SlotKind::Media { size, .. } => Some((slot.from..slot.to, size)),
            _ => None,
        });
        let pictures: Vec<_> = pictures.collect();
        for mark in &marks {
            let part = mark.from..mark.to;
            let written = &text[part.clone()];
            match &mark.kind {
                MarkKind::Shown(_) => parts.push((part, Part::Goes)),
                MarkKind::Fence | MarkKind::Language => {
                    let (mut line, mut at) = (String::new(), 0);
                    for word in words_in(written)
                        .filter(|w| !is_among(SIGNS, &written[w.clone()]) && !is_among(LANGUAGES, &written[w.clone()]))
                    {
                        line += &written[at..word.start];
                        at = word.end;
                    }
                    parts.push((part, Part::Is(line + &written[at..])));
                }
                MarkKind::Sign if words_in(written).any(|word| !is_among(SIGNS, &written[word])) => {
                    let is_link = |kind: &MarkKind| {
                        use MarkKind::{Address, BlockLink, PageLink, Tag};
                        matches!(kind, Address(_) | BlockLink(_) | PageLink(_) | Tag(_))
                    };
                    // behind a link's address stands how large its picture is
                    let end = written.rfind("){").filter(|_| written.ends_with('}')).map(|at| at + 1);
                    let of_it =
                        |(picture, _): &&(Range<usize>, Size)| picture.start <= part.start && part.end <= picture.end;
                    let size = end.and_then(|_| pictures.iter().find(of_it)).map_or(Size::Own, |(_, size)| *size);
                    let written = &written[..end.unwrap_or(written.len())];
                    let around = marks.iter().filter(|m| m.from <= mark.from && mark.to <= m.to && is_link(&m.kind));
                    let becomes = match around.min_by_key(|m| m.to - m.from).map(|link| &link.kind) {
                        // nobody is to see it
                        None => Part::Is(String::new()),
                        Some(MarkKind::PageLink(name) | MarkKind::Tag(name)) => {
                            leading_to(written, self.name(name, seen).unwrap_or(AWAY))
                        }
                        Some(MarkKind::BlockLink(id)) if self.is_there(id) => leading_to(written, id.as_written()),
                        Some(MarkKind::BlockLink(_)) => leading_to(written, NO_ID),
                        Some(MarkKind::Address(to)) if address_kind(to) == AddressKind::WebOrMail => {
                            leading_to(written, if seen.has_all(to) { to } else { AWAY })
                        }
                        Some(MarkKind::Address(to)) => {
                            let way = attachment(to).and_then(|(file, place)| {
                                Some(self.file(&file, seen)? + &place).filter(|_| seen.has_all(&place))
                            });
                            leading_to(written, &way.unwrap_or_else(|| AWAY.to_owned()))
                        }
                        Some(_) => leading_to(written, AWAY),
                    };
                    let becomes = match becomes {
                        Part::Is(link) => Part::Is(link + &written_size(size)),
                        other => other,
                    };
                    parts.push((part, becomes));
                }
                _ => {}
            }
        }
    }
}

/// The signs of a link around this address and nothing else, as words that would be seen by who points there.
fn leading_to(signs: &str, to: &str) -> Part {
    if words_in(&signs.replacen(to, "", 1)).next().is_none() {
        return Part::Is(signs.to_owned());
    }
    let is_sign = |c: char| "[]()".contains(c);
    let from = signs.len() - signs.trim_start_matches(is_sign).len();
    let end = signs.trim_end_matches(is_sign).len();
    Part::Is(format!("{}{to}{}", &signs[..from], &signs[end.max(from)..]))
}

/// As one writes it behind a picture; of what else is written there nobody sees anything.
fn written_size(size: Size) -> String {
    match size {
        Size::Own => String::new(),
        Size::Part(part) => format!("{{:width \"{part}%\"}}"),
        Size::Wide(wide) => format!("{{:width {wide}}}"),
        Size::High(high) => format!("{{:height {high}}}"),
    }
}

/// Where the address of this file stands in what is written for a picture.
fn written_file(text: &str, file: &str) -> Option<Range<usize>> {
    let begins = text.match_indices(['(', '[', '<', '"', ' ']).map(|(at, _)| at + 1);
    let ends: Vec<_> = text.match_indices([')', ']', '>', '"', ' ']).map(|(at, _)| at).collect();
    let is_it = |part: &Range<usize>| attachment(&text[part.clone()]).is_some_and(|(found, _)| found == file);
    begins.flat_map(|from| ends.iter().rev().filter(move |end| **end > from).map(move |end| from..*end)).find(is_it)
}

fn only_seen(text: &str, seen: &Seen, out: &mut String) {
    let mut at = 0;
    for word in words_in(text) {
        let written = &text[word.clone()];
        out.push_str(&text[at..word.start]);
        out.push_str(if seen.has(written) || is_among(SIGNS, written) { written } else { AWAY });
        at = word.end;
    }
    out.push_str(&text[at..]);
}
