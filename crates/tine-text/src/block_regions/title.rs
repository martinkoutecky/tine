//! A block's title, and the one place that changes it.
//!
//! - The title is the first line with text that is no property, date or drawer; without one it is a
//!   new empty line. A block whose first text is code has none, and is left alone.
//! - Dates alone on the block's first line are title text (`title_dates`), so that line is the title.
//! - A first row of a table, quote or list is a title only where nothing stands above it, not even a blank line.
//! - The marks of a title are those it has once it stands first ([`Edit::TitleFirst`]).
//! - What already is as asked leaves the text byte for byte.
//! - Else the title line is taken apart and written anew, heading, state, priority and text with one
//!   space after each mark, and stands first. What stood above it follows, blank lines go.
//! - Markup or code among the title's words that ends below its line moves as one with it.
use super::{newline, parse, raw_range, scan::flow_inline, BlockRegions, Edit, Header, Range};
use crate::block_text::Coords;
use lsdoc::ast::{Block, Inline, Span};

/// What a command wants of the title. An absent part stays, an empty one is taken away.
pub(super) struct Title {
    /// `1` to `6`, or `true` for the level of the block's depth. Org keeps both as a property.
    pub heading: Option<String>,
    pub marker: Option<String>,
    pub priority: Option<String>,
    /// Written after the title's text, as a tag is. Empty: the title only comes first.
    pub append: Option<String>,
}

impl BlockRegions {
    pub(super) fn set_title(&self, raw: &str, org: bool, want: Title) -> Result<String, String> {
        let Some(line) = self.title_line(raw, org) else {
            return Ok(raw.to_string());
        };
        let heading = want.heading.as_deref();
        let level = heading.map(|level| level.parse().unwrap_or(0));
        let level = level.filter(|_| !org);
        let same = |want: &Option<String>, has: &Option<String>| {
            want.is_none() || want.as_deref() == Some(has.as_deref().unwrap_or(""))
        };
        let holds = |h: &Header| {
            same(&want.marker, &h.marker)
                && same(&want.priority, &h.priority)
                && (level.is_none() || level == Some(h.heading.unwrap_or(0)))
        };
        // A new empty line stands first only once a line ending follows it.
        let stands = line.0 == 0 && (line.1 > 0 || !raw.starts_with(|c| c != '\r' && c != '\n'));
        let appended = want.append.is_none() || want.append.as_deref() == Some("") && stands;
        let mut text = raw.to_string();
        // A mark before dates would hide them, so they go below it; a tag leaves them.
        let marks = want.marker.is_some() || want.priority.is_some() || level.is_some();
        let first = self.title_first(raw, org, line, marks);
        let title = parse(&first, org);
        if !(appended && holds(&self.header) && holds(&title.header)) {
            match title.written(&first, org, level, &want) {
                Some(written) => text = written,
                None => return Ok(text),
            }
        }
        let Some(heading) = heading else {
            return Ok(text);
        };
        let value = Some(heading.to_string()).filter(|h| h == "true" || org && !h.is_empty());
        let key = "heading".to_string();
        let edit = Edit::Property {
            key,
            value,
            exact: false,
        };
        parse(&text, org).apply(&text, org, edit)
    }

    /// `raw` as a mark set on its title finds it: the title first, its dates below it.
    pub(super) fn with_title_first(&self, raw: &str, org: bool) -> String {
        let line = self.title_line(raw, org);
        line.map_or_else(
            || raw.to_string(),
            |line| self.title_first(raw, org, line, true),
        )
    }

    /// Where the title stands in `raw`: its line without the line ending, or an empty place for a
    /// new one. None when the block opens with code.
    fn title_line(&self, raw: &str, org: bool) -> Option<Range> {
        let mut start = raw.len();
        for line in super::line_ranges(raw, Range(0, raw.len())) {
            let text = line.slice(raw);
            if crate::bound::trim_block_start(text).is_empty() {
                continue;
            }
            start = start.min(line.0);
            let marked = start == line.0 && self.header.marks_title();
            if !marked && self.is_metadata(raw, org, line.0) {
                continue;
            }
            if self.opens_code(
                crate::bound::block_content_start(text) + line.0,
                raw,
                line.1,
            ) && !Self::opens_with_words(&raw[line.0..], org)
            {
                return None;
            } else if line.0 > 0 && !Self::opens_with_words(&raw[line.0..], org) {
                break;
            } else {
                let line = self
                    .dates_at(raw, org, line.0)
                    .map_or(line, |(_, line)| line);
                let end = line.slice(raw).trim_end_matches(['\r', '\n']).len();
                return Some(Range(line.0, line.0 + end));
            }
        }
        Some(Range(start, start))
    }

    /// Whether code that starts `at` goes on below the line's `end`. Code within one line is words of it.
    fn opens_code(&self, at: usize, raw: &str, end: usize) -> bool {
        let below = |r: &Range| {
            raw.get(end..r.1)
                .is_some_and(|text| !text.trim().is_empty())
        };
        self.literals.iter().any(|r| r.contains(at) && below(r))
    }

    /// The dates that open the line at `at`, and that whole line, where words follow them or not.
    fn dates_at(&self, raw: &str, org: bool, at: usize) -> Option<(Range, Range)> {
        let mut dates = self.planning.iter();
        let date = dates.find(|p| super::whole_line(raw, p.line).contains(at))?;
        let mut end = date.timestamp.1;
        // A line's regions hold its first date only.
        while let Some(rest) = raw.get(end..date.line.1).filter(|r| !r.trim().is_empty()) {
            let lead = crate::bound::block_content_start(rest);
            let read = parse(rest, org);
            let next = (read.title_date.map(|date| *date)).or(read.planning.into_iter().next());
            match next.filter(|next| next.timestamp.0 == lead) {
                Some(next) => end += next.timestamp.1,
                None => break,
            }
        }
        Some((Range(date.timestamp.0, end), date.line))
    }

    /// Whether the line at `at` is a property, a date alone or in a drawer.
    fn is_metadata(&self, raw: &str, org: bool, at: usize) -> bool {
        let dates = self.dates_at(raw, org, at);
        let words = |(dates, line): (Range, Range)| {
            raw.get(dates.1..line.1)
                .is_some_and(|w| !w.trim().is_empty())
        };
        self.property_regions.iter().any(|r| r.contains(at))
            || dates.is_some_and(|date| !words(date))
            || (self.drawers.iter()).any(|d| super::whole_line(raw, d.range).contains(at))
    }

    /// Whether the text that starts `below` another line opens with words, which can leave the lines under
    /// them: the first row of a table, a quote or a list cannot. One parse.
    fn opens_with_words(below: &str, org: bool) -> bool {
        super::read(&format!("x\n{below}"), org).is_some_and(|text| {
            let first = text.tree().get(1);
            matches!(first, Some(Block::Paragraph { .. } | Block::Heading { .. }))
        })
    }

    /// Where the lines end that move with the title's `line`: markup and code among its words stay whole. One parse.
    fn run_on(raw: &str, org: bool, line: Range) -> usize {
        let Some(text) = super::read(raw, org) else {
            return line.1;
        };
        let coords = Coords::Block(text.positions());
        let inline = text.tree().iter().filter_map(flow_inline).flatten();
        let inline = inline.filter_map(|i| raw_range(raw, markup(i)?, coords));
        let mut end = line.1;
        for r in inline {
            if r.0 >= line.0 && r.0 < end && r.1 > end {
                end = r.1 + raw[r.1..].find(['\r', '\n']).unwrap_or(raw.len() - r.1);
            }
        }
        end
    }

    /// `raw` with its title line first, then what stood above it and its dates, without blank lines.
    fn title_first(&self, raw: &str, org: bool, line: Range, marks: bool) -> String {
        let date = self.dates_at(raw, org, line.0).map(|(dates, _)| dates);
        let date = date.filter(|date| marks && date.1 < line.1);
        let words = date.map_or(line.0, |date| date.1);
        let moves = date.is_some() || !raw[..line.0].trim().is_empty();
        let end = if moves {
            Self::run_on(raw, org, line)
        } else {
            line.1
        };
        let mut out = raw[words..end].trim_start_matches([' ', '\t']).to_string();
        for above in raw[..line.0]
            .lines()
            .chain(date.iter().map(|d| d.slice(raw)))
        {
            if !crate::bound::trim_block_start(above).is_empty() {
                out.push_str(newline(raw));
                out.push_str(above);
            }
        }
        let below = &raw[end..];
        if !below.is_empty() && !below.starts_with(['\r', '\n']) {
            out.push_str(newline(raw));
        }
        out.push_str(below);
        out
    }

    /// `raw`, whose title line comes first and whose regions these are, with that line written anew.
    /// None where the parser accepted a mark it cannot place.
    fn written(&self, raw: &str, org: bool, level: Option<u32>, want: &Title) -> Option<String> {
        let h = &self.header;
        if h.marker.is_some() != h.marker_range.is_some()
            || h.priority.is_some() != h.priority_range.is_some()
        {
            return None;
        }
        let end = raw.find(['\r', '\n']).unwrap_or(raw.len());
        // Behind a property's value a tag would be more of that value, and behind dates alone it
        // would make them the block's.
        let taken = self.title_dates.is_some() || self.property_regions.iter().any(|r| r.0 < end);
        if taken && want.append.as_deref().is_some_and(|more| !more.is_empty()) {
            return None;
        }
        let has = if org { 0 } else { h.heading.unwrap_or(0) };
        let mut text = crate::bound::block_content_start(&raw[..end]) + has as usize;
        let mut out = String::new();
        for _ in 0..level.unwrap_or(has) {
            out.push('#');
        }
        let marks = [
            (h.marker_range, &want.marker, ["", ""]),
            (h.priority_range, &want.priority, ["[#", "]"]),
        ];
        for (range, want, [open, close]) in marks {
            let range = range.filter(|r| r.1 <= end);
            let (mut open, mut close) = (open, close);
            let mark = match (want, range) {
                (Some(want), _) => want.as_str(),
                (None, Some(range)) => {
                    (open, close) = ("", "");
                    range.slice(raw)
                }
                _ => "",
            };
            if !mark.is_empty() {
                Self::space(&mut out);
                out.push_str(open);
                out.push_str(mark);
                out.push_str(close);
            }
            if let Some(range) = range {
                text = range.1;
            }
        }
        // A mark is one only with a space behind it, also where the title's words are still to be typed.
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(raw[text..end].trim_start_matches([' ', '\t']));
        if let Some(more) = want.append.as_deref().filter(|more| !more.is_empty()) {
            out.truncate(out.trim_end_matches([' ', '\t']).len());
            Self::space(&mut out);
            out.push_str(more);
        }
        out.push_str(&raw[end..]);
        Some(out)
    }

    fn space(out: &mut String) {
        if !out.is_empty() {
            out.push(' ');
        }
    }
}

/// Where an inline node that is more than plain words stands.
fn markup(inline: &Inline) -> Option<&Option<Span>> {
    Some(match inline {
        Inline::Plain { .. } | Inline::Break { .. } | Inline::HardBreak { .. } => return None,
        Inline::Code { span, .. }
        | Inline::Verbatim { span, .. }
        | Inline::Emphasis { span, .. }
        | Inline::Subscript { span, .. }
        | Inline::Superscript { span, .. }
        | Inline::Link { span, .. }
        | Inline::NestedLink { span, .. }
        | Inline::Target { span, .. }
        | Inline::Tag { span, .. }
        | Inline::Macro { span, .. }
        | Inline::ExportSnippet { span, .. }
        | Inline::Latex { span, .. }
        | Inline::Timestamp { span, .. }
        | Inline::Cookie { span, .. }
        | Inline::Fnref { span, .. }
        | Inline::InlineHtml { span, .. }
        | Inline::Email { span, .. }
        | Inline::Entity { span, .. }
        | Inline::Hiccup { span, .. } => span,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{edit, parse, Edit};

    fn set(raw: &str, org: bool, parts: [Option<&str>; 4]) -> String {
        let [heading, marker, priority, append] = parts.map(|p| p.map(String::from));
        let want = Edit::Title {
            heading,
            marker,
            priority,
            append,
        };
        edit(raw, org, want).unwrap()
    }

    /// The table of the design: text, then a heading, a state, a priority and a tag set on it.
    #[test]
    fn a_title_command_changes_the_title_wherever_it_stands() {
        const DAY: &str = "SCHEDULED: <2026-07-10 Fri>";
        for (raw, want) in [
            ("", ["## ", "TODO ", "[#A] ", "#x"]),
            ("Text", ["## Text", "TODO Text", "[#A] Text", "Text #x"]),
            (
                "id:: u",
                [
                    "## \nid:: u",
                    "TODO \nid:: u",
                    "[#A] \nid:: u",
                    "#x\nid:: u",
                ],
            ),
            (
                "id:: u\nText",
                [
                    "## Text\nid:: u",
                    "TODO Text\nid:: u",
                    "[#A] Text\nid:: u",
                    "Text #x\nid:: u",
                ],
            ),
            (
                "Text\nid:: u",
                [
                    "## Text\nid:: u",
                    "TODO Text\nid:: u",
                    "[#A] Text\nid:: u",
                    "Text #x\nid:: u",
                ],
            ),
            (
                "\nid:: u",
                [
                    "## \nid:: u",
                    "TODO \nid:: u",
                    "[#A] \nid:: u",
                    "#x\nid:: u",
                ],
            ),
            (
                "@\nText\nmore",
                [
                    "## @\nText\nmore",
                    "TODO @\nText\nmore",
                    "[#A] @\nText\nmore",
                    "@\nText\nmore",
                ],
            ),
            (
                "\n@\nText\nmore",
                [
                    "## Text\n@\nmore",
                    "TODO Text\n@\nmore",
                    "[#A] Text\n@\nmore",
                    "Text #x\n@\nmore",
                ],
            ),
            (
                "\nDOING Text",
                [
                    "## DOING Text",
                    "TODO Text",
                    "DOING [#A] Text",
                    "DOING Text #x",
                ],
            ),
            ("TODO", ["## TODO ", "TODO", "TODO [#A] ", "TODO #x"]),
            (
                "\u{feff}DOING x",
                ["## DOING x", "TODO x", "DOING [#A] x", "DOING x #x"],
            ),
            (
                "## Text",
                ["## Text", "## TODO Text", "## [#A] Text", "## Text #x"],
            ),
            (
                "# TODO [#B] Text",
                [
                    "## TODO [#B] Text",
                    "# TODO [#B] Text",
                    "# TODO [#A] Text",
                    "# TODO [#B] Text #x",
                ],
            ),
            (
                "#tag Text",
                [
                    "## #tag Text",
                    "TODO #tag Text",
                    "[#A] #tag Text",
                    "#tag Text #x",
                ],
            ),
            (
                "DOING Text",
                [
                    "## DOING Text",
                    "TODO Text",
                    "DOING [#A] Text",
                    "DOING Text #x",
                ],
            ),
            // Beyond the design's: rows that cannot leave the rows under them, and a file with CRLF.
            (
                "id:: u\n> a\n> b",
                [
                    "## \nid:: u\n> a\n> b",
                    "TODO \nid:: u\n> a\n> b",
                    "[#A] \nid:: u\n> a\n> b",
                    "#x\nid:: u\n> a\n> b",
                ],
            ),
            (
                "\n| a |\n|---|",
                [
                    "## \n| a |\n|---|",
                    "TODO \n| a |\n|---|",
                    "[#A] \n| a |\n|---|",
                    "#x\n| a |\n|---|",
                ],
            ),
            (
                "id:: u\n- a",
                [
                    "## \nid:: u\n- a",
                    "TODO \nid:: u\n- a",
                    "[#A] \nid:: u\n- a",
                    "#x\nid:: u\n- a",
                ],
            ),
            (
                "id:: u\r\nText\r\nmore",
                [
                    "## Text\r\nid:: u\r\nmore",
                    "TODO Text\r\nid:: u\r\nmore",
                    "[#A] Text\r\nid:: u\r\nmore",
                    "Text #x\r\nid:: u\r\nmore",
                ],
            ),
        ] {
            let raw = raw.replace('@', DAY);
            for (i, (part, want)) in ["2", "TODO", "A", "#x"].iter().zip(want).enumerate() {
                let mut parts = [None; 4];
                parts[i] = Some(*part);
                let out = set(&raw, false, parts);
                assert_eq!(out, want.replace('@', DAY), "{part} on {raw:?}");
                // It reads back as asked, a second time changes nothing, and taking it away does.
                let header = parse(&out, false).header;
                let has = [
                    header.heading.map(|h| h.to_string()),
                    header.marker,
                    header.priority,
                ];
                if i < 3 {
                    assert_eq!(has[i].as_deref(), Some(*part), "{out:?}");
                    assert_eq!(set(&out, false, parts), out);
                    parts[i] = Some("");
                    let gone = parse(&set(&out, false, parts), false).header;
                    let left = [
                        gone.heading.map(|h| h.to_string()),
                        gone.marker,
                        gone.priority,
                    ];
                    for j in 0..3 {
                        assert_eq!(
                            left[j],
                            has[j].clone().filter(|_| j != i),
                            "{part} off {out:?}"
                        );
                    }
                }
            }
        }
    }

    /// Everything but the asked part survives, over every order of the pieces a block can hold.
    #[test]
    fn a_title_command_keeps_everything_else() {
        let md = [
            "id:: u",
            "a:: b",
            "SCHEDULED: <2026-07-10 Fri +1w>",
            "DEADLINE: <2026-07-11 Sat>",
            ":LOGBOOK:\nCLOCK: [2026-07-10 Fri 10:00:00]\n:END:",
            "",
            "Text",
            "## DOING [#B] Text",
            "- item\n- two",
            "| a | b |\n| c | d |",
            "> q\n> r",
        ];
        let org = [
            ":PROPERTIES:\n:id: u\n:END:",
            "SCHEDULED: <2026-07-10 Fri +1w>",
            ":LOGBOOK:\nCLOCK: [2026-07-10 Fri 10:00:00]\n:END:",
            "",
            "Text",
            "DOING [#B] Text",
        ];
        for (org, pieces) in [(false, &md[..]), (true, &org[..])] {
            for i in 0..pieces.len().pow(3) {
                let at = |n: usize| pieces[i / pieces.len().pow(n as u32) % pieces.len()];
                let raw = [at(0), at(1), at(2)].join("\n");
                let before = parse(&raw, org);
                // An Org heading is a property: its place is the property writer's.
                for parts in [
                    [Some("3"), None, None, None],
                    [None, Some("NOW"), None, None],
                    [None, None, Some("C"), None],
                    [None, None, None, Some("#x")],
                ]
                .into_iter()
                .skip(usize::from(org))
                {
                    let out = set(&raw, org, parts);
                    let after = parse(&out, org);
                    let ids = |r: &super::BlockRegions| r.id.as_ref().map(|p| p.value.clone());
                    // An Org id Logseq did not read behind the title is read once the title is first.
                    assert!(
                        ids(&before).is_none() || ids(&before) == ids(&after),
                        "{raw:?} -> {out:?}"
                    );
                    let kinds = |r: &super::BlockRegions| {
                        let mut k: Vec<_> = r.planning.iter().map(|p| p.kind.clone()).collect();
                        k.sort();
                        k
                    };
                    assert_eq!(kinds(&before), kinds(&after), "{raw:?} -> {out:?}");
                    assert_eq!(
                        before.drawers.len(),
                        after.drawers.len(),
                        "{raw:?} -> {out:?}"
                    );
                    let mut words: Vec<_> = raw
                        .split_whitespace()
                        .filter(|w| !out.split_whitespace().any(|o| o == *w))
                        .collect();
                    words.retain(|w| !["##", "DOING", "[#B]"].contains(w));
                    assert!(words.is_empty(), "{raw:?} -> {out:?}");
                }
            }
        }
    }

    #[test]
    fn code_has_no_title() {
        let set1 = |raw, i| set(raw, false, std::array::from_fn(|j| (j == i).then_some("A")));
        assert_eq!(set1("<div>x</div>\nb", 2), "[#A] <div>x</div>\nb");
        for raw in ["```js\nx\n```", "id:: u\n```js\nx\n```", "$$\nx\n$$"] {
            for i in 0..4 {
                let mut parts = [None; 4];
                parts[i] = Some(["1", "TODO", "A", "#x"][i]);
                assert_eq!(set(raw, false, parts), raw);
            }
        }
    }

    #[test]
    fn an_empty_append_only_puts_the_title_first() {
        for (raw, want) in [
            ("Text\nid:: u", "Text\nid:: u"),
            ("id:: u\nText", "Text\nid:: u"),
            ("id:: u", "\nid:: u"),
            ("\nid:: u", "\nid:: u"),
            ("", ""),
        ] {
            assert_eq!(set(raw, false, [None, None, None, Some("")]), want);
        }
    }

    #[test]
    fn a_heading_by_depth_and_in_org_is_a_property() {
        let heading = |raw, org, h| set(raw, org, [Some(h), None, None, None]);
        assert_eq!(heading("## Text", false, "true"), "Text\nheading:: true");
        assert_eq!(heading("Text\nheading:: true", false, "3"), "### Text");
        assert_eq!(heading("Text\nheading:: true", false, ""), "Text");
        assert_eq!(
            heading("TODO Text", true, "3"),
            "TODO Text\n:PROPERTIES:\n:heading: 3\n:END:"
        );
        assert_eq!(
            heading("Text\n:PROPERTIES:\n:heading: 3\n:END:", true, ""),
            "Text"
        );
    }

    /// A mark the parser accepts without saying where: no second one is written beside it.
    #[test]
    fn a_mark_without_a_place_leaves_the_text() {
        let raw = "TODO [#B] buy milk";
        for (marker, priority) in [(true, false), (false, true), (true, true)] {
            let mut regions = parse(raw, false);
            regions.header.marker_range = regions.header.marker_range.filter(|_| !marker);
            regions.header.priority_range = regions.header.priority_range.filter(|_| !priority);
            let want = super::Title {
                heading: None,
                marker: Some("DONE".into()),
                priority: Some("A".into()),
                append: None,
            };
            assert!(regions.written(raw, false, None, &want).is_none());
        }
    }

    #[test]
    fn nothing_to_change_changes_no_byte() {
        for raw in ["", "  TODO   [#A]  x ", "\n\n##   a", "id:: u\nText"] {
            let h = parse(raw, false).header;
            let level = h.heading.map_or(String::new(), |h| h.to_string());
            let parts = [
                Some(level.as_str()),
                Some(h.marker.as_deref().unwrap_or("")),
                Some(h.priority.as_deref().unwrap_or("")),
                None,
            ];
            assert_eq!(set(raw, false, parts), raw);
        }
    }

    /// Marks before a property, a date before words, and code or a formula that ends on its line.
    #[test]
    fn a_line_shared_with_a_title_is_the_title() {
        for (raw, i, part, want) in [
            ("TODO id:: x\nfoo", 1, "DOING", "DOING id:: x\nfoo"),
            ("TODO id:: x\nfoo", 1, "", "id:: x\nfoo"),
            ("TODO id:: x\nfoo", 2, "C", "TODO [#C] id:: x\nfoo"),
            ("[#A] a:: b\nfoo", 1, "TODO", "TODO [#A] a:: b\nfoo"),
            ("DOING [#B] a:: b", 1, "DONE", "DONE [#B] a:: b"),
            ("## a:: b", 0, "", "a:: b"),
            ("TODO a:: b\nfoo", 3, "#x", "TODO a:: b\nfoo"),
            (
                "SCHEDULED: <2026-12-20 Sun> Text\nb",
                1,
                "TODO",
                "TODO Text\nSCHEDULED: <2026-12-20 Sun>\nb",
            ),
            (
                "id:: u\nSCHEDULED: <2026-12-20 Sun> Text",
                3,
                "#x",
                "SCHEDULED: <2026-12-20 Sun> Text #x\nid:: u",
            ),
            (
                "SCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon> Text",
                1,
                "TODO",
                "TODO Text\nSCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon>",
            ),
            (
                "id:: u\nSCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon>",
                3,
                "#x",
                "#x\nid:: u\nSCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon>",
            ),
            // Dates alone on the first line are the title; a tag would make them the block's.
            (
                "SCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon>",
                3,
                "#x",
                "SCHEDULED: <2026-12-20 Sun> DEADLINE: <2026-12-21 Mon>",
            ),
            (
                "SCHEDULED: <2026-12-20>\nText",
                3,
                "#x",
                "SCHEDULED: <2026-12-20>\nText",
            ),
            // A title has the state it begins with, also behind a date or below a property.
            (
                "SCHEDULED: <2026-12-20 Sun> DONE Text",
                1,
                "",
                "Text\nSCHEDULED: <2026-12-20 Sun>",
            ),
            ("id:: u\nDONE TODO Text", 1, "", "TODO Text\nid:: u"),
            // A date a mark kept for the block is still its date without the mark.
            (
                "TODO SCHEDULED: <2026-12-20 Sun>\nText",
                1,
                "",
                "\nSCHEDULED: <2026-12-20 Sun>\nText",
            ),
            // What begins in the title and ends below it stays whole.
            (
                "id:: u\nEx ``a\nb``\nmore",
                1,
                "TODO",
                "TODO Ex ``a\nb``\nid:: u\nmore",
            ),
            (
                "\nSCHEDULED: <2026-12-20 Sun>\n``a\nb``",
                0,
                "2",
                "## ``a\nb``\nSCHEDULED: <2026-12-20 Sun>",
            ),
            (
                "id:: u\nSCHEDULED: <2026-12-20 Sun> Ex **a\nb** c\nmore",
                2,
                "A",
                "[#A] Ex **a\nb** c\nid:: u\nSCHEDULED: <2026-12-20 Sun>\nmore",
            ),
            (
                "id:: u\nEx **[l](x)\nc** ``d\ne``\nmore",
                1,
                "TODO",
                "TODO Ex **[l](x)\nc** ``d\ne``\nid:: u\nmore",
            ),
            (
                "id:: u\nEx <b>a\nb</b> c\nmore",
                1,
                "TODO",
                "TODO Ex <b>a\nb</b> c\nid:: u\nmore",
            ),
            ("$$x$$\n\ntail", 1, "TODO", "TODO $$x$$\n\ntail"),
            ("<!-- c -->\n\ntail", 2, "A", "[#A] <!-- c -->\n\ntail"),
        ] {
            let mut parts = [None; 4];
            parts[i] = Some(part);
            assert_eq!(set(raw, false, parts), want, "{raw:?}");
        }
    }
}
