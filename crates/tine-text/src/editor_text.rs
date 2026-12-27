//! The editor's view of one block: its text without the hidden property lines,
//! the hidden lines themselves, and the offset maps between that text and raw.
//!
//! Transcribes the window's `classifyLines` / `splitProps` / `joinProps` /
//! `rawOffsetToVisibleOffset` (`src/text/properties.ts:161-280` at
//! `b217e8727`), so the kernel's verbs and the editor share one projection
//! (outline-kernel DESIGN §5.1, twin 13). Offsets here are UTF-8 bytes; the
//! window converts its UTF-16 caret with [`utf16_to_byte`] / [`byte_to_utf16`].
//!
//! Which lines are metadata is the parser's answer (`block_regions`), never a
//! line pattern: a `key:: value` line inside a fence stays visible text. Cost is
//! O(block bytes) given the block's regions.

use crate::block_regions::{self, BlockRegions};
use serde::{Deserialize, Serialize};

use crate::property_keys::HIDDEN_BUILT_IN_PROPERTY_KEYS;
use crate::tine_keys::{AUTHOR, COMMENT_QUOTE, COMMENT_QUOTE_PREFIX, COMMENT_QUOTE_SUFFIX};
use tine_base::property_key::fold_property_key;
const COMMENT_HIDDEN: [&str; 4] = [
    COMMENT_QUOTE,
    COMMENT_QUOTE_PREFIX,
    COMMENT_QUOTE_SUFFIX,
    AUTHOR,
];

/// The shared comment discriminator, also used by the window's `quoteSelectorOf`.
/// The caller supplies only the block's own primary properties. An empty quote
/// still marks a comment; a parent is required only for its card presentation.
pub fn comment_quote<'a>(
    mut properties: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<&'a str> {
    properties.find_map(|(key, value)| (fold_property_key(key) == COMMENT_QUOTE).then_some(value))
}

/// Which accepted primary properties the editor hides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HidePolicy {
    /// An ordinary block editor: LOGBOOK, [`HIDDEN_BUILT_IN_PROPERTY_KEYS`], author, and comment context on comments.
    Builtin,
    /// A sheet cell: the built-ins plus every `tine.*` key.
    SheetCell,
    /// The normal editor plus the current graph's :block-hidden-properties.
    Configured {
        keys: Vec<String>,
        #[serde(default)]
        sheet_cell: bool,
    },
    /// Dedicated-control keys excluded from the properties form. This is not
    /// the textarea policy: newly hidden metadata must remain editable there.
    FormManaged,
    /// Identity/fold/list and conditional comment chrome, without graph config.
    /// Other metadata still counts as authored data when deciding emptiness.
    Structural,
    /// Only the text is editable: an annotation (PDF highlight) block, and
    /// `tine edit`, which keeps every property it is not told to replace (#840).
    All,
    /// Exactly these keys, lower-cased; with `norm`, compared after
    /// [`fold_property_key`] instead (the list-type transform, which the window
    /// spells through `propertyKeyNorm`).
    Keys {
        keys: Vec<String>,
        #[serde(default)]
        norm: bool,
    },
}

impl HidePolicy {
    /// Whether this policy hides `key` for exactly these parsed block regions.
    pub fn hides(&self, key: &str, regions: &BlockRegions) -> bool {
        self.hides_for_comment(key, has_comment_quote(regions))
    }

    /// A session may already hold the accepted own-property facts of a joined
    /// buffer. Query those without parsing the same edited text a second time.
    pub fn hides_properties<'a>(
        &self,
        key: &str,
        properties: impl Iterator<Item = (&'a str, &'a str)>,
    ) -> bool {
        self.hides_for_comment(key, comment_quote(properties).is_some())
    }

    pub(crate) fn hides_for_comment(&self, key: &str, comment: bool) -> bool {
        let lower = fold_property_key(key);
        let builtin = || {
            HIDDEN_BUILT_IN_PROPERTY_KEYS.contains(&lower.as_str())
                || lower == AUTHOR
                || (COMMENT_HIDDEN.contains(&lower.as_str()) && comment)
        };
        let structural = || {
            crate::property_visibility::FORM_MANAGED.contains(&lower.as_str())
                || (COMMENT_HIDDEN.contains(&lower.as_str()) && comment)
        };
        match self {
            HidePolicy::Builtin => builtin(),
            HidePolicy::SheetCell => builtin() || lower.starts_with("tine."),
            HidePolicy::Configured { keys, sheet_cell } => {
                builtin()
                    || (*sheet_cell && lower.starts_with("tine."))
                    || keys.iter().any(|k| fold_property_key(k) == lower)
            }
            HidePolicy::FormManaged => structural() || lower.starts_with("tine."),
            HidePolicy::Structural => structural(),
            HidePolicy::All => true,
            HidePolicy::Keys { keys, norm: true } => {
                keys.iter().any(|k| fold_property_key(k) == lower)
            }
            HidePolicy::Keys { keys, norm: false } => {
                keys.iter().any(|k| k.to_lowercase() == key.to_lowercase())
            }
        }
    }
}

fn has_comment_quote(regions: &BlockRegions) -> bool {
    comment_quote(
        regions
            .properties
            .iter()
            .filter(|p| p.primary)
            .map(|p| (p.key.as_str(), p.value.as_str())),
    )
    .is_some()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Visible,
    /// A hidden property line: kept in `hidden`.
    Hidden,
    /// An Org drawer wrapper whose every entry is hidden: rebuilt by `join`.
    Dropped,
}

/// One block split for the editor. `visible + hidden` rejoin through [`join`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EditorText {
    pub visible: String,
    pub hidden: String,
}

/// The raw lines (byte ranges without their `\n`) and their classes.
struct Classified {
    lines: Vec<(usize, usize)>,
    class: Vec<Line>,
}

fn classify(raw: &str, is_org: bool, regions: &BlockRegions, hide: &HidePolicy) -> Classified {
    classify_in_context(raw, is_org, regions, (hide, has_comment_quote(regions)))
}

fn classify_in_context(
    raw: &str,
    is_org: bool,
    regions: &BlockRegions,
    (hide, comment): (&HidePolicy, bool),
) -> Classified {
    let mut lines = Vec::new();
    let mut start = 0;
    for (at, _) in raw.match_indices('\n') {
        lines.push((start, at));
        start = at + 1;
    }
    lines.push((start, raw.len()));
    let mut class = vec![Line::Visible; lines.len()];
    if regions.quarantined {
        return Classified { lines, class };
    }
    let line_at = |byte: usize| lines.partition_point(|&(s, _)| s <= byte).saturating_sub(1);
    // An opaque region's bytes are shown as text, so a save writes back what
    // the user sees: none of its rows is hidden and no line of it is dropped.
    let own = || {
        (regions.properties.iter())
            .filter(|p| p.primary && !regions.opaque_regions.contains(&p.region))
    };
    // Unlike OG remove-built-in-properties' first-match line scan, hide every
    // accepted duplicate and never strip fenced examples. Carry original bytes
    // through the join instead of rebuilding OG's normalized property strings.
    for p in own() {
        if hide.hides_for_comment(&p.key, comment) {
            class[line_at(p.line.0)] = Line::Hidden;
        }
    }
    if !matches!(hide, HidePolicy::Keys { .. }) {
        for drawer in regions
            .drawers
            .iter()
            .filter(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
        {
            class[line_at(drawer.range.0)..=line_at(drawer.range.1.saturating_sub(1))]
                .fill(Line::Hidden);
        }
    }
    if is_org {
        if let Some(frame) = regions.hidden_frame(|p| hide.hides_for_comment(&p.key, comment)) {
            for at in frame {
                class[line_at(at)] = Line::Dropped;
            }
        }
    }
    Classified { lines, class }
}

/// Split `raw` into the editor's text and its hidden property lines, given the
/// regions parsed from exactly this `raw`.
pub fn split_with(
    raw: &str,
    is_org: bool,
    regions: &BlockRegions,
    hide: &HidePolicy,
) -> EditorText {
    classified_text(raw, &classify(raw, is_org, regions, hide))
}

fn classified_text(raw: &str, c: &Classified) -> EditorText {
    let mut visible: Vec<&str> = Vec::new();
    let mut hidden: Vec<&str> = Vec::new();
    for (&(s, e), class) in c.lines.iter().zip(&c.class) {
        match class {
            Line::Visible => visible.push(&raw[s..e]),
            Line::Hidden => hidden.push(&raw[s..e]),
            Line::Dropped => {}
        }
    }
    EditorText {
        visible: visible.join("\n"),
        hidden: hidden.join("\n"),
    }
}

/// [`split_with`], parsing `raw` once.
pub fn split(raw: &str, is_org: bool, hide: &HidePolicy) -> EditorText {
    split_with(raw, is_org, &block_regions::parse(raw, is_org), hide)
}

/// The editor offset of raw byte `raw_offset`. An offset inside a hidden line
/// maps to the point where that line would have appeared.
pub fn raw_to_visible_with(
    raw: &str,
    is_org: bool,
    regions: &BlockRegions,
    hide: &HidePolicy,
    raw_offset: usize,
) -> usize {
    let c = classify(raw, is_org, regions, hide);
    classified_offset(raw, &c, raw_offset, str::len)
}

#[inline]
fn classified_offset(raw: &str, c: &Classified, at: usize, len: fn(&str) -> usize) -> usize {
    let target = floor_boundary(raw, at.min(raw.len()));
    let (mut visible_len, mut any_visible) = (0, false);
    for (&(s, e), class) in c.lines.iter().zip(&c.class) {
        let here = s <= target && target <= e;
        if *class == Line::Visible {
            let line_start = visible_len + usize::from(any_visible);
            if here {
                return line_start + len(&raw[s..target]);
            }
            any_visible = true;
            visible_len = line_start + len(&raw[s..e]);
        } else if here {
            return visible_len;
        }
    }
    visible_len
}

/// The raw byte offset of editor offset `visible_offset`: always inside a
/// visible line, so [`raw_to_visible_with`] maps it back unchanged.
pub fn visible_to_raw_with(
    raw: &str,
    is_org: bool,
    regions: &BlockRegions,
    hide: &HidePolicy,
    visible_offset: usize,
) -> usize {
    let c = classify(raw, is_org, regions, hide);
    let mut visible_len = 0;
    let mut any_visible = false;
    let mut last_end = None;
    for (&(s, e), class) in c.lines.iter().zip(&c.class) {
        if *class != Line::Visible {
            continue;
        }
        let line_start = visible_len + usize::from(any_visible);
        let line_end = line_start + (e - s);
        if visible_offset <= line_end {
            return floor_boundary(raw, s + visible_offset.saturating_sub(line_start));
        }
        any_visible = true;
        visible_len = line_end;
        last_end = Some(e);
    }
    last_end.unwrap_or(0)
}

/// Reattach hidden metadata to editor text. Properties retain their established
/// placement; LOGBOOK goes after title, planning and head properties. A supplied
/// LOGBOOK replaces the retained one. A quarantined Org parse refuses.
pub fn join(visible: &str, hidden: &str, is_org: bool) -> Result<String, String> {
    if hidden.is_empty() {
        return Ok(visible.to_string());
    }
    let regions = block_regions::parse(visible, is_org);
    join_with(visible, hidden, is_org, &regions)
}

/// Extract only real LOGBOOK drawers, leaving property lines for their existing
/// join. Keys-only policies (notably block copy's HIDE_ID) keep drawers visible.
pub(crate) fn logbook_hidden(raw: &str, is_org: bool) -> String {
    logbook_parts(raw, is_org).1.join("\n")
}

fn has_logbook(r: &BlockRegions) -> bool {
    r.drawers
        .iter()
        .any(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
}

/// Hidden row groups as one text, the empty ones left out.
fn rows(groups: &[&str]) -> String {
    let groups: Vec<_> = groups.iter().copied().filter(|g| !g.is_empty()).collect();
    groups.join("\n")
}

fn replace_logbook(visible: &str, properties: String, is_org: bool) -> Result<String, String> {
    let (text, supplied) = logbook_parts(visible, is_org);
    let retained = rows(&[&properties, &supplied.join("\n")]);
    join_with(
        &text,
        &retained,
        is_org,
        &block_regions::parse(&text, is_org),
    )
}

fn logbook_parts(raw: &str, is_org: bool) -> (String, Vec<String>) {
    if !block_regions::may_have_logbook(raw) {
        return (raw.to_string(), Vec::new());
    }
    let regions = block_regions::parse(raw, is_org);
    let drawers: Vec<_> = regions
        .drawers
        .iter()
        .filter(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
        .collect();
    let mut at = 0;
    let properties = raw
        .split('\n')
        .filter(|line| {
            let start = at;
            at += line.len() + 1;
            !drawers
                .iter()
                .any(|d| d.range.0 <= start && start < d.range.1)
        })
        .collect::<Vec<_>>()
        .join("\n");
    (
        properties,
        drawers
            .iter()
            .map(|d| {
                d.range
                    .slice(raw)
                    .trim_end_matches(['\r', '\n'])
                    .to_string()
            })
            .collect(),
    )
}

fn without_supplied_properties(hidden: &str, is_org: bool, regions: &BlockRegions) -> String {
    // OG with-built-in-properties also omits retained keys already present in
    // the submitted content. A CLI raw read and a sheet transfer both carry
    // authored rows: their explicit values win over the retained metadata.
    // Ask the parser so fenced examples cannot replace a block property.
    let supplied: Vec<_> = regions
        .properties
        .iter()
        .filter(|p| p.primary)
        .map(|p| fold_property_key(&p.key))
        .collect();
    if supplied.is_empty() {
        hidden.to_string()
    } else {
        // Org hidden entries travel without their drawer wrappers.
        let payload = if is_org {
            format!(":PROPERTIES:\n{hidden}\n:END:")
        } else {
            hidden.to_string()
        };
        let parsed = block_regions::parse(&payload, is_org);
        let offset = if is_org { ":PROPERTIES:\n".len() } else { 0 };
        let mut at = offset;
        hidden
            .split('\n')
            .filter(|line| {
                let start = at;
                at += line.len() + 1;
                !parsed.properties.iter().any(|p| {
                    p.primary && p.line.0 == start && supplied.contains(&fold_property_key(&p.key))
                })
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

fn join_properties(
    visible: &str,
    hidden: &str,
    is_org: bool,
    regions: &BlockRegions,
) -> Result<String, String> {
    // Markdown's wasm fast path may supply no regions. It already needs a
    // parse to find the visible property group; share it with collision checks.
    let parsed;
    let regions = if is_org {
        regions
    } else {
        parsed = block_regions::parse(visible, false);
        &parsed
    };
    let retained = without_supplied_properties(hidden, is_org, regions);
    let hidden = retained.as_str();
    if hidden.is_empty() {
        // A raw CLI read can supply every retained key. It still needs the
        // same single-group restoration when a new row follows the body.
        if !is_org && regions.property_regions.len() > 1 {
            if let Some(joined) = join_into_visible_group(visible, hidden, regions) {
                return Ok(joined);
            }
        }
        return Ok(visible.to_string());
    }
    if !is_org {
        if let Some(joined) = join_into_visible_group(visible, hidden, regions) {
            return Ok(joined);
        }
        if visible.is_empty() {
            return Ok(hidden.to_string());
        }
        return Ok(regions.reattach_properties(visible, hidden));
    }
    regions.reattach_org_properties(visible, hidden)
}

/// Restore property rows independently before restoring history. Every group
/// (including rows originally after LOGBOOK) must retain parser ownership.
fn join_properties_preserving(
    visible: &str,
    hidden: &str,
    is_org: bool,
    regions: &BlockRegions,
) -> Result<String, String> {
    let retained = without_supplied_properties(hidden, is_org, regions);
    let hidden = retained.as_str();
    let joined = join_properties(visible, hidden, is_org, regions)?;
    if hidden.is_empty() {
        return Ok(joined);
    }
    let payload = if is_org {
        format!(":PROPERTIES:\n{hidden}\n:END:")
    } else {
        hidden.to_string()
    };
    if regions.insertion_preserves_metadata(visible, is_org, &payload, &joined) {
        return Ok(joined);
    }
    // A lazy container can swallow the usual property position too.
    regions.insert_drawer(visible, is_org, &payload)
}

/// [`join`], given the regions parsed from exactly `visible`.
pub fn join_with(
    visible: &str,
    hidden: &str,
    is_org: bool,
    visible_regions: &BlockRegions,
) -> Result<String, String> {
    if hidden.is_empty() {
        return Ok(visible.to_string());
    }
    // A negative-only fast path; accepted drawer ownership below is always
    // parser-owned. Avoid parsing ordinary hidden property payloads as drawers.
    if !block_regions::may_have_logbook(hidden) {
        // A newly authored/supplied drawer needs the same ownership guard even
        // when there was no prior history. Org's title heuristic otherwise
        // inserts the retained ID inside a titleless supplied drawer.
        if has_logbook(visible_regions) {
            return join_properties_preserving(visible, hidden, is_org, visible_regions);
        }
        return join_properties(visible, hidden, is_org, visible_regions);
    }
    // Hidden Org property entries have no PROPERTIES wrapper. Parse this
    // transport as Markdown so a standalone :id: cannot own the next drawer.
    let (properties, drawers) = logbook_parts(hidden, false);
    if !drawers.is_empty() && has_logbook(visible_regions) {
        return replace_logbook(visible, properties, is_org);
    }
    // Markdown metadata that preceded the hidden drawer stays in the head;
    // trailing metadata keeps the established trailing-property convention.
    let hidden_regions = block_regions::parse(hidden, false);
    let first_drawer = hidden_regions
        .drawers
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case("LOGBOOK"));
    let raw = if !is_org && first_drawer.is_some_and(|d| d.range.0 > 0) {
        let at = first_drawer.unwrap().range.0;
        let head = without_supplied_properties(
            hidden[..at].trim_end_matches(['\r', '\n']),
            false,
            visible_regions,
        );
        let (tail, _) = logbook_parts(&hidden[at..], false);
        let base = join_properties_preserving(visible, &tail, false, visible_regions)?;
        if head.is_empty() {
            base
        } else {
            block_regions::parse(&base, false).insert_drawer(&base, false, &head)?
        }
    } else if !drawers.is_empty() {
        join_properties_preserving(visible, &properties, is_org, visible_regions)?
    } else {
        join_properties(visible, &properties, is_org, visible_regions)?
    };
    if drawers.is_empty() {
        return Ok(raw);
    }
    // Merge preserves every history in one drawer, in the order of `hidden`,
    // without trimming/reformatting clock or other drawer lines.
    let mut drawer = drawers[0].clone();
    for extra in &drawers[1..] {
        let first_regions = block_regions::parse(&drawer, is_org);
        let extra_regions = block_regions::parse(extra, is_org);
        let first = &first_regions.drawers[0];
        let other = &extra_regions.drawers[0];
        let body = extra.find('\n').map_or(other.close, |at| at + 1);
        drawer.insert_str(first.close, &extra[body..other.close]);
    }
    let regions = block_regions::parse(&raw, is_org);
    regions.insert_drawer(&raw, is_org, &drawer)
}

/// What one commit of an open block gives back, as
/// `(raw, replaced, typed_drawer, authored_id, assigning)`. The editor buffer is
/// joined by `join_session`; `joined`, a text the code view joined itself, is
/// only checked. Either way a block that had an authored ID row keeps its rows
/// as they are (error `identity-change`), and `authored_id` is the joined text's.
#[allow(clippy::too_many_arguments)]
pub fn commit_session(
    visible: &str,
    hidden: &str,
    is_org: bool,
    source: &str,
    hide: &HidePolicy,
    replaced: bool,
    assigning: bool,
    joined: Option<String>,
) -> Result<(String, bool, bool, Option<String>, bool), String> {
    let (raw, replaced, typed, assigning) = match joined {
        Some(raw) => {
            let regions = (!assigning).then(|| block_regions::parse(source, is_org));
            let assigning = identity_kept(source, &raw, is_org, regions.as_ref(), assigning)?;
            (raw, replaced, false, assigning)
        }
        None => join_session(visible, hidden, is_org, source, hide, replaced, assigning)?,
    };
    let text = crate::BlockText::titled(&raw, crate::block_text::text_format(is_org));
    let id = block_regions::from_blocks(&raw, is_org, &text).id;
    Ok((raw, replaced, typed, id.map(|p| p.value), assigning))
}

/// Join one editor buffer in an active session, returning
/// `(raw, replaced, typed_drawer, assigning)`. The owner alone decides retained
/// LOGBOOK history and whether the edit began without an authored ID row: once
/// `replaced` is set, any hidden LOGBOOK in `hidden` is stripped here and typed
/// drawers stay canonical; once `assigning` is set, consecutive commits in the
/// same session may finish typing a newly added ID row. `hidden` is what the
/// editor does not show: an ID row there is no longer being typed.
fn join_session(
    visible: &str,
    hidden: &str,
    is_org: bool,
    source: &str,
    hide: &HidePolicy,
    replaced: bool,
    assigning: bool,
) -> Result<(String, bool, bool, bool), String> {
    let r = block_regions::may_have_logbook(visible).then(|| block_regions::parse(visible, is_org));
    let typed = r.as_ref().is_some_and(has_logbook);
    let (props, had_drawer) = if (replaced || typed) && block_regions::may_have_logbook(hidden) {
        let (p, d) = logbook_parts(hidden, false);
        (p, !d.is_empty())
    } else {
        (hidden.to_string(), false)
    };
    let replaced = replaced || (typed && had_drawer);
    let regions = (!assigning || !hidden.is_empty()).then(|| block_regions::parse(source, is_org));
    let assigning = assigning
        && !regions.as_ref().is_some_and(|r| {
            r.id_rows(source, is_org).any(|p| {
                let row = p.line.slice(source).trim_end_matches(['\r', '\n']);
                hidden.lines().any(|line| line == row)
            })
        });
    let raw = if typed && replaced {
        replace_logbook(visible, props, is_org)?
    } else if let Some(r) = r.as_ref().filter(|_| typed) {
        join_with(visible, hidden, is_org, r)?
    } else if props.is_empty() {
        visible.to_string()
    } else {
        rejoin(
            visible,
            &props,
            is_org,
            source,
            hide,
            regions.as_ref().unwrap(),
        )?
    };
    let assigning = identity_kept(source, &raw, is_org, regions.as_ref(), assigning)?;
    Ok((raw, replaced, typed, assigning))
}

/// The one identity check of an editor commit: a block that had an authored ID
/// row keeps its rows as they are, however the new one was entered. Returns the
/// session's `assigning`.
/// `regions` are `source`'s; only a session already `assigning` may omit them.
fn identity_kept(
    source: &str,
    raw: &str,
    is_org: bool,
    regions: Option<&BlockRegions>,
    assigning: bool,
) -> Result<bool, String> {
    let assigning = assigning || regions.is_none_or(|r| r.id_rows(source, is_org).next().is_none());
    if !assigning && regions.is_some_and(|r| r.id_change(source, raw, is_org).is_some()) {
        return Err("identity-change".into());
    }
    Ok(assigning)
}

/// Set a block's text as typing `text` into its editor would (Spec §2.4
/// "set-text"): `text` replaces the editor text of `raw` and the hidden
/// property lines ([`HidePolicy::Builtin`]) are kept. The caller's marker
/// transition (`logbook`) follows, as the window's `setRaw`. A quarantined Org
/// block with hidden lines refuses.
pub fn set_text(raw: &str, is_org: bool, text: &str) -> Result<String, String> {
    set_text_with_policy(raw, is_org, text, &HidePolicy::Builtin)
}

/// Hosts with a graph apply the same configured projection as the window.
pub fn set_text_with_policy(
    raw: &str,
    is_org: bool,
    text: &str,
    hide: &HidePolicy,
) -> Result<String, String> {
    let regions = block_regions::parse(raw, is_org);
    let current = split_with(raw, is_org, &regions, hide);
    rejoin(text, &current.hidden, is_org, raw, hide, &regions)
}

/// Text-only edits can retain the exact metadata layout of the source buffer.
/// The projection's two strings alone cannot recover whether a hidden property
/// preceded a visible planning line. Splice visible edits through the same
/// source map when they touch no hidden bytes; structural replacements
/// and explicit drawer content use the canonical join above.
pub fn join_preserving(
    visible: &str,
    hidden: &str,
    is_org: bool,
    source: &str,
    hide: &HidePolicy,
) -> Result<String, String> {
    let regions = block_regions::parse(source, is_org);
    rejoin(visible, hidden, is_org, source, hide, &regions)
}

fn rejoin(
    visible: &str,
    hidden: &str,
    is_org: bool,
    source: &str,
    hide: &HidePolicy,
    regions: &BlockRegions,
) -> Result<String, String> {
    let mut canonical = None;
    let mut accepts_splice = |edited: &str| -> Result<bool, String> {
        let edited_regions = block_regions::parse(edited, is_org);
        if split_with(edited, is_org, &edited_regions, hide).hidden != hidden {
            return Ok(false);
        }
        // Every Markdown group is primary to our parser, but OG reads only
        // the first. Ownership alone cannot detect a splice separating a new
        // visible property from retained rows, or retaining an old split.
        // Most edits have at most one group and need no canonical join.
        if edited_regions.property_regions.len() <= 1 {
            return Ok(true);
        }
        if canonical.is_none() {
            canonical = Some(join(visible, hidden, is_org)?);
        }
        Ok(edited_regions.property_regions.len()
            <= block_regions::parse(canonical.as_ref().unwrap(), is_org)
                .property_regions
                .len())
    };
    // The caller's policy produced `hidden`; another would miss the splice.
    let previous = split_with(source, is_org, &regions, hide);
    if previous.hidden == hidden
        && !(block_regions::may_have_logbook(visible)
            && has_logbook(&block_regions::parse(visible, is_org)))
    {
        if previous.visible == visible {
            return Ok(source.to_string());
        }
        if previous.visible.is_empty() {
            return join(visible, hidden, is_org);
        }
        let prefix = previous
            .visible
            .bytes()
            .zip(visible.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let start = floor_boundary(&previous.visible, prefix);
        let suffix = previous.visible[start..]
            .bytes()
            .rev()
            .zip(visible[start..].bytes().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let old_end = ceil_boundary(&previous.visible, previous.visible.len() - suffix);
        let new_end = ceil_boundary(visible, visible.len() - suffix);
        let from = visible_to_raw_with(source, is_org, &regions, hide, start);
        let to = visible_to_raw_with(source, is_org, &regions, hide, old_end);
        let c = classify(source, is_org, &regions, hide);
        // LF-normalized Org text must use the line splice below: a
        // contiguous replacement can consume an untouched CR terminator
        // (including the last CR owned by the block rather than the page).
        let normalized_org = is_org && previous.visible.contains('\r') && !visible.contains('\r');
        if !normalized_org
            && !c
                .lines
                .iter()
                .zip(&c.class)
                .any(|(&(s, e), class)| *class != Line::Visible && s < to && e >= from)
        {
            let edited = format!(
                "{}{}{}",
                &source[..from],
                &visible[start..new_end],
                &source[to..]
            );
            // A syntax edit (for example a new quote opener) can swallow
            // otherwise untouched hidden bytes. Retain their ownership,
            // not only their spelling, or use canonical placement below.
            if accepts_splice(&edited)? {
                return Ok(edited);
            }
        }
        // Replace-all can edit both sides of a hidden group. The outer
        // prefix/suffix then spans metadata, but each surviving visible
        // line still maps to its own exact source range. Splice those
        // ranges with the same source map, retaining every intervening
        // hidden row, wrapper and CRLF terminator.
        let old_lines: Vec<_> = c
            .lines
            .iter()
            .zip(&c.class)
            .filter_map(|(&(s, e), class)| (*class == Line::Visible).then_some((s, e)))
            .collect();
        let mut new_lines: Vec<_> = visible.split('\n').collect();
        // Org's reader retains the final CR while the page owns its LF.
        // A textarea normalizes that CR to LF, exposing an extra empty
        // line. It represents the existing terminator, not an Enter edit.
        if previous.visible.ends_with('\r') && new_lines.last() == Some(&"") {
            new_lines.pop();
        }
        if old_lines.len() == new_lines.len() {
            let mut edited = String::new();
            let mut at = 0;
            for ((s, e), line) in old_lines.into_iter().zip(new_lines) {
                edited.push_str(&source[at..s]);
                if source[s..e].ends_with('\r') {
                    edited.push_str(line.strip_suffix('\r').unwrap_or(line));
                    edited.push('\r');
                } else {
                    edited.push_str(line);
                }
                at = e;
            }
            edited.push_str(&source[at..]);
            if accepts_splice(&edited)? {
                return Ok(edited);
            }
        }
    }
    // Tine keeps an empty title line here to distinguish a cleared outline
    // block from page properties. OG trims this line (with-built-in-properties
    // and transform-content); this is an intentional safety divergence. This
    // shared join has no tree position: even a child can later become the first
    // root, so retain the distinction uniformly rather than encode location in
    // the editor projection or expand the page-header block-key policy.
    if !is_org && visible.is_empty() && !hidden.is_empty() {
        return join(visible, hidden, is_org).map(|joined| format!("\n{joined}"));
    }
    canonical.map_or_else(|| join(visible, hidden, is_org), Ok)
}

fn ceil_boundary(s: &str, mut at: usize) -> usize {
    while !s.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// Markdown text that keeps a property group of its own takes the hidden lines
/// at the end of that group. Appending them below the body started a second
/// group, and OG keeps only a block's first one (`extract-blocks`,
/// graph_parser/block.cljs): an edited `Title / id:: / owner:: / body` block lost
/// its `id::` in OG, breaking its references there. OG itself writes built-ins
/// at the group's head (`with-built-in-properties`, frontend/util/property.cljs);
/// the end keeps the order Tine has always written, and both are one group.
/// `None` when the text has no group (or its parse is quarantined).
fn join_into_visible_group(visible: &str, hidden: &str, regions: &BlockRegions) -> Option<String> {
    // A removed final hidden row leaves its preceding CR on the projection's
    // last visible line. Once this group receives the row, that CR has no LF
    // partner at EOF. Interior CRLF terminators remain unchanged.
    let visible = visible.strip_suffix('\r').unwrap_or(visible);
    if regions.quarantined {
        return None;
    }
    let Some(region) = regions
        .properties
        .iter()
        .find(|p| p.primary)
        .map(|p| p.region)
    else {
        return if hidden.is_empty() {
            None
        } else {
            before_properties_drawer(visible, hidden, regions)
        };
    };
    // The submitted text may itself contain a new property group after the
    // body. OG with-built-in-properties gathers those rows into its first
    // group too. Restoring only hidden rows would still hide the newly typed
    // properties from OG. Move parser-accepted Markdown rows, retaining their
    // bytes and leaving literal examples and opaque drawer syntax alone.
    let later: std::collections::HashSet<_> = regions
        .properties
        .iter()
        .filter(|p| p.primary && p.region != region)
        .map(|p| p.line.0)
        .collect();
    if !later.is_empty() {
        let mut kept = Vec::new();
        let mut moved = Vec::new();
        let mut at = 0;
        for line in visible.split('\n') {
            if later.contains(&at) {
                moved.push(line);
            } else {
                kept.push(line);
            }
            at += line.len() + 1;
        }
        let visible = kept.join("\n");
        let hidden = if hidden.is_empty() {
            moved.join("\n")
        } else {
            format!("{}\n{hidden}", moved.join("\n"))
        };
        return join_into_visible_group(&visible, &hidden, &block_regions::parse(&visible, false));
    }
    if hidden.is_empty() {
        return Some(visible.to_string());
    }
    append_in_markdown_group(visible, hidden, regions, region)
}

fn append_in_markdown_group(
    visible: &str,
    hidden: &str,
    regions: &BlockRegions,
    region: usize,
) -> Option<String> {
    let last = regions
        .properties
        .iter()
        .filter(|p| p.primary && p.region == region)
        .map(|p| p.line.0)
        .max()?;
    let Some(at) = visible[last..].find('\n').map(|n| last + n) else {
        return Some(format!("{visible}\n{hidden}"));
    };
    // A CRLF block keeps CRLF on the moved-in last hidden line.
    let cr = if visible[..at].ends_with('\r') && !hidden.ends_with('\r') {
        "\r"
    } else {
        ""
    };
    Some(format!(
        "{}\n{hidden}{cr}{}",
        &visible[..at],
        &visible[at..]
    ))
}

/// mldoc reads `key:: value` rows directly above a Markdown `:PROPERTIES:` drawer
/// as one group with it (review round 2, 2026-10-24); below the body they were a
/// second group, which OG drops.
fn before_properties_drawer(
    visible: &str,
    hidden: &str,
    regions: &block_regions::BlockRegions,
) -> Option<String> {
    let at = visible.find('\n')? + 1;
    if !regions.properties_drawer_at(visible, at) {
        return None;
    }
    let cr = if visible[..at].ends_with("\r\n") && !hidden.ends_with('\r') {
        "\r"
    } else {
        ""
    };
    Some(format!(
        "{}{hidden}{cr}\n{}",
        &visible[..at],
        &visible[at..]
    ))
}

fn floor_boundary(s: &str, mut at: usize) -> usize {
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The byte offset of UTF-16 offset `units` in `s` (clamped; a unit inside a
/// surrogate pair rounds down to the character's start).
pub fn utf16_to_byte(s: &str, units: usize) -> usize {
    let mut seen = 0;
    for (at, c) in s.char_indices() {
        if seen + c.len_utf16() > units {
            return at;
        }
        seen += c.len_utf16();
    }
    s.len()
}

/// The UTF-16 offset of byte `byte` in `s` (clamped, rounded down to a boundary).
pub fn byte_to_utf16(s: &str, byte: usize) -> usize {
    let at = floor_boundary(s, byte.min(s.len()));
    s[..at].encode_utf16().count()
}

/// ECMAScript WhiteSpace and LineTerminator, the set `String.prototype.trim`
/// strips: the one Rust answer (the link owner and the outline both ask it).
/// It differs from Rust's `char::is_whitespace` at U+0085 (not JS whitespace)
/// and U+FEFF (JS whitespace).
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// JavaScript's `String.prototype.trim() === ""` (see [`is_js_whitespace`]).
pub fn js_blank(s: &str) -> bool {
    s.chars().all(is_js_whitespace)
}

/// JavaScript's `String.prototype.trim()` (see [`is_js_whitespace`]). O(bytes).
pub fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_whitespace)
}

/// Why an outline verb's text edit cannot be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A text's parse is quarantined or opaque, so its rows cannot be moved.
    Unparseable,
    /// A merge would drop a referenced `id::`: both blocks have one.
    ReferencedIdentity,
}

/// [`join`], refusing where the joined text cannot be read back.
fn join_or_refuse(visible: &str, hidden: &str, is_org: bool) -> Result<String, Refusal> {
    join(visible, hidden, is_org).map_err(|_| Refusal::Unparseable)
}

/// The raw offset in `raw` of the editor offset `visible`, under `hide`.
pub fn visible_to_raw(raw: &str, is_org: bool, hide: &HidePolicy, visible: usize) -> usize {
    let regions = block_regions::parse(raw, is_org);
    visible_to_raw_with(raw, is_org, &regions, hide, visible)
}

/// The editor caret, in UTF-16 units, of raw offset `at` under `p` and already-parsed `r`.
#[inline]
pub fn caret_with(raw: &str, org: bool, r: &BlockRegions, p: &HidePolicy, at: usize) -> usize {
    let c = classify(raw, org, r, p);
    classified_offset(raw, &c, at, |s| s.encode_utf16().count())
}

/// The editor caret, in UTF-16 units, of raw offset `raw_offset` under `hide`.
/// One block parse.
pub fn editor_caret(raw: &str, is_org: bool, hide: &HidePolicy, raw_offset: usize) -> usize {
    let r = block_regions::parse(raw, is_org);
    caret_with(raw, is_org, &r, hide, raw_offset)
}

/// Where Enter at a raw offset cuts a block's editor text, and the texts the
/// two sides get. The caret counts bytes of the live layout; the settled raw
/// owns the retained metadata. A caret on either side of a break cuts at it.
pub struct Cut<'a> {
    raw: &'a str,
    is_org: bool,
    hide: &'a HidePolicy,
    et: EditorText,
    /// The caret in the editor text.
    offset: usize,
    split_before: usize,
    split_after: usize,
    /// Only blank text before the cut, and some text after it.
    pub head: bool,
    /// Enter at the start of a planning line under an empty first line keeps
    /// that line: a block's first line is its title, and Logseq reads no date
    /// there (planning is written below an empty title for that reason).
    keeps_title_line: bool,
}

impl<'a> Cut<'a> {
    pub fn at(raw: &'a str, live: &str, org: bool, hide: &'a HidePolicy, at: usize) -> Self {
        let regions = block_regions::parse(live, org);
        let saved = (!std::ptr::eq(live, raw)).then(|| block_regions::parse(raw, org));
        let comment = has_comment_quote(saved.as_ref().unwrap_or(&regions));
        let classified = classify_in_context(live, org, &regions, (hide, comment));
        let mut et = classified_text(live, &classified);
        if let Some(saved) = saved {
            et.hidden = split_with(raw, org, &saved, hide).hidden;
        }
        let offset = classified_offset(live, &classified, at, str::len);
        let visible = et.visible.as_bytes();
        let boundary_before = offset < visible.len() && visible[offset] == b'\n';
        let boundary_after = offset > 0 && visible[offset - 1] == b'\n';
        let advance = usize::from(boundary_before && !boundary_after);
        let split_before = offset - usize::from(boundary_after);
        let split_after = offset + advance;
        let head = js_blank(&et.visible[..split_before]) && !js_blank(&et.visible[split_after..]);
        let keeps_title_line = head && regions.planning.iter().any(|p| p.line.0 == at + advance);
        let (split_before, split_after) = if keeps_title_line {
            (offset, offset)
        } else {
            (split_before, split_after)
        };
        Cut {
            raw,
            is_org: org,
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
    pub fn stays_in_header(&self) -> bool {
        self.head || !js_blank(self.after())
    }

    /// The text with a newline at the caret, and the raw caret after it.
    pub fn newline(&self) -> Result<(String, usize), Refusal> {
        let (et, offset) = (&self.et, self.offset);
        let text = format!("{}\n{}", &et.visible[..offset], &et.visible[offset..]);
        let raw = join_or_refuse(&text, &et.hidden, self.is_org)?;
        let caret = visible_to_raw(&raw, self.is_org, &HidePolicy::Builtin, offset + 1);
        Ok((raw, caret))
    }

    /// The original block's text after the cut, with every hidden row: the
    /// text before the cut; on a blank head, the text after the boundary, or
    /// `None` where the original stays as it is (a cut at its start, or one
    /// that keeps its title line).
    pub fn kept(&self) -> Result<Option<String>, Refusal> {
        let visible = if !self.head {
            &self.et.visible[..self.split_before]
        } else if self.offset > 0 && !self.keeps_title_line {
            self.after()
        } else {
            return Ok(None);
        };
        join_preserving(visible, &self.et.hidden, self.is_org, self.raw, self.hide)
            .map(Some)
            .map_err(|_| Refusal::Unparseable)
    }

    /// The new block's text: the text after the cut (nothing on a blank head),
    /// with the list type of a numbered item (OG inherits
    /// `:logseq.order-list-type`).
    pub fn split_off(&self, plain_child: bool) -> Result<String, Refusal> {
        let text = if self.head { "" } else { self.after() };
        if plain_child {
            return Ok(text.to_string());
        }
        use crate::block_text::{declared_properties, own_numbered, text_format};
        let block = crate::BlockText::titled(self.raw, text_format(self.is_org));
        if own_numbered(declared_properties(&block)) {
            with_own_numbered(text, self.is_org, true)
        } else {
            Ok(text.to_string())
        }
    }
}

/// The survivor's text after absorbing one block.
pub struct Absorbed {
    pub raw: String,
    /// The editor offset where the two texts meet.
    pub join: usize,
    /// The editor offset at the end of the joined text.
    pub end: usize,
    /// The absorbed block's `id::` row moved to the survivor.
    pub id_moved: bool,
}

/// The survivor's editor text followed by the absorbed block's (with a line
/// break between two non-empty texts when `line_break`), over the survivor's
/// hidden rows, the absorbed `id::` row when it is `referenced` and the
/// absorbed clocks (before the survivor's, in one drawer); the absorbed
/// block's other hidden rows are dropped. Refuses when
/// either text has an opaque region, or the absorbed `id::` is referenced and
/// the survivor has one too.
pub fn absorb(
    survivor: &str,
    absorbed: &str,
    is_org: bool,
    hide: &HidePolicy,
    referenced: bool,
    line_break: bool,
) -> Result<Absorbed, Refusal> {
    let keep_regions = block_regions::parse(survivor, is_org);
    let gone_regions = block_regions::parse(absorbed, is_org);
    // An opaque drawer shows as text, so the joined text would read it as the
    // survivor's own drawer and drop the survivor's hidden rows (its id).
    if [&keep_regions, &gone_regions]
        .iter()
        .any(|r| !r.opaque_regions.is_empty())
    {
        return Err(Refusal::Unparseable);
    }
    let keep = split_with(survivor, is_org, &keep_regions, hide);
    let lost = split_with(absorbed, is_org, &gone_regions, hide);
    let mut hidden = keep.hidden;
    let between = if line_break && !keep.visible.is_empty() && !lost.visible.is_empty() {
        "\n"
    } else {
        ""
    };
    let visible = format!("{}{between}{}", keep.visible, lost.visible);
    // OG move-to-prev-block strips properties and the absorbed logbook; the
    // clocks are the user's record, so Tine keeps them.
    // The same rule serves Delete, whose OG unreferenced path differs (F2).
    // The join can also free a drawer that the absorbed block's quote held.
    let (visible, freed) = logbook_parts(&visible, is_org);
    let clocks = rows(&[&logbook_hidden(absorbed, is_org), &freed.join("\n")]);
    let id_moved = referenced && gone_regions.id.is_some();
    if id_moved {
        if keep_regions.id.is_some() {
            return Err(Refusal::ReferencedIdentity);
        }
        for p in gone_regions.id_rows(absorbed, is_org).filter(|p| p.primary) {
            let row = p.line.slice(absorbed).trim_end_matches(['\r', '\n']);
            hidden = rows(&[&hidden, row]);
        }
    }
    if !clocks.is_empty() {
        // Stopping a task closes only the last clock, so the survivor's stay
        // last: its running clock must still find its end.
        let own = block_regions::parse(&hidden, false).drawers;
        let mut own = own
            .iter()
            .filter(|d| d.name.eq_ignore_ascii_case("LOGBOOK"));
        let (head, tail) = hidden.split_at(own.next().map_or(hidden.len(), |d| d.range.0));
        hidden = rows(&[head.trim_end_matches('\n'), &clocks, tail]);
    }
    let raw = join_or_refuse(&visible, &hidden, is_org)?;
    let (check, src) = if id_moved {
        (&gone_regions, absorbed)
    } else {
        (&keep_regions, survivor)
    };
    if check.id_change(src, &raw, is_org).is_some() {
        return Err(Refusal::ReferencedIdentity);
    }
    Ok(Absorbed {
        raw,
        join: keep.visible.len(),
        end: visible.len(),
        id_moved,
    })
}

/// The text without its `id::` row.
fn without_id(raw: &str, is_org: bool, regions: &BlockRegions) -> String {
    let hide = HidePolicy::Keys {
        keys: vec!["id".into()],
        norm: false,
    };
    split_with(raw, is_org, regions, &hide).visible
}

/// One clipboard block, read once for the insertion kernel: its IDs, fold and
/// text in the destination format. The parse stays here. O(block bytes) per reading.
pub struct Pasted<'a> {
    raw: std::borrow::Cow<'a, str>,
    org: bool,
    regions: BlockRegions,
}

impl<'a> Pasted<'a> {
    /// Reads the block, returning `None` if the parser quarantines its text.
    pub fn read(raw: &'a str, org: bool) -> Option<Self> {
        let regions = block_regions::parse(raw, org);
        let raw = raw.into();
        (!regions.quarantined).then_some(Self { raw, org, regions })
    }

    /// The comparison key of every accepted ID value, including repetitions and empty values.
    pub fn id_claims(&self) -> impl Iterator<Item = String> + '_ {
        self.regions
            .properties
            .iter()
            .filter(|p| p.key.eq_ignore_ascii_case("id"))
            .map(|p| crate::authored::AuthoredId::folded(&p.value))
    }

    /// Only a removable winner can travel as a move key. Check every removable claim.
    pub fn primary_ids(&self) -> (Option<String>, Vec<String>) {
        self.regions.primary_ids()
    }

    /// Removes the removable ID rows and reads the resulting text for its remaining primary IDs.
    pub fn remove_ids(&mut self) -> Vec<String> {
        self.raw = without_id(&self.raw, self.org, &self.regions).into();
        self.regions = block_regions::parse(&self.raw, self.org);
        self.regions.primary_ids().1
    }

    /// Whether a primary collapsed row says `true`.
    pub fn collapsed(&self) -> bool {
        self.regions.collapsed()
    }

    /// The text as it stands.
    pub fn into_raw(self) -> String {
        self.raw.into_owned()
    }

    /// Reattaches properties and LOGBOOK in the destination format, using the
    /// source reading to decide which rows can travel.
    pub fn translated(&self, to_org: bool, keep_ids: bool) -> Result<String, Refusal> {
        let (raw, from_org, regions) = (self.raw.as_ref(), self.org, &self.regions);
        if regions.quarantined {
            return Err(Refusal::Unparseable);
        }
        if from_org == to_org {
            return Ok(if keep_ids {
                raw.to_owned()
            } else {
                without_id(raw, from_org, regions)
            });
        }
        let parts = split_with(raw, from_org, regions, &HidePolicy::All);
        let mut rows: Vec<_> = regions
            .properties
            .iter()
            .filter(|p| p.primary && (keep_ids || !p.key.eq_ignore_ascii_case("id")))
            .map(|p| {
                let written = &raw[p.value_range.0..p.line.1];
                let value = written
                    .strip_suffix("\r\n")
                    .or_else(|| written.strip_suffix('\n'))
                    .unwrap_or(written)
                    .trim_start_matches(is_js_whitespace);
                let key = &p.key;
                if to_org {
                    format!(":{key}: {value}")
                } else {
                    format!("{key}:: {value}")
                }
            })
            .collect();
        if block_regions::may_have_logbook(&parts.hidden) {
            let hidden = block_regions::parse(&parts.hidden, false);
            if hidden.quarantined {
                return Err(Refusal::Unparseable);
            }
            rows.extend(
                hidden
                    .drawers
                    .iter()
                    .filter(|d| d.name.eq_ignore_ascii_case("LOGBOOK"))
                    .map(|d| {
                        let s = d.range.slice(&parts.hidden);
                        s.strip_prefix('\u{feff}')
                            .unwrap_or(s)
                            .trim_end_matches(['\r', '\n'])
                            .to_owned()
                    }),
            );
        }
        if rows.is_empty() {
            return Ok(parts.visible);
        }
        let hidden = rows.join("\n");
        let visible = if to_org || block_regions::may_have_logbook(&hidden) {
            block_regions::parse(&parts.visible, to_org)
        } else {
            BlockRegions::default()
        };
        if visible.quarantined {
            return Err(Refusal::Unparseable);
        }
        join_with(&parts.visible, &hidden, to_org, &visible).map_err(|_| Refusal::Unparseable)
    }
}

/// Set or clear the block's own list type using parser-owned metadata placement.
/// O(block bytes). OG writes the property at `outliner/core.cljs:420-433` (6e7afa8eb).
pub fn with_list_type(raw: &str, is_org: bool, value: Option<&str>) -> Result<String, Refusal> {
    use crate::block_text::ORDER_LIST_KEY;
    let hide = HidePolicy::Keys {
        keys: vec![ORDER_LIST_KEY.to_string()],
        norm: true,
    };
    let visible = split(raw, is_org, &hide).visible;
    let Some(value) = value else {
        return Ok(visible);
    };
    let property = if is_org {
        format!(":{ORDER_LIST_KEY}: {value}")
    } else {
        format!("{ORDER_LIST_KEY}:: {value}")
    };
    join_or_refuse(&visible, &property, is_org)
}

/// Set the block's own numbered-list property or clear it.
pub fn with_own_numbered(raw: &str, is_org: bool, enabled: bool) -> Result<String, Refusal> {
    with_list_type(
        raw,
        is_org,
        enabled.then_some(crate::block_text::NUMBERED_LIST_TYPE),
    )
}

/// The hidden text of an empty block a pasted forest may replace: its editor
/// text is blank and it has no LOGBOOK; `None` otherwise.
pub fn reusable_host(raw: &str, is_org: bool) -> Option<String> {
    let text = split(raw, is_org, &HidePolicy::Structural);
    (js_blank(&text.visible) && logbook_hidden(raw, is_org).is_empty()).then_some(text.hidden)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_copy_removes_only_removable_source_ids() {
        let rows = [
            (false, true, "Title\nid:: test-id"),
            (false, false, "Title\n:PROPERTIES:\n:id: test-id\n:END:"),
            (false, false, "Title\n#+id: test-id"),
            (true, true, "Title\n:PROPERTIES:\n:id: test-id\n:END:"),
            (
                true,
                false,
                "Title\n:PROPERTIES:\n:id: test-id\n:END:\n:PROPERTIES:\n:status: x\n:END:",
            ),
            (
                true,
                false,
                "Title\nBody\n:PROPERTIES:\n:id: test-id\n:END:",
            ),
            (true, false, "Title\n#+id: test-id"),
            (true, false, "Title\nid:: test-id"),
        ];
        for (from, removable, raw) in rows {
            let text = Pasted::read(raw, from).unwrap();
            let visible = split_with(raw, from, &text.regions, &HidePolicy::All).visible;
            for to in [false, true] {
                let result = text.translated(to, false).unwrap();
                if removable {
                    assert!(
                        !block_regions::parse(&result, to)
                            .properties
                            .iter()
                            .any(|p| p.key.eq_ignore_ascii_case("id") && p.value == "test-id"),
                        "{raw:?} -> {result:?}"
                    );
                }
                let mut lines = result.lines();
                for line in visible.lines() {
                    assert!(
                        lines.any(|written| written == line),
                        "{line:?} in {result:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn list_type_writer_replaces_underscore_spelling_instead_of_duplicating_it() {
        let next = with_list_type(
            "item\nlogseq.order_list_type:: number",
            false,
            Some("bullet"),
        )
        .expect("editable block");
        let spellings = [
            "order-list-type",
            "order-list_type",
            "order_list-type",
            "order_list_type",
        ];
        let matches: usize = spellings
            .iter()
            .map(|&spelling| next.matches(spelling).count())
            .sum();
        assert_eq!(matches, 1);
        assert!(next.contains("logseq.order-list-type:: bullet"));
    }

    #[test]
    fn split_uses_the_same_trimmed_list_type_as_insertion() {
        for org in [false, true] {
            for (value, numbered) in [
                ("\u{feff}number\u{feff}", true),
                ("\u{85}number\u{85}", false),
            ] {
                let raw = with_list_type("item", org, Some(value)).expect("editable block");
                let cut = Cut::at(&raw, &raw, org, &HidePolicy::Builtin, 1);
                let expected = if numbered {
                    with_own_numbered("tem", org, true).expect("editable block")
                } else {
                    "tem".into()
                };
                assert_eq!(cut.split_off(false).expect("editable block"), expected);
            }
        }
    }

    #[test]
    fn gh741_logbook_property_key_casing_matrix() {
        let id = "11111111-1111-4111-8111-111111111111";
        let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
        let mut failures = Vec::new();
        for org in [false, true] {
            let wrap = |key: &str, value: &str| {
                if org {
                    format!(":PROPERTIES:\n:{key}: {value}\n:END:")
                } else {
                    format!("{key}:: {value}")
                }
            };
            for key in [
                "id",
                "collapsed",
                "logseq.order-list-type",
                "tine.quote",
                "tine.author",
            ] {
                let old = if key == "id" { id } else { "old" };
                let new = if key == "id" { id } else { "new" };
                let raw = format!("plain\n{}\n{drawer}", wrap(key, old));
                let parts = split(&raw, org, &HidePolicy::All);
                for spelling in [key.to_string(), key.to_ascii_uppercase()] {
                    for title in ["plain\n", ""] {
                        let visible = format!("{title}{}", wrap(&spelling, new));
                        match join(&visible, &parts.hidden, org) {
                            Ok(out) => {
                                let parsed = block_regions::parse(&out, org);
                                let mut values: Vec<_> = parsed
                                    .properties
                                    .iter()
                                    .filter(|p| p.primary && p.key.eq_ignore_ascii_case(key))
                                    .map(|p| p.value.as_str())
                                    .collect();
                                values.sort();
                                // Explicit content owns this key, including
                                // case-equivalent spellings; retained history
                                // must not bring back the old property value.
                                let expected = vec![new];
                                assert_eq!(
                                    values, expected,
                                    "{org}/{key}/{spelling}/{title}: {out}"
                                );
                                assert_eq!(logbook_hidden(&out, org), drawer);
                                if key == "id" {
                                    assert_eq!(parsed.id.unwrap().value, id);
                                }
                            }
                            Err(error) => {
                                failures.push(format!("{org}/{key}/{spelling}/{title:?}: {error}"))
                            }
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} false refusals: {failures:#?}",
            failures.len()
        );
    }

    #[test]
    fn gh741_logbook_canonical_restoration_preserves_ownership() {
        let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]  \nopaque row\n:END:";
        let id = "11111111-1111-4111-8111-111111111111";
        for org in [false, true] {
            let props = if org {
                format!(":PROPERTIES:\n:owner: Ada\n:id: {id}\n:END:")
            } else {
                format!("owner:: Ada\nid:: {id}")
            };
            let raw = format!("DOING x\n{props}\n{drawer}\nBody");
            for text in [
                "",
                "> quoted",
                "> quoted\n> more",
                "- list",
                "1. list",
                "| a | b |",
                "```\nunclosed",
                "#+BEGIN_QUOTE\nunclosed",
            ] {
                let out = set_text(&raw, org, text).unwrap();
                let parsed = block_regions::parse(&out, org);
                assert_eq!(
                    parsed.id.as_ref().map(|p| p.value.as_str()),
                    Some(id),
                    "{org}/{text}: {out}"
                );
                assert_eq!(logbook_hidden(&out, org), drawer, "{org}/{text}: {out}");
                assert_eq!(
                    split(&out, org, &HidePolicy::Builtin).visible,
                    text,
                    "{org}/{text}: {out}"
                );
                // A second edit must still find the retained history.
                assert_eq!(
                    logbook_hidden(&set_text(&out, org, "new").unwrap(), org),
                    drawer
                );
            }
            // An ordinary property remains independently parser-owned too.
            let out = set_text(&raw, org, &format!("{props}\n> quoted")).unwrap();
            let parsed = block_regions::parse(&out, org);
            assert!(
                parsed
                    .properties
                    .iter()
                    .any(|p| p.primary && p.key == "owner" && p.value == "Ada"),
                "{out}"
            );
            assert_eq!(logbook_hidden(&out, org), drawer);
        }
    }

    #[test]
    fn gh741_logbook_canonical_restoration_checks_both_property_groups() {
        let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
        let raw = format!("DOING x\ntine.quote:: selected words\n{drawer}\ntine.author:: Ada");
        let out = set_text(&raw, false, "> quoted").unwrap();
        let parsed = block_regions::parse(&out, false);
        for (key, value) in [("tine.quote", "selected words"), ("tine.author", "Ada")] {
            assert!(
                parsed
                    .properties
                    .iter()
                    .any(|p| p.primary && p.key == key && p.value == value),
                "{key}: {out}"
            );
        }
        assert_eq!(logbook_hidden(&out, false), drawer);
    }

    #[test]
    fn gh741_logbook_supplied_titleless_drawer_keeps_hidden_identity() {
        let id = "11111111-1111-4111-8111-111111111111";
        let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
        for org in [false, true] {
            let props = if org {
                format!(":PROPERTIES:\n:id: {id}\n:END:")
            } else {
                format!("id:: {id}")
            };
            let out = set_text(&format!("plain\n{props}"), org, drawer).unwrap();
            assert_eq!(block_regions::parse(&out, org).id.unwrap().value, id);
            assert_eq!(logbook_hidden(&out, org), drawer);
        }
    }

    #[test]
    fn gh741_logbook_hidden_roundtrip_and_content_wins() {
        let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]  \n:END:";
        for org in [false, true] {
            for raw in [drawer.to_string(), format!("DOING x\n{drawer}\nBody")] {
                let t = split(&raw, org, &HidePolicy::Builtin);
                assert!(!t.visible.contains(":LOGBOOK:"));
                assert_eq!(join(&t.visible, &t.hidden, org).unwrap(), raw);
                assert_eq!(
                    set_text(&raw, org, &t.visible.replace("x", "new")).unwrap(),
                    raw.replace("x", "new")
                );
                let replacement = "DOING new\n:LOGBOOK:\nCLOCK: [2026-10-22 Thu 09:00:00]\n:END:";
                assert_eq!(set_text(&raw, org, replacement).unwrap(), replacement);
                let pasted = "DOING new\nBody\n:LOGBOOK:\nCLOCK: [2026-10-22 Thu 09:00:00]\n:END:";
                assert_eq!(
                    set_text(&raw, org, pasted).unwrap(),
                    format!("{replacement}\nBody")
                );
            }
            let fence = if org {
                "#+BEGIN_SRC text\n:LOGBOOK:\nCLOCK: literal\n:END:\n#+END_SRC"
            } else {
                "```\n:LOGBOOK:\nCLOCK: literal\n:END:\n```"
            };
            assert_eq!(split(fence, org, &HidePolicy::Builtin).visible, fence);
        }
    }

    #[test]
    fn gh741_logbook_planning_properties_and_crlf_keep_bytes() {
        for (org, raw) in [
            (false, "DOING x\nSCHEDULED: <2026-10-21 Wed>\nowner:: Ada\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]  \n:END:\nBody"),
            (false, "DOING x\nid:: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:\nBody"),
            (true, "DOING x\n:PROPERTIES:\n:owner: Ada\n:id: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b\n:END:\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:\nBody"),
            (false, "DOING x\r\n:LOGBOOK:\r\nCLOCK: [2026-10-21 Wed 08:54:45]  \r\n:END:\r\nBody"),
            (false, "DOING x\ncollapsed:: true\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:\nDEADLINE: <2026-10-22 Thu>"),
        ] {
            let text = split(raw, org, &HidePolicy::Builtin).visible.replace("x", "new");
            assert_eq!(set_text(raw, org, &text).unwrap(), raw.replacen("x", "new", 1));
        }
    }

    #[test]
    fn gh741_logbook_titleless_and_unicode_edits() {
        for org in [false, true] {
            let drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
            assert_eq!(
                set_text(drawer, org, "new").unwrap(),
                format!("new\n{drawer}")
            );
            for (before, after) in [("é🙂", "ô🙂"), ("é🙂", "é🙃"), ("plain", "é🙂")]
            {
                let raw = format!("DOING {before}\n{drawer}\nBody");
                assert_eq!(
                    set_text(&raw, org, &format!("DOING {after}\nBody")).unwrap(),
                    format!("DOING {after}\n{drawer}\nBody")
                );
            }
        }
    }

    #[test]
    fn gh741_logbook_survives_replacing_text_with_literal_containers() {
        for org in [false, true] {
            let raw = "DOING x\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
            let text = if org {
                "#+BEGIN_SRC text\n:LOGBOOK:\nCLOCK: literal\n:END:\n#+END_SRC"
            } else {
                "```\n:LOGBOOK:\nCLOCK: literal\n:END:\n```"
            };
            let edited = set_text(raw, org, text).unwrap();
            assert!(block_regions::parse(&edited, org)
                .drawers
                .iter()
                .any(|d| d.name.eq_ignore_ascii_case("LOGBOOK")));
            assert_eq!(split(&edited, org, &HidePolicy::Builtin).visible, text);
        }
        let raw = "DOING x\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
        let edited = set_text(raw, false, "> quoted\n> continuation").unwrap();
        assert!(block_regions::parse(&edited, false)
            .drawers
            .iter()
            .any(|d| d.name.eq_ignore_ascii_case("LOGBOOK")));
        assert_eq!(
            split(&edited, false, &HidePolicy::Builtin).visible,
            "> quoted\n> continuation"
        );
    }

    fn roundtrip(raw: &str, is_org: bool) {
        let t = split(raw, is_org, &HidePolicy::Builtin);
        assert_eq!(join(&t.visible, &t.hidden, is_org).unwrap(), raw, "{raw:?}");
    }

    /// GH #721 follow-up F3: hidden rows rejoined to a block that ends in a quote go
    /// before the quote (where the parser accepts them), never after it, where the
    /// quote swallows them as lazy lines. Same placement as the window's `joinProps`.
    #[test]
    fn hidden_rows_rejoin_before_a_final_quote() {
        for (raw, text, expected) in [
            ("collapsed:: true\n> q", "> q2", "collapsed:: true\n> q2"),
            (
                "Title\ncollapsed:: true\n> q",
                "T2\n> q",
                "T2\ncollapsed:: true\n> q",
            ),
            (
                "collapsed:: true\n> [!TIP]\n> helpful",
                "> [!TIP]\n> more",
                "collapsed:: true\n> [!TIP]\n> more",
            ),
            ("collapsed:: true\r\n> q", "> q2", "collapsed:: true\n> q2"),
            // Not a trailing quote: below the body, as before.
            ("collapsed:: true\nbody", "body2", "collapsed:: true\nbody2"),
            (
                "collapsed:: true\na > b",
                "a > c",
                "collapsed:: true\na > c",
            ),
        ] {
            let out = set_text(raw, false, text).unwrap();
            assert_eq!(out.replace("\r\n", "\n"), expected, "{raw:?}");
            assert!(tine_outline_facet_collapsed(&out), "{out:?}");
        }
    }
    fn tine_outline_facet_collapsed(raw: &str) -> bool {
        crate::BlockText::titled(raw, crate::Format::Markdown)
            .tree()
            .iter()
            .any(|b| {
                matches!(b, lsdoc::ast::Block::Properties { props, .. }
                if props.iter().any(|p| p.0 == "collapsed" && p.1 == "true"))
            })
    }

    /// A block with its own visible property group keeps one group: the hidden
    /// lines join its end, never below the body
    /// as a second group that OG ignores (REG-HIDDEN-PROPS-STAY-IN-THE-GROUP).
    #[test]
    fn hidden_rows_rejoin_the_visible_property_group() {
        let id = "id:: 650e8400-e29b-41d4-a716-446655440000";
        for (raw, edit, expected) in [
            (
                format!("Title\n{id}\nowner:: Ada\nbody line"),
                ("Title", "Title X"),
                format!("Title X\nowner:: Ada\n{id}\nbody line"),
            ),
            (
                format!("Title\ncollapsed:: true\n{id}\nowner:: Ada\nbody"),
                ("body", "body 2"),
                format!("Title\nowner:: Ada\ncollapsed:: true\n{id}\nbody 2"),
            ),
            // A page-properties block: the group is the whole text.
            (
                format!("{id}\ntags:: a\nalias:: b"),
                ("alias:: b", "alias:: c"),
                format!("tags:: a\nalias:: c\n{id}"),
            ),
            // A group before a final quote: hidden lines stay in the group.
            (
                format!("Title\n{id}\nowner:: Ada\nbody\n> quote"),
                ("body", "body 2"),
                format!("Title\nowner:: Ada\n{id}\nbody 2\n> quote"),
            ),
            // CRLF: the moved-in line keeps the block's line ending.
            (
                format!("Title\r\nowner:: Ada\r\nbody\r\n{id}"),
                ("body", "body 2"),
                format!("Title\r\nowner:: Ada\r\n{id}\r\nbody 2"),
            ),
            // A block an earlier edit split into two groups is repaired to one.
            (
                format!("Title\nowner:: Ada\nbody\n{id}"),
                ("body", "body 2"),
                format!("Title\nowner:: Ada\n{id}\nbody 2"),
            ),
        ] {
            let t = split(&raw, false, &HidePolicy::Builtin);
            let visible = t.visible.replacen(edit.0, edit.1, 1);
            let out = join(&visible, &t.hidden, false).unwrap();
            assert_eq!(out, expected, "{raw:?}");
            assert_eq!(
                join_with(&visible, &t.hidden, false, &BlockRegions::default()).unwrap(),
                out
            );
            let groups = crate::BlockText::titled(&out, crate::Format::Markdown)
                .tree()
                .iter()
                .filter(|b| matches!(b, lsdoc::ast::Block::Properties { .. }))
                .count();
            assert_eq!(groups, 1, "{out:?}");
        }
    }

    #[test]
    fn set_text_keeps_hidden_properties_and_takes_the_text() {
        let md = "TODO old\nid:: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b\ncolor:: red";
        assert_eq!(
            set_text(md, false, "DONE new\ncolor:: blue").unwrap(),
            "DONE new\nid:: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b\ncolor:: blue"
        );
        let org = "* old\n:PROPERTIES:\n:id: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b\n:END:";
        let set = set_text(org, true, "new").unwrap();
        assert!(set.starts_with("new"), "{set:?}");
        assert!(
            set.contains(":id: 6512bd43-d9ca-4c95-b0b4-1c2d3e4f5a6b"),
            "{set:?}"
        );
        assert_eq!(set_text("plain", false, "other").unwrap(), "other");
    }

    #[test]
    fn ordinary_metadata_stays_visible_and_body_edits_preserve_bytes() {
        for (is_org, raw) in [
            (false, "The obstacle is the way.\nauthor:: Marcus Aurelius  \t\nquote-suffix:: after  "),
            (true, "The obstacle is the way.\n:PROPERTIES:\n:author: Marcus Aurelius  \t\n:quote-suffix: after  \n:END:"),
            // A user's own `quote::` is not a comment (Discussion #825).
            (false, "Book notes\nquote:: The obstacle is the way.\nauthor:: Marcus Aurelius"),
            (true, "Book notes\n:PROPERTIES:\n:quote: The obstacle is the way.\n:author: Marcus Aurelius\n:END:"),
        ] {
            let t = split(raw, is_org, &HidePolicy::Builtin);
            assert_eq!(t.visible, raw);
            assert_eq!(t.hidden, "");
            let edited = raw.replacen("The obstacle", "An obstacle", 1);
            assert_eq!(set_text(raw, is_org, &edited).unwrap(), edited);
        }
    }

    #[test]
    fn key_queries_and_projection_share_the_own_quote_discriminator() {
        for (is_org, raw, comment) in [
            (false, "Body\ntine.author:: Ada\ntine.quote-suffix:: after", false),
            (
                false,
                "Body\ntine.QuOtE:: \ntine.author:: Ada\ntine.quote-suffix:: after",
                true,
            ),
            (
                true,
                "Body\n:PROPERTIES:\n:tine.author: Ada\n:tine.quote-suffix: after\n:END:",
                false,
            ),
            (
                true,
                "Body\n:PROPERTIES:\n:tine.QuOtE: \n:tine.author: Ada\n:tine.quote-suffix: after\n:END:",
                true,
            ),
            (
                false,
                "Body\ntine.author:: Ada\n```\ntine.quote:: literal\n```",
                false,
            ),
        ] {
            let regions = block_regions::parse(raw, is_org);
            for hide in [HidePolicy::Builtin, HidePolicy::SheetCell] {
                // A sheet cell hides every `tine.*` key, comment or not
                // (D-20261102-PNS made the comment keys `tine.*`).
                let comment_or_cell = comment || matches!(hide, HidePolicy::SheetCell);
                let t = split_with(raw, is_org, &regions, &hide);
                for key in COMMENT_HIDDEN {
                    assert_eq!(
                        hide.hides(key, &regions),
                        key == AUTHOR || comment_or_cell,
                        "{raw:?}: {key}"
                    );
                    assert_eq!(
                        hide.hides_properties(
                            key,
                            regions
                                .properties
                                .iter()
                                .filter(|p| p.primary)
                                .map(|p| (p.key.as_str(), p.value.as_str()))
                        ),
                        key == AUTHOR || comment_or_cell,
                    );
                }
                assert!(t.hidden.contains("author"));
                assert!(!t.visible.contains("author"));
                for key in HIDDEN_BUILT_IN_PROPERTY_KEYS {
                    assert!(hide.hides(key, &regions));
                }
            }
        }
    }

    #[test]
    fn comment_metadata_is_hidden_and_survives_body_edits_byte_exact() {
        for (is_org, raw, hidden) in [
            (false, "My view\ntine.QuOtE:: selected words  \ntine.quote-prefix:: before\ntine.quote-suffix:: after\ntine.author:: Ada Test\ncollapsed:: false", "tine.QuOtE:: selected words  \ntine.quote-prefix:: before\ntine.quote-suffix:: after\ntine.author:: Ada Test\ncollapsed:: false"),
            (true, "My view\n:PROPERTIES:\n:tine.QuOtE: selected words  \n:tine.quote-prefix: before\n:tine.quote-suffix: after\n:tine.author: Ada Test\n:collapsed: false\n:END:", ":tine.QuOtE: selected words  \n:tine.quote-prefix: before\n:tine.quote-suffix: after\n:tine.author: Ada Test\n:collapsed: false"),
        ] {
            let t = split(raw, is_org, &HidePolicy::Builtin);
            assert_eq!(t.visible, "My view", "{raw:?}");
            assert_eq!(t.hidden, hidden);
            let edited = set_text(raw, is_org, "My revised view").unwrap();
            assert_eq!(split(&edited, is_org, &HidePolicy::Builtin).hidden, hidden);
            assert_eq!(edited, raw.replacen("My view", "My revised view", 1));
        }
    }

    #[test]
    fn handwritten_comment_properties_remain_accepted_content_on_save() {
        for (is_org, typed) in [
            (
                false,
                "My view\ntine.quote:: selected words\ntine.author:: Ada",
            ),
            (
                true,
                "My view\n:PROPERTIES:\n:tine.quote: selected words\n:tine.author: Ada\n:END:",
            ),
        ] {
            // Typing metadata by hand saves the entered bytes, just as before;
            // the next editor session projects those accepted properties out.
            assert_eq!(set_text("old", is_org, typed).unwrap(), typed);
            let regions = block_regions::parse(typed, is_org);
            assert!(regions
                .properties
                .iter()
                .any(|p| p.key == "tine.quote" && p.value == "selected words"));
        }
        let fenced = "```\ntine.quote:: literal words\ntine.author:: example\n```";
        assert_eq!(split(fenced, false, &HidePolicy::Builtin).visible, fenced);
    }

    #[test]
    fn markdown_hides_the_builtins_and_keeps_fenced_lookalikes() {
        let raw = "text\nid:: 650e8400-e29b-41d4-a716-446655440000\ncollapsed:: true";
        let t = split(raw, false, &HidePolicy::Builtin);
        assert_eq!(t.visible, "text");
        assert_eq!(
            t.hidden,
            "id:: 650e8400-e29b-41d4-a716-446655440000\ncollapsed:: true"
        );
        roundtrip(raw, false);
        let fenced = "```\nid:: x\n```";
        assert_eq!(split(fenced, false, &HidePolicy::Builtin).visible, fenced);
        let user = "text\nowner:: me";
        assert_eq!(split(user, false, &HidePolicy::Builtin).visible, user);
    }

    #[test]
    fn org_drops_an_all_hidden_drawer_and_rebuilds_it() {
        let raw = "title\n:PROPERTIES:\n:id: 650e8400-e29b-41d4-a716-446655440000\n:END:\nbody";
        let t = split(raw, true, &HidePolicy::Builtin);
        assert_eq!(t.visible, "title\nbody");
        assert_eq!(t.hidden, ":id: 650e8400-e29b-41d4-a716-446655440000");
        roundtrip(raw, true);
    }

    #[test]
    fn offsets_round_trip_through_visible_lines() {
        let raw = "ab\nid:: 650e8400-e29b-41d4-a716-446655440000\ncd";
        let regions = block_regions::parse(raw, false);
        let p = HidePolicy::Builtin;
        assert_eq!(split_with(raw, false, &regions, &p).visible, "ab\ncd");
        for v in 0..=5 {
            let r = visible_to_raw_with(raw, false, &regions, &p, v);
            assert_eq!(raw_to_visible_with(raw, false, &regions, &p, r), v);
        }
        // Inside the hidden line: where the line would have been.
        assert_eq!(raw_to_visible_with(raw, false, &regions, &p, 6), 2);
    }

    #[test]
    fn utf16_offsets_convert_at_character_boundaries() {
        let s = "a😀b";
        assert_eq!(utf16_to_byte(s, 1), 1);
        assert_eq!(utf16_to_byte(s, 3), 5);
        assert_eq!(byte_to_utf16(s, 5), 3);
        assert!(js_blank(" \u{FEFF}\n"));
        assert!(!js_blank("\u{85}"));
    }

    #[test]
    fn translated_strips_one_leading_bom_from_logbook_drawers_across_formats() {
        let md = "\u{feff}:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:\nstatus:: Open";
        let to_org = Pasted::read(md, false)
            .unwrap()
            .translated(true, false)
            .unwrap();
        assert_eq!(
            to_org,
            ":PROPERTIES:\n:status: Open\n:END:\n:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:"
        );
        let md_cr = "\u{feff}:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:\nstatus:: Open\r";
        assert_eq!(
            Pasted::read(md_cr, false)
                .unwrap()
                .translated(true, false)
                .unwrap(),
            "status:: Open\r\n:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:"
        );
        let md_body = "\u{feff}:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:\nBody\nstatus:: Open";
        assert_eq!(
            Pasted::read(md_body, false)
                .unwrap()
                .translated(true, false)
                .unwrap(),
            "Body\n:PROPERTIES:\n:status: Open\n:END:\n:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:"
        );
        let org_body = "\u{feff}:LOGBOOK:\r\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\r\n:END:\r\nBody";
        assert_eq!(
            Pasted::read(org_body, true)
                .unwrap()
                .translated(false, false)
                .unwrap(),
            "Body\n:LOGBOOK:\r\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\r\n:END:"
        );
        let lone = "\u{feff}:LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:";
        assert_eq!(
            Pasted::read(lone, false)
                .unwrap()
                .translated(true, false)
                .unwrap(),
            ":LOGBOOK:\nCLOCK: [2026-01-01 Thu 10:00]--[2026-01-01 Thu 10:05] =>  0:05\n:END:"
        );
    }

    #[test]
    fn an_id_row_the_editor_hides_is_no_longer_being_typed() {
        for (is_org, source) in [
            (false, "title\nid:: a"),
            (true, "title\n:PROPERTIES:\n:id: a\n:END:"),
        ] {
            let hide = HidePolicy::Builtin;
            let hidden = split(source, is_org, &hide).hidden;
            let typed = source.replace('a', "b");
            let joined = join_session(&typed, &hidden, is_org, source, &hide, false, true);
            assert_eq!(joined, Err("identity-change".into()), "{source}");
            // While the row is in the editor, typing on in it stays open.
            let joined = join_session(&typed, "", is_org, source, &hide, false, true).unwrap();
            assert_eq!((joined.0, joined.3), (typed, true));
        }
    }

    #[test]
    fn join_session_replaces_history_canonically_without_resurrection_or_layout_jump() {
        let id = "11111111-1111-4111-8111-111111111111";
        let old = ":LOGBOOK:\nCLOCK: [2026-10-20 Tue 08:00:00]\n:END:";
        let new = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 09:00:00]\n:END:";
        let third = ":LOGBOOK:\nCLOCK: [2026-10-22 Thu 10:00:00]\n:END:";

        for is_org in [false, true] {
            let props = if is_org {
                format!(":PROPERTIES:\n:id: {id}\n:END:")
            } else {
                format!("id:: {id}")
            };
            let raw0 = format!("DOING x\n{props}\n{old}");
            let s0 = split(&raw0, is_org, &HidePolicy::Builtin);
            assert!(s0.hidden.contains("2026-10-20"));

            // Keystroke 1: typed drawer after body -> canonical M2 layout, replaced=true.
            let vis1 = format!("DOING x\nbody\n{new}");
            let (raw1, rep1, typed1, a1) = join_session(
                &vis1,
                &s0.hidden,
                is_org,
                &raw0,
                &HidePolicy::Builtin,
                false,
                false,
            )
            .unwrap();
            assert_eq!(raw1, format!("DOING x\n{props}\n{new}\nbody"));
            assert!(rep1);
            assert!(typed1);
            assert!(!a1);

            // Keystroke 2: body edit with stale hidden still containing old LOGBOOK stays canonical.
            let vis2 = format!("DOING x\nbody2\n{new}");
            let (raw2, rep2, typed2, a2) = join_session(
                &vis2,
                &s0.hidden,
                is_org,
                &raw1,
                &HidePolicy::Builtin,
                rep1,
                a1,
            )
            .unwrap();
            assert_eq!(raw2, format!("DOING x\n{props}\n{new}\nbody2"));
            assert!(rep2);
            assert!(typed2);
            assert!(!a2);

            // Keystroke 3: breaking `:END:` with stale hidden neither resurrects old clock nor duplicates new.
            let vis3 = format!("{vis1} suffix");
            let (raw3, rep3, typed3, a3) = join_session(
                &vis3,
                &s0.hidden,
                is_org,
                &raw2,
                &HidePolicy::Builtin,
                rep2,
                a2,
            )
            .unwrap();
            assert!(!raw3.contains("2026-10-20"));
            assert_eq!(raw3.matches("2026-10-21").count(), 1);
            assert!(raw3.contains(id));
            assert!(rep3);
            assert!(!typed3);
            assert!(!a3);

            // Keystroke 4: restoring `:END:` roundtrips canonically.
            let s3 = split(&raw3, is_org, &HidePolicy::Builtin);
            let (raw4, rep4, typed4, a4) = join_session(
                &vis1,
                &s3.hidden,
                is_org,
                &raw3,
                &HidePolicy::Builtin,
                rep3,
                a3,
            )
            .unwrap();
            assert_eq!(raw4, raw1);
            assert!(rep4);
            assert!(typed4);
            assert!(!a4);

            // Keystroke 5: two drawers merge canonically into one drawer.
            let vis5 = format!("DOING x\nbody\n{new}\n{third}");
            let (raw5, _, _, _) = join_session(
                &vis5,
                &s0.hidden,
                is_org,
                &raw4,
                &HidePolicy::Builtin,
                rep4,
                a4,
            )
            .unwrap();
            assert_eq!(
                raw5,
                format!("DOING x\n{props}\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 09:00:00]\nCLOCK: [2026-10-22 Thu 10:00:00]\n:END:\nbody")
            );

            // Paste-identical-drawer (`next === raw`) then break `:END:` with stale hidden: no duplication.
            let vis_same = format!("DOING x\n{old}");
            let (same1, same_rep, _, same_a) = join_session(
                &vis_same,
                &s0.hidden,
                is_org,
                &raw0,
                &HidePolicy::Builtin,
                false,
                false,
            )
            .unwrap();
            assert_eq!(same1, raw0);
            assert!(same_rep);
            let (same2, _, _, _) = join_session(
                &format!("{vis_same} suffix"),
                &s0.hidden,
                is_org,
                &same1,
                &HidePolicy::Builtin,
                same_rep,
                same_a,
            )
            .unwrap();
            assert_eq!(same2.matches("2026-10-20").count(), 1);

            // Block WITHOUT prior LOGBOOK keeps non-M2 typed layout (`replaced = false`).
            let no_prior = format!("DOING x\n{props}");
            let sn = split(&no_prior, is_org, &HidePolicy::Builtin);
            let (rawn, repn, typedn, _) = join_session(
                &vis1,
                &sn.hidden,
                is_org,
                &no_prior,
                &HidePolicy::Builtin,
                false,
                false,
            )
            .unwrap();
            assert!(!repn);
            assert!(typedn);
            assert!(rawn.find("body").unwrap() < rawn.find(":LOGBOOK:").unwrap());

            // Fenced literal `:LOGBOOK:` retains hidden history.
            let fenced = format!("DOING x\n```\n{new}\n```");
            let (rawf, repf, typedf, _) = join_session(
                &fenced,
                &s0.hidden,
                is_org,
                &raw0,
                &HidePolicy::Builtin,
                false,
                false,
            )
            .unwrap();
            assert!(!repf);
            assert!(!typedf);
            assert!(rawf.contains("2026-10-20"));
        }
    }

    #[test]
    fn join_session_allows_incremental_new_id_and_protects_preexisting_rows() {
        let u = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
        for (is_org, initial, steps) in [
            (
                false,
                "one",
                vec![
                    "one\nid:: ".to_string(),
                    "one\nid:: 6".to_string(),
                    format!("one\nid:: {u}"),
                ],
            ),
            (
                false,
                "one",
                vec![
                    "one\nID:: ".to_string(),
                    "one\nID:: 6".to_string(),
                    format!("one\nID:: {u}"),
                ],
            ),
            (
                false,
                "one",
                vec![
                    "one\nid:: 6512".to_string(),
                    "one\nid:: 6512b".to_string(),
                    format!("one\nid:: {u}"),
                ],
            ),
            (
                false,
                "one",
                vec![
                    "one\n:PROPERTIES:\n:id:\n:END:".to_string(),
                    "one\n:PROPERTIES:\n:id: 6\n:END:".to_string(),
                    format!("one\n:PROPERTIES:\n:id: {u}\n:END:"),
                ],
            ),
            (
                true,
                "one",
                vec![
                    "one\n:PROPERTIES:\n:id:\n:END:".to_string(),
                    "one\n:PROPERTIES:\n:id: 6\n:END:".to_string(),
                    format!("one\n:PROPERTIES:\n:id: {u}\n:END:"),
                ],
            ),
            (
                false,
                "one\ncollapsed:: true",
                vec![
                    "one\nid:: ".to_string(),
                    "one\nid:: 6".to_string(),
                    format!("one\nid:: {u}"),
                ],
            ),
        ] {
            let s0 = split(initial, is_org, &HidePolicy::Builtin);
            let mut raw = initial.to_string();
            let mut rep = false;
            let mut assigning = false;
            for vis in steps {
                let (next, next_rep, _, next_assigning) = join_session(
                    &vis,
                    &s0.hidden,
                    is_org,
                    &raw,
                    &HidePolicy::Builtin,
                    rep,
                    assigning,
                )
                .unwrap();
                raw = next;
                rep = next_rep;
                assigning = next_assigning;
                assert!(assigning);
            }
            assert!(raw.contains(u), "{raw:?}");
            // New session (assigning = false) protects the now-existing id.
            let s1 = split(&raw, is_org, &HidePolicy::Builtin);
            let replaced = if is_org {
                "one\n:PROPERTIES:\n:id: 750e8400-e29b-41d4-a716-446655440000\n:END:"
            } else {
                "one\nid:: 750e8400-e29b-41d4-a716-446655440000"
            };
            let err = join_session(
                replaced,
                &s1.hidden,
                is_org,
                &raw,
                &HidePolicy::Builtin,
                false,
                false,
            );
            assert_eq!(err.err().as_deref(), Some("identity-change"));
        }
        // A pre-existing blank row is still protected when the edit begins.
        let err = join_session(
            "one\nid:: 6",
            "",
            false,
            "one\nid:: ",
            &HidePolicy::Builtin,
            false,
            false,
        );
        assert_eq!(err.err().as_deref(), Some("identity-change"));
    }

    #[test]
    fn absorb_unreferenced_markdown_drawer_does_not_rebind_survivor_id() {
        let u = "6512bd43-d9ca-4e3b-9f7a-1a2b3c4d5e6f";
        let v = "750e8400-e29b-41d4-a716-446655440000";
        let survivor = format!("prev\nid:: {u}");
        let absorbed = format!("next\n:PROPERTIES:\n:id: {v}\n:END:");
        let res = absorb(
            &survivor,
            &absorbed,
            false,
            &HidePolicy::Builtin,
            false,
            true,
        );
        assert_eq!(res.err(), Some(Refusal::ReferencedIdentity));
    }

    /// Each half's clocks survive a join, and the survivor's running clock is
    /// still the one a later stop closes.
    #[test]
    fn a_join_keeps_both_clock_histories_and_the_running_clock_last() {
        let done = "CLOCK: [2026-12-22 Tue 10:00:00]--[2026-12-22 Tue 10:05:00] =>  00:05:00";
        let open = "CLOCK: [2026-12-22 Tue 09:00:00]";
        let task = |text: &str, clock: &str| format!("{text}\n:LOGBOOK:\n{clock}\n:END:");
        for org in [false, true] {
            let join = |a: &str, b: &str| {
                absorb(a, b, org, &HidePolicy::Builtin, false, false)
                    .unwrap()
                    .raw
            };
            assert_eq!(join("a", &task("DONE b", done)), task("aDONE b", done));
            assert_eq!(join("", &task("DOING b", open)), task("DOING b", open));
            let both = join(&task("DOING a", open), &task("DONE b", done));
            assert_eq!(both, task("DOING aDONE b", &format!("{done}\n{open}")));
            let regions = block_regions::parse(&both, org);
            let last = regions.drawers[0].clocks.last().unwrap();
            assert_eq!(last.slice(&both).trim_end(), open);
            // The join frees a drawer that the absorbed block's quote held.
            let quoted = absorb(
                &task("DOING a", open),
                &task("> b", done),
                org,
                &HidePolicy::Builtin,
                false,
                false,
            )
            .unwrap();
            assert_eq!(quoted.raw, task("DOING a> b", &format!("{done}\n{open}")));
            assert_eq!(quoted.end, "DOING a> b".len());
        }
    }
}
