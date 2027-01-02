//! THE ONE way from the text of a block to HTML: for paper as the window shows it, with the classes of its styles, and for a
//! piece that is taken along without them. A page of a website is to come out of it too (chapter 15).
use crate::own_html::harmless;
use crate::site::{Addresses, Attached};
use crate::take::{AddressKind, address_kind};
use page::{
    Beside, BlockLook, GivenId, Ground, Mark, MarkKind, Meaning, Quotation, Side, Size, Slot, SlotKind, Snapshot,
    WrittenHtml, attachment, quoted,
};
use rules::PageId;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

/// References in references are followed as far as the window does.
const REFERENCES: usize = 5;

/// What only paper needs, and what is found on the way.
pub(crate) struct Paper<'a> {
    pub(crate) graph: &'a Snapshot,
    pub(crate) shows_arrows: bool,
    /// Of nested names, where these are shown by their ends alone.
    pub(crate) endings: HashMap<String, String>,
    pub(crate) box_names: &'a BTreeMap<String, String>,
    pub(crate) missing: &'a str,
    pub(crate) empty_block: &'a str,
    pub(crate) pictures: BTreeSet<String>,
    pub(crate) quoted: BTreeSet<PageId>,
    pub(crate) still_reading: bool,
    /// A page of a website: what names, references and pictures lead to there.
    pub(crate) site: Option<&'a Addresses<'a>>,
}

/// `paper`: else plain HTML, in which nothing is asked of the graph.
#[derive(Default)]
pub(crate) struct Html<'a> {
    pub(crate) out: String,
    pub(crate) paper: Option<Paper<'a>>,
    pub(crate) drop_brackets: bool,
    pub(crate) drop_emphasis: bool,
    pub(crate) drop_tags: bool,
    /// Some letters of the block are read from the right: names, dates and code among them are read by themselves, as on the screen.
    pub(crate) is_mixed: bool,
    /// Those that it stands in just now.
    pub(crate) references: Vec<GivenId>,
    /// It stands in a link, in which there can be no other.
    pub(crate) in_link: bool,
}

/// The text of a block with what `page` says of it. `skip`: parts that are not to be seen, in order, none in another.
#[derive(Clone, Copy)]
pub(crate) struct Words<'t> {
    pub(crate) text: &'t str,
    pub(crate) marks: &'t [Mark],
    pub(crate) slots: &'t [Slot],
    pub(crate) skip: &'t [Range<usize>],
    /// HTML that the writer has put there, for a website.
    pub(crate) own: &'t [WrittenHtml],
}

/// THE ONE escaping for all XML and HTML, text and attributes.
pub(crate) fn escape(text: &str, in_attr: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' if in_attr => out.push_str("&#10;"),
            '\r' if in_attr => out.push_str("&#13;"),
            '\t' if in_attr => out.push_str("&#9;"),
            c if c < ' ' && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

pub(crate) fn picture_label(name: &str, file: &str) -> String {
    if !name.trim().is_empty() { name.trim().to_owned() } else { file.rsplit('/').next().unwrap_or(file).to_owned() }
}

pub(crate) fn letters_on(ground: &Ground) -> &'static str {
    match ground.is_dark {
        None => "inherit",
        Some(true) => "#f0f0ee",
        Some(false) => "#24262b",
    }
}

/// Without the signs of what is marked there.
pub(crate) fn inner_without_signs(text: &str, range: &Range<usize>, marks: &[Mark]) -> String {
    let (mut out, mut at) = (String::new(), range.start);
    let is_sign = |m: &&Mark| m.kind == MarkKind::Sign && range.start <= m.from && m.to <= range.end;
    for sign in marks.iter().filter(is_sign) {
        out.push_str(text.get(at..sign.from).unwrap_or_default());
        at = at.max(sign.to);
    }
    out + text.get(at..range.end).unwrap_or_default()
}

impl Words<'_> {
    /// The part of `range` from `at` on that is seen in one piece; first what is hidden is passed over.
    fn seen(&self, at: &mut usize, range: &Range<usize>) -> Option<usize> {
        while let Some(hidden) = self.skip.iter().find(|s| s.start <= *at && *at < s.end) {
            *at = hidden.end;
        }
        let next = self.skip.iter().map(|s| s.start).find(|start| start > at);
        (*at < range.end).then(|| next.map_or(range.end, |next| next.min(range.end)))
    }

    /// Is there more than blanks?
    pub(crate) fn says_anything(&self) -> bool {
        let mut at = 0;
        while let Some(end) = self.seen(&mut at, &(0..self.text.len())) {
            if !self.text[at..end].trim().is_empty() {
                return true;
            }
            at = end;
        }
        false
    }

    /// The rows of a table, each with its cells, without the blanks around their words.
    fn rows(&self, table: &Range<usize>) -> Vec<Vec<Range<usize>>> {
        let mut rows: Vec<(usize, Vec<Range<usize>>)> = Vec::new();
        for cell in self.marks.iter().filter(|m| m.kind == MarkKind::Cell && table.start <= m.from && m.to <= table.end)
        {
            let line = self.text[..cell.from].rfind('\n').map_or(0, |end| end + 1);
            let words = &self.text[cell.from..cell.to];
            let words = words.strip_prefix('|').unwrap_or(words);
            let from = cell.to - words.trim_start().len();
            let words = from..from + words.trim().len();
            match rows.last_mut() {
                Some((same, row)) if *same == line => row.push(words),
                _ => rows.push((line, vec![words])),
            }
        }
        rows.into_iter().map(|(_, row)| row).collect()
    }
}

impl<'a> Html<'a> {
    fn site(&self) -> Option<&'a Addresses<'a>> {
        self.paper.as_ref()?.site
    }
}

impl Html<'_> {
    /// The name of a page as it is shown.
    pub(crate) fn ending<'n>(&'n self, name: &'n str) -> &'n str {
        self.paper.as_ref().and_then(|p| p.endings.get(name)).map_or(name, String::as_str)
    }

    fn text(&mut self, text: &str) {
        self.out.push_str(&escape(text, false).replace('\n', "<br>\n"));
    }

    fn class(&self, class: &str) -> String {
        let apart =
            |kinds: &[&str]| kinds.iter().any(|kind| class.strip_prefix("mark ").is_some_and(|c| c.starts_with(kind)));
        let way = match () {
            () if !self.is_mixed => "",
            () if apart(&["Code", "State", "Priority", "Date"]) => " dir=\"ltr\"",
            () if apart(&["Tag", "PageLink", "BlockLink", "Address"]) => " dir=\"auto\"",
            () => "",
        };
        if self.paper.is_some() { format!(" class=\"{class}\"{way}") } else { String::new() }
    }

    fn begin(&mut self, tag: &str, class: &str) {
        let class = self.class(class);
        self.out.push_str(&format!("<{tag}{class}>"));
    }

    fn end(&mut self, tag: &str) {
        self.out.push_str(&format!("</{tag}>"));
    }

    /// What is in there leads to this address, unless it stands in a link already.
    fn leading(&mut self, class: &str, to: Option<String>, inner: impl FnOnce(&mut Self)) {
        let class = self.class(class);
        let Some(to) = to.filter(|_| !self.in_link) else {
            self.out.push_str(&format!("<span{class}>"));
            inner(self);
            return self.end("span");
        };
        self.out.push_str(&format!("<a{class} href=\"{}\">", escape(&to, true)));
        self.in_link = true;
        inner(self);
        self.in_link = false;
        self.end("a");
    }

    /// Of a website: where this name leads.
    fn address_of(&self, name: &str) -> Option<String> {
        let paper = self.paper.as_ref()?;
        paper.site?.of_name(paper.graph, name)
    }

    /// The name of a page by itself.
    pub(crate) fn page(&mut self, name: &str) {
        let (to, words) = (self.address_of(name), escape(self.ending(name), false));
        self.leading("page", to, |html| html.out.push_str(&words));
    }

    /// The same where it may be called otherwise.
    pub(crate) fn page_as(&mut self, name: &str, words: &str) {
        if words == name {
            return self.page(name);
        }
        let (to, words) = (self.address_of(name), escape(words, false));
        self.leading("page", to, |html| html.out.push_str(&words));
    }

    /// The same in a list of pages.
    pub(crate) fn entry(&mut self, name: &str) {
        let words = escape(self.ending(name), false);
        self.out.push_str("<li class=\"page\" dir=\"auto\">");
        match self.address_of(name) {
            Some(to) => self.leading("page", Some(to), |html| html.out.push_str(&words)),
            None => self.out.push_str(&words),
        }
        self.end("li");
    }

    /// Of a property of a page.
    pub(crate) fn value(&mut self, text: &str, marks: &[Mark], slots: &[Slot]) {
        self.inline(Words { text, marks, slots, skip: &[], own: &[] }, 0..text.len(), marks);
    }

    /// A picture, or what it is called where a website can't have it. `own`: further attributes.
    pub(crate) fn picture(&mut self, file: &str, label: &str, own: &str) {
        let (escaped, label) = (escape(file, true), escape(label, true));
        let Some(paper) = &mut self.paper else {
            return self.out.push_str(&format!("<img src=\"{escaped}\" alt=\"{label}\">"));
        };
        let Some(site) = paper.site else {
            paper.pictures.insert(file.to_owned());
            return self.out.push_str(&format!("<img data-file=\"{escaped}\" alt=\"{label}\"{own}>"));
        };
        self.out.push_str(&match site.of_file(file) {
            Attached::At(address) | Attached::Drawn { address, .. } => {
                format!("<img src=\"{}\" alt=\"{label}\" loading=\"lazy\"{own}>", escape(&address, true))
            }
            Attached::Missing => format!("<span class=\"missing\">{label}</span>"),
        });
    }

    /// `depth`: what a heading without a size of its own goes by; `None`: it stays plain.
    pub(crate) fn block(&mut self, words: Words<'_>, said: &Meaning, look: &BlockLook, depth: Option<u16>) {
        let Words { text, marks, skip, .. } = words;
        if marks.iter().any(|m| m.kind == MarkKind::Plain) {
            return self.plain(words);
        }
        let mut parts: Vec<&Mark> = Vec::new();
        for m in marks {
            use MarkKind::{Box, CodeBlock, Heading, Quote, Rule, Table};
            let is_part = matches!(m.kind, CodeBlock | Quote | Box(_) | Table { .. } | Rule | Heading(_));
            let is_free = !skip.iter().any(|s| s.start <= m.from && m.to <= s.end)
                && !parts.iter().any(|p| p.from < m.to && m.from < p.to);
            if is_part && is_free {
                parts.push(m);
            }
        }
        parts.sort_by_key(|m| m.from);
        let has_own = parts.first().is_some_and(|m| m.from == 0 && matches!(m.kind, MarkKind::Heading(_)));
        let size = match look.heading.filter(|_| !has_own) {
            Some(0) => depth.map(|depth| depth.saturating_add(1).min(6) as u8),
            size => size.map(|size| size.min(6)),
        };
        let before = std::mem::take(&mut self.out);
        let mut at = 0;
        for part in parts {
            let range = part.from..part.to;
            self.inline(words, at..range.start.max(at), marks);
            self.without_blank_ends(0);
            match &part.kind {
                MarkKind::CodeBlock => self.code_block(words, &range, said),
                MarkKind::Heading(size) => {
                    let tag = format!("h{}", (*size).clamp(1, 6));
                    self.begin(&tag, &format!("mark Heading {}", (*size).clamp(1, 6)));
                    self.inline(words, range, marks);
                    self.end(&tag);
                }
                MarkKind::Quote => {
                    self.out.push_str("<blockquote>");
                    self.lines(words, range);
                    self.end("blockquote");
                }
                MarkKind::Box(kind) => {
                    let class = self.class("box");
                    self.out.push_str(&format!("<aside{class} data-box=\"{}\">", escape(kind, true)));
                    self.lines(words, range);
                    self.end("aside");
                }
                MarkKind::Table { head, sides } => self.table(words, &range, *head, sides),
                _ => self.out.push_str("<hr>"),
            }
            at = part.to + usize::from(text.as_bytes().get(part.to) == Some(&b'\n'));
        }
        self.inline(words, at..text.len(), marks);
        self.without_blank_ends(0);
        let own = std::mem::replace(&mut self.out, before);
        match size.filter(|_| !own.is_empty()) {
            Some(size) => {
                self.begin(&format!("h{size}"), &format!("mark Heading {size}"));
                self.out.push_str(&own);
                self.end(&format!("h{size}"));
            }
            None => self.out.push_str(&own),
        }
    }

    /// Too large to be read.
    fn plain(&mut self, words: Words<'_>) {
        let (mut at, on_paper) = (0, self.paper.is_some());
        self.begin("div", "plain-block");
        while let Some(end) = words.seen(&mut at, &(0..words.text.len())) {
            let text = &words.text[at..end];
            if on_paper {
                self.out.push_str(&escape(text, false))
            } else {
                self.text(text)
            }
            at = end;
        }
        self.end("div");
    }

    fn lines(&mut self, words: Words<'_>, range: Range<usize>) {
        let from = self.out.len();
        self.inline(words, range, words.marks);
        self.without_blank_ends(from);
    }

    /// Takes the line ends off that stand first and last in what was written from there on.
    fn without_blank_ends(&mut self, from: usize) {
        const END: &str = "<br>\n";
        while self.out[from..].ends_with(END) {
            self.out.truncate(self.out.len() - END.len());
        }
        while self.out[from..].starts_with(END) {
            self.out.replace_range(from..from + END.len(), "");
        }
    }

    fn code_block(&mut self, words: Words<'_>, range: &Range<usize>, said: &Meaning) {
        let code = said.code.iter().find(|c| c.lines.start <= range.start && range.end <= c.lines.end);
        let body = code.map_or(range.clone(), |c| c.body.clone());
        let body = words.text.get(body.clone()).map_or(range.clone(), |_| body);
        let result = |s: &'_ Slot| match &s.what {
            SlotKind::Calculated { beside, .. } if range.start <= s.from && s.to <= range.end => {
                Some((s.from, beside.clone()))
            }
            _ => None,
        };
        let results: Vec<_> = words.slots.iter().filter(|_| self.paper.is_some()).filter_map(result).collect();
        let text = &words.text[body.clone()];
        self.begin("pre", if results.is_empty() { "code-block" } else { "code-block calc-block" });
        self.out.push_str("<code>");
        if results.is_empty() {
            self.out.push_str(&escape(text.strip_suffix('\n').unwrap_or(text), false));
        } else {
            let mut at = body.start;
            for line in text.trim_end_matches('\n').split('\n') {
                self.out.push_str(if at > body.start { "\n" } else { "" });
                self.out.push_str(&format!("<span class=\"calc-line\"><span>{}</span>", escape(line, false)));
                let end = at + line.trim_end_matches('\r').len();
                let (class, result) = match results.iter().find(|(from, _)| *from == end) {
                    Some((_, Beside::Result(result))) => ("result", result.as_str()),
                    Some((_, Beside::Marked(_))) => ("unmet", "?"),
                    _ => ("", ""),
                };
                if !class.is_empty() {
                    let result = escape(result, false);
                    self.out.push_str(&format!(
                        "<span class=\"slot calculated\"><span class=\"{class}\">{result}</span></span>"
                    ));
                }
                self.out.push_str("</span>");
                at += line.len() + 1;
            }
        }
        self.out.push_str("</code></pre>");
    }

    fn table(&mut self, words: Words<'_>, range: &Range<usize>, has_head: bool, sides: &[Option<Side>]) {
        let on_paper = self.paper.is_some();
        self.out.push_str(if on_paper { "<div class=\"text-table\"><table>" } else { "<table>" });
        let rows = words.rows(range);
        let close = match rows.len() {
            0 => "</table>",
            1 if has_head => "</thead></table>",
            _ => "</tbody></table>",
        };
        for (i, row) in rows.into_iter().enumerate() {
            let is_head = i == 0 && has_head;
            self.out.push_str(match i {
                0 if has_head => "<thead><tr>",
                0 => "<tbody><tr>",
                1 if has_head => "</thead><tbody><tr>",
                _ => "<tr>",
            });
            for (column, cell) in row.into_iter().enumerate() {
                let tag = if is_head { "th" } else { "td" };
                let side = match sides.get(column).copied().flatten() {
                    Some(Side::Center) => self.class("Center"),
                    Some(Side::Right) => self.class("Right"),
                    _ => String::new(),
                };
                self.out.push_str(&format!("<{tag}{side}{}>", if on_paper { " dir=\"auto\"" } else { "" }));
                self.inline(words, cell, words.marks);
                self.end(tag);
            }
            self.out.push_str("</tr>");
        }
        self.out.push_str(close);
        self.out.push_str(if on_paper { "</div>" } else { "" });
    }

    /// `marks`: those that are still to be drawn, as one may stand in another of the same length.
    fn inline(&mut self, words: Words<'_>, range: Range<usize>, marks: &[Mark]) {
        let (text, on_paper, mut at) = (words.text, self.paper.is_some(), range.start);
        while let Some(end) = words.seen(&mut at, &range) {
            let is_slot = |s: &&Slot| {
                let is_drawn = match s.what {
                    SlotKind::Picture { .. } | SlotKind::Formula { .. } => true,
                    SlotKind::Reference(_) | SlotKind::Media { .. } | SlotKind::Moment(_) => on_paper,
                    _ => false,
                };
                is_drawn && s.from >= at && s.to <= end
            };
            let slot = words.slots.iter().filter(is_slot).min_by_key(|s| s.from);
            let is_mark = |(_, m): &(usize, &Mark)| m.from >= at && m.to <= end && is_inline(&m.kind, on_paper);
            let mark = marks.iter().enumerate().filter(is_mark);
            let mark = mark.min_by_key(|(i, m)| (m.from, std::cmp::Reverse(m.to), *i));
            // what says only how words look, or is a player, is drawn as such
            let other = slot.map(|s| s.from).into_iter().chain(mark.map(|(_, m)| m.from)).min();
            let is_first = |own: &&WrittenHtml| match other {
                Some(other) => own.part.start < other || own.is_meant && own.part.start == other,
                None => true,
            };
            let own = words.own.iter().find(|own| own.part.start >= at && own.part.end <= end);
            if let Some(own) = own.filter(is_first) {
                self.text(&text[at..own.part.start]);
                self.own_html(own);
                at = own.part.end;
                continue;
            }
            if let Some(slot) = slot.filter(|s| mark.is_none_or(|(_, m)| s.from <= m.from)) {
                self.text(&text[at..slot.from]);
                self.slot(text, slot);
                at = slot.to;
            } else if let Some((i, mark)) = mark {
                self.text(&text[at..mark.from]);
                at = mark.to;
                if matches!(mark.kind, MarkKind::Fence | MarkKind::Language) {
                    at += usize::from(at < end && text.as_bytes()[at] == b'\n');
                } else {
                    self.mark(words, mark, &marks[i + 1..]);
                }
            } else {
                self.text(&text[at..end]);
                at = end;
            }
        }
    }

    fn own_html(&mut self, own: &WrittenHtml) {
        let site = self.site();
        let file = |address: &str| match site?.of_file(&attachment(address)?.0) {
            Attached::At(way) | Attached::Drawn { address: way, .. } => Some(way),
            Attached::Missing => None,
        };
        self.out.push_str(&harmless(&own.html, own.is_meant, self.in_link, &file));
    }

    /// The place of words that are covered.
    pub(crate) fn covered(&mut self, words: &str) {
        self.begin("span", "mark Cloze");
        self.out.push_str(&"\u{a0}".repeat(words.chars().count()));
        self.end("span");
    }

    fn mark(&mut self, words: Words<'_>, mark: &Mark, rest: &[Mark]) {
        let (text, inner, on_paper) = (words.text, mark.from..mark.to, self.paper.is_some());
        let emphasis = !self.drop_emphasis;
        let (tag, class) = match &mark.kind {
            MarkKind::Sign | MarkKind::Fence | MarkKind::Language => return,
            MarkKind::Shown(letters) => return self.text(letters),
            MarkKind::Typed(sign) if self.paper.as_ref().is_some_and(|p| p.shows_arrows) => {
                return self.out.push(*sign);
            }
            MarkKind::Path(name) => match self.paper.as_ref().and_then(|p| p.endings.get(name)).cloned() {
                Some(ending) => return self.text(&ending),
                None => ("", ""),
            },
            MarkKind::Becomes { text, marks } => {
                self.begin("span", "instead becomes");
                self.inline(Words { text, marks, slots: &[], skip: &[], own: &[] }, 0..text.len(), marks);
                return self.end("span");
            }
            MarkKind::Bullet(letters) if on_paper => {
                let letters = escape(letters, false);
                return self.out.push_str(&format!("<span class=\"instead bullet\">{letters}</span> "));
            }
            MarkKind::Bullet(letters) => return self.text(&format!("{letters} ")),
            MarkKind::Check(done) if on_paper => {
                let (class, sign) = if *done { (" done", "☑") } else { ("", "☐") };
                return self.out.push_str(&format!("<span class=\"instead check{class}\">{sign}</span> "));
            }
            MarkKind::Check(done) => return self.text(if *done { "[x] " } else { "[ ] " }),
            MarkKind::BoxName(name) => {
                let shown = self.paper.as_ref().and_then(|p| p.box_names.get(name)).unwrap_or(name).clone();
                let (tag, blank) = if on_paper { ("span", "") } else { ("strong", " ") };
                self.begin(tag, "instead box-name");
                self.text(&shown);
                self.end(tag);
                return self.out.push_str(blank);
            }
            MarkKind::Code => {
                self.begin("code", "mark Code");
                self.out.push_str(&escape(&inner_without_signs(text, &inner, rest), false));
                return self.end("code");
            }
            // as on the screen: seen by who points at it
            MarkKind::Cloze if self.site().is_some() => {
                self.out.push_str("<span class=\"mark Cloze\" tabindex=\"0\">");
                self.out.push_str(&escape(&inner_without_signs(text, &inner, rest), false));
                return self.end("span");
            }
            // on paper only its place is seen, and nobody copies it out of the file
            MarkKind::Cloze => {
                return self.covered(&inner_without_signs(text, &inner, rest));
            }
            MarkKind::Tag(_) if self.drop_tags => return,
            MarkKind::Tag(_) | MarkKind::PageLink(_) if !on_paper => {
                let is_link = matches!(mark.kind, MarkKind::PageLink(_));
                self.out.push_str(if is_link { "<span class=\"page-link\">" } else { "<span class=\"tag\">" });
                let mut signs =
                    rest.iter().filter(|m| m.kind == MarkKind::Sign && inner.start <= m.from && m.to <= inner.end);
                if !is_link || !self.drop_brackets && signs.all(|m| m.to - m.from == 2) {
                    self.out.push_str(&escape(&text[inner], false));
                } else {
                    self.inline(words, inner, rest);
                }
                return self.end("span");
            }
            MarkKind::Address(address) if address_kind(address) == AddressKind::WebOrMail => {
                let to = Some(address.clone());
                return self.leading("mark Address", to, |html| html.inline(words, inner, rest));
            }
            MarkKind::Address(address) if self.site().is_some() => {
                let site = self.site();
                let to = attachment(address).zip(site).and_then(|((file, place), site)| match site.of_file(&file) {
                    Attached::At(to) => Some(to + &place),
                    Attached::Drawn { .. } | Attached::Missing => None,
                });
                return self.leading("mark Address", to, |html| html.inline(words, inner, rest));
            }
            MarkKind::PageLink(name) | MarkKind::Tag(name) => {
                let class = if matches!(mark.kind, MarkKind::Tag(_)) { "mark Tag" } else { "mark PageLink" };
                let to = self.address_of(name);
                return self.leading(class, to, |html| html.inline(words, inner, rest));
            }
            MarkKind::BlockLink(id) => {
                let to = self.paper.as_ref().and_then(|p| p.site?.of_block(p.graph, id));
                return self.leading("mark BlockLink", to, |html| html.inline(words, inner, rest));
            }
            MarkKind::State(state) => {
                self.begin("span", &format!("mark State {state:?}"));
                self.inline(words, inner, rest);
                return self.end("span");
            }
            MarkKind::Colored(colours) if emphasis => {
                let letters = colours.letters.as_deref().or_else(|| colours.ground.as_ref().map(letters_on));
                let style = [
                    letters.map(|colour| format!("color:{}", escape(colour, true))),
                    colours.ground.as_ref().map(|g| format!("background-color:{}", escape(&g.color, true))),
                    colours.line.as_ref().map(|colour| format!("text-decoration:underline {}", escape(colour, true))),
                ];
                let style = style.into_iter().flatten().collect::<Vec<_>>().join(";");
                self.out.push_str(&format!("<span style=\"{style}\">"));
                self.inline(words, inner, rest);
                return self.end("span");
            }
            MarkKind::Priority(_) => ("span", "mark Priority"),
            MarkKind::Date { which, .. } if self.site().is_some() => {
                // as in the window (ui/src/surface/glass/look.ts), without its brackets
                let said = text[inner].split_once(':').map_or("", |(_, said)| said).trim();
                let said = said.get(1..said.len().saturating_sub(1)).unwrap_or(said);
                let said = escape(said, false);
                return self.out.push_str(&format!("<span class=\"date-chip {which:?}\" dir=\"ltr\">{said}</span>"));
            }
            MarkKind::Date { .. } => ("span", "mark Date"),
            MarkKind::Property => ("span", "mark Property"),
            MarkKind::Footnote => ("span", "mark Footnote"),
            MarkKind::Bold if emphasis => ("strong", "mark Bold"),
            MarkKind::Italic if emphasis => ("em", "mark Italic"),
            MarkKind::Strike if emphasis => ("del", "mark Strike"),
            MarkKind::Underline if emphasis => ("u", "mark Underline"),
            MarkKind::Highlight if emphasis => ("mark", "mark Highlight"),
            MarkKind::Raised if emphasis => ("sup", "mark Raised"),
            MarkKind::Lowered if emphasis => ("sub", "mark Lowered"),
            MarkKind::Keys => ("kbd", "mark Keys"),
            _ => ("", ""),
        };
        if tag.is_empty() {
            return self.inline(words, inner, rest);
        }
        self.begin(tag, class);
        self.inline(words, inner, rest);
        self.end(tag);
    }

    fn slot(&mut self, text: &str, slot: &Slot) {
        let written = escape(&text[slot.from..slot.to], false);
        match (&slot.what, &mut self.paper) {
            (SlotKind::Picture { file, name, .. }, None) => self.picture(file, &picture_label(name, file), ""),
            (SlotKind::Picture { file, name, size, .. }, Some(_)) => {
                let (around, own) = match size {
                    Size::Own => (String::new(), String::new()),
                    Size::Part(part) => (format!(" style=\"width:{part}%\""), " class=\"sized\"".into()),
                    Size::Wide(wide) => (format!(" style=\"width:{wide}px\""), " class=\"sized\"".into()),
                    Size::High(high) => (String::new(), format!(" class=\"sized\" style=\"height:{high}px\"")),
                };
                self.out.push_str(&format!("<span class=\"slot picture\"{around}>"));
                self.picture(file, &picture_label(name, file), &own);
                self.end("span");
            }
            (SlotKind::Formula { .. }, None) => {
                self.out.push_str(&format!("<span class=\"formula\">{written}</span>"));
            }
            (SlotKind::Formula { tex, display, .. }, Some(_)) => {
                let (class, tex) = (if *display { " display" } else { "" }, escape(tex, true));
                self.out.push_str(&format!(
                    "<span class=\"slot math{class}\"><span class=\"frame\"><span class=\"formula\" data-tex=\"{tex}\" data-display=\"{}\">{written}</span></span></span>",
                    u8::from(*display)
                ));
            }
            (SlotKind::Reference(id), Some(_)) => self.reference(id),
            (SlotKind::Media { file, video, .. }, Some(Paper { site: Some(site), .. })) => {
                let tag = if *video { "video" } else { "audio" };
                let label = escape(&picture_label("", file), true);
                self.out.push_str(&match site.of_file(file) {
                    Attached::At(to) => {
                        let to = escape(&to, true);
                        format!("<{tag} controls preload=\"none\" src=\"{to}\" title=\"{label}\"></{tag}>")
                    }
                    Attached::Drawn { .. } | Attached::Missing => format!("<span class=\"missing\">{label}</span>"),
                });
            }
            // nothing plays there: what it is called
            (SlotKind::Media { file, .. }, Some(_)) => self.out.push_str(&escape(&picture_label("", file), false)),
            (SlotKind::Moment(seconds), Some(_)) => self.out.push_str(&format!("{}:{:02}", seconds / 60, seconds % 60)),
            _ => {}
        }
    }

    fn reference(&mut self, id: &GivenId) {
        let Some(paper) = &mut self.paper else { return };
        let hint = |words: &str| format!("<span class=\"hint\">{}</span>", escape(words, false));
        const CLASS: &str = "slot reference mark BlockLink";
        const BEGIN: &str = "<span class=\"slot reference mark BlockLink";
        if self.references.len() >= REFERENCES || self.references.contains(id) {
            return self.out.push_str(&format!("{BEGIN}\">{}</span>", hint("…")));
        }
        let graph = paper.graph;
        let answer = graph.directory.who_has(id, &graph.pages);
        paper.still_reading |= matches!(answer, page::Answer::NotYet);
        let found = match answer {
            page::Answer::Is(Some((page, block))) => {
                paper.quoted.insert(page);
                graph.pages.get(page).and_then(|page| Some((page.block(block)?, page.kind())))
            }
            _ => None,
        };
        let Some((block, kind)) = found else {
            return self.out.push_str(&format!("{BEGIN} gone\">{}</span>", hint(paper.missing)));
        };
        let (quoted, empty) = (quoted(block, kind, &graph.settings.macros), hint(paper.empty_block));
        let to = paper.site.and_then(|site| site.of_block(graph, id));
        self.leading(CLASS, to, |html| html.quotation(id, &quoted, &empty));
    }

    fn quotation(&mut self, id: &GivenId, quoted: &Quotation, empty: &str) {
        if let Some(done) = quoted.ticked {
            let (class, sign) = if done { (" done", "☑") } else { ("", "☐") };
            self.out.push_str(&format!("<span class=\"tick{class}\">{sign}</span>"));
        }
        if quoted.text.is_empty() {
            self.out.push_str(empty);
        } else {
            self.references.push(id.clone());
            let words = Words { text: &quoted.text, marks: &quoted.marks, slots: &quoted.slots, skip: &[], own: &[] };
            self.inline(words, 0..quoted.text.len(), &quoted.marks);
            self.references.pop();
        }
        self.out.push_str(if quoted.more { "<span class=\"hint\"> …</span>" } else { "" });
    }
}

/// In what goes along, macros and references have been put in as words, and the rest of these stay as they are written.
fn is_inline(kind: &MarkKind, on_paper: bool) -> bool {
    use MarkKind::*;
    match kind {
        Becomes { .. }
        | Typed(_)
        | Path(_)
        | BlockLink(_)
        | State(_)
        | Priority(_)
        | Date { .. }
        | Property
        | Footnote
        | Cloze => on_paper,
        CodeText(_) | CodeBlock | Quote | Box(_) | Item | Rule | Table { .. } | Cell | Heading(_) | Plain => false,
        _ => true,
    }
}
