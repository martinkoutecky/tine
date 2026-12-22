//! Page title extraction from a page preamble or parser-owned page header.

use tine_base::format::Format;
use tine_text::block_text::text_format;
use tine_text::page_header::{markdown_property_line, page_header_text, title_property_in};

/// The preamble's title, when nonempty: Markdown's `title::`, Org's `#+title:`
/// or `:title:`. The preamble is exactly the page model's `pre_block`: the text
/// before the first block-opening line as the outline authority
/// (`tine_text::doc`, lsdoc) reads it. A leading unbulleted `# heading` is
/// a block, so a `title::` under it is that block's property, not the page's
/// (OG `extract.cljc` `get-page-name` takes `title` only from leading
/// properties); a bullet-looking line inside a fence is not a boundary.
/// `content` is the whole file or a prefix that [`preamble_read`] reported
/// settled. `None` when no supported title precedes that boundary. Cost one
/// lsdoc outline parse, O(content bytes); no I/O or error.
pub fn page_title_from_preamble(content: &str, format: Format) -> Option<String> {
    page_title_from_header(content, format)
}

/// How much of a page [`page_title_from_preamble`] needs, for a reader that
/// streams whole lines from the start of the file.
#[deny(missing_docs)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreambleRead {
    /// The prefix ends at the first block; its title has been read in the
    /// same outline parse (`None` means the preamble has no title).
    Settled(Option<String>),
    /// Read the next line and ask again.
    More,
    /// Only the whole file decides where the preamble ends.
    Whole,
}

/// Whether `prefix` (whole lines from the start of a page, the last one just
/// read; called once per line) settles the preamble, so that
/// [`page_title_from_preamble`] over it answers as over the whole file.
/// Settled only while every line before the first block is blank, a property
/// line or an Org directive/drawer line: those cannot open a literal region
/// (fence, `#+BEGIN_…`) that a later line closes and that would hide the
/// block line (an unclosed fence in a prefix does not hide it). When a
/// Markdown page starts with a properties-only first bullet (`- key:: val`),
/// streaming reads only that first block's leading property lines and settles
/// at the first non-property line or second block, never the whole file. Any
/// other preamble line answers [`PreambleRead::Whole`]. Cost O(last line) per
/// inert line; bounded by the preamble or first block's leading property lines,
/// never page size. Pure, infallible.
pub fn preamble_read(prefix: &str, format: Format) -> PreambleRead {
    let body = prefix.strip_suffix('\n').unwrap_or(prefix);
    let body = body.strip_suffix('\r').unwrap_or(body);
    let last = body.rsplit(['\r', '\n']).next().unwrap_or("");
    let trimmed = last.trim_start();
    let inert = trimmed.trim_end().is_empty()
        || markdown_property_line(last).is_some()
        || (format == Format::Org && org_meta_line(trimmed));
    if inert {
        return PreambleRead::More;
    }
    if format == Format::Md && prefix.trim_start().starts_with('-') {
        let read = tine_text::doc::read_native_page(prefix, false, false);
        if read.document.pre_block.is_none() && !read.headers.is_empty() {
            if read.headers.len() > 1 {
                return PreambleRead::Settled(page_title_from_header(prefix, format));
            }
            return page_header_text(None, read.document.roots.first().map(|b| b.raw()))
                .map_or(PreambleRead::Settled(None), |_| PreambleRead::More);
        }
    }
    if trimmed.starts_with(['-', '#', '*']) {
        let end = preamble_end(prefix, format);
        if end < prefix.len() {
            let pre = &prefix[..end];
            let title = (!pre.trim().is_empty()).then(|| page_title_from_header(pre, format));
            return PreambleRead::Settled(title.flatten());
        }
    }
    PreambleRead::Whole
}

/// An Org `#+key: value` directive (not a `#+BEGIN_…` opener) or a `:key:`
/// drawer line.
fn org_meta_line(trimmed: &str) -> bool {
    let directive = trimmed
        .strip_prefix("#+")
        .and_then(|rest| rest.split_once(':'))
        .is_some_and(|(key, _)| {
            !key.is_empty()
                && !key.to_ascii_lowercase().starts_with("begin")
                && !key.contains(char::is_whitespace)
        });
    let drawer = trimmed
        .strip_prefix(':')
        .and_then(|rest| rest.split_once(':'))
        .is_some_and(|(key, _)| !key.is_empty() && !key.contains(char::is_whitespace));
    directive || drawer
}

/// The span of the page header title's name value (as [`page_title_from_header`]
/// reads it: a `title::` property, Org `#+title:` directive or `:title:`
/// drawer line) when that title still names `old` (`refs::same_page`). `None`:
/// no title, or a title naming another page (user content a rename must not
/// touch). The renamed title's bytes have one producer,
/// `refs::RenameProposal::rebind_title`; this only answers whether the title
/// is the page's own. Cost O(content bytes); no I/O or error.
pub fn own_title_span(content: &str, format: Format, old: &str) -> Option<std::ops::Range<usize>> {
    let value = title_name_span(content, format)?;
    crate::refs::same_page(&content[value.clone()], old).then_some(value)
}

/// The title in the parser-owned page header, before the outline or in its
/// first properties-only root. Uses the same header selection as the model
/// observation and the alias reader. Cost O(content bytes), one outline parse;
/// no I/O. `None` when the selected header has no nonempty title.
pub fn page_title_from_header(content: &str, format: Format) -> Option<String> {
    title_name_span(content, format).map(|value| content[value].to_owned())
}

/// Byte length of the page's preamble: where the outline authority opens the
/// first block, else the whole text (as `doc::parse`/`org::parse_org` read it).
fn preamble_end(content: &str, format: Format) -> usize {
    // Same length as `content` (a lone `\r` becomes `\n`), so offsets carry over.
    let text = tine_text::org::lone_cr_to_lf(content);
    tine_text::doc::first_header_start(&text, text_format(format.is_org())).unwrap_or(text.len())
}

pub(crate) fn title_name_span(content: &str, format: Format) -> Option<std::ops::Range<usize>> {
    // A necessary token, not header recognition: avoid parsing ordinary
    // referrers with no title key. The parser still owns every candidate.
    if !content
        .as_bytes()
        .windows(5)
        .any(|token| token.eq_ignore_ascii_case(b"title"))
    {
        return None;
    }
    let read = tine_text::doc::read_native_page(content, format.is_org(), true);
    let doc = &read.document;
    let raw = page_header_text(doc.pre_block.as_deref(), doc.roots.first().map(|b| b.raw()))?;
    let regions = tine_text::block_regions::parse_document(raw, format == Format::Org);
    let value = title_property_in(&regions)?;
    // The parser owns the header selection and property recognition; the
    // reader's source map places its offset. A native property value is one line.
    let start = read
        .map?
        .native(doc.pre_block.is_none().then_some(0), value.start);
    Some(start..start + value.len())
}

#[cfg(test)]
mod page_title_tests {
    use super::page_title_from_header;
    use crate::key_ref_tests;
    use tine_base::format::Format;
    use tine_text::block_regions;

    /// A title after a byte mark is the page's title, at its place in the file.
    #[test]
    fn a_byte_mark_hides_no_title() {
        for (text, format) in [
            ("\u{feff}title:: Old\n\n- one\n", Format::Md),
            ("\u{feff}#+TITLE: Old\r\n* one\r\n", Format::Org),
        ] {
            let span = super::own_title_span(text, format, "Old").unwrap();
            assert_eq!(&text[span], "Old");
        }
    }

    /// REG-PROP-VALUE-LEAD: in every form, block and page, a property's row holds the parser's
    /// value trimmed as Logseq trims it, and a page's title reads the same value.
    #[test]
    fn a_property_value_is_the_parsed_value_logseq_trims() {
        let mut wrong = Vec::new();
        for v in key_ref_tests::value_cases() {
            let (text, org) = (&v.case.text, v.case.org);
            let doc = if org {
                tine_text::org::parse_org(text)
            } else {
                tine_text::doc::parse(text)
            };
            let rows = if v.page {
                let pre = doc.pre_block.as_deref().unwrap();
                let regions = block_regions::parse_document(pre, org);
                let rows = regions.page_properties().filter(|p| p.key == v.key);
                rows.map(|p| p.value.clone()).collect::<Vec<_>>()
            } else {
                let regions = block_regions::parse(doc.roots[0].raw(), org);
                let rows = regions.properties.into_iter().filter(|p| p.key == v.key);
                rows.map(|p| p.value).collect()
            };
            if rows != Vec::from_iter(v.value.clone()) {
                wrong.push((text.clone(), rows));
            }
            if v.key == "title" {
                let format = if org { Format::Org } else { Format::Md };
                let title = page_title_from_header(text, format);
                if title != v.value.clone().filter(|_| v.page) {
                    wrong.push((text.clone(), Vec::from_iter(title)));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:?}", wrong.len());
    }
}
