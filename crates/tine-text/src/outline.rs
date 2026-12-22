//! The page-outline authority: which physical lines of a Markdown or Org page
//! open a block, and at which structural level.
//!
//! The physical layer of the page is `crate::Layout` (lsdoc's outline
//! read once, under the bound of `crate::bound`): which bytes are which
//! block's layout, text and breaks. This module builds the block forest and
//! the reader's [`SourceMap`] from it; a refused page has no blocks (the
//! whole text is the pre-block). `doc::parse` and `org::parse_org` build every
//! [`Document`](crate::doc::Document) from [`page`]; nothing else decides
//! where a block starts (I-12).
//!
//! Cost: one lsdoc outline parse of the page, O(page bytes), plus O(lines).

use crate::doc::DocBlock;
use crate::{Format, Layout, Refusal, Slot};

#[cfg(feature = "test-counters")]
thread_local! {
    pub(crate) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where the reader took its answer from (`doc::read_native_page`): the
/// physical layer it read ([`crate::Layout`], whose answers it derefs to)
/// and how many of its lines are the pre-block. LF, CRLF and lone-CR lines
/// share line indices, so offsets in the reader's LF text map to native bytes
/// by line.
#[derive(Debug)]
pub struct SourceMap {
    page: crate::Layout,
    /// Lines of the pre-block.
    pre_block: usize,
}

impl std::ops::Deref for SourceMap {
    type Target = crate::Layout;
    fn deref(&self) -> &crate::Layout {
        &self.page
    }
}

impl SourceMap {
    /// The map of `page` as the reader read it, with `pre_block` lines of
    /// pre-block. O(1).
    pub(crate) fn new(page: Layout, pre_block: usize) -> Self {
        Self { page, pre_block }
    }
    /// The lines of the pre-block.
    pub fn pre_block(&self) -> std::ops::Range<usize> {
        0..self.pre_block
    }
    /// The native byte of offset `at` in the reader's text of the pre-block
    /// (`block` none) or of block `block`'s `raw`. O(log lines).
    pub fn native(&self, block: Option<usize>, at: usize) -> usize {
        let lines = block.map_or(self.pre_block(), |n| self.block(n));
        self.to_file(lines, at)
    }
}

/// The physical layer of `text` with one block per header line, or why the
/// page has none. One bounded lsdoc outline parse, O(page bytes).
pub(crate) fn page(text: &str, format: Format) -> Result<Layout, Refusal> {
    page_lf(text, &crate::lf_form(text), format)
}

/// [`page`] for a caller holding `lf`, the LF form of `text`.
fn page_lf(text: &str, lf: &str, format: Format) -> Result<Layout, Refusal> {
    #[cfg(feature = "test-counters")]
    READS.with(|n| n.set(n.get() + 1));
    Layout::read(text, lf, format)
}

/// [`page`] of `text` (whose LF form is `lf`), or (with a diagnostic) the
/// whole text as the pre-block when the outline is not representable.
pub(crate) fn page_or_preamble(text: &str, lf: &str, format: Format) -> Layout {
    page_lf(text, lf, format).unwrap_or_else(|refusal| {
        tine_base::diag_line::diagnostic_line(match refusal {
            Refusal::Invalid => "page outline events invalid; shown as page text",
            Refusal::Unowned => "page outline not owned by lsdoc; shown as page text",
            Refusal::SharedLine => "page outline has two blocks on one line; shown as page text",
        });
        Layout::preamble_only(text, format)
    })
}

/// The block-opening lines of `text`, in source order. `Err` names why no
/// outline is representable.
pub fn headers(text: &str, format: Format) -> Result<Vec<Slot>, Refusal> {
    page(text, format).map(|page| page.slots().to_vec())
}

/// Byte offset of the first block-opening line of `text`, or `None` when
/// there is none or the outline is not representable: `doc::parse`/
/// `org::parse_org` then read the whole text as the preamble. Silent (the
/// page parse reports refusals).
pub fn first_header_start(text: &str, format: Format) -> Option<usize> {
    page(text, format).ok()?.block_start(0)
}

/// Headers, or none (with a diagnostic) when the outline is not representable.
pub(crate) fn headers_or_none(text: &str, format: Format) -> Vec<Slot> {
    page_or_preamble(text, &crate::lf_form(text), format)
        .slots()
        .to_vec()
}

/// The blocks of `page`, one per slot: its content, nested by level.
pub(crate) fn blocks(page: &Layout, text: &str, is_org: bool) -> Vec<DocBlock> {
    let flat = (0..page.slots().len()).map(|n| {
        let mut block = DocBlock::new(page.content(text, page.block(n)));
        block.is_org = is_org;
        (page.slots()[n].level, block)
    });
    build_tree(flat.collect(), |p, c| p.children.push(c))
}

/// Nest a source-order `(level, item)` list: each item goes under the nearest
/// earlier item of a smaller level. Iterative, O(items).
fn build_tree<T>(flat: Vec<(u32, T)>, push: impl Fn(&mut T, T)) -> Vec<T> {
    let (mut roots, mut stack): (Vec<T>, Vec<(u32, T)>) = (Vec::new(), Vec::new());
    let attach = |stack: &mut [(u32, T)], roots: &mut Vec<T>, done: T| match stack.last_mut() {
        Some((_, parent)) => push(parent, done),
        None => roots.push(done),
    };
    for (level, item) in flat {
        while stack.last().is_some_and(|(open, _)| *open >= level) {
            let (_, done) = stack.pop().expect("checked nonempty");
            attach(&mut stack, &mut roots, done);
        }
        stack.push((level, item));
    }
    while let Some((_, done)) = stack.pop() {
        attach(&mut stack, &mut roots, done);
    }
    roots
}

/// Whether lsdoc reads `line`, alone, as an unbulleted Markdown heading.
pub(crate) fn is_unbulleted_heading_line(line: &str) -> bool {
    !line.contains(['\n', '\r'])
        && crate::bound::parse_outline_bounded(line, false).is_some_and(|events| {
            matches!(events.as_slice(), [only]
                if only.kind == lsdoc::OutlineHeaderKind::MarkdownUnbulletedAtxHeading
                    && only.header_start == 0)
        })
}

/// One pasted outline node (`TX-clip-tree` single owner, mirroring window `OutlineNode`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PasteNode {
    pub raw: String,
    pub children: Vec<PasteNode>,
}

fn lead_ws(s: &str) -> usize {
    s.bytes().take_while(|&b| b == b' ' || b == b'\t').count()
}

fn marker_len(rest: &str, org: bool, opening: bool) -> Option<(usize, usize)> {
    let b = rest.as_bytes();
    let (tok, stars) = match *b.first()? {
        b'*' if org => (b.iter().take_while(|&&x| x == b'*').count(), 1),
        b'-' | b'+' if !opening || !org => (1, 0),
        b'*' if !org => (1, 0),
        b'#' if opening && !org => (b.iter().take_while(|&&x| x == b'#').count(), 0),
        c if !opening && c.is_ascii_digit() => {
            let d = b.iter().take_while(|&&x| x.is_ascii_digit()).count();
            matches!(b.get(d), Some(b'.' | b')')).then_some((d + 1, 0))?
        }
        _ => return None,
    };
    let tail = &rest[tok..];
    let ws = tail.len() - tail.trim_start_matches(char::is_whitespace).len();
    let ok = ws > 0 || (!opening && tail.is_empty());
    ok.then_some((tok + usize::from(!opening) * ws, stars * tok))
}

fn node(raw: impl Into<String>) -> PasteNode {
    PasteNode {
        raw: raw.into(),
        children: vec![],
    }
}

fn parse_flat_paste(lf: &str, org: bool, lits: &[crate::block_regions::Range]) -> Vec<PasteNode> {
    let lit = |at: usize| lits.iter().find(|r| r.0 <= at && at < r.1).copied();
    let trow = |l: &str| l.contains('|') && l.trim().len() > 1;
    let tdelim = |l: &str| {
        let cells: Vec<_> = l.trim().trim_matches('|').split('|').collect();
        cells.len() >= 2
            && cells.iter().all(|c| {
                let d = c.trim().trim_matches(':');
                d.len() >= 3 && d.bytes().all(|b| b == b'-')
            })
    };
    let lines: Vec<&str> = lf.split('\n').collect();
    let (mut flat, mut bcol, mut i, mut at): (Vec<(u32, PasteNode)>, Option<usize>, usize, usize) =
        (Vec::new(), None, 0, 0);
    let append =
        |f: &mut Vec<(u32, PasteNode)>, s: &str| f.last_mut().unwrap().1.raw.extend(["\n", s]);
    while i < lines.len() {
        let (line, indent) = (lines[i], lead_ws(lines[i]));
        let (mut next, mut next_at, mut next_bcol) = (i + 1, at + line.len() + 1, None);
        if let Some(r) = lit(at + indent) {
            while next < lines.len() && next_at < r.1 {
                next_at += lines[next].len() + 1;
                next += 1;
            }
            let dedent = bcol.filter(|_| r.0 < at).unwrap_or(0);
            let raw = lines[i..next]
                .iter()
                .map(|l| &l[lead_ws(l).min(dedent)..])
                .collect::<Vec<_>>()
                .join("\n");
            if bcol.is_some_and(|c| r.0 < at || indent >= c) {
                append(&mut flat, &raw);
                next_bcol = bcol;
            } else {
                flat.push((indent as u32, node(raw)));
            }
        } else if trow(line) && lines.get(next).is_some_and(|n| tdelim(n)) {
            while next < lines.len()
                && lit(next_at + lead_ws(lines[next])).is_none()
                && trow(lines[next])
            {
                next_at += lines[next].len() + 1;
                next += 1;
            }
            let rows: Vec<_> = lines[i..next].iter().map(|l| l.trim()).collect();
            flat.push((indent as u32, node(rows.join("\n"))));
        } else if let Some((mlen, stars)) = marker_len(&line[indent..], org, false) {
            flat.push((
                (indent + stars.saturating_sub(1)) as u32,
                node(&line[indent + mlen..]),
            ));
            next_bcol = Some(indent + mlen);
        } else if let Some(col) = bcol.filter(|&c| !line.trim().is_empty() && indent >= c) {
            append(&mut flat, &line[indent.min(col)..]);
            next_bcol = bcol;
        } else if !line.trim().is_empty() {
            flat.push((indent as u32, node(line.trim())));
        }
        (i, at, bcol) = (next, next_at, next_bcol);
    }
    build_tree(flat, |p, c| p.children.push(c))
}

/// Single `paste-group` owner: when `plain == false`, parses clipboard text as an
/// outline (Org `* ` headlines via lsdoc's parser so drawers/planning/body stay
/// attached). `admission`: `Some(false)` always reads an outline; `Some(true)`
/// applies OG's plain-text admission (`paste.cljs:101-107,34-47`); `None` is a
/// sheet cell, which takes an outline only from tabless lines at different
/// space indents. A refused text returns `None`, to insert as inline text.
pub fn paste_outline(
    text: &str,
    format: Format,
    admission: Option<bool>,
) -> Option<Vec<PasteNode>> {
    let lf = crate::lf_form(text);
    if admission.is_none() {
        let mut first = None;
        let nested = lf
            .split('\n')
            .filter(|l| !crate::editor_text::js_trim(l).is_empty())
            .any(|l| *first.get_or_insert(lead_ws(l)) != lead_ws(l));
        if !nested || lf.contains('\t') {
            return None;
        }
    }
    let plain = admission == Some(true);
    if text.len() > 64 * 1024 * 1024 {
        return (!plain).then(Vec::new);
    }
    let org = matches!(format, Format::Org);
    let lits = crate::block_regions::parse_document(&lf, org).literals;
    if plain {
        let in_lit = |at| {
            lits.iter()
                .any(|r| r.0 <= at && at < r.0 + lf[r.0..r.1].trim_end().len())
        };
        let mut at = 0;
        let opens = lf.split_inclusive('\n').any(|line| {
            let hit = !in_lit(at + lead_ws(line))
                && marker_len(&line[lead_ws(line)..], org, true).is_some();
            at += line.len();
            hit
        });
        if !opens {
            let (mut nodes, mut start, mut pos) = (Vec::new(), 0, 0);
            let mut push = |s: &str| {
                if !s.trim().is_empty() {
                    nodes.push(node(s.trim()));
                }
            };
            while let Some(rel) = lf[pos..].find("\n\n") {
                let (brk, mut end) = (pos + rel, pos + rel + 2);
                while lf.as_bytes().get(end) == Some(&b'\n') {
                    end += 1;
                }
                if !in_lit(brk) {
                    push(&lf[start..brk]);
                    start = end;
                }
                pos = end;
            }
            push(&lf[start..]);
            return (start > 0 && !nodes.is_empty()).then_some(nodes);
        }
    }
    if org {
        let mut heads = crate::bound::parse_outline_bounded(&lf, true).unwrap_or_default();
        heads.retain(|h| {
            h.kind == lsdoc::OutlineHeaderKind::OrgHeadline
                && h.level > 0
                && h.line.start <= h.structural_prefix.end
                && h.structural_prefix.end <= lf.len()
        });
        if let Some(first) = heads.first().map(|h| h.line.start) {
            let pre: Vec<_> = lits.iter().filter(|r| r.1 <= first).copied().collect();
            let mut out = if first > 0 {
                parse_flat_paste(&lf[..first], true, &pre)
            } else {
                vec![]
            };
            let mut org_flat = Vec::with_capacity(heads.len());
            for (i, h) in heads.iter().enumerate() {
                let end = heads.get(i + 1).map_or(lf.len(), |n| n.line.start);
                let mut raw = lf.get(h.structural_prefix.end..end).unwrap_or("");
                while let Some((head, _)) =
                    raw.rsplit_once('\n').filter(|(_, t)| t.trim().is_empty())
                {
                    raw = head;
                }
                org_flat.push((h.level, node(raw)));
            }
            out.extend(build_tree(org_flat, |p, c| p.children.push(c)));
            return Some(out);
        }
    }
    Some(parse_flat_paste(&lf, org, &lits))
}

#[cfg(test)]
mod paste_tests {
    use super::*;

    #[test]
    fn a_sheet_cell_takes_an_outline_only_from_lines_at_different_indents() {
        let sheet = |text| paste_outline(text, Format::Markdown, None);
        for literal in [
            "",
            "one",
            "  one",
            "a\nb",
            " a\n\n b\r\n",
            "- a\n\t- b",
            "a\n  b\tc",
            "\n \n",
        ] {
            assert_eq!(sheet(literal), None, "{literal:?}");
        }
        for outline in ["- a\n  - b", "- a\r\n\r\n  - b", "- a\r  - b"] {
            let child = PasteNode {
                raw: "a".into(),
                children: vec![node("b")],
            };
            assert_eq!(sheet(outline), Some(vec![child]), "{outline:?}");
        }
    }

    #[test]
    fn first_line_fences_strip_bullet_indent_while_later_line_fences_keep_it() {
        for (src, want) in [
            (
                "- ```py\n  def f():\n      return 1\n  ```\n- next",
                "```py\ndef f():\n    return 1\n```",
            ),
            (
                "- ~~~py\n  def f():\n      return 1\n  ~~~\n- next",
                "~~~py\ndef f():\n    return 1\n~~~",
            ),
            (
                "- #+BEGIN_SRC py\n  def f():\n      return 1\n  #+END_SRC\n- next",
                "#+BEGIN_SRC py\ndef f():\n    return 1\n#+END_SRC",
            ),
            ("- $$\n  x + y\n  $$\n- next", "$$\nx + y\n$$"),
            (
                "- head\n  ```py\n  def f():\n      return 1\n  ```\n- next",
                "head\n  ```py\n  def f():\n      return 1\n  ```",
            ),
        ] {
            let out = paste_outline(src, Format::Markdown, Some(false)).unwrap();
            assert_eq!(out.len(), 2, "{src:?}");
            assert_eq!(out[0].raw, want, "{src:?}");
            assert_eq!(out[1].raw, "next", "{src:?}");
        }
    }

    #[test]
    fn org_paste_strips_trailing_blank_lines_between_headlines() {
        for (src, want) in [
            ("* a\n\n* b", vec!["a", "b"]),
            ("* a\nbody\n\n* b", vec!["a\nbody", "b"]),
            ("* a\n\n\n* b\n\n", vec!["a", "b"]),
            ("* a\n  \n* b", vec!["a", "b"]),
            ("* a\n\nbody\n\n* b", vec!["a\n\nbody", "b"]),
        ] {
            for plain in [false, true] {
                let out = paste_outline(src, Format::Org, Some(plain)).unwrap();
                let got: Vec<&str> = out.iter().map(|n| n.raw.as_str()).collect();
                assert_eq!(got, want, "{src:?} plain={plain}");
            }
        }
        let with_drawer = paste_outline(
            "* Parent\n:PROPERTIES:\n:id: x\n:END:\n\n** Child",
            Format::Org,
            Some(false),
        )
        .unwrap();
        assert_eq!(
            with_drawer,
            vec![PasteNode {
                raw: "Parent\n:PROPERTIES:\n:id: x\n:END:".into(),
                children: vec![node("Child")],
            }]
        );
    }

    #[test]
    fn unicode_whitespace_after_list_marker_strips_marker_consistently() {
        for plain in [false, true] {
            let nested =
                paste_outline("-\u{a0}a\n  -\u{a0}b", Format::Markdown, Some(plain)).unwrap();
            assert_eq!(
                nested,
                vec![PasteNode {
                    raw: "a".into(),
                    children: vec![node("b")],
                }],
                "plain={plain}"
            );
            let wide =
                paste_outline("-\u{3000}a\n-\u{3000}b", Format::Markdown, Some(plain)).unwrap();
            assert_eq!(wide, vec![node("a"), node("b")], "plain={plain}");
        }
        let numbered =
            paste_outline("1.\u{a0}a\n2.\u{a0}b", Format::Markdown, Some(false)).unwrap();
        assert_eq!(numbered, vec![node("a"), node("b")]);
        let org_list = paste_outline("-\u{a0}a\n-\u{a0}b", Format::Org, Some(false)).unwrap();
        assert_eq!(org_list, vec![node("a"), node("b")]);
    }
}
