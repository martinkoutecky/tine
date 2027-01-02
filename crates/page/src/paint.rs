use crate::html::Colours;
use crate::macros::Macros;
use crate::meaning::{head_and_rest, is_priority, meaning, own, parts};
use crate::slots::embedded;
use crate::table::Side;
use crate::{GivenId, Kind, Patch, Source, State, endings};
use lsdoc::ast::{self, Inline, Span, Url};
use rules::Block;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How a part of a text is drawn. Marks may lie in one another.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub struct Mark {
    pub from: usize,
    pub to: usize,
    pub kind: MarkKind,
}

impl Mark {
    /// For a window, which counts places as JavaScript does: `place` tells its own; those in what a macro becomes are counted here.
    pub fn placed(self, place: &dyn Fn(usize) -> usize) -> Mark {
        let kind = match self.kind {
            MarkKind::Becomes { text, marks } => {
                let units = |at: usize| text[..at].encode_utf16().count();
                MarkKind::Becomes { marks: marks.into_iter().map(|m| m.placed(&units)).collect(), text }
            }
            other => other,
        };
        Mark { from: place(self.from), to: place(self.to), kind }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
pub enum MarkKind {
    /// Signs of the markup, shown only near the cursor.
    Sign,
    Bold,
    Italic,
    Strike,
    Underline,
    Highlight,
    Code,
    /// Raised above the line, and lowered under it.
    Raised,
    Lowered,
    /// A key of the keyboard.
    Keys,
    Colored(Colours),
    /// A user's own macro, and what is read in its place; the places in `marks` are those of `text`.
    Becomes {
        text: String,
        marks: Vec<Mark>,
    },
    /// Words that are seen when one presses there.
    Cloze,
    /// A footnote's name, where it is called and where it stands.
    Footnote,
    /// Of a code block, behind its first sign.
    Language,
    /// The code itself, whole lines without the signs of any other thing, and its language as it is written; also of one
    /// empty line, so it may be as long as nothing.
    CodeText(String),
    /// Of whole lines, as all up to `Rule`; one in the other they mean one in the other.
    CodeBlock,
    Quote,
    /// Its kind, in small letters: `note`.
    Box(String),
    /// All lines of an entry of a list, with those under it.
    Item,
    /// A line that only begins or ends one of these.
    Fence,
    Rule,
    /// A table written as text: whole lines, and its cells, each from its first `|` to the next. `head`: its first row is one.
    Table {
        head: bool,
        sides: Vec<Option<Side>>,
    },
    Cell,
    /// Signs in whose place these letters stand, away from the cursor; the first before a list's entry.
    Bullet(String),
    Shown(String),
    /// The sign that begins a box and says its kind.
    BoxName(String),
    /// With the sign of its entry.
    Check(bool),
    Heading(u8),
    /// A link to the page of this name.
    PageLink(#[ts(as = "crate::PageName")] String),
    Tag(#[ts(as = "crate::PageName")] String),
    /// A nested name of a page where a link or tag has no words of its own: the end of it may be shown alone, but near the
    /// cursor.
    Path(#[ts(as = "crate::PageName")] String),
    BlockLink(GivenId),
    Address(String),
    State(State),
    Priority(crate::Priority),
    /// Scheduled or deadline, where it counts.
    Date {
        which: crate::DateKind,
        when: crate::When,
    },
    /// The line of a property.
    Property,
    /// Its name in it, without the signs beside it.
    PropertyName,
    /// An arrow or a dash, typed in plain signs: shown as this one, but near the cursor.
    Typed(char),
    /// More than 100 KB: drawn as it is (P7).
    Plain,
}

/// What a part of a text lies in. The parser doesn't say where the lines of what lies in a list's entry are (AST.md).
#[derive(Clone, Copy, PartialEq)]
enum In {
    Text,
    /// One with `>` before each line.
    Quote,
    Item,
}

pub(crate) const LONGEST: usize = 100_000;

/// What to draw how, in bytes of the block's text; marks that lie in others stand behind them.
pub fn paint(block: &Block, kind: Kind) -> Vec<Mark> {
    painted(block, kind, &[], 0)
}

/// With what these macros become in it.
pub fn paint_with(block: &Block, kind: Kind, macros: &Macros) -> Vec<Mark> {
    painted(block, kind, macros, 0)
}

pub(crate) fn painted(block: &Block, kind: Kind, macros: &Macros, depth: usize) -> Vec<Mark> {
    let text = block.text();
    if text.len() > LONGEST {
        return vec![Mark { from: 0, to: text.len(), kind: MarkKind::Plain }];
    }
    let mut marks = Marks { text, kind, macros, depth, found: Vec::new(), in_link: false, within_html: 0 };
    let said = meaning(block, kind);
    if let Some(size) = said.heading {
        marks.add(0..text.find('\n').unwrap_or(text.len()), MarkKind::Heading(size));
    }
    if let Some((state, word)) = &said.state {
        marks.add(word.clone(), MarkKind::State(*state));
    }
    if let Some(priority) = &said.priority
        && let Some(which) = crate::Priority::of(&text[priority.clone()])
    {
        marks.add(priority.clone(), MarkKind::Priority(which));
    }
    if said.heading.is_some() {
        let from = text[..said.title].find('#').unwrap_or(0);
        let signs = text[from..].trim_start_matches('#');
        let to = text.len() - signs.trim_start_matches([' ', '\t']).len(); // hidden without the blank, the words would stand indented
        marks.add(from..to, MarkKind::Sign);
    }
    if let Some(front) = said.front_matter(text) {
        marks.add(0.."---".len(), MarkKind::Property);
        marks.add(front.end - "---".len()..front.end, MarkKind::Property);
    }
    for property in &said.properties {
        marks.add(property.line.clone(), MarkKind::Property);
        if let Some(at) = text[property.line.clone()].find(&property.spelled) {
            let from = property.line.start + at;
            marks.add(from..from + property.spelled.len(), MarkKind::PropertyName);
        }
    }
    for date in &said.dates {
        let Some((part, stamp)) = date.parts_of_date(text) else { continue };
        if let Some((which, when)) = date.as_date() {
            marks.add(part, MarkKind::Date { which, when });
        } else if kind == Kind::Org && date.name == crate::PropertyName::CLOSED {
            marks.add(part.start..stamp.start, MarkKind::Sign);
            marks.add(stamp, MarkKind::Strike);
        }
    }
    // what the head says of the page is no text: its signs are not read as words either
    let (_, words) = head_and_rest(block, kind);
    marks.text = &words;
    marks.blocks(&parts(&words, kind), In::Text);
    marks.found.sort_by_key(|m| (m.from, std::cmp::Reverse(m.to)));
    marks.found
}

/// The box of a list's entry whose signs stand here gets its tick, or loses it. `None`: no box is there, or several are.
pub fn tick_box(block: &Block, kind: Kind, signs: &std::ops::Range<usize>) -> Option<Patch> {
    let marks = paint(block, kind).into_iter().filter(|m| m.from < signs.end && signs.start < m.to);
    let mut boxes =
        marks.filter_map(|m| if let MarkKind::Check(done) = m.kind { Some((m.from..m.to, done)) } else { None });
    let (Some((part, done)), None) = (boxes.next(), boxes.next()) else { return None };
    let at = part.start + block.text()[part].find('[')? + 1;
    Some(Patch { part: at..at + 1, text: if done { " " } else { "x" }.to_owned() })
}

/// Only what stands in the words, for who has read the text already.
pub(crate) fn marks_in(text: &str, kind: Kind, parts: &[ast::Block]) -> Vec<Mark> {
    let mut marks = Marks { text, kind, macros: &[], depth: 0, found: Vec::new(), in_link: false, within_html: 0 };
    marks.blocks(parts, In::Text);
    marks.found
}

pub(crate) struct Marks<'a> {
    pub(crate) text: &'a str,
    pub(crate) kind: Kind,
    pub(crate) macros: &'a Macros,
    /// How many macros this text lies in.
    pub(crate) depth: usize,
    found: Vec<Mark>,
    in_link: bool,
    /// In how many elements of HTML.
    pub(crate) within_html: usize,
}

impl Marks<'_> {
    pub(crate) fn add(&mut self, part: std::ops::Range<usize>, kind: MarkKind) {
        let whole =
            |at: usize| (0..=at.min(self.text.len())).rev().find(|&i| self.text.is_char_boundary(i)).unwrap_or(0);
        let (from, to) = (whole(part.start), whole(part.end));
        if from < to || matches!(kind, MarkKind::CodeText(_)) {
            self.found.push(Mark { from, to, kind });
        }
    }

    /// As it is written, not as the parser has it: that puts the parts between commas together anew.
    fn cloze(&mut self, part: std::ops::Range<usize>, name: usize) {
        let said = self.text.get(part.clone()).unwrap_or_default();
        let inside = said.get(2 + name..said.len().saturating_sub(2)).unwrap_or_default();
        let words = inside.trim();
        let words = words.strip_prefix('(').and_then(|w| w.strip_suffix(')')).unwrap_or(words).trim();
        let Some(at) = inside.find(words).filter(|_| !words.is_empty()) else { return };
        let from = part.start + 2 + name + at;
        let words = from..from + words.len();
        self.add(part.start..words.start, MarkKind::Sign);
        self.add(words.end..part.end, MarkKind::Sign);
        self.add(part, MarkKind::Cloze);
        self.words(words);
    }

    /// Of a text that stands within this one.
    pub(crate) fn of_words(&self, text: &str, blocks: &[ast::Block]) -> Vec<Mark> {
        let mut inner = Marks {
            text,
            kind: self.kind,
            macros: self.macros,
            depth: self.depth,
            found: Vec::new(),
            in_link: self.in_link,
            within_html: self.within_html + 1,
        };
        inner.blocks(blocks, In::Text);
        inner.found
    }

    fn blocks(&mut self, blocks: &[ast::Block], inside: In) {
        for block in blocks {
            match block {
                ast::Block::Paragraph { inline, .. }
                | ast::Block::Heading { inline, .. }
                | ast::Block::Bullet { inline, .. } => self.inlines(inline),
                ast::Block::FootnoteDef { inline, name, span } => {
                    self.footnote(span.map(own), name);
                    self.inlines(inline);
                }
                ast::Block::Quote { children, span, .. } => {
                    let signs = span.filter(|_| inside != In::Item).map(|span| self.quote(span, inside == In::Quote));
                    self.blocks(children, if signs == Some(true) { In::Quote } else { inside });
                }
                ast::Block::Custom { children, span, name, .. } => {
                    if let Some(span) = span.filter(|_| inside != In::Item) {
                        self.a_box(span, name);
                    }
                    self.blocks(children, inside);
                }
                ast::Block::List { items, span } => {
                    if let Some(span) = span.filter(|_| inside != In::Item) {
                        self.list(span, items);
                    }
                    items.iter().for_each(|item| self.item(item));
                }
                ast::Block::Src { span: Some(span), .. } | ast::Block::Example { span: Some(span), .. } => {
                    self.code(*span)
                }
                // a formula, and `slots` says where
                ast::Block::Export { name, .. } if name.eq_ignore_ascii_case("latex") => {}
                // written for others to read, or for nobody
                ast::Block::Export { span: Some(span), .. }
                | ast::Block::CommentBlock { span: Some(span), .. }
                | ast::Block::Comment { span: Some(span), .. } => self.unseen(*span),
                _ if inside == In::Item => {}
                ast::Block::Directive { name, key: Some(key), span: Some(span), .. } if self.kind == Kind::Org => {
                    if name.eq_ignore_ascii_case("caption") {
                        let key = own(*key);
                        self.add(own(*span).start..key.start, MarkKind::Sign);
                        self.add(key, MarkKind::Bold);
                    } else {
                        self.unseen(*span);
                    }
                }
                ast::Block::Hr { span: Some(span) } => self.rule(*span),
                ast::Block::RawHtml { span: Some(span), .. } => self.html(own(*span)),
                ast::Block::Hiccup { span: Some(span), .. } => self.hiccup(own(*span)),
                ast::Block::Table { header, rows, aligns, span: Some(span) } => {
                    let all: Vec<_> = header.iter().chain(rows).collect();
                    self.table(*span, &all, header.is_some(), aligns);
                    all.iter().flat_map(|row| row.iter()).for_each(|cell| self.inlines(cell));
                }
                _ => {}
            }
        }
    }

    fn item(&mut self, item: &ast::ListItem) {
        self.inlines(&item.name);
        self.blocks(&item.content, In::Item);
        item.items.iter().for_each(|below| self.item(below));
    }

    /// A `\\` that only says that the sign behind it is meant as such.
    /// `same`: where its words stand in the text as they are, and how long.
    fn escaped(&mut self, span: Span, same: impl Iterator<Item = (usize, usize)>) {
        let mut at = span.0;
        for (from, len) in same {
            let gap = own(Span(at, from));
            // only punctuation can be meant as such: `\frac` in a formula that is none stays as it is written
            let next = self.text.get(gap.end..).and_then(|t| t.chars().next());
            if self.text.get(gap.clone()) == Some("\\") && next.is_some_and(|c| c.is_ascii_punctuation()) {
                self.add(gap, MarkKind::Sign);
            }
            at = from + len;
        }
    }

    /// `[^1]`, `[fn:1]`, also with a colon behind it: only the name is seen.
    fn footnote(&mut self, part: Option<std::ops::Range<usize>>, name: &str) {
        let Some(part) = part else { return };
        let Some((sign, _)) = self.text.get(part.clone()).and_then(|t| t.split_once(name)) else { return };
        let from = part.start + sign.len();
        let to = from + name.len();
        let behind = self.text[to..part.end].trim_start_matches(']').trim_start_matches(':');
        self.add(part.start..from, MarkKind::Sign);
        self.add(from..to, MarkKind::Footnote);
        self.add(to..part.end - behind.len(), MarkKind::Sign);
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Emphasis { emph, children, span: Some(span) } => {
                    let kind = match emph.as_str() {
                        "Bold" => MarkKind::Bold,
                        "Strike_through" => MarkKind::Strike,
                        "Underline" => MarkKind::Underline,
                        "Highlight" => MarkKind::Highlight,
                        _ => MarkKind::Italic,
                    };
                    self.around(*span, children, kind);
                }
                // In an Org link label an underscore inside a filename is a letter.
                Inline::Subscript { .. } if self.in_link && self.kind == Kind::Org => {}
                Inline::Subscript { children, span: Some(span) } => self.around(*span, children, MarkKind::Lowered),
                Inline::Superscript { children, span: Some(span) } => self.around(*span, children, MarkKind::Raised),
                Inline::Fnref { name, span, definition } if definition.is_empty() => self.footnote(span.map(own), name),
                Inline::InlineHtml { span: Some(span), .. } => self.html_in_line(own(*span)),
                Inline::Hiccup { span: Some(span), .. } => self.hiccup(own(*span)),
                Inline::ExportSnippet { span: Some(span), .. } => self.add(own(*span), MarkKind::Sign),
                Inline::Plain { span: Some(span), span_map, .. } => {
                    if let Some(map) = span_map {
                        self.escaped(*span, map.iter().map(|same| (same.1, same.2)));
                    }
                    if !self.in_link {
                        self.typed(own(*span));
                        self.mail(own(*span));
                    }
                }
                Inline::Entity { unicode, span: Some(span), .. } => {
                    self.add(own(*span), MarkKind::Shown(unicode.clone()));
                }
                Inline::Code { span: Some(span), text } | Inline::Verbatim { span: Some(span), text } => {
                    let part = own(*span);
                    let signs = part.len().saturating_sub(text.len()) / 2;
                    self.add(part.clone(), MarkKind::Code);
                    self.add(part.start..part.start + signs, MarkKind::Sign);
                    self.add(part.end - signs..part.end, MarkKind::Sign);
                }
                Inline::Tag { span: Some(span), .. } if is_priority(self.text, &own(*span)) => {}
                Inline::Tag { children, span: Some(span) } => {
                    let name = name_in(children);
                    let part = own(*span);
                    self.add(part.clone(), MarkKind::Tag(name.clone()));
                    if self.text.get(part.clone()).is_some_and(|all| all.starts_with("#[[") && all.ends_with("]]")) {
                        self.add(part.start + 1..part.start + 3, MarkKind::Sign);
                        self.add(part.end - 2..part.end, MarkKind::Sign);
                    }
                    self.path(part, &name);
                }
                // that of a block stands in the place of its words, or its rows stand under them
                Inline::Macro { name, args, span: Some(span) } => {
                    let what = args.join(", ");
                    let part = own(*span);
                    match (embedded(name, args), name.to_ascii_lowercase().as_str()) {
                        (Some(Source::Page(page)), _) => self.link(part, &[], &page, MarkKind::PageLink),
                        (_, "cloze") => self.cloze(part, name.len()),
                        // until they are players
                        (_, "tweet" | "twitter" | "video" | "youtube" | "vimeo" | "bilibili" | "img")
                            if what.starts_with("https://") || what.starts_with("http://") =>
                        {
                            let address = what.split_whitespace().next().unwrap_or_default();
                            self.link(part, &[], address, MarkKind::Address)
                        }
                        (None, _) => self.own_macro(part, name, args),
                        _ => {}
                    }
                }
                Inline::Email { span: Some(span), .. } => {
                    let part = own(*span);
                    let written = self.text.get(part.clone()).unwrap_or_default();
                    let address = written.trim_start_matches('<').trim_end_matches('>');
                    let from = part.start + written.find(address).unwrap_or(0);
                    let to = from + address.len();
                    self.add(part.clone(), MarkKind::Address(format!("mailto:{address}")));
                    self.add(part.start..from, MarkKind::Sign);
                    self.add(to..part.end, MarkKind::Sign);
                }
                Inline::NestedLink { content, span: Some(span) } => {
                    self.link(own(*span), &[], bare(content), MarkKind::PageLink);
                    self.names_within(own(*span));
                }
                Inline::Link { url, label, span: Some(span), .. } => match url {
                    url if let Some(id) = crate::reference::id_in(url, self.kind) => {
                        self.link(own(*span), label, id, |id| MarkKind::BlockLink(id.into()))
                    }
                    Url::PageRef { v } => self.link(own(*span), label, v, MarkKind::PageLink),
                    Url::BlockRef { .. } => {} // words between brackets
                    // a target without a dot is a page (chapter 04)
                    Url::Search { v } if !v.contains('.') => self.link(own(*span), label, v, MarkKind::PageLink),
                    Url::Search { v } | Url::File { v } | Url::EmbedData { v } => {
                        self.link(own(*span), label, v, MarkKind::Address)
                    }
                    Url::Complex { protocol, link } => {
                        let (protocol, link) =
                            (protocol.as_deref().unwrap_or_default(), link.as_deref().unwrap_or_default());
                        let between = if protocol.eq_ignore_ascii_case("mailto") { ":" } else { "://" };
                        let address = [protocol, link].join(between);
                        self.link(own(*span), label, &address, MarkKind::Address);
                    }
                },
                _ => {}
            }
        }
    }

    /// What stands around the children are signs.
    fn around(&mut self, span: Span, children: &[Inline], kind: MarkKind) {
        let part = own(span);
        self.add(part.clone(), kind);
        if let Some(inside) = covered(children) {
            self.add(part.start..inside.start, MarkKind::Sign);
            self.add(inside.end..part.end, MarkKind::Sign);
        }
        self.inlines(children);
    }

    fn link(&mut self, part: std::ops::Range<usize>, label: &[Inline], to: &str, kind: fn(String) -> MarkKind) {
        self.add(part.clone(), kind(to.to_owned()));
        let shown = covered(label).or_else(|| {
            let from = self.text.get(part.clone())?.find(to)? + part.start;
            Some(from..from + to.len())
        });
        if let Some(shown) = shown.filter(|s| part.start <= s.start && s.end <= part.end) {
            self.add(part.start..shown.start, MarkKind::Sign);
            self.add(shown.end..part.end, MarkKind::Sign);
        }
        if covered(label).is_none()
            && let MarkKind::PageLink(name) = kind(to.to_owned())
        {
            self.path(part, &name);
        }
        let before = std::mem::replace(&mut self.in_link, true);
        self.inlines(label);
        self.in_link = before;
    }

    /// In `[[Notes on [[Ada]]]]` the inner words lead to the inner page (chapter 04).
    fn names_within(&mut self, part: std::ops::Range<usize>) {
        let mut open = Vec::new();
        let mut at = part.start;
        while let Some(rest) = self.text.get(at..part.end).filter(|rest| !rest.is_empty()) {
            if rest.starts_with("[[") {
                open.push(at);
            } else if rest.starts_with("]]")
                && let Some(from) = open.pop()
                && !open.is_empty()
            {
                self.add(from..at + 2, MarkKind::PageLink(self.text[from + 2..at].to_owned()));
            }
            let is_sign = rest.starts_with("[[") || rest.starts_with("]]");
            at += if is_sign { 2 } else { rest.chars().next().map_or(1, char::len_utf8) };
        }
    }

    /// Where the name stands in this link or tag. What stands in the words of a link is as the user wants it.
    fn path(&mut self, part: std::ops::Range<usize>, name: &str) {
        if !self.in_link
            && let Some(path) = self.text.get(part.clone()).and_then(|written| path_in(written, name))
        {
            self.found.push(Mark { from: part.start + path.from, to: part.start + path.to, ..path });
        }
    }

    /// Bare mail addresses (chapter 03); web addresses the parser finds.
    fn mail(&mut self, part: std::ops::Range<usize>) {
        let Some(text) = self.text.get(part.clone()) else { return };
        for (sign, _) in text.match_indices('@') {
            if let Some(mail) = mail_at(text, sign) {
                let address = MarkKind::Address(format!("mailto:{}", &text[mail.clone()]));
                self.add(part.start + mail.start..part.start + mail.end, address);
            }
        }
    }

    fn typed(&mut self, part: std::ops::Range<usize>) {
        let is_of_them = |c: char| "-=<>".contains(c);
        let mut from = part.start;
        while let Some(at) = self.text.get(from..part.end).and_then(|t| t.find(is_of_them)) {
            let begins = from + at;
            let rest = &self.text[begins..part.end];
            let ends = begins + rest.find(|c| !is_of_them(c)).unwrap_or(rest.len());
            let is_blank = |c: Option<char>| c.is_none_or(char::is_whitespace);
            let is_between =
                is_blank(self.text[..begins].chars().next_back()) == is_blank(self.text[ends..].chars().next());
            let sign = match &self.text[begins..ends] {
                "->" => Some('→'),
                "-->" => Some('⟶'),
                "<-" => Some('←'),
                "<--" => Some('⟵'),
                "<->" => Some('⟷'),
                "<-->" => Some('⟺'),
                "=>" | "==>" => Some('⇒'),
                "<=>" | "<==>" => Some('⇔'),
                "--" if is_between => Some('–'), // not in `--force`
                "---" if is_between => Some('—'),
                _ => None,
            };
            if let Some(sign) = sign
                && !self.text[..begins].ends_with('\\')
            {
                self.add(begins..ends, MarkKind::Typed(sign));
            }
            from = ends;
        }
    }
}

/// Where a mail address stands in running text around this `@`, as `Ada.L+x@example.org`, without the full stop of the sentence.
/// `git@host.org:a/b` and a part of a path are none.
fn mail_at(text: &str, sign: usize) -> Option<std::ops::Range<usize>> {
    let of_name = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let of_host = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let before = text[..sign].trim_end_matches(of_name);
    let name = text[before.len()..sign].trim_start_matches(['.', '-', '+', '%']);
    let behind = text[sign + 1..].trim_start_matches(of_host);
    let host = text[sign + 1..text.len() - behind.len()].trim_end_matches(['.', '-']);
    let (labels, top) = host.rsplit_once('.')?;
    let is_host = labels.split('.').all(|label| !label.is_empty() && !label.starts_with('-'))
        && top.chars().count() > 1
        && top.chars().all(char::is_alphabetic);
    let goes_on = behind.starts_with(['/', '@', '_'])
        || behind.strip_prefix(':').is_some_and(|rest| rest.starts_with(|c: char| !c.is_whitespace()));
    let is_alone = !before.ends_with(['/', ':', '@', '\\']) && !goes_on;
    (!name.is_empty() && is_host && is_alone).then(|| sign - name.len()..sign + 1 + host.len())
}

/// The place of a nested name in what is `written` for it.
pub(crate) fn path_in(written: &str, name: &str) -> Option<Mark> {
    endings(name).next()?;
    let from = written.find(name)?;
    Some(Mark { from, to: from + name.len(), kind: MarkKind::Path(name.to_owned()) })
}

pub(crate) fn bare(link: &str) -> &str {
    link.strip_prefix("[[").and_then(|l| l.strip_suffix("]]")).unwrap_or(link)
}

/// From the first of them to the last.
pub(crate) fn covered(inlines: &[Inline]) -> Option<std::ops::Range<usize>> {
    let spans: Vec<_> = inlines.iter().filter_map(span_of).map(own).collect();
    Some(spans.first()?.start..spans.last()?.end)
}

fn span_of(inline: &Inline) -> Option<Span> {
    match inline {
        Inline::Plain { span, .. }
        | Inline::Code { span, .. }
        | Inline::Verbatim { span, .. }
        | Inline::Emphasis { span, .. }
        | Inline::Link { span, .. }
        | Inline::NestedLink { span, .. }
        | Inline::Tag { span, .. }
        | Inline::Macro { span, .. }
        | Inline::Latex { span, .. }
        | Inline::Break { span }
        | Inline::HardBreak { span }
        | Inline::Subscript { span, .. }
        | Inline::Superscript { span, .. }
        | Inline::Target { span, .. }
        | Inline::ExportSnippet { span, .. }
        | Inline::Cookie { span, .. }
        | Inline::Fnref { span, .. }
        | Inline::InlineHtml { span, .. }
        | Inline::Email { span, .. }
        | Inline::Entity { span, .. }
        | Inline::Hiccup { span, .. }
        | Inline::Timestamp { span, .. } => *span,
    }
}

fn name_in(children: &[Inline]) -> String {
    let said = |child: &Inline| match child {
        Inline::Plain { text, .. } => text.clone(),
        Inline::Link { url: Url::PageRef { v }, .. } => v.clone(),
        Inline::NestedLink { content, .. } => bare(content).to_owned(),
        _ => String::new(),
    };
    children.iter().map(said).collect()
}
