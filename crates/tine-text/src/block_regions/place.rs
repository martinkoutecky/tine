//! Where a row Tine writes stands in a block: the one answer for every writer
//! (fold, id, properties, dates, clocks, and the editor's hidden rows).
//!
//! - After the title and its planning; a Markdown id or list row at the end.
//! - A block that opens with a table, a quote or a footnote has no title: before
//!   it, as OG `frontend.util.property/insert-property` (its `has-title?`).
//! - A task or heading with such content on its title line: at the end, after an
//!   empty line where the content would take the row in. That line stays whole.
//!   An Org drawer is read only at the title, so there it does break the line.
//! - The end only where the parser reads the row there and no quote ends the block.
use super::{newline, raw_range, splice, whole_line, BlockRegions, Planning, Property, Range};
use crate::block_text::Coords;
use lsdoc::ast::Block;

#[derive(PartialEq)]
pub(super) enum Opening {
    Title,
    Bare,
    Marked,
}

impl BlockRegions {
    /// What the title line holds. One parse of the block.
    pub(super) fn opening(&self, raw: &str, org: bool) -> Opening {
        let Some(text) = super::read(raw, org) else {
            return Opening::Title;
        };
        let lead = text.positions().content_start();
        let [Block::Bullet {
            inline,
            span: Some(span),
            ..
        }
        | Block::Heading {
            inline,
            span: Some(span),
            ..
        }, next, ..] = text.tree()
        else {
            return Opening::Title;
        };
        let end = text.positions().covers(*span).end;
        let taking = matches!(
            next,
            Block::Table { .. } | Block::Quote { .. } | Block::FootnoteDef { .. }
        );
        if !inline.is_empty() || raw[lead..end].contains('\n') {
            Opening::Title
        } else if self.header.marks_title() {
            match next {
                Block::Paragraph { .. } | Block::Properties { .. } | Block::Drawer { .. } => {
                    Opening::Title
                }
                _ => Opening::Marked,
            }
        } else if taking || self.endless_literal(raw, org, lead) {
            Opening::Bare
        } else {
            Opening::Title
        }
    }
    /// Whether the code or formula the block opens with takes in every later
    /// line (`\begin{x}` without its end). One parse for a block that is one
    /// such container, else none.
    fn endless_literal(&self, raw: &str, org: bool, lead: usize) -> bool {
        const PROBE: &str = "SCHEDULED: <2026-01-01 Thu>";
        (self.literals.iter()).any(|r| r.0 == lead && whole_line(raw, *r).1 == raw.len())
            && self.at_end(raw, org, PROBE, &|| false).is_none()
    }
    /// Where the rows that end `raw` begin, if a property group is among them: that
    /// group, with the dates and drawers after it.
    fn last_rows(&self, raw: &str) -> Option<usize> {
        let drawers = self.drawers.iter().map(|d| whole_line(raw, d.range));
        let others = self.planning.iter().map(|p| p.line).chain(drawers);
        let groups = self.property_regions.iter().map(|r| (*r, true));
        let mut rows: Vec<_> = others.map(|r| (r, false)).chain(groups).collect();
        super::sort_by_start(&mut rows, |(r, _)| r.1);
        let (mut at, mut start) = (raw.len(), None);
        // Once, from the last row back: each must end where the next one begins.
        for (row, group) in rows.into_iter().rev() {
            #[cfg(test)]
            tests::ROWS.set(tests::ROWS.get() + 1);
            if row.1 == at && row.0 < at {
                at = row.0;
                start = if group { Some(at) } else { start };
            }
        }
        start
    }
    /// The one end-of-block rule: the edits of `raw` that put `rows` after its last
    /// line, or `None` where the parser would not read them there. They never lean on
    /// the rows that already stand there: the parser is asked without those, since a
    /// copy can drop them. Under a quote the one empty line goes before them all.
    pub(super) fn at_end(
        &self,
        raw: &str,
        org: bool,
        rows: &str,
        marked: &dyn Fn() -> bool,
    ) -> Option<Vec<(Range, String)>> {
        let ended = raw.is_empty() || raw.ends_with('\n');
        let ending = if ended { "" } else { newline(raw) };
        let (end, last) = (raw.len(), self.last_rows(raw));
        let at = last.unwrap_or(end);
        let mut out = [&raw[..at], if at == end { ending } else { "" }].concat();
        let place = out.len();
        let mut parted = last.is_some() && out.lines().last().map(str::trim) == Some("");
        loop {
            // Org reads a date in more places than a drawer. The rows that follow a date
            // must not lean on it, so what is asked there is the drawer.
            let stricter = org && !parted && marked();
            let row = if stricter { ":LOGBOOK:\n:END:" } else { rows };
            if reads_row_at(&[&out, row].concat(), org, out.len(), parted) {
                return Some(vec![
                    (Range(at, at), out.split_off(place)),
                    (Range(end, end), [ending, rows].concat()),
                ]);
            }
            if parted || last.is_none() && !marked() {
                return None;
            }
            out.push_str(newline(raw));
            parted = true;
        }
    }
    /// The place at the title, before any planning.
    fn title_place(&self, raw: &str, org: bool, opening: &Opening) -> usize {
        if *opening == Opening::Bare {
            let lead = crate::bound::block_content_start(raw);
            raw[..lead].rfind('\n').map_or(0, |p| p + 1)
        } else {
            self.title_end(raw, org)
        }
    }
    /// The place at the title for a property row or a drawer.
    pub(super) fn row_place(&self, raw: &str, org: bool, opening: &Opening) -> usize {
        self.after_planning(self.title_place(raw, org, opening))
    }
    /// The editor's hidden Markdown rows under text without a property group.
    /// `raw` keeps its last line, an empty one too.
    pub(crate) fn reattach_properties(&self, raw: &str, hidden: &str) -> String {
        // Typing: most text takes the rows at the end, and costs that one parse.
        let opening = std::cell::LazyCell::new(|| self.opening(raw, false));
        let marked = || *opening == Opening::Marked;
        let text = format!("{raw}\n");
        let end = self.at_end(&text, false, hidden, &marked);
        let hidden = hidden.strip_suffix('\r').unwrap_or(hidden);
        let end = end.map(|edits| splice(&text, edits));
        end.unwrap_or_else(|| self.inserted(raw, self.group_place(raw, &opening), hidden))
    }
    /// Dates for the place `at`. A block's first line is its title, and Logseq
    /// takes no date from it: at the first byte it goes after an empty line.
    pub(super) fn below_title_line(raw: &str, at: usize, row: &str) -> String {
        [if at == 0 { newline(raw) } else { "" }, row].concat()
    }
    /// `edits` (what the write does to the title line of `raw`) and those that put the date
    /// rows `row` in it, and whether the rows are read there. Where no place reads them
    /// they stand at the title.
    pub(super) fn dated(
        &self,
        raw: &str,
        org: bool,
        which: &str,
        row: &str,
        mut edits: Vec<(Range, String)>,
    ) -> (Vec<(Range, String)>, bool) {
        let opening = self.opening(raw, org);
        let at = self.title_place(raw, org, &opening);
        let place = Self::insertion(raw, at, &Self::below_title_line(raw, at, row));
        let below = raw.len() - at + place.1.len() - place.1.find(row).unwrap_or(0);
        edits.push(place);
        let out = splice(raw, edits.clone());
        // A definition under the title would take the (last) date as its term.
        let start = out.len() - below + row.rfind('\n').map_or(0, |p| p + 1);
        // The reader lists no closing date; its place is the title's.
        let read = which == "Closed" || reads_row_at(&out, org, start, true);
        if opening != Opening::Marked && read {
            return (edits, true);
        }
        let end = self.at_end(raw, org, row, &|| true);
        let read = end.is_some();
        if let Some(end) = end {
            edits.pop();
            edits.extend(end);
        }
        (edits, read)
    }
    /// The dates a write of kind `which` replaces or clears, the block's own before those of
    /// its title line. The one answer for the edit and for what the picker starts from.
    pub(super) fn picked_over<'a>(&'a self, which: &'a str) -> impl Iterator<Item = &'a Planning> {
        let dates = self.planning.iter().chain(&self.title_dates);
        dates.filter(move |date| date.kind == which)
    }
    /// What the date picker starts from: the first date a pick of kind `which` replaces.
    pub fn picked_over_date<'a>(&'a self, which: &'a str) -> Option<&'a serde_json::Value> {
        self.picked_over(which).next().map(|date| &date.date)
    }
    /// The edit of `raw` that takes the dates `taken` out of its title line, if there are
    /// any. The other dates stay there.
    pub(super) fn title_without(&self, raw: &str, taken: &[&Planning]) -> Option<(Range, String)> {
        let line = taken.first()?.line.slice(raw);
        let kept = self.title_dates.iter().filter(|date| !taken.contains(date));
        let kept: Vec<_> = kept.map(|date| date.timestamp.slice(raw)).collect();
        let end = line.trim_end_matches(['\r', '\n']).len();
        Some((Range(0, end), kept.join(" ")))
    }
    /// `out`, an edit of `raw`, with an empty first line where the edit left a date
    /// line first: there it would be the title, and the block would lose its date.
    /// Parses only where the first line starts like a date.
    pub(crate) fn keep_dated(&self, raw: &str, org: bool, out: String) -> String {
        let opens = |key: &str| {
            let start = out.split('\n').next().unwrap_or("").trim_start();
            (start.get(..key.len())).is_some_and(|start| start.eq_ignore_ascii_case(key))
        };
        if self.title_dates.is_empty()
            && out != raw
            && ["SCHEDULED:", "DEADLINE:", "CLOSED:"]
                .into_iter()
                .any(opens)
            && !super::parse(&out, org).title_dates.is_empty()
        {
            return Self::below_title_line(raw, 0, &out);
        }
        out
    }
    /// `out`, a block whose planning was taken away, without the empty first
    /// line [`Self::dated`] put above it.
    pub(super) fn without_planning_line(&self, raw: &str, org: bool, out: &str) -> String {
        let nl = newline(raw);
        let ours = raw.starts_with(nl) && self.planning.iter().any(|p| p.line.0 == nl.len());
        let bare = |rest: &str| super::parse(rest, org).opening(rest, org) == Opening::Bare;
        let rest = out.strip_prefix(nl).filter(|rest| ours && bare(rest));
        rest.unwrap_or(out).to_string()
    }
}

/// Whether the parser reads a row written at `start` as the block's own
/// property, drawer or date, and (unless `after_quote`) no `>` quote stands right before it.
fn reads_row_at(raw: &str, org: bool, start: usize, after_quote: bool) -> bool {
    let Some(text) = super::read(raw, org) else {
        return false;
    };
    let opens = |b: &Block| match b {
        Block::Quote { span, .. } => raw_range(raw, span, Coords::Block(text.positions())),
        _ => None,
    };
    if !after_quote
        && (crate::swallowed_rows::final_quote(text.tree()).and_then(opens))
            .is_some_and(|r| r.slice(raw).trim_start().starts_with('>'))
    {
        return false;
    }
    let (regions, planning) = super::from_blocks_with_planning(raw, org, &text);
    let own = |p: &Property| p.primary && p.sheet_field && !regions.is_swallowed(p);
    (regions.properties.iter()).any(|p| p.line.0 == start && own(p))
        || regions.drawers.iter().any(|d| d.range.0 == start)
        || (planning.iter()).any(|p| p.line_start == start && p.top_level)
}

#[cfg(test)]
mod tests {
    use super::super::{parse, whole_line, Range};
    std::thread_local! {
        /// Rows [`BlockRegions::last_rows`](super::BlockRegions::last_rows) looked at.
        pub(super) static ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    /// The rows that end a block are walked once, however many there are, and the
    /// answer is that of asking anew at every row.
    #[test]
    fn the_rows_that_end_a_block_are_walked_once() {
        const ROW: &str = "SCHEDULED: <2026-01-01 Thu>\n";
        const LOG: &str = ":LOGBOOK:\nCLOCK: [2026-01-01 Thu 08:00:00]\n:END:\n";
        for (org, raw) in [
            (false, format!("Title\n{}", ROW.repeat(500))),
            (false, format!("Title\nid:: x\n{}", ROW.repeat(500))),
            (false, format!("Title\n{}", LOG.repeat(200))),
            (
                false,
                format!("Title\n{}", format!("a:: b\n{ROW}{LOG}").repeat(100)),
            ),
            (
                true,
                format!("Title\n{}", format!("{ROW}{LOG}").repeat(100)),
            ),
            (false, format!("Title\na:: b\n\nbody\n{}", ROW.repeat(100))),
        ] {
            let r = parse(&raw, org);
            let drawers = r.drawers.iter().map(|d| whole_line(&raw, d.range));
            let others: Vec<_> = r.planning.iter().map(|p| p.line).chain(drawers).collect();
            let (mut at, mut start) = (raw.len(), None);
            loop {
                let ends = |r: &&Range| r.1 == at && r.0 < at;
                if let Some(group) = r.property_regions.iter().rfind(ends) {
                    (at, start) = (group.0, Some(group.0));
                } else if let Some(row) = others.iter().rfind(ends) {
                    at = row.0;
                } else {
                    break;
                }
            }
            ROWS.set(0);
            assert_eq!(r.last_rows(&raw), start, "{:?}", &raw[..40]);
            assert!(others.len() >= 100);
            assert!(ROWS.get() <= others.len() + r.property_regions.len());
        }
    }
}
