//! Block handles for CLI previews and writes.

use serde_json::{json, Value};
use tine_base::format::Format;
use tine_core::model::{BlockDto, PageDto};
use tine_names::PageId;
use tine_outline::editor_text::{split, HidePolicy};

use crate::wire::ErrorBody;

const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

/// A block's fingerprint: 6 lowercase base32 characters (30
/// bits) of FNV-1a 64 over its editor text, which collapsing or a lazy
/// `id::` does not change.
pub fn fingerprint(raw: &str, org: bool) -> String {
    let visible = split(raw, org, &HidePolicy::Builtin).visible;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in visible.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (0..6)
        .map(|i| BASE32[((hash >> (59 - 5 * i)) & 31) as usize] as char)
        .collect()
}

/// The 1-based dotted outline position of `path` (0-based child indexes).
pub fn position(path: &[usize]) -> String {
    path.iter()
        .map(|i| (i + 1).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

/// `pos~fp` for the block at `path`.
pub fn handle_of(doc: &PageDto, path: &[usize]) -> Option<String> {
    let block = block_at(&doc.blocks, path)?;
    Some(handle(path, &block.raw, is_org(doc)))
}

/// `pos~fp` for a block at `path` whose raw text is `raw`.
pub fn handle(path: &[usize], raw: &str, org: bool) -> String {
    format!("{}~{}", position(path), fingerprint(raw, org))
}

/// Put `handle` on every block of a page payload's `blocks` (the JSON form
/// of a read), so a script reads the same handles the text output prints.
pub fn annotate_handles(blocks: &mut Value, org: bool, prefix: &str) {
    let Some(list) = blocks.as_array_mut() else {
        return;
    };
    for (index, block) in list.iter_mut().enumerate() {
        let address = format!("{prefix}{}", index + 1);
        let Some(fields) = block.as_object_mut() else {
            continue;
        };
        let raw = fields.get("raw").and_then(Value::as_str).unwrap_or("");
        let handle = format!("{address}~{}", fingerprint(raw, org));
        fields.insert("handle".into(), json!(handle));
        if let Some(children) = fields.get_mut("children") {
            annotate_handles(children, org, &format!("{address}."));
        }
    }
}

pub fn is_org(doc: &PageDto) -> bool {
    doc.format == Format::Org
}

pub fn block_at<'a>(blocks: &'a [BlockDto], path: &[usize]) -> Option<&'a BlockDto> {
    let (first, rest) = path.split_first()?;
    let block = blocks.get(*first)?;
    if rest.is_empty() {
        Some(block)
    } else {
        block_at(&block.children, rest)
    }
}

pub(crate) fn block_at_mut<'a>(
    blocks: &'a mut [BlockDto],
    path: &[usize],
) -> Option<&'a mut BlockDto> {
    let (first, rest) = path.split_first()?;
    let block = blocks.get_mut(*first)?;
    if rest.is_empty() {
        Some(block)
    } else {
        block_at_mut(&mut block.children, rest)
    }
}

pub fn walk(
    blocks: &[BlockDto],
    prefix: &mut Vec<usize>,
    visit: &mut impl FnMut(&[usize], &BlockDto),
) {
    for (index, block) in blocks.iter().enumerate() {
        prefix.push(index);
        visit(prefix, block);
        walk(&block.children, prefix, visit);
        prefix.pop();
    }
}

/// A block address as a write names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Handle {
    /// A persisted `id::` UUID, graph-wide.
    Uuid(String),
    /// `page/pos~fp`, or `page/pos` (only with `--rev`).
    At {
        page: String,
        pos: Vec<usize>,
        fp: Option<String>,
    },
}

fn bad_handle(text: &str) -> ErrorBody {
    ErrorBody::new(
        "bad-args",
        format!("`{text}` is not a block handle (use an id:: UUID or PAGE/POS~FP)"),
        false,
    )
}

/// Parse a handle. The page is everything before the last `/`, since page
/// names hold `/` (namespaces).
pub(crate) fn parse_handle(text: &str) -> Result<Handle, ErrorBody> {
    let text = text.trim();
    if crate::verbs::check_uuid(text).is_ok() {
        return Ok(Handle::Uuid(text.to_ascii_lowercase()));
    }
    let (page, address) = text.rsplit_once('/').ok_or_else(|| bad_handle(text))?;
    let (pos, fp) = match address.split_once('~') {
        Some((pos, fp)) => (pos, Some(fp.to_ascii_lowercase())),
        None => (address, None),
    };
    let pos: Vec<usize> = pos
        .split('.')
        .map(|part| {
            part.parse::<usize>()
                .ok()
                .filter(|n| *n >= 1)
                .map(|n| n - 1)
        })
        .collect::<Option<_>>()
        .ok_or_else(|| bad_handle(text))?;
    let fp_ok = fp.as_deref().map_or(true, |fp| {
        fp.len() == 6 && fp.bytes().all(|b| BASE32.contains(&b))
    });
    if page.trim().is_empty() || pos.is_empty() || !fp_ok {
        return Err(bad_handle(text));
    }
    Ok(Handle::At {
        page: page.to_string(),
        pos,
        fp,
    })
}

pub fn stale(page: &PageId, message: impl Into<String>, extra: Value) -> ErrorBody {
    let mut body = ErrorBody::new("stale", message, false);
    let mut detail = json!({ "admitted": false, "page": page.as_str() });
    if let (Some(detail), Some(extra)) = (detail.as_object_mut(), extra.as_object()) {
        detail.extend(extra.clone());
    }
    body.detail = Some(detail);
    body
}

/// Resolve the block a handle names on `doc` (the host's current read).
/// A fingerprint resolves only when exactly one block on the page carries
/// it: position-first over a shared
/// fingerprint could pick the wrong block.
pub(crate) fn resolve_on(
    doc: &PageDto,
    page: &PageId,
    handle: &Handle,
    text: &str,
    rev_checked: bool,
) -> Result<Vec<usize>, ErrorBody> {
    let org = is_org(doc);
    match handle {
        Handle::Uuid(uuid) => {
            let mut found = Vec::new();
            walk(&doc.blocks, &mut Vec::new(), &mut |path, block| {
                let regions = tine_outline::block_regions::parse(&block.raw, org);
                if regions
                    .id
                    .as_ref()
                    .is_some_and(|id| id.value.trim().eq_ignore_ascii_case(uuid))
                {
                    found.push(path.to_vec());
                }
            });
            match found.len() {
                1 => Ok(found.remove(0)),
                0 => Err(stale(
                    page,
                    format!("no block on the page has id:: {uuid}"),
                    json!({ "handle": text }),
                )),
                _ => Err(stale(
                    page,
                    format!("{} blocks on the page have id:: {uuid}", found.len()),
                    json!({
                        "handle": text,
                        "candidates": found.iter().filter_map(|p| handle_of(doc, p)).collect::<Vec<_>>(),
                    }),
                )),
            }
        }
        Handle::At { pos, fp: None, .. } => {
            if !rev_checked {
                return Err(ErrorBody::new(
                    "bad-args",
                    format!("`{text}` has no fingerprint; give POS~FP, or pass --rev"),
                    false,
                ));
            }
            block_at(&doc.blocks, pos)
                .map(|_| pos.clone())
                .ok_or_else(|| {
                    stale(
                        page,
                        format!("the page has no block {}", position(pos)),
                        json!({ "handle": text }),
                    )
                })
        }
        Handle::At { fp: Some(fp), .. } => {
            let mut found = Vec::new();
            walk(&doc.blocks, &mut Vec::new(), &mut |path, block| {
                if fingerprint(&block.raw, org) == *fp {
                    found.push(path.to_vec());
                }
            });
            match found.len() {
                1 => Ok(found.remove(0)),
                0 => Err(stale(
                    page,
                    format!("no block on the page matches `{text}` any more; read the page again"),
                    json!({ "handle": text }),
                )),
                _ => Err(stale(
                    page,
                    format!(
                        "{} blocks on the page match `{text}`; address one by its id:: or by position with --rev",
                        found.len()
                    ),
                    json!({
                        "handle": text,
                        "candidates": found.iter().filter_map(|p| handle_of(doc, p)).collect::<Vec<_>>(),
                    }),
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_parse_page_names_with_slashes() {
        assert_eq!(
            parse_handle("Projects/Tine/3.1~abc234").unwrap(),
            Handle::At {
                page: "Projects/Tine".into(),
                pos: vec![2, 0],
                fp: Some("abc234".into()),
            }
        );
        assert_eq!(
            parse_handle("6512BD43-D9CA-4C95-B0B4-1C2D3E4F5A6B").unwrap(),
            Handle::Uuid("6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b".into())
        );
        for bad in [
            "nopage",
            "P/0",
            "P/1~abc",
            "P/1~ABC1!x",
            "/1~abcdef",
            "P/1..2",
        ] {
            assert!(parse_handle(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_fingerprint_ignores_hidden_properties() {
        let plain = fingerprint("TODO write", false);
        assert_eq!(plain.len(), 6);
        assert_eq!(
            fingerprint(
                "TODO write\ncollapsed:: true\nid:: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b",
                false
            ),
            plain
        );
        assert_ne!(fingerprint("TODO writes", false), plain);
        for org in [false, true] {
            assert_eq!(
                fingerprint(
                    "TODO write\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:00]\n:END:",
                    org
                ),
                plain
            );
        }
    }
}
