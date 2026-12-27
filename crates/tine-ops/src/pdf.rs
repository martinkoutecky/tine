//! PDF highlight model + OG-compatible persistence.
//!
//! Two artifacts, matching Logseq:
//!  1. `assets/<key>.edn` — `{:highlights [...] :extra {}}` with scaled rects.
//!  2. `pages/hls__<key>.md` — an index page: a `file::`/`file-path::` pre-block
//!     plus one annotation block per highlight (`hl-page`, `hl-color`,
//!     `ls-type:: annotation`, `id`, and area-image `hl-stamp`). The block `id`
//!     equals the highlight id.

use tine_base::edn::{self, Edn};
use tine_text::authored::AuthoredId;
use tine_text::doc::{DocBlock, Document};
mod sidecar;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use tine_base::format::Format;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Rect {
    pub top: f64,
    pub left: f64,
    pub width: f64,
    pub height: f64,
    /// Coordinate-space dimensions used by current Logseq sidecars. `None`
    /// means the rectangle already uses the PDF's scale-1 page coordinates
    /// (the shape written by older Tine versions).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub source_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub source_height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Position {
    pub page: i64,
    pub bounding: Rect,
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Highlight {
    pub id: String,
    pub page: i64,
    pub position: Position,
    pub color: String,
    /// Selected text (text highlight) or None for area highlights.
    pub text: Option<String>,
    /// Image stamp (area highlight) or None for text highlights.
    pub image: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct PdfState {
    pub highlights: Vec<Highlight>,
    pub page: Option<i64>,
    pub scale: Option<f64>,
}

trait Entry: Clone + PartialEq {
    fn id(&self) -> &str;
    fn overlay(&self, base: &Self, disk: &Self) -> Self;
}

macro_rules! entry {
    (native, $h:ident, id) => ($h.id.as_str());
    (wire, $h:ident, id) => ($h["id"].as_str().unwrap());
    (native, $h:ident, $k:ident) => ($h.$k);
    (wire, $h:ident, $k:ident) => ($h[stringify!($k)]);
    (impl $r:ident, $t:ty, $(($($k:ident),+)),+) => {
        impl Entry for $t {
            fn id(&self) -> &str { entry!($r, self, id) }
            fn overlay(&self, base: &Self, disk: &Self) -> Self {
                let mut next = disk.clone();
                $(if $(entry!($r, self, $k) != entry!($r, base, $k))||+ {
                    $(entry!($r, next, $k).clone_from(&entry!($r, self, $k));)+
                })+
                next
            }
        }
    };
    ($($g:tt)*) => {
        #[cfg(feature = "store")]
        entry!(impl native, Highlight, $($g)*);
        entry!(impl wire, serde_json::Value, $($g)*);
    };
}
entry!((page, position), (color), (text), (image));

type Base<'a, H> = HashMap<&'a str, &'a H>;

/// Apply a queued edit or Keep Mine over a newer sidecar. O(input bytes).
pub fn replay(json: &str) -> serde_json::Result<String> {
    let input: serde_json::Value = serde_json::from_str(json)?;
    let rows = |i: usize| input[i].as_array().unwrap().as_slice();
    let old = rows(0).iter().map(|h| (h.id(), h)).collect();
    serde_json::to_string(&reconcile(&old, rows(1), rows(2), false).unwrap())
}

#[cfg(feature = "store")]
pub(crate) fn commit(
    base: &Base<Highlight>,
    local: &[Highlight],
    disk: &[Highlight],
) -> Option<Vec<Highlight>> {
    reconcile(base, local, disk, true)
}

// Commit keeps submitted order and refuses edit/delete conflicts. Replay
// keeps fresh order and applies local intent even across such a conflict.
fn reconcile<H: Entry>(base: &Base<H>, local: &[H], disk: &[H], commit: bool) -> Option<Vec<H>> {
    let (first, rest) = if commit { (local, disk) } else { (disk, local) };
    let seen: HashSet<_> = first.iter().map(H::id).collect();
    let other: HashMap<_, _> = rest.iter().map(|h| (h.id(), h)).collect();
    let mut next = Vec::with_capacity(first.len());
    for (primary, rows) in [(true, first), (false, rest)] {
        for h in rows {
            if !primary && seen.contains(h.id()) {
                continue;
            }
            let old = base.get(h.id()).copied();
            let peer = primary.then(|| other.get(h.id()).copied()).flatten();
            // A native deletion compares the same last disk occurrence as an edit.
            let current = if commit && !primary { other[h.id()] } else { h };
            next.push(match (old, peer) {
                (Some(b), Some(d)) if commit => h.overlay(b, d),
                (Some(b), Some(l)) => l.overlay(b, h),
                (None, Some(l)) if !commit => l.clone(),
                (Some(b), None) if b == current => continue,
                (Some(_), None) if commit => return None,
                (Some(_), None) if primary => continue,
                _ => h.clone(),
            });
        }
    }
    Some(next)
}

// ----------------------------------------------------------------- EDN <-> model

fn kw(s: &str) -> Edn {
    Edn::Keyword(s.to_string())
}

fn finite(values: &[f64]) -> bool {
    values.iter().all(|value| value.is_finite())
}

fn rect_from(e: &Edn) -> Option<Rect> {
    if let (Some(top), Some(left), Some(width), Some(height)) = (
        e.get("top").and_then(Edn::as_f64),
        e.get("left").and_then(Edn::as_f64),
        e.get("width").and_then(Edn::as_f64),
        e.get("height").and_then(Edn::as_f64),
    ) {
        return (finite(&[top, left, width, height]) && width >= 0.0 && height >= 0.0).then_some(
            Rect {
                top,
                left,
                width,
                height,
                source_width: None,
                source_height: None,
            },
        );
    }

    // Logseq's current sidecars store rectangle corners as x1/y1/x2/y2; their
    // width/height fields describe the full PDF page rather than this rectangle.
    let left = e.get("x1")?.as_f64()?;
    let top = e.get("y1")?.as_f64()?;
    let right = e.get("x2")?.as_f64()?;
    let bottom = e.get("y2")?.as_f64()?;
    let source_width = e.get("width")?.as_f64()?;
    let source_height = e.get("height")?.as_f64()?;
    (finite(&[left, top, right, bottom, source_width, source_height])
        && right >= left
        && bottom >= top
        && source_width > 0.0
        && source_height > 0.0)
        .then_some(Rect {
            top,
            left,
            width: right - left,
            height: bottom - top,
            source_width: Some(source_width),
            source_height: Some(source_height),
        })
}

fn rect_to(r: &Rect) -> Edn {
    match (r.source_width, r.source_height) {
        (Some(source_width), Some(source_height))
            if source_width.is_finite()
                && source_height.is_finite()
                && source_width > 0.0
                && source_height > 0.0 =>
        {
            Edn::Map(vec![
                (kw("x1"), Edn::Float(r.left)),
                (kw("y1"), Edn::Float(r.top)),
                (kw("x2"), Edn::Float(r.left + r.width)),
                (kw("y2"), Edn::Float(r.top + r.height)),
                (kw("width"), Edn::Float(source_width)),
                (kw("height"), Edn::Float(source_height)),
            ])
        }
        _ => Edn::Map(vec![
            (kw("top"), Edn::Float(r.top)),
            (kw("left"), Edn::Float(r.left)),
            (kw("width"), Edn::Float(r.width)),
            (kw("height"), Edn::Float(r.height)),
        ]),
    }
}

/// A highlight's id, as the `id::` of its note block is read: its case does not count.
fn highlight_id(e: &Edn) -> Option<String> {
    match e {
        Edn::Str(id) => Some(AuthoredId::folded(id)),
        Edn::Tagged(tag, value) if tag == "uuid" => match value.as_ref() {
            Edn::Str(id) => Some(AuthoredId::folded(id)),
            _ => None,
        },
        _ => None,
    }
}

fn id_to(id: &str) -> Edn {
    if uuid::Uuid::parse_str(id).is_ok() {
        Edn::Tagged("uuid".to_string(), Box::new(Edn::Str(id.to_string())))
    } else {
        // Preserve compatibility with old/non-UUID fixtures rather than writing
        // an invalid #uuid reader literal that Logseq would reject.
        Edn::Str(id.to_string())
    }
}

fn highlight_from(e: &Edn) -> Option<Highlight> {
    let id = highlight_id(e.get("id")?)?;
    let page = e.get("page")?.as_i64()?;
    let pos = e.get("position")?;
    let position = Position {
        page: pos.get("page").and_then(Edn::as_i64).unwrap_or(page),
        bounding: rect_from(pos.get("bounding")?)?,
        rects: pos
            .get("rects")
            .and_then(Edn::as_vec)
            .map(|v| v.iter().filter_map(rect_from).collect())
            .unwrap_or_default(),
    };
    let color = e
        .get("properties")
        .and_then(|p| p.get("color"))
        .and_then(Edn::as_str)
        .unwrap_or("yellow")
        .to_string();
    let content = e.get("content");
    let mut text = content
        .and_then(|c| c.get("text"))
        .and_then(Edn::as_str)
        .map(String::from);
    let image = content.and_then(|c| c.get("image")).and_then(Edn::as_i64);
    // OG writes the "[:span]" sentinel for a new area highlight
    // (`extensions/pdf/core.cljs:491-506` at OG 6e7afa8eb). Older Tine sidecars
    // used an empty string. Neither is presentation text, so normalize both to
    // Tine's stable internal `None` representation.
    if image.is_some() && matches!(text.as_deref(), Some("" | "[:span]")) {
        text = None;
    }
    Some(Highlight {
        id,
        page,
        position,
        color,
        text,
        image,
    })
}

fn highlight_to(h: &Highlight) -> Edn {
    let position = Edn::Map(vec![
        (kw("bounding"), rect_to(&h.position.bounding)),
        (
            kw("rects"),
            Edn::List(h.position.rects.iter().map(rect_to).collect()),
        ),
        (kw("page"), Edn::Int(h.position.page)),
    ]);
    let mut content_pairs = Vec::new();
    if let Some(t) = &h.text {
        content_pairs.push((kw("text"), Edn::Str(t.clone())));
    } else if h.image.is_some() {
        // OG's new area map uses this exact sentinel
        // (`extensions/pdf/core.cljs:491-506` at OG 6e7afa8eb).
        content_pairs.push((kw("text"), Edn::Str("[:span]".to_string())));
    }
    if let Some(image) = h.image {
        content_pairs.push((kw("image"), Edn::Int(image)));
    }
    // OG's new text map contains only :text, with no nil :image key
    // (`extensions/pdf/core.cljs:636-653` at OG 6e7afa8eb).
    Edn::Map(vec![
        (kw("id"), id_to(&h.id)),
        (kw("page"), Edn::Int(h.page)),
        (kw("position"), position),
        (kw("content"), Edn::Map(content_pairs)),
        (
            kw("properties"),
            Edn::Map(vec![(kw("color"), Edn::Str(h.color.clone()))]),
        ),
    ])
}

/// Parse `assets/<key>.edn` contents into highlights.
pub fn parse_highlights(edn_str: &str) -> Vec<Highlight> {
    let Some(root) = parse_sidecar(edn_str) else {
        return Vec::new();
    };
    root.get("highlights")
        .and_then(Edn::as_vec)
        .map(|v| v.iter().filter_map(highlight_from).collect())
        .unwrap_or_default()
}

/// Read highlights plus OG's persisted last-view page and scale. Unsupported
/// string scale modes such as `"auto"` intentionally map to `None`; Tine's
/// fit-width default is their visual equivalent and the original EDN remains
/// untouched until the user actually changes the view.
pub fn parse_pdf_state(edn_str: &str) -> PdfState {
    let Some(root) = parse_sidecar(edn_str) else {
        return PdfState::default();
    };
    let highlights = root
        .get("highlights")
        .and_then(Edn::as_vec)
        .map(|v| v.iter().filter_map(highlight_from).collect())
        .unwrap_or_default();
    let extra = root.get("extra");
    let page = extra
        .and_then(|e| e.get("page"))
        .and_then(Edn::as_i64)
        .filter(|page| *page >= 1);
    let scale = extra
        .and_then(|e| e.get("scale"))
        .and_then(Edn::as_f64)
        .filter(|scale| scale.is_finite() && *scale > 0.0);
    PdfState {
        highlights,
        page,
        scale,
    }
}

/// Recursively merge `new` pairs onto `old` (in place): a key present in both whose
/// values are BOTH maps is merged deeper; otherwise `new` overwrites. Keys only in
/// `old` are kept. This is how foreign EDN (data Tine doesn't model) round-trips.
fn deep_merge(old: &mut Vec<(Edn, Edn)>, new: Vec<(Edn, Edn)>) {
    for (k, nv) in new {
        if let Some(pos) = old.iter().position(|(ek, _)| *ek == k) {
            match (&mut old[pos].1, nv) {
                (Edn::Map(om), Edn::Map(nm)) => deep_merge(om, nm),
                (slot, nv) => *slot = nv,
            }
        } else {
            old.push((k, nv));
        }
    }
}

/// Tine's fields for one highlight, merged ONTO its existing EDN map (matched by id)
/// so any keys the user/Logseq added — at the top level or inside content/properties —
/// survive a highlight edit. A brand-new highlight has no existing map → just ours.
/// Only the model fields that CHANGED are written: an untouched entry is kept
/// value-for-value, and a recolour does not rewrite `:position`, so rects or
/// spellings this model cannot read survive an unrelated edit.
fn merge_highlight(existing: Option<&Edn>, h: &Highlight) -> Edn {
    let (Some(Edn::Map(old)), Edn::Map(mut new)) = (existing, highlight_to(h)) else {
        return highlight_to(h);
    };
    if let Some(prior) = existing.and_then(highlight_from) {
        if prior == *h {
            return existing.cloned().unwrap_or_else(|| highlight_to(h));
        }
        new.retain(|(key, _)| match key {
            Edn::Keyword(name) => match name.as_str() {
                "page" => prior.page != h.page,
                "position" => prior.position != h.position,
                "content" => prior.text != h.text || prior.image != h.image,
                "properties" => prior.color != h.color,
                _ => true,
            },
            _ => true,
        });
    }
    let mut merged = old.clone();
    let rewrites_position = new
        .iter()
        .any(|(key, _)| matches!(key, Edn::Keyword(name) if name == "position"));
    // `:position/:bounding` is deep-merged so foreign metadata survives,
    // but its old and current coordinate spellings must not coexist: an
    // old `:top` would otherwise shadow newly-written `:x1` on the next
    // read. `:rects` is replaced as a whole by deep_merge below.
    if let Some((_, Edn::Map(position))) = merged.iter_mut().find(|(key, _)| {
        rewrites_position && matches!(key, Edn::Keyword(name) if name == "position")
    }) {
        if let Some((_, Edn::Map(bounding))) = position
            .iter_mut()
            .find(|(key, _)| matches!(key, Edn::Keyword(name) if name == "bounding"))
        {
            bounding.retain(|(key, _)| {
                !matches!(
                    key,
                    Edn::Keyword(name)
                        if matches!(
                            name.as_str(),
                            "top" | "left" | "x1" | "y1" | "x2" | "y2" | "width" | "height"
                        )
                )
            });
        }
    }
    deep_merge(&mut merged, new);
    Edn::Map(merged)
}

/// Serialize highlights to `assets/<key>.edn`, deep-merging each edited record onto
/// its prior map. Preserve foreign root keys, `:extra` and per-highlight metadata.
/// Unchanged records retain their authored bytes, including strings, numeric tokens
/// and layout; new records use Logseq's Fipp layout. No I/O is performed here;
/// the feature layer owns validation and the guarded revision-checked write.
pub fn write_highlights(highlights: &[Highlight], existing_edn: &str) -> String {
    let form = sidecar_form(existing_edn);
    let root = form.as_ref().map(edn::Form::value);
    let mut existing_by_id: HashMap<String, Vec<&Edn>> = HashMap::new();
    for entry in root
        .as_ref()
        .and_then(|r| r.get("highlights"))
        .and_then(Edn::as_vec)
        .into_iter()
        .flatten()
    {
        if let Some(id) = entry.get("id").and_then(highlight_id) {
            existing_by_id.entry(id).or_default().push(entry);
        }
    }
    let mut hl_items: Vec<Edn> = highlights
        .iter()
        .map(|h| {
            // Of several entries with one id, an untouched highlight keeps its own.
            let existing = existing_by_id.get(h.id.as_str()).and_then(|all| {
                all.iter()
                    .find(|e| all.len() > 1 && highlight_from(e).as_ref() == Some(h))
                    .or(all.last())
            });
            merge_highlight(existing.copied(), h)
        })
        .collect();
    // An entry this model cannot read (reversed rect, missing position, a
    // foreign shape) was never shown to the user, so no caller can have
    // deleted it: carry it through value-for-value at its original index
    // (L01 H1; in-scope: malformed imported content, a newer OG sidecar).
    let owned: HashSet<&str> = highlights.iter().map(|h| h.id.as_str()).collect();
    if let Some(entries) = root
        .as_ref()
        .and_then(|r| r.get("highlights"))
        .and_then(Edn::as_vec)
    {
        for (index, entry) in entries.iter().enumerate() {
            let claimed = entry
                .get("id")
                .and_then(highlight_id)
                .is_some_and(|id| owned.contains(id.as_str()));
            if highlight_from(entry).is_none() && !claimed {
                hl_items.insert(index.min(hl_items.len()), entry.clone());
            }
        }
    }
    let hl_vec = Edn::Vec(hl_items);

    // Keep every existing root key; replace only `:highlights`; ensure `:extra` exists
    // (OG canonical). A new/empty/unparseable file yields the canonical skeleton.
    let mut pairs: Vec<(Edn, Edn)> = match root.as_ref() {
        Some(Edn::Map(p)) => p.clone(),
        _ => Vec::new(),
    };
    let mut had_highlights = false;
    let mut had_extra = false;
    for (k, v) in pairs.iter_mut() {
        match k {
            Edn::Keyword(s) if s == "highlights" => {
                *v = hl_vec.clone();
                had_highlights = true;
            }
            Edn::Keyword(s) if s == "extra" => had_extra = true,
            _ => {}
        }
    }
    if !had_highlights {
        pairs.push((kw("highlights"), hl_vec));
    }
    if !had_extra {
        pairs.push((kw("extra"), Edn::Map(vec![])));
    }
    sidecar::write(
        &Edn::Map(pairs),
        form.as_ref().zip(root.as_ref()),
        existing_edn,
    )
}

fn sidecar_form(source: &str) -> Option<edn::Form> {
    edn::read(source, edn::MAX_INPUT_BYTES, edn::Mode::PdfSidecar)
}

/// Read a bounded PDF sidecar, including its legacy CR-only comment lines.
pub(crate) fn parse_sidecar(source: &str) -> Option<Edn> {
    sidecar_form(source).map(|form| form.value_with_tags(false))
}

// ----------------------------------------------------------------- hls__ page

/// Sanitize a PDF filename into the key used for the edn file + hls page.
///
/// Matches Logseq's `safe-sanitize-file-name` (the npm `sanitize-filename`
/// 1.6.3 library applied to the filename **stem**): only OS-illegal characters
/// are stripped — **case, `-`, `_`, spaces, and unicode letters are preserved**.
/// So `paper-1.pdf` and `paper_1.pdf` get *distinct* keys, exactly as OG keeps
/// them; `My Paper.pdf` → key `My Paper`. (Tine's old key lowercased and mapped
/// every non-alphanumeric to `_`, which diverged from OG and collided distinct
/// PDFs — see `legacy_asset_key` for the read-fallback/migration path.)
pub fn asset_key(pdf_filename: &str) -> String {
    crate::pdf_key::asset_key(pdf_filename, false)
}

/// Read-fallback identity for highlights from pre-launch Tine versions.
pub fn legacy_asset_key(pdf_filename: &str) -> String {
    crate::pdf_key::legacy_asset_key(pdf_filename)
}

pub fn hls_page_name(key: &str) -> String {
    tine_names::HighlightName::from_asset(key).into_string()
}

/// Build the `hls__<key>` index page document for a set of highlights.
#[cfg(test)]
pub fn hls_page_document(pdf_filename: &str, label: &str, highlights: &[Highlight]) -> Document {
    hls_page_document_for_format(pdf_filename, label, highlights, Format::Md)
}

#[cfg(any(test, feature = "test-faults"))]
pub fn hls_page_document_for_format(
    pdf_filename: &str,
    label: &str,
    highlights: &[Highlight],
    format: Format,
) -> Document {
    merge_hls_page_for_format(
        None,
        pdf_filename,
        label,
        highlights,
        &HashSet::new(),
        format,
    )
}

/// Test shorthand: every existing annotation id missing from `highlights`
/// counts as deleted by this write.
#[cfg(test)]
pub fn merge_hls_page(
    existing: Option<&Document>,
    pdf_filename: &str,
    label: &str,
    highlights: &[Highlight],
) -> Document {
    let removed = existing
        .map(|doc| {
            doc.roots
                .iter()
                .filter_map(|b| b.property("id"))
                .filter(|id| highlights.iter().all(|h| h.id != *id))
                .collect()
        })
        .unwrap_or_default();
    merge_hls_page_for_format(
        existing,
        pdf_filename,
        label,
        highlights,
        &removed,
        Format::Md,
    )
}

/// Upsert highlights into an existing `hls__` page, **preserving each existing
/// annotation block (and its child notes) by `id`** and the page's block order.
/// A block is dropped only when its id is in `removed` — highlights this write
/// knows were deleted. An annotation whose id the writer does not know (its
/// sidecar entry is unreadable, or the page arrived by sync before the sidecar)
/// is kept (L01 H1/H2). New highlights go after the last annotation block.
pub fn merge_hls_page_for_format(
    existing: Option<&Document>,
    pdf_filename: &str,
    label: &str,
    highlights: &[Highlight],
    removed: &HashSet<String>,
    format: Format,
) -> Document {
    let asset_path = tine_names::link::asset_destination(pdf_filename);
    let pointers = match format {
        Format::Md => vec![
            format!("file:: [{label}]({asset_path})"),
            format!("file-path:: {asset_path}"),
        ],
        Format::Org => vec![
            format!("#+FILE: [[{asset_path}][{label}]]"),
            format!("#+FILE-PATH: {asset_path}"),
        ],
    };
    let pre = if let Some(prev) = existing.and_then(|doc| doc.pre_block.as_deref()) {
        // The parser owns which preamble lines are the page's `file`/`file-path`
        // properties: an example inside a code fence is text and survives.
        let regions = tine_text::block_regions::parse_document(prev, format == Format::Org);
        if regions.quarantined {
            prev.to_string()
        } else {
            let mut found = [false; 2];
            let mut stale = Vec::new();
            for property in regions.page_properties() {
                let index = match property.key.to_ascii_lowercase().as_str() {
                    "file" => 0,
                    "file-path" => 1,
                    _ => continue,
                };
                let matches = if index == 1 {
                    tine_names::link::pdf_asset_file(&property.value) == pdf_filename
                } else {
                    tine_text::links::sole_file_or_search_link(
                        &property.value,
                        format == Format::Org,
                    )
                    .is_some_and(|v| tine_names::link::pdf_asset_file(&v) == pdf_filename)
                };
                if matches {
                    found[index] = true;
                } else {
                    stale.push(property.line);
                }
            }
            let mut pre = String::new();
            for (index, pointer) in pointers.iter().enumerate() {
                if !found[index] {
                    pre.push_str(pointer);
                    pre.push('\n');
                }
            }
            let mut at = 0;
            for range in stale {
                pre.push_str(&prev[at..range.0]);
                at = range.1;
            }
            pre.push_str(&prev[at..]);
            if found.iter().any(|found| *found) {
                pre
            } else {
                pre.trim_end_matches('\n').to_string()
            }
        }
    } else {
        pointers.join("\n")
    };

    let by_id: HashMap<&str, &Highlight> = highlights.iter().map(|h| (h.id.as_str(), h)).collect();
    let mut placed: HashSet<&str> = HashSet::new();
    let mut roots: Vec<DocBlock> = Vec::new();
    let mut after_last_annotation = 0;
    for b in existing.map(|doc| doc.roots.as_slice()).unwrap_or_default() {
        let annotation = b.property("ls-type").as_deref() == Some("annotation");
        let id = b.property("id").filter(|_| annotation);
        match id.as_deref() {
            // Keep the user's note text + child blocks, but refresh the highlight
            // metadata (color/page) from the authoritative highlight — so
            // recoloring in the PDF pane updates the colored badge here too. A
            // duplicate block for the same id is kept as it is, never dropped.
            Some(id) if !placed.contains(id) && by_id.contains_key(id) => {
                let (&key, h) = by_id.get_key_value(id).expect("checked");
                placed.insert(key);
                roots.push(refresh_annotation(
                    b.clone(),
                    h,
                    format,
                    &b.projection().regions,
                ));
            }
            Some(id) if removed.contains(id) => continue,
            _ => roots.push(b.clone()),
        }
        if annotation {
            after_last_annotation = roots.len();
        }
    }
    let fresh: Vec<DocBlock> = highlights
        .iter()
        .filter(|h| placed.insert(h.id.as_str()))
        .map(|h| highlight_block(h, format))
        .collect();
    roots.splice(after_last_annotation..after_last_annotation, fresh);
    Document {
        pre_block: Some(pre),
        roots,
        org: format == Format::Org,
    }
}

fn property_line(key: &str, value: impl std::fmt::Display, format: Format) -> String {
    match format {
        Format::Md => format!("{key}:: {value}"),
        Format::Org => format!(":{key}: {value}"),
    }
}

fn markdown_annotation(body: &str, metadata: &str) -> String {
    // Logseq's property writer puts properties before a quote-leading body.
    let start = tine_text::bound::trim_block_start(body);
    let (starts_quote, ends_quote) = tine_text::links::quote_edges(start, false);
    if starts_quote {
        format!("{metadata}\n{body}")
    } else {
        // A trailing quote must end before the metadata, including lazy continuations.
        let needs_blank = ends_quote && !body.ends_with("\n\n") && !body.ends_with("\r\n\r\n");
        let separator = if needs_blank { "\n" } else { "" };
        format!("{body}{separator}{metadata}")
    }
}

/// Refresh an existing annotation block's `hl-color::` / `hl-page::` to match the
/// (possibly recolored / re-paged) highlight, preserving everything else — the
/// user's text body, any extra properties, and the note children.
fn refresh_annotation(
    mut block: DocBlock,
    h: &Highlight,
    format: Format,
    regions: &tine_text::block_regions::BlockRegions,
) -> DocBlock {
    use tine_text::block_regions::Edit;
    // Keep Markdown annotation metadata in one trailing group. The ordinary
    // property editor hoists user properties after the headline; on multiline
    // highlights that splits the group containing the Logseq block identity.
    let (body, metadata) = if format == Format::Md {
        // A display projection trims whitespace; saving uses the original spans.
        let mut body = String::new();
        let mut metadata = String::new();
        let mut at = 0;
        let mut previous_region = None;
        for property in &regions.properties {
            if previous_region == Some(property.region) {
                continue;
            }
            previous_region = Some(property.region);
            let range = regions.property_regions[property.region];
            body.push_str(&block.raw()[at..range.0]);
            at = range.1;
            if !metadata.is_empty() {
                metadata.push('\n');
            }
            metadata.push_str(range.slice(block.raw()).trim_end_matches(['\r', '\n']));
        }
        body.push_str(&block.raw()[at..]);
        if !body.ends_with('\n') {
            body.push('\n');
        }
        (Some(body), Some(metadata))
    } else {
        (None, None)
    };
    let metadata_regions = metadata
        .as_ref()
        .map(|raw| tine_text::block_regions::parse(raw, false));
    let raw = metadata_regions
        .as_ref()
        .unwrap_or(regions)
        .apply(
            metadata.as_deref().unwrap_or(block.raw()),
            format == Format::Org,
            Edit::Properties {
                values: vec![
                    ("hl-color".into(), h.color.clone()),
                    ("hl-page".into(), h.page.to_string()),
                ],
            },
        )
        .expect("parsed annotation");
    let raw = if let Some(body) = body {
        markdown_annotation(&body, &raw)
    } else {
        raw
    };
    block.set_raw(raw);
    block
}

fn highlight_block(h: &Highlight, format: Format) -> DocBlock {
    let mut lines = Vec::new();
    let text = h.text.as_deref().unwrap_or_default();
    // Org owns a drawer only directly below its heading. Keep multiline text
    // together below the drawer, rather than interleaving it with metadata.
    let body = format == Format::Org && text.contains('\n');
    lines.push(if body {
        String::new()
    } else {
        text.to_string()
    });
    if format == Format::Org {
        lines.push(":PROPERTIES:".to_string());
    }
    lines.push(property_line("hl-page", h.page, format));
    lines.push(property_line("hl-color", &h.color, format));
    if let Some(image_stamp) = h.image {
        lines.push(property_line("hl-type", "area", format));
        // OG's file-graph writer copies :content.image verbatim into hl-stamp.
        // Text highlights have no image stamp and omit both area properties.
        lines.push(property_line("hl-stamp", image_stamp, format));
    }
    lines.push(property_line("ls-type", "annotation", format));
    lines.push(property_line("id", &h.id, format));
    if format == Format::Org {
        lines.push(":END:".to_string());
        if body {
            lines.push(text.to_string());
        }
    }
    let mut block = DocBlock::new(if format == Format::Md {
        lines[0].push('\n');
        markdown_annotation(&lines[0], &lines[1..].join("\n"))
    } else {
        lines.join("\n")
    });
    block.set_org(format == Format::Org);
    block
}

#[cfg(test)]
mod tests {
    #[test]
    fn pdf_wire_omits_only_missing_rectangle_dimensions() {
        use serde_json::{json, to_value};

        let rect = Rect {
            top: 1.0,
            left: 2.0,
            width: 3.0,
            height: 4.0,
            source_width: None,
            source_height: None,
        };
        assert_eq!(
            to_value(&rect).unwrap(),
            json!({"top": 1.0, "left": 2.0, "width": 3.0, "height": 4.0})
        );
        let scaled = Rect {
            source_width: Some(20.0),
            source_height: Some(30.0),
            ..rect
        };
        assert_eq!(
            to_value(scaled).unwrap(),
            json!({"top": 1.0, "left": 2.0, "width": 3.0, "height": 4.0,
            "source_width": 20.0, "source_height": 30.0})
        );
        assert_eq!(
            to_value(PdfState::default()).unwrap(),
            json!({"highlights": [], "page": null, "scale": null})
        );
    }

    use super::*;

    fn sample() -> Highlight {
        Highlight {
            id: "5e8f9c7b-1234-5678-abcd-ef1234567890".into(),
            page: 42,
            position: Position {
                page: 42,
                bounding: Rect {
                    top: 100.0,
                    left: 50.0,
                    width: 400.0,
                    height: 200.0,
                    source_width: None,
                    source_height: None,
                },
                rects: vec![Rect {
                    top: 100.0,
                    left: 50.0,
                    width: 400.0,
                    height: 20.0,
                    source_width: None,
                    source_height: None,
                }],
            },
            color: "yellow".into(),
            text: Some("some highlighted text".into()),
            image: None,
        }
    }

    #[test]
    fn a_note_keeps_its_text_whatever_the_case_of_the_highlights_id() {
        const UPPER: &str = "6A5604F8-A337-4336-A711-2BA6BC14FBFD";
        for (sidecar, note) in [
            (UPPER.to_owned(), UPPER.to_owned()),
            (UPPER.to_owned(), UPPER.to_lowercase()),
            (UPPER.to_lowercase(), UPPER.to_owned()),
        ] {
            let edn = format!(
                r##"{{:highlights [{{:id #uuid "{sidecar}" :page 1 :position {{:bounding {{:x1 1.0 :y1 1.0 :x2 2.0 :y2 2.0 :width 10.0 :height 10.0}} :rects () :page 1}} :content {{:text "t"}} :properties {{:color "yellow"}}}}]}}"##
            );
            let highlights = parse_highlights(&edn);
            assert_eq!(highlights.len(), 1);
            let page = tine_text::doc::parse(&format!(
                "- my note\n  ls-type:: annotation\n  hl-page:: 1\n  id:: {note}\n\t- below\n"
            ));
            let merged = merge_hls_page(Some(&page), "a.pdf", "a", &highlights);
            assert_eq!(merged.roots.len(), 1, "{sidecar} {note}");
            assert!(merged.roots[0].raw().starts_with("my note"));
            assert_eq!(merged.roots[0].children.len(), 1);
        }
    }

    #[test]
    fn first_highlight_keeps_the_authored_fallback_label() {
        use tine_names::link::{classify, Destination, Origin, Pdf};
        for label in ["a%20b.pdf", "a b.pdf"] {
            let dest = format!("docs/{label}");
            let target = classify(Destination::Text(&dest), Origin::MdEmbed);
            let Some(Pdf::OutsideReader {
                fallback: Some(file),
                label: raw,
                ..
            }) = target.pdf()
            else {
                panic!("{dest}")
            };
            for format in [Format::Md, Format::Org] {
                let doc = hls_page_document_for_format(file.as_str(), raw, &[sample()], format);
                let expected = match format {
                    Format::Md => format!(
                        "file:: [{label}](../assets/a b.pdf)\nfile-path:: ../assets/a b.pdf"
                    ),
                    Format::Org => format!(
                        "#+FILE: [[../assets/a b.pdf][{label}]]\n#+FILE-PATH: ../assets/a b.pdf"
                    ),
                };
                assert_eq!(doc.pre_block.as_deref(), Some(expected.as_str()));
            }
        }
    }

    #[test]
    fn r3_quote_annotations_keep_identity_after_creation_and_refresh() {
        let mut plain = sample();
        plain.text = Some("plain\n".into());
        let md = tine_text::doc::serialize(&hls_page_document("x.pdf", "x", &[plain]));
        assert!(md.contains("- plain\n\n  hl-page:: 42"), "{md}");
        let mut failures = Vec::new();
        for quote in [
            "> single",
            "> first\n> second",
            "> > nested",
            "> first\nlazy continuation",
        ] {
            for prefix in ["", "intro\n\n"] {
                for newline in ["\n", "\r\n"] {
                    for refresh in [false, true] {
                        let body = format!("{prefix}{quote}").replace('\n', newline);
                        let mut h = sample();
                        h.text = Some(body.clone());
                        let existing = refresh.then(|| tine_text::doc::parse(&format!(
                            "- hl-page:: 1{newline}  hl-color:: red{newline}  ls-type:: annotation{newline}  id:: {}{newline}  {newline}  {}{newline}",
                            h.id, body.replace('\n', "\n  ")
                        )));
                        let mut doc = merge_hls_page(existing.as_ref(), "x.pdf", "x", &[h.clone()]);
                        if prefix.is_empty() {
                            let block = &doc.roots[0];
                            let quote_at = block.raw().find('>').unwrap();
                            assert!(
                                block
                                    .projection()
                                    .regions
                                    .property_regions
                                    .iter()
                                    .all(|range| range.1 <= quote_at),
                                "body={body:?}, refresh={refresh}, raw={:?}, regions={:?}",
                                block.raw(),
                                block.projection().regions.property_regions
                            );
                        }
                        for save in 0..2 {
                            let serialized = tine_text::doc::serialize(&doc)
                                .replace("\r\n", "\n")
                                .replace('\n', newline);
                            let parsed = tine_text::doc::parse(&serialized);
                            let block = &parsed.roots[0];
                            if parsed.roots.len() != 1
                                || block.property("ls-type").as_deref() != Some("annotation")
                                || block.property("id").as_deref() != Some(h.id.as_str())
                                || block.property("hl-page").as_deref() != Some("42")
                                || block.property("hl-color").as_deref() != Some("yellow")
                            {
                                failures.push(format!("body={body:?}, refresh={refresh}, save={save}, blocks={}, type={:?}", parsed.roots.len(), block.property("ls-type")));
                            }
                            assert!(block
                                .raw()
                                .replace("\r\n", "\n")
                                .contains(&body.replace("\r\n", "\n")));
                            doc = merge_hls_page(Some(&parsed), "x.pdf", "x", &[h.clone()]);
                        }
                    }
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn annotation_saves_preserve_literal_and_outside_pointers() {
        for (file, path) in [
            ("part#2.pdf", "../assets/part#2.pdf"),
            (
                "Invoice_#12_1700000000000_0.pdf",
                "../assets/Invoice_#12_1700000000000_0.pdf",
            ),
            ("doc.pdf", "../../Papers/doc.pdf"),
            ("x#page=2", "../assets/x#page=2"),
        ] {
            for format in [Format::Md, Format::Org] {
                let mut doc = hls_page_document_for_format(file, file, &[sample()], format);
                doc.pre_block = Some(match format {
                    Format::Md => {
                        format!("file:: [{file}]({path})\ntitle:: Notes\nfile-path:: {path}")
                    }
                    Format::Org => {
                        format!("#+FILE: [[{path}][{file}]]\n#+TITLE: Notes\n#+FILE-PATH: {path}")
                    }
                });
                let serialize = |d: &Document| match format {
                    Format::Md => tine_text::doc::serialize(d),
                    Format::Org => tine_text::org::serialize_org(d),
                };
                let original = serialize(&doc);
                for _ in 0..2 {
                    let parsed = match format {
                        Format::Md => tine_text::doc::parse(&serialize(&doc)),
                        Format::Org => tine_text::org::parse_org(&serialize(&doc)),
                    };
                    doc = merge_hls_page_for_format(
                        Some(&parsed),
                        file,
                        "New label",
                        &[sample()],
                        &HashSet::new(),
                        format,
                    );
                    assert_eq!(serialize(&doc), original, "{file} {format:?}");
                }
            }
        }
    }

    #[test]
    fn r3_generated_pdf_pointers_round_trip_and_keep_label() {
        let mut failures = Vec::new();
        for file in [
            "a%20b.pdf",
            "a%25b.pdf",
            "a%2Fb.pdf",
            "a%2Eb.pdf",
            "a%41b.pdf",
            "a%FFb.pdf",
            "nested/a%20b.pdf",
            "a%ZZ%.pdf",
            "plain.pdf",
        ] {
            for format in [Format::Md, Format::Org] {
                let doc = merge_hls_page_for_format(
                    None,
                    file,
                    "Original label",
                    &[],
                    &HashSet::new(),
                    format,
                );
                let serialized = match format {
                    Format::Md => tine_text::doc::serialize(&doc),
                    Format::Org => tine_text::org::serialize_org(&doc),
                };
                let parsed = match format {
                    Format::Md => tine_text::doc::parse(&serialized),
                    Format::Org => tine_text::org::parse_org(&serialized),
                };
                let regions = tine_text::block_regions::parse_document(
                    parsed.pre_block.as_deref().unwrap(),
                    format == Format::Org,
                );
                assert_eq!(regions.page_properties().count(), 2);
                for property in regions.page_properties() {
                    if property.key.eq_ignore_ascii_case("file-path") {
                        if tine_names::link::pdf_asset_file(&property.value) != file {
                            failures.push(format!("{format:?} file-path: {file}"));
                        }
                    } else if property.key.eq_ignore_ascii_case("file") {
                        use lsdoc::ast::{Inline, Url};
                        let nodes = tine_text::bound::parse_inline_bounded(
                            &property.value,
                            if format == Format::Org { "org" } else { "md" },
                        )
                        .unwrap();
                        let [Inline::Link {
                            url: Url::Search { v } | Url::File { v },
                            ..
                        }] = nodes.as_slice()
                        else {
                            panic!("{serialized}")
                        };
                        if tine_names::link::pdf_asset_file(v) != file {
                            failures.push(format!("{format:?} file: {file}"));
                        }
                    }
                }
                let again = merge_hls_page_for_format(
                    Some(&parsed),
                    file,
                    "Replacement label",
                    &[],
                    &HashSet::new(),
                    format,
                );
                if again.pre_block != parsed.pre_block {
                    failures.push(format!("{format:?} second-save label changed: {file}"));
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn highlights_edn_roundtrip() {
        let hs = vec![sample()];
        let edn_str = write_highlights(&hs, "");
        let parsed = parse_highlights(&edn_str);
        assert_eq!(parsed, hs);
    }

    #[test]
    fn new_text_highlight_omits_nil_image_key() {
        let out = write_highlights(&[sample()], "");
        let root = edn::parse_strict(&out).unwrap();
        let stored = &root.get("highlights").and_then(Edn::as_vec).unwrap()[0];
        let content = stored.get("content").unwrap();
        assert_eq!(
            content.get("text").and_then(Edn::as_str),
            Some("some highlighted text")
        );
        assert_eq!(
            content.get("image"),
            None,
            "new OG-shaped text highlight: {out}"
        );
    }

    #[test]
    fn write_preserves_foreign_edn() {
        // audit C#4: editing a highlight must NOT drop Logseq's root :extra / other root
        // keys / unknown per-highlight fields.
        let existing = r#"{:highlights [{:id "abc" :page 3
            :position {:page 3 :bounding {:top 10 :left 20 :width 30 :height 40} :rects []}
            :content {:text "hi"} :properties {:color "green"}
            :ls-mystery "keep-me"}]
            :extra {:zoom 1.5} :future-root-key 42}"#;
        let mut h = sample();
        h.id = "abc".into();
        h.color = "red".into(); // an edit Tine owns
        let out = write_highlights(&[h], existing);
        let root = tine_base::edn::parse(&out).unwrap();
        // root :extra and the unknown root key survive
        assert_eq!(
            root.get("extra")
                .and_then(|e| e.get("zoom"))
                .and_then(tine_base::edn::Edn::as_f64),
            Some(1.5)
        );
        assert_eq!(
            root.get("future-root-key")
                .and_then(tine_base::edn::Edn::as_i64),
            Some(42)
        );
        // the unknown per-highlight field survives, and Tine's edit applied
        let hl = &root
            .get("highlights")
            .and_then(tine_base::edn::Edn::as_vec)
            .unwrap()[0];
        assert_eq!(
            hl.get("ls-mystery").and_then(tine_base::edn::Edn::as_str),
            Some("keep-me")
        );
        assert_eq!(
            hl.get("properties")
                .and_then(|p| p.get("color"))
                .and_then(tine_base::edn::Edn::as_str),
            Some("red")
        );
    }

    #[test]
    fn parses_og_shaped_edn() {
        let src = r#"{:highlights [{:id "abc" :page 3
            :position {:page 3 :bounding {:top 10 :left 20 :width 30 :height 40}
                       :rects [{:top 10 :left 20 :width 30 :height 12}]}
            :content {:text "hello"} :properties {:color "green"}}] :extra {}}"#;
        let hs = parse_highlights(src);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].id, "abc");
        assert_eq!(hs[0].color, "green");
        assert_eq!(hs[0].text.as_deref(), Some("hello"));
        assert_eq!(hs[0].position.rects.len(), 1);
    }

    #[test]
    fn parses_current_logseq_uuid_list_and_corner_rect_shape() {
        let src = r#"{:highlights [{:id #uuid "6a5604f8-a337-4336-a711-2ba6bc14fbfd"
            :page 1
            :position {:bounding {:x1 292.1 :y1 488.4 :x2 555.5 :y2 535.1
                                  :width 822 :height 1063.7}
                       :rects ({:x1 292.1 :y1 488.4 :x2 555.5 :y2 535.1
                                :width 822 :height 1063.7})
                       :page 1}
            :content {:text "MyLifeOrganized"}
            :properties {:color "yellow"}}]
            :extra {:page 1}}"#;
        let hs = parse_highlights(src);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].id, "6a5604f8-a337-4336-a711-2ba6bc14fbfd");
        assert_eq!(hs[0].position.bounding.left, 292.1);
        assert!((hs[0].position.bounding.width - 263.4).abs() < 1e-9);
        assert_eq!(hs[0].position.bounding.source_width, Some(822.0));
        assert_eq!(hs[0].position.bounding.source_height, Some(1063.7));
        assert_eq!(hs[0].position.rects.len(), 1);
        assert!((hs[0].position.rects[0].height - 46.7).abs() < 1e-9);
    }

    #[test]
    fn writes_current_logseq_uuid_list_and_corner_rect_shape() {
        let mut h = sample();
        for rect in std::iter::once(&mut h.position.bounding).chain(h.position.rects.iter_mut()) {
            rect.source_width = Some(612.0);
            rect.source_height = Some(792.0);
        }
        let out = write_highlights(&[h.clone()], "");
        assert!(
            out.contains(r#":id #uuid "5e8f9c7b-1234-5678-abcd-ef1234567890""#),
            "{out}"
        );
        assert!(out.contains(":rects ("), "{out}");
        assert!(out.contains(":x1 50"), "{out}");
        assert!(out.contains(":x2 450"), "{out}");
        assert_eq!(parse_highlights(&out), vec![h]);
    }

    #[test]
    fn new_area_highlight_writes_og_span_sentinel_and_empty_rect_list() {
        let mut h = sample();
        h.text = None;
        h.image = Some(1659920114630);
        h.position.rects.clear();
        let out = write_highlights(&[h.clone()], "");
        let root = edn::parse_strict(&out).unwrap();
        let stored = &root.get("highlights").and_then(Edn::as_vec).unwrap()[0];
        assert_eq!(
            stored
                .get("content")
                .unwrap()
                .get("text")
                .and_then(Edn::as_str),
            Some("[:span]")
        );
        assert!(stored
            .get("position")
            .unwrap()
            .get("rects")
            .and_then(Edn::as_vec)
            .unwrap()
            .is_empty());
        assert_eq!(parse_highlights(&out), vec![h]);
    }

    #[test]
    fn pdf_state_reads_og_extra_and_highlight_writes_keep_it_with_foreign_data() {
        let existing = r#"{:highlights [] :extra {:page 7 :scale 1.75 :plugin "keep"} :future 42}"#;
        let state = parse_pdf_state(existing);
        assert_eq!(state.page, Some(7));
        assert_eq!(state.scale, Some(1.75));

        // Tine no longer writes the view position into the sidecar, but an OG-written
        // one must survive every highlight write together with foreign fields.
        let out = write_highlights(&[sample()], existing);
        let root = edn::parse_strict(&out).unwrap();
        let extra = root.get("extra").unwrap();
        assert_eq!(extra.get("page").and_then(Edn::as_i64), Some(7));
        assert_eq!(extra.get("scale").and_then(Edn::as_f64), Some(1.75));
        assert_eq!(extra.get("plugin").and_then(Edn::as_str), Some("keep"));
        assert_eq!(root.get("future").and_then(Edn::as_i64), Some(42));
        let state = parse_pdf_state(&out);
        assert_eq!((state.page, state.scale), (Some(7), Some(1.75)));
        assert_eq!(state.highlights, vec![sample()]);
    }

    #[test]
    fn geometry_migration_removes_shadowing_old_keys_but_keeps_foreign_metadata() {
        let existing = r#"{:highlights [{:id #uuid "5e8f9c7b-1234-5678-abcd-ef1234567890"
          :page 42 :position {:page 42
            :bounding {:top 1 :left 2 :width 3 :height 4 :plugin-note "keep"}
            :rects [{:top 1 :left 2 :width 3 :height 4}]}
          :content {:text "old"} :properties {:color "yellow"}}] :extra {}}"#;
        let mut h = sample();
        for rect in std::iter::once(&mut h.position.bounding).chain(h.position.rects.iter_mut()) {
            rect.source_width = Some(612.0);
            rect.source_height = Some(792.0);
        }
        let out = write_highlights(&[h.clone()], existing);
        let root = edn::parse_strict(&out).unwrap();
        let stored = &root.get("highlights").and_then(Edn::as_vec).unwrap()[0];
        let bounding = stored.get("position").unwrap().get("bounding").unwrap();
        assert_eq!(bounding.get("top"), None, "old geometry survived: {out}");
        assert_eq!(
            bounding.get("plugin-note").and_then(Edn::as_str),
            Some("keep")
        );
        assert_eq!(parse_highlights(&out), vec![h]);
    }

    #[test]
    fn hls_page_has_annotation_blocks() {
        let doc = hls_page_document("my-book.pdf", "My Book", &[sample()]);
        let md = tine_text::doc::serialize(&doc);
        assert!(md.contains("file-path:: ../assets/my-book.pdf"));
        assert!(md.contains("ls-type:: annotation"));
        assert!(md.contains("hl-page:: 42"));
        assert!(md.contains("hl-color:: yellow"));
        assert!(md.contains("id:: 5e8f9c7b-1234-5678-abcd-ef1234567890"));
        // The block round-trips through the markdown parser.
        let back = tine_text::doc::parse(&md);
        assert_eq!(back.roots.len(), 1);
        assert_eq!(back.roots[0].property("hl-page").as_deref(), Some("42"));
    }

    #[test]
    fn org_hls_page_uses_og_page_properties_and_annotation_drawer() {
        let doc = hls_page_document_for_format("my-book.pdf", "My Book", &[sample()], Format::Org);
        let org = tine_text::org::serialize_org(&doc);
        assert!(
            org.contains("#+FILE: [[../assets/my-book.pdf][My Book]]"),
            "{org}"
        );
        assert!(org.contains("#+FILE-PATH: ../assets/my-book.pdf"), "{org}");
        assert!(org.contains("* some highlighted text"), "{org}");
        assert!(org.contains(":PROPERTIES:"), "{org}");
        assert!(org.contains(":hl-page: 42"), "{org}");
        assert!(org.contains(":ls-type: annotation"), "{org}");
        assert!(
            org.contains(":id: 5e8f9c7b-1234-5678-abcd-ef1234567890"),
            "{org}"
        );
        assert!(tine_text::org::org_round_trips(&org));
        let parsed = tine_text::org::parse_org(&org);
        assert_eq!(parsed.roots[0].property("hl-page").as_deref(), Some("42"));
    }

    #[test]
    fn removing_one_of_two_entries_with_one_id_keeps_the_other_as_it_was() {
        let id = "5e8f9c7b-1234-5678-abcd-ef1234567890";
        let entry = |spelled: &str, content: &str, extra: &str| {
            format!("{{:id \"{spelled}\", :page 1, :position {{:bounding {{:top 1, :left 2, :width 3, :height 4}}, :rects (), :page 1}}, :content {content}, :{extra} true}}")
        };
        let first = entry(id, "{:text \"words\"}", "first");
        let second = entry(
            &format!("\u{feff}{id}"),
            "{:text \"[:span]\", :image 7}",
            "second",
        );
        let sidecar = format!("{{:highlights [{first} {second}]}}");
        let both = parse_highlights(&sidecar);
        for (kept, entry, gone) in [(0, &first, "second"), (1, &second, "first")] {
            let out = write_highlights(&both[kept..=kept], &sidecar);
            assert!(out.contains(entry.as_str()), "{out}");
            assert!(!out.contains(gone), "{out}");
            assert_eq!(parse_highlights(&out), both[kept..=kept]);
        }
    }

    #[test]
    fn merge_preserves_user_top_level_notes() {
        let h = sample();
        // Existing page: a user's own top-level note + one annotation block.
        let existing = tine_text::doc::parse(&format!(
            "- my summary note\n- highlighted text\n  ls-type:: annotation\n  id:: {}\n",
            h.id
        ));
        let merged = merge_hls_page(Some(&existing), "paper.pdf", "Paper", &[h.clone()]);
        let raws: Vec<&str> = merged.roots.iter().map(|b| b.raw()).collect();
        assert!(
            raws.iter().any(|r| r.contains("my summary note")),
            "user note dropped: {raws:?}"
        );
        assert!(
            raws.iter().any(|r| r.contains(&h.id)),
            "annotation missing: {raws:?}"
        );
    }

    #[test]
    fn merge_hls_page_preserves_matching_asset_properties() {
        for (format, pre) in [
            (Format::Md, "tags:: reading\r\nfile:: [Original label](../assets/paper.pdf)\r\nfile-path:: ../assets/paper.pdf\r\n"),
            (Format::Org, "#+TITLE: hls\r\n#+FILE: [[../assets/paper.pdf][Original label]]\r\n#+FILE-PATH: ../assets/paper.pdf\r\n"),
        ] {
            let existing = Document { pre_block: Some(pre.into()), roots: Vec::new(), org: format == Format::Org };
            let merged = merge_hls_page_for_format(
                Some(&existing), "paper.pdf", "Different label", &[sample()], &HashSet::new(), format,
            );
            assert_eq!(merged.pre_block.as_deref(), Some(pre));
        }
    }

    #[test]
    fn merge_hls_page_preserves_every_spelling_of_the_same_asset() {
        for format in [Format::Md, Format::Org] {
            for path in [
                "../assets/paper.pdf",
                "assets/paper.pdf",
                "./assets/paper.pdf",
                "paper.pdf",
                "../assets/./paper.pdf",
                "..\\assets\\paper.pdf",
                "file:../assets/paper.pdf",
                "file%3A..%2Fassets%2Fpaper.pdf",
            ] {
                let pre = match format {
                    Format::Md => format!("file:: [Old]({path})\r\nfile-path:: {path}\r\n"),
                    Format::Org => format!("#+FILE: [[{path}][Old]]\r\n#+FILE-PATH: {path}\r\n"),
                };
                let existing = Document {
                    pre_block: Some(pre.clone()),
                    roots: Vec::new(),
                    org: format == Format::Org,
                };
                let merged = merge_hls_page_for_format(
                    Some(&existing),
                    "paper.pdf",
                    "NEW",
                    &[sample()],
                    &HashSet::new(),
                    format,
                );
                assert_eq!(
                    merged.pre_block.as_deref(),
                    Some(pre.as_str()),
                    "{format:?}: {path}"
                );
            }
            let pre = match format {
                Format::Md => "file:: [Old](assets/other.pdf)\nfile-path:: assets/other.pdf\n",
                Format::Org => "#+FILE: [[assets/other.pdf][Old]]\n#+FILE-PATH: assets/other.pdf\n",
            };
            let existing = Document {
                pre_block: Some(pre.into()),
                roots: Vec::new(),
                org: format == Format::Org,
            };
            let merged = merge_hls_page_for_format(
                Some(&existing),
                "paper.pdf",
                "NEW",
                &[sample()],
                &HashSet::new(),
                format,
            );
            let pre = merged.pre_block.unwrap();
            assert!(pre.contains("NEW"), "{format:?}: {pre}");
            assert!(!pre.contains("other.pdf"), "{format:?}: {pre}");
        }
    }

    #[test]
    fn multiline_highlight_keeps_one_property_group_after_refresh() {
        for format in [Format::Md, Format::Org] {
            let mut h = sample();
            h.text = Some("First text line\n\n#+BEGIN_NOTE\nexample:: keep\n#+END_NOTE\nSecond text line\nThird text line\n\n".into());
            let first = hls_page_document_for_format("paper.pdf", "Paper", &[h.clone()], format);
            h.color = "green".into();
            let refreshed = merge_hls_page_for_format(
                Some(&first),
                "paper.pdf",
                "Paper",
                &[h.clone()],
                &HashSet::new(),
                format,
            );
            for doc in [&first, &refreshed] {
                let raw = doc.roots[0].raw();
                assert!(
                    raw.contains(h.text.as_deref().unwrap()),
                    "text split by properties: {raw}"
                );
                assert_eq!(doc.roots[0].property("id").as_deref(), Some(h.id.as_str()));
                assert_eq!(
                    doc.roots[0].property("ls-type").as_deref(),
                    Some("annotation")
                );
            }
            assert_eq!(
                refreshed.roots[0].property("hl-color").as_deref(),
                Some("green")
            );
        }
    }

    #[test]
    fn merge_hls_page_only_generates_missing_or_stale_pointers() {
        for pre in [
            "file:: [Original label](../assets/paper%20name.pdf)\n",
            "file:: [Original label](../assets/paper%20name.pdf)\nfile-path:: ../assets/old.pdf\n",
        ] {
            let existing = Document {
                pre_block: Some(pre.into()),
                roots: Vec::new(),
                org: false,
            };
            let merged = merge_hls_page(Some(&existing), "paper name.pdf", "New label", &[]);
            let pre = merged.pre_block.unwrap();
            assert!(pre.contains("file:: [Original label](../assets/paper%20name.pdf)\n"));
            assert!(pre.contains("file-path:: ../assets/paper name.pdf"));
            assert!(!pre.contains("old.pdf"));
            assert!(!pre.contains("New label"));
        }
    }

    #[test]
    fn merge_hls_page_keeps_user_page_properties() {
        // Existing hls page with a user property (tags::) + stale file::/file-path::.
        let existing = tine_text::doc::parse(
            "tags:: reading\nfile:: [old](../assets/old.pdf)\nfile-path:: ../assets/old.pdf\n",
        );
        let merged = merge_hls_page(Some(&existing), "paper.pdf", "Paper", &[]);
        let pre = merged.pre_block.unwrap();
        assert!(
            pre.contains("tags:: reading"),
            "user page property dropped: {pre}"
        );
        assert!(
            pre.contains("file-path:: ../assets/paper.pdf"),
            "file-path not updated: {pre}"
        );
        assert!(!pre.contains("old.pdf"), "stale file path kept: {pre}");
    }

    /// C5 L01-S2: only the parser's `file`/`file-path` page properties are
    /// regenerated; lookalike lines inside a code fence are preamble text.
    #[test]
    fn merge_hls_page_keeps_fenced_lookalike_preamble_lines() {
        let fence =
            "```text\nfile:: keep this literal example\nfile-path:: keep this second example\n```";
        let existing = tine_text::doc::parse(&format!(
            "tags:: reading\nfile:: [old](../assets/old.pdf)\nfile-path:: ../assets/old.pdf\n\n{fence}\n"
        ));
        let pre = merge_hls_page(Some(&existing), "paper.pdf", "Paper", &[])
            .pre_block
            .unwrap();
        assert_eq!(
            pre,
            format!("file:: [Paper](../assets/paper.pdf)\nfile-path:: ../assets/paper.pdf\ntags:: reading\n\n{fence}")
        );
        // Idempotent: a second merge over the first result changes nothing.
        let again = merge_hls_page_for_format(
            Some(&tine_text::doc::parse(&pre)),
            "paper.pdf",
            "Paper",
            &[],
            &HashSet::new(),
            Format::Md,
        );
        assert_eq!(again.pre_block.as_deref(), Some(pre.as_str()));
    }

    #[test]
    fn merge_hls_page_regenerates_org_file_directives_only() {
        let existing = tine_text::org::parse_org(
            "#+TITLE: hls\n#+FILE: [[../assets/old.pdf][old]]\n#+FILE-PATH: ../assets/old.pdf\n#+BEGIN_SRC text\n#+FILE: keep\n#+END_SRC\n* h\n:PROPERTIES:\n:id: x\n:END:\n",
        );
        let pre = merge_hls_page_for_format(
            Some(&existing),
            "paper.pdf",
            "Paper",
            &[],
            &HashSet::new(),
            Format::Org,
        )
        .pre_block
        .unwrap();
        assert_eq!(
            pre,
            "#+FILE: [[../assets/paper.pdf][Paper]]\n#+FILE-PATH: ../assets/paper.pdf\n#+TITLE: hls\n#+BEGIN_SRC text\n#+FILE: keep\n#+END_SRC"
        );
    }

    /// Preamble text the parser refuses is never rewritten: no deletion, no
    /// growth on every save.
    #[test]
    fn merge_hls_page_leaves_a_parser_refused_preamble_alone() {
        let deep = ">".repeat(5000);
        let pre_text = format!("file:: [old](../assets/old.pdf)\n{deep} x");
        let existing = Document {
            pre_block: Some(pre_text.clone()),
            roots: Vec::new(),
            org: false,
        };
        let once = merge_hls_page(Some(&existing), "paper.pdf", "Paper", &[]);
        assert_eq!(once.pre_block.as_deref(), Some(pre_text.as_str()));
    }

    #[test]
    fn merge_preserves_note_children() {
        // First save: one highlight.
        let h1 = sample();
        let page1 = hls_page_document("b.pdf", "b", &[h1.clone()]);
        // User adds a note child under the highlight, then edits on disk.
        let mut md = tine_text::doc::serialize(&page1);
        md.push_str("\t- my note about this highlight\n");
        let edited = tine_text::doc::parse(&md);
        assert_eq!(edited.roots[0].children.len(), 1);

        // Second save: same highlight + a new one. Note must survive.
        let mut h2 = sample();
        h2.id = "new-id-2".into();
        h2.text = Some("second highlight".into());
        let merged = merge_hls_page(Some(&edited), "b.pdf", "b", &[h1, h2]);
        assert_eq!(merged.roots.len(), 2);
        assert_eq!(merged.roots[0].children.len(), 1, "note child preserved");
        assert_eq!(
            merged.roots[0].children[0].raw(),
            "my note about this highlight"
        );
        assert!(merged.roots[1].raw().contains("second highlight"));
    }

    #[test]
    fn merge_updates_color_on_recolor() {
        // First save: yellow highlight, with a user note child.
        let mut h = sample();
        h.color = "yellow".into();
        let page = hls_page_document("b.pdf", "b", &[h.clone()]);
        let mut md = tine_text::doc::serialize(&page);
        md.push_str("\t- my note\n");
        let edited = tine_text::doc::parse(&md);

        // Recolor to green and re-merge.
        h.color = "green".into();
        let merged = merge_hls_page(Some(&edited), "b.pdf", "b", &[h]);
        assert_eq!(merged.roots.len(), 1);
        assert!(
            merged.roots[0].raw().contains("hl-color:: green"),
            "color not updated: {}",
            merged.roots[0].raw()
        );
        assert!(
            !merged.roots[0].raw().contains("hl-color:: yellow"),
            "old color kept: {}",
            merged.roots[0].raw()
        );
        assert_eq!(
            merged.roots[0].children.len(),
            1,
            "note child must survive a recolor"
        );
        assert_eq!(merged.roots[0].children[0].raw(), "my note");
    }

    #[test]
    fn merge_drops_deleted_highlights() {
        let h1 = sample();
        let page = hls_page_document("b.pdf", "b", &[h1]);
        // Re-save with an empty highlight set → block removed.
        let merged = merge_hls_page(Some(&page), "b.pdf", "b", &[]);
        assert_eq!(merged.roots.len(), 0);
    }

    #[test]
    fn asset_key_matches_og_sanitize_filename() {
        // Case + `-`/`_`/spaces preserved; `-` and `_` stay DISTINCT (no collision).
        assert_eq!(asset_key("paper-1.pdf"), "paper-1");
        assert_eq!(asset_key("paper_1.pdf"), "paper_1");
        assert_ne!(asset_key("paper-1.pdf"), asset_key("paper_1.pdf"));
        assert_eq!(asset_key("My Paper.pdf"), "My Paper");
        // OS-illegal chars dropped (empty replacement), case otherwise kept.
        assert_eq!(asset_key("a/b:c.pdf"), "abc");
        assert_eq!(asset_key("Re: notes?.pdf"), "Re notes");
        // Uppercase extension handled.
        assert_eq!(asset_key("Book.PDF"), "Book");
        // Trailing dots/spaces stripped; reserved device name removed.
        assert_eq!(asset_key("draft. .pdf"), "draft");
        assert_eq!(asset_key("CON.pdf"), "");
    }

    #[test]
    fn legacy_key_is_the_old_lowercase_scheme() {
        assert_eq!(legacy_asset_key("paper-1.pdf"), "paper_1");
        assert_eq!(legacy_asset_key("My Paper.pdf"), "my_paper");
        // Already-simple names agree with the new key (no migration needed).
        assert_eq!(legacy_asset_key("paper.pdf"), asset_key("paper.pdf"));
    }

    #[test]
    fn text_highlight_omits_area_metadata() {
        let md = tine_text::doc::serialize(&hls_page_document("x.pdf", "x", &[sample()]));
        assert!(!md.contains("hl-type:: area"));
        assert!(!md.contains("hl-stamp::"));
    }

    #[test]
    fn area_highlight_uses_image_as_hl_stamp() {
        let mut h = sample();
        h.text = None;
        h.image = Some(1659920114630);
        let md = tine_text::doc::serialize(&hls_page_document("x.pdf", "x", &[h]));
        assert!(md.contains("hl-type:: area"));
        assert!(md.contains("hl-stamp:: 1659920114630"));
    }

    #[test]
    fn merge_preserves_existing_annotation_properties() {
        let h = sample();
        let existing = tine_text::doc::parse(&format!(
            "- highlighted text\n  hl-page:: 1\n  hl-color:: red\n  ls-type:: annotation\n  id:: {}\n  hl-stamp:: foreign-value\n  plugin-data:: keep-me\n",
            h.id
        ));

        let merged = merge_hls_page(Some(&existing), "x.pdf", "x", &[h]);
        let raw = &merged.roots[0].raw();
        assert!(raw.contains("hl-stamp:: foreign-value"), "{raw}");
        assert!(raw.contains("plugin-data:: keep-me"), "{raw}");
    }
}
