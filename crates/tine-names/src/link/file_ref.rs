//! Which file of the graph a written link leads to, and how the link is
//! written once that file has moved.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::scheme::{drive_colon, strip_file_scheme};
use super::target::push_uri_component;
use super::{anchor_route, percent_decode, push_segments, AnchorRoute};
use tine_text::reference_evidence::{rename_targets, RewriteTarget};

/// The folder part of a graph path (`""` at the graph root).
fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Percent-encode only the characters a bare Markdown destination cannot hold
/// literally, keeping every other character (accented letters too) as written.
fn push_md_dest(out: &mut String, s: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for ch in s.chars() {
        if ch.is_whitespace() || matches!(ch, '(' | ')' | '`' | '%' | '#' | '?' | '<' | '>' | '}') {
            let mut buf = [0u8; 4];
            for &b in ch.encode_utf8(&mut buf).as_bytes() {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0xf) as usize] as char);
            }
        } else {
            out.push(ch);
        }
    }
}

/// One link as written in a page: the whole link, its destination inside it,
/// and the graph path of the page's file, whose folder a relative destination
/// starts from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FileLink {
    pub node: String,
    pub dest: Range<usize>,
    pub path: String,
    pub org: bool,
}

impl FileLink {
    /// The destination for the file's new place when the link leads to a file
    /// of `moved` (folded old path to new path); `None` when it leads
    /// elsewhere, `Some(None)` when the new place has no spelling here. The
    /// first reading that is a file decides, so one that is exactly a path of
    /// `staying` ends the search.
    ///
    /// A destination is read as written, then percent-decoded; whole, then
    /// without its `?`, `#` or `::` tail; from the page's folder, then from
    /// the graph root. Addresses, drives and absolute paths, also once
    /// decoded, are not graph links. O(link bytes), two parses of the link
    /// when it leads to a moved file.
    pub(crate) fn follow(
        &self,
        moved: &HashMap<String, String>,
        staying: &HashSet<String>,
    ) -> Option<Option<String>> {
        let dest = &self.node[self.dest.clone()];
        let path = strip_file_scheme(dest).unwrap_or(dest);
        let local = matches!(
            anchor_route(dest),
            AnchorRoute::Relative | AnchorRoute::File
        );
        if moved.is_empty() || !local || drive_colon(&percent_decode(path), false).is_some() {
            return None;
        }
        let tail = [path.find(['?', '#']), path.find("::")];
        let mut readings = std::iter::once(path.len())
            .chain(tail.into_iter().flatten().min())
            .flat_map(|end| [(end, false), (end, true)])
            .flat_map(|(end, decoded)| [folder(&self.path), ""].map(|base| (end, decoded, base)));
        let (end, decoded, base, old, new) = readings.find_map(|(end, decoded, base)| {
            let text = &path[..end];
            let text = if decoded {
                Cow::Owned(percent_decode(text))
            } else {
                Cow::Borrowed(text)
            };
            if text.starts_with(['/', '\\']) {
                return None;
            }
            let from = format!("{base}/{text}");
            let mut segments = Vec::new();
            push_segments(&mut segments, &from, true);
            let read = segments.join("/");
            if staying.contains(&read) {
                return Some(None);
            }
            let old = crate::page_key(&read).into_string();
            let new = moved.get(&old)?;
            Some(Some((end, decoded, base, old, new)))
        })??;
        // A merge writes its source's text into the survivor's file, so its
        // links are written from the kept file's folder.
        let home = (moved.get(crate::page_key(&self.path).as_str())).unwrap_or(&self.path);
        let same_folder = folder(&old) == crate::page_key(folder(new)).as_str()
            && crate::page_key(folder(home)) == crate::page_key(folder(&self.path));
        let (kept, written) = if same_folder {
            // The folder ends at the last slash, `%2F` in a decoded reading.
            let text = path[..end].to_ascii_uppercase();
            let encoded = text.rfind("%2F").filter(|_| decoded).map(|at| at + 2);
            let leaf = text.rfind('/').max(encoded).map_or(0, |at| at + 1);
            (
                path[..leaf].to_owned(),
                &new[new.rfind('/').map_or(0, |at| at + 1)..],
            )
        } else {
            let from = if base.is_empty() { "" } else { folder(home) };
            let up = from.split('/').filter(|part| !part.is_empty()).count();
            ("../".repeat(up), new.as_str())
        };
        let prefix = &dest[..dest.len() - path.len()];
        let build = |encode: fn(&mut String, &str)| {
            let mut to = format!("{prefix}{kept}");
            for (at, part) in written.split('/').enumerate() {
                if at > 0 {
                    to.push('/');
                }
                encode(&mut to, part);
            }
            to.push_str(&path[end..]);
            self.reads(&to).then_some(to)
        };
        if !self.org && !self.node[..self.dest.start].ends_with('<') {
            return Some(build(push_md_dest));
        }
        // Markdown reads `%41` as an escape, so a name holding one is escaped;
        // a `}` could end a macro around the link.
        let escape = decoded || written.contains('}') || (!self.org && written.contains('%'));
        Some(
            [
                String::push_str as fn(&mut String, &str),
                push_uri_component,
            ]
            .into_iter()
            .skip(escape.into())
            .find_map(build),
        )
    }

    /// Whether the link still reads as this link, with the destination `to`.
    fn reads(&self, to: &str) -> bool {
        let Range { start, end } = self.dest;
        let link = format!("{}{to}{}", &self.node[..start], &self.node[end..]);
        let names = |text: &str| {
            let mut block = tine_text::doc::DocBlock::new(text);
            block.set_org(self.org);
            let source = block.projection().reference_source();
            (source.explicit.iter().map(|r| (r.rule, r.name.clone()))).collect::<Vec<_>>()
        };
        let whole = RewriteTarget::FileLink {
            node: 0..link.len(),
            dest: start..start + to.len(),
        };
        rename_targets(&link, self.org).contains(&whole) && names(&self.node) == names(&link)
    }
}
