//! The text door: every question the outline verbs ask about a block's text.
//! The verbs decide structure and move, clone and compare a block's text
//! unchanged; what a text says, and the text an edit leaves, is answered here
//! by the text rules (`editor_text`, `block_regions`, `tine_text`). No other
//! file of the kernel names those modules or builds block text.

use super::{Change, Format, OutlinePage, Reason};
use crate::block_regions;
pub(super) use crate::editor_text::HidePolicy;
use crate::editor_text::{self, js_blank, js_trim, EditorText};

/// The block-level list property (OG `:logseq.order-list-type`).
const ORDER_LIST_KEY: &str = "logseq.order-list-type";

/// `visible` over the hidden rows `hidden`, through the editor's join.
pub(super) fn join(visible: &str, hidden: &str, format: Format) -> Result<String, Reason> {
    editor_text::join(visible, hidden, format.is_org()).map_err(|_| Reason::Unparseable)
}

/// The raw offset in `raw` of the editor offset `visible`.
pub(super) fn raw_offset(raw: &str, format: Format, visible: usize, hide: &HidePolicy) -> usize {
    let regions = block_regions::parse(raw, format.is_org());
    editor_text::visible_to_raw_with(raw, format.is_org(), &regions, hide, visible)
}

/// The text of a new empty block.
pub(super) fn empty() -> String {
    String::new()
}

/// Where Enter at a raw offset cuts a block's editor text, and the texts the
/// two sides get. A caret on either side of a line break cuts at that break.
pub(super) struct Cut<'a> {
    raw: &'a str,
    format: Format,
    hide: &'a HidePolicy,
    et: EditorText,
    /// The caret in the editor text.
    offset: usize,
    split_before: usize,
    split_after: usize,
    /// Only blank text before the cut, and some text after it.
    pub(super) head: bool,
    /// Enter at the start of a planning line under an empty first line keeps
    /// that line: a block's first line is its title, and Logseq reads no date
    /// there (planning is written below an empty title for that reason).
    keeps_title_line: bool,
}

impl<'a> Cut<'a> {
    pub(super) fn at(
        raw: &'a str,
        format: Format,
        hide: &'a HidePolicy,
        raw_offset: usize,
    ) -> Self {
        let regions = block_regions::parse(raw, format.is_org());
        let et = editor_text::split_with(raw, format.is_org(), &regions, hide);
        let offset =
            editor_text::raw_to_visible_with(raw, format.is_org(), &regions, hide, raw_offset);
        let visible = et.visible.as_bytes();
        let boundary_before = offset < visible.len() && visible[offset] == b'\n';
        let boundary_after = offset > 0 && visible[offset - 1] == b'\n';
        let split_before = if boundary_after { offset - 1 } else { offset };
        let split_after = if !boundary_after && boundary_before {
            offset + 1
        } else {
            offset
        };
        let head = js_blank(&et.visible[..split_before]) && !js_blank(&et.visible[split_after..]);
        let keeps_title_line = head && regions.planning.iter().any(|p| p.line.0 == raw_offset);
        Cut {
            raw,
            format,
            hide,
            et,
            offset,
            split_before,
            split_after,
            head,
            keeps_title_line,
        }
    }

    fn after(&self) -> &str {
        &self.et.visible[self.split_after..]
    }

    /// Enter in the page header inserts a newline there, unless it is at the
    /// end of a non-blank header.
    pub(super) fn stays_in_header(&self) -> bool {
        self.head || !js_blank(self.after())
    }

    /// The text with a newline at the caret, and the raw caret after it.
    pub(super) fn newline(&self) -> Result<(String, usize), Reason> {
        let (et, offset, format) = (&self.et, self.offset, self.format);
        let text = format!("{}\n{}", &et.visible[..offset], &et.visible[offset..]);
        let raw = join(&text, &et.hidden, format)?;
        let regions = block_regions::parse(&raw, format.is_org());
        let caret = editor_text::visible_to_raw_with(
            &raw,
            format.is_org(),
            &regions,
            &HidePolicy::Builtin,
            offset + 1,
        );
        Ok((raw, caret))
    }

    /// The original block's text after the cut, with every hidden row: the
    /// text before the cut; on a blank head, the text after the boundary, or
    /// `None` where the original stays as it is (a cut at its start, or one
    /// that keeps its title line).
    pub(super) fn kept(&self) -> Result<Option<String>, Reason> {
        let visible = if !self.head {
            &self.et.visible[..self.split_before]
        } else if self.offset > 0 && !self.keeps_title_line {
            self.after()
        } else {
            return Ok(None);
        };
        editor_text::join_preserving(
            visible,
            &self.et.hidden,
            self.format.is_org(),
            self.raw,
            self.hide,
        )
        .map(Some)
        .map_err(|_| Reason::Unparseable)
    }

    /// The new block's text: the text after the cut (nothing on a blank head),
    /// with the list type of an ordered item (OG inherits
    /// `:logseq.order-list-type`).
    pub(super) fn split_off(&self) -> Result<String, Reason> {
        let text = if self.head { "" } else { self.after() };
        if is_ordered(self.raw, self.format) {
            raw_with_order_list_type(text, Some("number"), self.format)
        } else {
            Ok(text.to_string())
        }
    }
}

/// The survivor's text after absorbing one block.
pub(super) struct Absorbed {
    pub(super) raw: String,
    /// The editor offset where the two texts meet.
    pub(super) join: usize,
    /// The editor offset at the end of the joined text.
    pub(super) end: usize,
    /// The absorbed block's `id::` row moved to the survivor.
    pub(super) id_moved: bool,
}

/// The survivor's editor text followed by the absorbed block's (with a line
/// break between two non-empty texts when `line_break`), over the survivor's
/// hidden rows, plus the absorbed `id::` row when it is `referenced`; the
/// absorbed block's other hidden rows and clocks are dropped. Refuses when
/// either text has an opaque region, or the absorbed `id::` is referenced and
/// the survivor has one too.
pub(super) fn absorb(
    survivor: &str,
    absorbed: &str,
    format: Format,
    hide: &HidePolicy,
    referenced: bool,
    line_break: bool,
) -> Result<Absorbed, Reason> {
    let keep_regions = block_regions::parse(survivor, format.is_org());
    let gone_regions = block_regions::parse(absorbed, format.is_org());
    // An opaque drawer shows as text, so the joined text would read it as the
    // survivor's own drawer and drop the survivor's hidden rows (its id).
    if [&keep_regions, &gone_regions]
        .iter()
        .any(|r| !r.opaque_regions.is_empty())
    {
        return Err(Reason::Unparseable);
    }
    let keep = editor_text::split_with(survivor, format.is_org(), &keep_regions, hide);
    let lost = editor_text::split_with(absorbed, format.is_org(), &gone_regions, hide);
    let survivor_has_id = keep_regions.id.is_some_and(|p| !p.value.trim().is_empty());
    let absorbed_id = gone_regions
        .id
        .filter(|p| !p.value.trim().is_empty())
        .map(|p| js_trim(p.line.slice(absorbed)).to_string());
    if referenced && absorbed_id.is_some() && survivor_has_id {
        return Err(Reason::ReferencedIdentity);
    }
    let mut hidden = keep.hidden;
    // OG move-to-prev-block strips properties and the absorbed logbook. Keep
    // the same rule for Delete, whose OG unreferenced path differs (F2).
    let id_moved = match (referenced, &absorbed_id) {
        (true, Some(id)) => {
            hidden = if hidden.is_empty() {
                id.clone()
            } else {
                format!("{hidden}\n{id}")
            };
            true
        }
        _ => false,
    };
    let between = if line_break && !keep.visible.is_empty() && !lost.visible.is_empty() {
        "\n"
    } else {
        ""
    };
    let visible = format!("{}{between}{}", keep.visible, lost.visible);
    Ok(Absorbed {
        raw: join(&visible, &hidden, format)?,
        join: keep.visible.len(),
        end: visible.len(),
        id_moved,
    })
}

/// The block's `id::` value, trimmed.
pub(super) fn id(raw: &str, format: Format) -> Option<String> {
    block_regions::parse(raw, format.is_org())
        .id
        .map(|id| id.value.trim().to_string())
}

/// The text without its `id::` row.
pub(super) fn without_id(raw: &str, format: Format) -> String {
    let hide = HidePolicy::Keys {
        keys: vec!["id".into()],
        norm: false,
    };
    editor_text::split(raw, format.is_org(), &hide).visible
}

/// The block's own properties as the window's facets read them: every
/// top-level parser Properties node, in order (`render/facets.ts`).
fn own_properties(raw: &str, format: Format) -> Vec<(String, String)> {
    let mut read =
        tine_text::BlockText::titled(raw, crate::block_text::text_format(format.is_org()));
    std::mem::take(read.tree_mut())
        .into_iter()
        .filter_map(|b| match b {
            lsdoc::ast::Block::Properties { props, .. } => Some(props),
            _ => None,
        })
        .flatten()
        .map(|p| (p.0, p.1))
        .collect()
}

/// The block's own list type, trimmed: the value of its first own property
/// whose key is the list key under `property_key_norm` (the window's
/// `isOrdered` compares keys by `propertyKeyNorm`).
pub(super) fn own_list_type(raw: &str, format: Format) -> Option<String> {
    let key = editor_text::property_key_norm(ORDER_LIST_KEY);
    own_properties(raw, format)
        .into_iter()
        .find(|(k, _)| editor_text::property_key_norm(k) == key)
        .map(|(_, v)| js_trim(&v).to_string())
}

/// The window's `isOrdered` (`edits/properties.ts`): the block's list type
/// is `number`.
fn is_ordered(raw: &str, format: Format) -> bool {
    let key = editor_text::property_key_norm(ORDER_LIST_KEY);
    own_properties(raw, format)
        .iter()
        .find(|(k, _)| editor_text::property_key_norm(k) == key)
        .is_some_and(|(_, v)| v.trim() == "number")
}

/// The window's `rawWithOrderListType` (`edits/properties.ts`). OG writes
/// the property at `outliner/core.cljs:420-433` (6e7afa8eb).
pub(super) fn raw_with_order_list_type(
    raw: &str,
    value: Option<&str>,
    format: Format,
) -> Result<String, Reason> {
    let hide = HidePolicy::Keys {
        keys: vec![ORDER_LIST_KEY.to_string()],
        norm: true,
    };
    let visible = editor_text::split(raw, format.is_org(), &hide).visible;
    let Some(value) = value else {
        return Ok(visible);
    };
    let property = match format {
        Format::Org => format!(":{ORDER_LIST_KEY}: {value}"),
        Format::Md => format!("{ORDER_LIST_KEY}:: {value}"),
    };
    join(&visible, &property, format)
}

/// Whether a pasted text is collapsed: a primary `collapsed` property (key
/// compared ASCII case-insensitively) with the value `true`.
pub(super) fn is_collapsed(raw: &str, format: Format) -> bool {
    block_regions::parse(raw, format.is_org())
        .properties
        .iter()
        .any(|p| p.primary && p.key.eq_ignore_ascii_case("collapsed") && p.value == "true")
}

/// The window's `rawWithCollapsed(raw, false)` (`edits/properties.ts`):
/// drop the persisted `collapsed` property.
pub(super) fn raw_expanded(raw: &str, format: Format) -> Result<String, Reason> {
    if format.is_org() {
        let edit = block_regions::Edit::Property {
            key: "collapsed".into(),
            value: None,
            exact: false,
        };
        return block_regions::edit(raw, true, edit).map_err(|_| Reason::Unparseable);
    }
    let t = editor_text::split(raw, false, &HidePolicy::Builtin);
    let hidden = remove_property_lines(&t.hidden, "collapsed")?;
    join(&t.visible, &hidden, format)
}

/// The property rows `block` without `key`:
/// every accepted line for `key` removed, the rest byte for byte; all blank
/// leaves nothing.
fn remove_property_lines(block: &str, key: &str) -> Result<String, Reason> {
    if block.is_empty() {
        return Ok(String::new());
    }
    let regions = block_regions::parse(block, false);
    if regions.quarantined {
        return Err(Reason::Unparseable);
    }
    let mut out = Vec::new();
    let mut start = 0;
    for line in block.split('\n') {
        let dropped = regions
            .properties
            .iter()
            .any(|p| p.primary && p.line.0 == start && p.key.to_lowercase() == key.to_lowercase());
        if !dropped {
            out.push(line);
        }
        start += line.len() + 1;
    }
    Ok(if out.iter().all(|l| js_blank(l)) {
        String::new()
    } else {
        out.join("\n")
    })
}

/// The hidden text of an empty block a pasted forest may replace: its editor
/// text is blank and it has no LOGBOOK; `None` otherwise.
pub(super) fn reusable_host(raw: &str, format: Format) -> Option<String> {
    let text = editor_text::split(raw, format.is_org(), &HidePolicy::Structural);
    (js_blank(&text.visible) && editor_text::logbook_hidden(raw, format.is_org()).is_empty())
        .then_some(text.hidden)
}

/// The focus caret of `change` in the editor's UTF-16 units, under `hide`:
/// `None` unless the focus has a raw offset and its block's text is known,
/// read from the change's upserts first, then from `pages` (the pages the
/// change was computed from). One block parse.
pub fn editor_offset(change: &Change, pages: &[OutlinePage], hide: &HidePolicy) -> Option<usize> {
    let f = change.focus.as_ref()?;
    let offset = f.raw_offset?;
    let (raw, format) = change
        .pages
        .iter()
        .find_map(|patch| {
            let u = patch.upserts.iter().find(|u| u.key == f.key)?;
            let page = pages.iter().find(|p| p.name == patch.name)?;
            Some((u.raw.as_str(), page.format))
        })
        .or_else(|| {
            pages
                .iter()
                .find_map(|p| p.blocks.get(&f.key).map(|b| (b.raw.as_str(), p.format)))
        })?;
    let org = format.is_org();
    let r = block_regions::parse(raw, org);
    let at = editor_text::raw_to_visible_with(raw, org, &r, hide, offset);
    Some(editor_text::byte_to_utf16(
        &editor_text::split_with(raw, org, &r, hide).visible,
        at,
    ))
}
