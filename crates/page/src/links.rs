//! Which pages a text links to: the one reader of links, for references as for a rename (P6).
use crate::hidden::said_apart;
use crate::html::{is_block_of_html, moved_by, words_in_line, words_of_element};
use crate::meaning::{BULLET, Property, is_priority, own, parts_of};
use crate::names::name_key;
use crate::paint::bare;
use crate::{Kind, PropertyLinks, PropertyName};
use lsdoc::ast::{self, Inline, Span, Url};
use rules::Block;
use std::collections::HashSet;
use std::ops::Range;

/// A name used in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub name: String,
    pub how: How,
    /// Where the name stands, without brackets; where it is written otherwise than it reads, the whole link. A property's
    /// name stands there as it was written.
    pub at: Range<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum How {
    /// `[[Name]]`, also with a label.
    Link,
    /// `#name`, `#[[two words]]`; in Org also behind a headline.
    Tag,
    /// `{{embed [[Name]]}}`.
    Embed,
    /// A name in `tags::` or another list of names, with or without brackets.
    InTags,
    /// A name in `alias::`: another name of the page itself, no link.
    Alias,
    /// The name of a property; only where it is a link (chapter 05).
    Key,
    /// In a query (`queries::names_in` finds those), and in any other macro but `embed`.
    Query,
    /// The same, for the database of Logseq, which has all names in small letters; and in `filters::`.
    QueryInSmallLetters,
    /// The name of a property in a query.
    QueryKey,
    /// What a query asks of `alias::`: it goes with the alias, not with a page of that name.
    QueryAlias,
    /// A link to a file of notes, `[text](../pages/Name.md)`: `name` is the path, as it is written.
    File,
}

impl How {
    /// Does it lead to the page, so that the page names it among its references?
    pub fn is_link(self) -> bool {
        matches!(self, How::Link | How::Tag | How::Embed | How::InTags | How::Key)
    }
}

/// How the value of a property is read.
pub(crate) enum Value {
    /// In quotes: it has no links.
    Literal,
    /// Names with commas between them, used in this way.
    Names(How),
    Text,
}

pub(crate) fn value_of(property: &PropertyName, said: &str, properties: &PropertyLinks) -> Value {
    if said.starts_with('"') && said.ends_with('"') {
        return Value::Literal;
    }
    properties.names_in(property).map_or(Value::Text, Value::Names)
}

/// In the order of the text. Also in a text that is so long that it is drawn as it is (P7). What a formula means by a name
/// is not read, nor what stands in a query.
pub fn links_in(block: &Block, kind: Kind, properties: &PropertyLinks) -> Vec<Link> {
    let text = block.text();
    let mut found = vec![];
    if may_link(text) || block.is_head() && text.contains(':') {
        let mut links = Links { text, kind, properties, found, from: 0, within_html: 0 };
        links.blocks(&parts_of(block, kind));
        found = links.found;
        found.sort_by_key(|l| (l.at.start, l.at.end));
    }
    // a hidden line leads where it says, and has no place in the text
    for line in said_apart(block) {
        found.extend(links_in(&line, kind, properties).into_iter().map(|l| Link { at: text.len()..text.len(), ..l }));
    }
    found
}

/// The names in the value of this property, by itself; none if it is one text (chapter 05).
pub(crate) fn names_in_value(name: &PropertyName, value: &str, kind: Kind, properties: &PropertyLinks) -> Vec<String> {
    let text = value.trim();
    if properties.without_links.contains(name) {
        return vec![];
    }
    let mut links = Links { text, kind, properties, found: vec![], from: 0, within_html: 0 };
    links.value(name, text, 0);
    links.found.into_iter().map(|link| link.name).collect()
}

/// The names in `{"name" true, "other" false}`; one with a sign that has to be written otherwise in quotes is left out.
fn filtered_by(said: &str) -> Vec<Range<usize>> {
    let quotes: Vec<usize> = said.match_indices('"').map(|(i, _)| i).collect();
    if said.contains('\\') {
        return vec![];
    }
    quotes.chunks_exact(2).map(|pair| pair[0] + 1..pair[1]).collect()
}

fn may_link(text: &str) -> bool {
    text.bytes().any(|b| matches!(b, b'[' | b'#' | b'{'))
        || text.contains("::")
        || text.contains(":\n")
        || text.ends_with(':')
}

/// The source is the text with a bullet before it.
const IN_BLOCK: isize = -(BULLET as isize);

struct Links<'a> {
    text: &'a str,
    kind: Kind,
    properties: &'a PropertyLinks,
    found: Vec<Link>,
    /// Up to here the text has been read: for a link of which the parser doesn't say where it stands.
    from: usize,
    within_html: usize,
}
/// So many elements of HTML may lie in one another.
const MOST_WITHIN: usize = 30;

impl Links<'_> {
    fn blocks(&mut self, blocks: &[ast::Block]) {
        for block in blocks {
            match block {
                ast::Block::Bullet { inline, htags, .. } | ast::Block::Heading { inline, htags, .. } => {
                    self.inlines(inline, IN_BLOCK);
                    let line = self.text.find('\n').unwrap_or(self.text.len());
                    for tag in htags {
                        let at = self.text[..line].rfind(&format!(":{tag}:")).map(|i| i + 1..i + 1 + tag.len());
                        self.add(tag, How::Tag, at.unwrap_or(0..line));
                    }
                }
                ast::Block::Paragraph { inline, .. } | ast::Block::FootnoteDef { inline, .. } => {
                    self.inlines(inline, IN_BLOCK)
                }
                ast::Block::Custom { name, .. } if name.eq_ignore_ascii_case("query") => {} // `queries` reads it
                ast::Block::Quote { children, .. } | ast::Block::Custom { children, .. } => self.blocks(children),
                ast::Block::List { items, .. } => items.iter().for_each(|item| self.item(item)),
                ast::Block::Table { header, rows, .. } => {
                    header.iter().chain(rows).flatten().for_each(|cell| self.inlines(cell, IN_BLOCK));
                }
                ast::Block::RawHtml { span: Some(span), .. } => {
                    let part = self.place(*span, IN_BLOCK);
                    if !is_block_of_html(&self.text[part.clone()]) {
                        self.words_in_html(part);
                    }
                }
                ast::Block::Properties { entries, .. } => {
                    entries.iter().for_each(|e| self.property(own(e.key), own(e.value)));
                }
                ast::Block::Directive { key: Some(key), value_span: Some(value), .. } => {
                    self.property(own(*key), own(*value));
                }
                _ => {}
            }
        }
    }

    fn words_in_html(&mut self, part: Range<usize>) {
        if self.within_html == MOST_WITHIN || !may_link(&self.text[part.clone()]) {
            return;
        }
        self.within_html += 1;
        let begin = moved_by(&part) + IN_BLOCK;
        for block in words_in_line(self.text, &part, self.kind).1 {
            if let ast::Block::Bullet { inline, .. } | ast::Block::Paragraph { inline, .. } = block {
                self.inlines(&inline, begin);
            }
        }
        self.within_html -= 1;
    }

    fn item(&mut self, item: &ast::ListItem) {
        self.inlines(&item.name, IN_BLOCK);
        self.blocks(&item.content);
        item.items.iter().for_each(|below| self.item(below));
    }

    fn property(&mut self, key: Range<usize>, value: Range<usize>) {
        let (Some(name), Some(said)) = (self.text.get(key.clone()), self.text.get(value.clone())) else { return };
        let name = PropertyName::of(name);
        let without_links = &self.properties.without_links;
        if self.properties.leads_by_its_name(&name) {
            self.add(name.as_page(), How::Key, key);
        }
        if name == PropertyName::FILTERS {
            for name in filtered_by(said) {
                self.add_at(How::QueryInSmallLetters, value.start + name.start..value.start + name.end);
            }
        } else if !without_links.contains(&name) {
            self.value(&name, said, value.start);
        }
    }

    /// The value begins at `begin`.
    fn value(&mut self, name: &PropertyName, said: &str, begin: usize) {
        let how = match value_of(name, said, self.properties) {
            Value::Literal => return,
            Value::Names(how) => how,
            Value::Text => {
                let read = lsdoc::property_references(said, self.kind.name());
                return self.inlines(&read, begin as isize);
            }
        };
        for part in names_at(said) {
            let plain = plain_name(&said[part.clone()]).to_owned();
            let at = begin + part.end - plain.len()..begin + part.end;
            self.add(&plain, how, at);
        }
    }

    /// `begin`: where in the text the source of these stands.
    fn inlines(&mut self, inlines: &[Inline], begin: isize) {
        for inline in inlines {
            match inline {
                Inline::Link { url, label, image: false, span, .. } => {
                    if let Some(path) = file_of(url) {
                        self.file(path, *span, begin);
                    } else if let Some(name) = self.page_of(url) {
                        // the target stands behind the label in Markdown, before it in Org
                        self.named(name, How::Link, *span, begin, self.kind != Kind::Org);
                    }
                    self.inlines(label, begin);
                }
                Inline::NestedLink { content, span } => self.nested(content, *span, begin),
                Inline::Tag { span: Some(span), .. } if is_priority(self.text, &self.place(*span, begin)) => {}
                Inline::Tag { children, span } => match &children[..] {
                    [Inline::NestedLink { content, .. }] => {
                        self.named(bare(content), How::Tag, *span, begin, false);
                    }
                    _ => {
                        let name: String = children.iter().map(tag_text).collect();
                        self.named(bare(&name), How::Tag, *span, begin, false);
                    }
                },
                Inline::Macro { name, args, span } if name == "embed" => {
                    let name = args.join(", ");
                    if name.trim().starts_with("[[") {
                        self.named(bare(name.trim()), How::Embed, *span, begin, false);
                    }
                }
                Inline::Macro { name, span: Some(span), .. } => {
                    let part = self.place(*span, begin);
                    let inside = &self.text[part.clone()];
                    let from = part.start + inside.find(name.as_str()).map_or(0, |i| i + name.len());
                    let to = part.start + inside.rfind("}}").unwrap_or(inside.len());
                    match name.as_str() {
                        _ if from >= to => {}
                        "query" | "tine-query" => {} // `queries` reads it
                        "namespace" => {
                            let part = names_at(&self.text[from..to]).first().cloned();
                            part.into_iter().for_each(|p| self.add_at(How::Query, from + p.start..from + p.end));
                        }
                        _ => self.links_in_macro(from..to),
                    }
                }
                Inline::Emphasis { children, .. }
                | Inline::Subscript { children, .. }
                | Inline::Superscript { children, .. } => self.inlines(children, begin),
                Inline::InlineHtml { span: Some(span), .. } => {
                    let part = self.place(*span, begin);
                    if let Some(words) = words_of_element(&self.text[part.clone()]) {
                        self.words_in_html(part.start + words.start..part.start + words.end);
                    }
                }
                Inline::Fnref { definition, .. } => self.inlines(definition, begin),
                _ => {}
            }
        }
    }

    fn links_in_macro(&mut self, part: Range<usize>) {
        let mut at = part.start;
        while let Some(from) = self.text[at..part.end].find("[[").map(|i| at + i + 2) {
            let Some(to) = self.text[from..part.end].find("]]").map(|i| from + i) else { return };
            self.add_at(How::Query, from..to);
            at = to + 2;
        }
    }

    /// The path stands behind the label in Markdown, and before it in Org.
    fn file(&mut self, path: &str, span: Option<Span>, begin: isize) {
        let part = span.map_or(self.from..self.text.len(), |s| self.place(s, begin));
        let text = &self.text[part.clone()];
        let found = if self.kind == Kind::Org { text.find(path) } else { text.rfind(path) };
        found.into_iter().for_each(|i| self.add_at(How::File, part.start + i..part.start + i + path.len()));
    }

    fn page_of<'u>(&self, url: &'u Url) -> Option<&'u str> {
        let name = match url {
            Url::PageRef { v } => v,
            // `[label](Name)`: a target without a dot is a page (chapter 04)
            Url::Search { v } if self.kind == Kind::Org || !v.contains('.') => v,
            _ => return None,
        };
        let is_file = name.trim_start_matches(['.', '/']).starts_with("assets") || name.starts_with("draws");
        let is_block = crate::reference::id_in(url, self.kind).is_some();
        (!is_file && !is_block).then(|| bare(name))
    }

    /// `[[Notes on [[Ada]]]]` links to both.
    fn nested(&mut self, content: &str, span: Option<Span>, begin: isize) {
        let mut open = Vec::new();
        let mut at = 0;
        while at < content.len() {
            let rest = &content.as_bytes()[at..];
            if rest.starts_with(b"[[") {
                at += 2;
                open.push(at);
            } else if rest.starts_with(b"]]") {
                if let Some(from) = open.pop() {
                    self.named(&content[from..at], How::Link, span, begin, false);
                }
                at += 2;
            } else {
                at += 1;
            }
        }
    }

    fn named(&mut self, name: &str, how: How, span: Option<Span>, begin: isize, is_last: bool) {
        let part = span.map_or(self.from..self.text.len(), |s| self.place(s, begin));
        let text = &self.text[part.clone()];
        let found = if is_last { text.rfind(name) } else { text.find(name) };
        let at = found.map_or(part.clone(), |i| part.start + i..part.start + i + name.len());
        if span.is_none() && found.is_some() {
            self.from = at.end;
        }
        self.add(name, how, at);
    }

    /// Where a span of the parser stands in the text.
    fn place(&self, span: Span, begin: isize) -> Range<usize> {
        let place = |at: usize| at.saturating_add_signed(begin).min(self.text.len());
        let part = place(span.0)..place(span.1);
        if self.text.get(part.clone()).is_some() { part } else { self.from..self.text.len() }
    }

    fn add_at(&mut self, how: How, at: Range<usize>) {
        let name = self.text[at.clone()].to_owned();
        self.add(&name, how, at);
    }

    fn add(&mut self, name: &str, how: How, at: Range<usize>) {
        if !name.trim().is_empty() {
            self.found.push(Link { name: name.trim().to_owned(), how, at });
        }
    }
}

/// The path in the graph, or outside it, of a file that could be a page's.
fn file_of(url: &Url) -> Option<&str> {
    let path = match url {
        Url::Search { v } | Url::File { v } => v,
        Url::Complex { protocol: Some(protocol), link: Some(link) } if protocol == "file" => link,
        _ => return None,
    };
    let end = path.rsplit_once('.')?.1.to_ascii_lowercase();
    matches!(end.as_str(), "md" | "markdown" | "org").then_some(path)
}

fn tag_text(child: &Inline) -> &str {
    match child {
        Inline::Plain { text, .. } => text,
        Inline::Link { full, .. } => full,
        Inline::NestedLink { content, .. } => content,
        _ => "",
    }
}

/// What a page says of itself once one comes to it that says `new`; `there`: what it says of that by now, `own`: its name.
/// Of names each once, and no alias that is its own name. `None`: only one of the two can be said.
pub fn joined(new: &Property, there: Option<&str>, own: &str, properties: &PropertyLinks) -> Option<String> {
    let has = there.unwrap_or("");
    let is_names =
        |said: &str| said.trim().is_empty() || matches!(value_of(&new.name, said, properties), Value::Names(_));
    if !is_names(&new.value) || !is_names(has) {
        return there.is_none().then(|| new.value.clone());
    }
    let is_alias = matches!(value_of(&new.name, &new.value, properties), Value::Names(How::Alias));
    let key = |name: &str| name_key(plain_name(name));
    let mut seen: HashSet<String> = names_at(has).into_iter().map(|part| key(&has[part])).collect();
    seen.extend(is_alias.then(|| name_key(own)));
    let mut all = has.trim().to_owned();
    for part in names_at(&new.value) {
        if seen.insert(key(&new.value[part.clone()])) {
            let is_inside = new.value[..part.start].ends_with("[[") && new.value[part.end..].starts_with("]]");
            let part = if is_inside { part.start - 2..part.end + 2 } else { part };
            all += if all.is_empty() { "" } else { ", " };
            all += &new.value[part];
        }
    }
    Some(all)
}

/// The aliases with `new` in the place of this one, or without it. `None`: it is not among them.
pub fn other_alias(property: &Property, alias: &str, new: Option<&str>, properties: &PropertyLinks) -> Option<String> {
    let said = property.value.as_str();
    if !matches!(value_of(&property.name, said, properties), Value::Names(How::Alias)) {
        return None;
    }
    other_name(said, alias, new)
}

/// A list of names with `new` in the place of this one, or without it. `None`: it is not among them.
pub(crate) fn other_name(said: &str, name: &str, new: Option<&str>) -> Option<String> {
    let (all, mut now, mut from, mut is_there) = (names_at(said), String::new(), 0, false);
    for (i, part) in all.iter().enumerate() {
        if name_key(plain_name(&said[part.clone()])) != name_key(name) {
            continue;
        }
        is_there = true;
        let is_inside = said[..part.start].ends_with("[[") && said[part.end..].starts_with("]]");
        if let Some(new) = new {
            let has_comma = !is_inside && new.contains([',', '\u{ff0c}']);
            now += &said[from..part.start];
            now += &if has_comma { format!("[[{new}]]") } else { new.to_owned() };
            from = part.end;
        } else {
            // with the comma behind it, or that before the last one
            let signs = if is_inside { 2 } else { 0 };
            let start = |i: usize| all[i].start - if said[..all[i].start].ends_with("[[") { 2 } else { 0 };
            let end = all.get(i + 1).map_or(said.len(), |_| start(i + 1));
            now += &said[from..(part.start - signs).max(from)];
            from = end;
        }
    }
    now += &said[from..];
    is_there.then(|| now.trim().trim_end_matches([',', '\u{ff0c}']).trim_end().to_owned())
}

/// The name that such a part is: `#tea` and `#[[green tea]]` are written so, too.
pub(crate) fn plain_name(part: &str) -> &str {
    part.strip_prefix('#').map_or(part, bare)
}

/// `a, [[b, c]]`: names with commas between them, each without blanks and brackets; also with commas of full width.
pub(crate) fn names_at(value: &str) -> Vec<Range<usize>> {
    let (mut names, mut depth, mut from) = (Vec::new(), 0_u32, 0);
    let mut add = |part: Range<usize>| {
        let said = &value[part.clone()];
        let from = part.start + said.len() - said.trim_start().len();
        let name = said.trim();
        let inside = name.strip_prefix("[[").and_then(|n| n.strip_suffix("]]"));
        let from = if inside.is_some() { from + 2 } else { from };
        let name = inside.unwrap_or(name);
        if !name.is_empty() {
            names.push(from..from + name.len());
        }
    };
    let mut at = 0;
    while at < value.len() {
        let rest = &value[at..];
        let first = rest.chars().next().expect("not at the end");
        let len = if rest.starts_with("[[") {
            depth += 1;
            2
        } else if rest.starts_with("]]") {
            depth = depth.saturating_sub(1);
            2
        } else {
            if matches!(first, ',' | '，') && depth == 0 {
                add(from..at);
                from = at + first.len_utf8();
            }
            first.len_utf8()
        };
        at += len;
    }
    add(from..value.len());
    names
}

/// In a link the name stands behind one of these signs, never behind a letter; blanks may be between. Only the name of a
/// property may stand behind a word: `TODO soil:: wet`.
pub fn may_be_link(text: &[u8], place: Range<usize>) -> bool {
    if text[place.end..].starts_with(b"::") {
        return true;
    }
    let before = text[..place.start].iter().rev().find(|b| !b.is_ascii_whitespace() || **b == b'\n');
    matches!(before, None | Some(b'[' | b'#' | b'+' | b':' | b',' | b'(' | b'\n' | 0))
}
