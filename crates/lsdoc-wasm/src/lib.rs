//! WASM entry point for Tine's in-browser block parser.
//!
//! The frontend renders block bodies from lsdoc's AST. To parse synchronously
//! (no Tauri IPC, no fallback flash), `lsdoc` is compiled to WebAssembly and the
//! AST is shipped to JS as a JSON string — the SAME `serde_json` encoding the IPC
//! path used, which `src/render/ast.ts` already mirrors 1:1.

use wasm_bindgen::prelude::*;
mod name_index;

// Panic = abort, so a Rust panic is a bare wasm `unreachable` trap whose message is
// otherwise lost (the og "Unreachable code should not be executed (evaluating
// 'page_header_json')" report carried no cause). The hook runs BEFORE the abort: it
// logs the message to the console and keeps the latest one for `last_panic`, which the
// glue (scripts/build-wasm.mjs) reads when it recovers from a trap. Only the location and a
// literal message are kept (I-5: no page text in logs). The hook itself must never panic
// (that would be a second abort inside the abort): it uses `try_borrow_mut` and formats
// into a fresh String.
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

thread_local! {
    static LAST_PANIC: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

#[wasm_bindgen(start)]
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        // I-5: keep the location and only a fixed literal message (wasm_panic_report.rs).
        let place = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let message = tine_base::wasm_panic_report::panic_report(&place, info.payload());
        LAST_PANIC.with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut() {
                *slot = message.clone();
            }
        });
        console_error(&message);
    }));
}

/// The message of the most recent panic in this instance ("" if none). A trapped
/// instance still answers small calls; the glue reads this before reinstantiating.
#[wasm_bindgen]
pub fn last_panic() -> String {
    LAST_PANIC.with(|slot| slot.try_borrow().map(|s| s.clone()).unwrap_or_default())
}

/// `value` as JSON text. Every type sent to the window serializes.
fn json(value: &(impl serde::Serialize + ?Sized)) -> String {
    serde_json::to_string(value).unwrap()
}

/// An error as the exception the window catches.
fn refusal(error: impl ToString) -> JsValue {
    JsValue::from_str(&error.to_string())
}

/// Native page-name key: O(name bytes), no I/O; Rust trim/lowercase/slashes/NFC.
#[wasm_bindgen]
pub fn page_identity_key(name: &str) -> String {
    tine_names::page_key(name).into_string()
}

/// Native group-field grammar: O(value bytes), no I/O; invalid tokens return null.
#[wasm_bindgen]
pub fn canonical_group_field(value: &str) -> Option<String> {
    tine_query::view::canonical_group_token(value).map(str::to_owned)
}

/// The colour declarations each note `style` keeps in rendered output ("" if
/// none): the export sanitizer's rule, so app and export agree. One call per
/// sanitized fragment: `values` concatenated with their UTF-16 `lengths` in;
/// the kept declarations concatenated out, their UTF-16 lengths written to
/// `kept_lengths` (the same count as `lengths`). O(total bytes).
#[wasm_bindgen]
pub fn color_only_styles(values: &str, lengths: &[u32], kept_lengths: &mut [u32]) -> String {
    let (kept, counts) = tine_names::html_sanitize::color_only_styles(values, lengths);
    for (slot, count) in kept_lengths.iter_mut().zip(counts) {
        *slot = count;
    }
    kept
}

/// The native file-format answer, including mixed-case Org extensions.
#[wasm_bindgen]
pub fn page_file_format(path: &str) -> String {
    tine_base::format::Format::from_path(std::path::Path::new(path))
        .ext()
        .to_string()
}

/// Split already-parsed linkable property values with the native separator.
/// O(value bytes), without parsing or I/O. Empty members retain their position.
#[wasm_bindgen]
pub fn split_linkable_property(value: &str) -> Vec<String> {
    value
        .split(block_regions::is_linkable_property_separator)
        .map(str::to_owned)
        .collect()
}

/// OG property tokens, shared with native property atomization. O(value bytes).
#[wasm_bindgen]
pub fn linkable_property_names(value: &str, is_org: bool) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    tine_text::property_refs::linkable_names(value, is_org)
        .into_iter()
        .filter(|name| seen.insert(tine_names::page_key(name)))
        .collect()
}

/// The same page-property edit used by the native owner and the page form.
#[wasm_bindgen]
pub fn page_parts_with_property(
    parts_json: &str,
    is_org: bool,
    key: &str,
    value: Option<String>,
) -> Result<String, JsValue> {
    let parts: Vec<String> = serde_json::from_str(parts_json).map_err(refusal)?;
    let next = tine_text::block_regions::set_page_properties(&parts, is_org, key, value.as_deref())
        .map_err(|e| JsValue::from_str(&e))?;
    Ok(json(&next))
}

/// The alias spellings a page declares (census Q7): the store's own answer,
/// `tine_text::page_header::page_alias_spellings` (the pre-block, else a
/// properties-only first root; keys `alias`/`aliases`; quoted values skipped;
/// one spelling per page identity). The page header's alias list shows this.
/// O(header bytes).
#[wasm_bindgen]
pub fn page_alias_spellings(
    pre_block: Option<String>,
    first_root: Option<String>,
    is_org: bool,
) -> Vec<String> {
    tine_text::page_header::page_alias_spellings(
        pre_block.as_deref(),
        first_root.as_deref(),
        is_org,
    )
}

/// Every page name one block's source references, in source order (may
/// repeat): the reference evidence's own walk (`reference_evidence/walk.rs`)
/// over the same block parse, under the default parse config. O(block bytes)
/// plus one inline parse per property value or macro argument; no I/O.
#[wasm_bindgen]
pub fn block_reference_names(raw: &str, is_org: bool) -> Vec<String> {
    let text = BlockText::titled(raw, text_format(is_org));
    let regions = block_regions::from_blocks(raw, is_org, &text);
    tine_text::reference_evidence::project_with_config(
        raw,
        is_org,
        &text,
        &regions,
        tine_config::ParseConfig::default_ref(),
    )
    .explicit
    .into_iter()
    .map(|reference| reference.name)
    .collect()
}

/// OG built-ins excluded from default query-table property columns.
#[wasm_bindgen]
pub fn is_og_built_in_property(key: &str) -> bool {
    tine_text::property_keys::is_og_built_in_property_key(key)
}

/// Whether All pages leaves this name out (a UUID, a drawing, an OG built-in
/// page; I-12: the one answerer, `tine_text::reference_evidence::hidden_from_all_pages`, shared
/// with tine-index).
#[wasm_bindgen]
pub fn hidden_from_all_pages(name: &str) -> bool {
    tine_text::reference_evidence::hidden_from_all_pages(name)
}

/// The prose of a page preamble after its page header, as UTF-8 byte
/// offsets, and the header text left without it: `[start, end, header]`, or
/// `null` (I-12: the one answerer, `page_preamble::preamble_split`, whose
/// range the store's reference answer reads too).
#[wasm_bindgen]
pub fn page_preamble_content_json(raw: &str, is_org: bool) -> String {
    json(&tine_text::page_preamble::preamble_split(raw, is_org).map(|(r, h)| (r.0, r.1, h)))
}

/// Opening text's pieces `[[is group, text], ...]` in source order; empty body
/// text is a blank line (I-12: the one answerer, `page_preamble::opening_pieces`).
#[wasm_bindgen]
pub fn page_opening_groups_json(text: &str, is_org: bool) -> String {
    json(&tine_text::page_preamble::opening_pieces(text, is_org))
}

/// Comparison identities, then an ASCII mask string in input order. Each
/// character is `b'0'` plus the literal format bits and the fallback bits at 2–3.
#[wasm_bindgen]
pub fn fold_property_keys(keys: Vec<String>) -> Vec<String> {
    use tine_text::property_keys as property;
    let mut formats = String::with_capacity(keys.len());
    let mut identities: Vec<_> = keys
        .iter()
        .map(|key| {
            let identity = tine_base::property_key::fold_property_key(key);
            let raw = property::block_property_key_formats(key);
            let fallback = property::sheet_property_key_fallback_formats(key, &identity);
            formats.push(char::from(b'0' + raw + (fallback << 2)));
            identity
        })
        .collect();
    identities.push(formats);
    identities
}

#[wasm_bindgen]
pub fn is_render_hidden_property_identity(key: &str) -> bool {
    tine_render::render_facets::is_render_hidden_property_identity(key, &[])
}

/// Whether a block property key is hidden from rendered chips (I-12: the one
/// answerer the static export also asks). O(key bytes + hidden keys), no I/O.
#[wasm_bindgen]
pub fn is_render_hidden_prop(key: &str, user_hidden: Vec<String>, pre_block: bool) -> bool {
    if pre_block {
        tine_render::render_facets::is_render_hidden_page_prop(key, &user_hidden)
    } else {
        tine_render::render_facets::is_render_hidden_prop(key, &user_hidden)
    }
}

/// The checkbox a task marker draws: true checked, false empty, undefined none.
#[wasm_bindgen]
pub fn task_checkbox_state(marker: &str) -> Option<bool> {
    tine_render::render_facets::task_checkbox_state(marker)
}

use tine_text::block_regions;
use tine_text::editor_text;

use tine_outline::outline;
use tine_text::block_text::{self, text_format};
use tine_text::logbook;
use tine_text::{bound, BlockText};

/// Accepted single Markdown property line, using the native borrowed grammar.
/// O(line bytes), no parse or I/O; malformed input serializes as null.
#[wasm_bindgen]
pub fn property_line_json(line: &str) -> String {
    let pair = lsdoc::markdown_property_line(line).map(|(k, v)| (&line[k], &line[v]));
    json(&pair)
}

/// `[fields, icon]` of a page header: its property ownership, with parser-owned literals
/// excluded, and the `[property, value]` in force as its icon, or null. O(preamble bytes); no block wrapper or I/O.
#[wasm_bindgen]
pub fn page_regions_json(parts: Vec<String>, is_org: bool, authored: bool) -> String {
    let values = block_regions::BlockRegions::page_values(&parts, is_org, authored);
    json(&values)
}

/// Accepted marker/priority of one block with their byte spans (`block_regions::header_tokens`).
/// O(block bytes); no regions walk.
#[wasm_bindgen]
pub fn header_tokens_json(raw: &str, is_org: bool) -> String {
    json(&block_regions::header_tokens(raw, is_org))
}

/// Authored display lines from the window's already parsed source offsets.
/// The metadata pairs are UTF-8 bytes; the window header offsets are UTF-16.
/// O(block bytes and metadata ranges), no parse.
#[wasm_bindgen]
pub fn authored_body_json(
    raw: &str,
    is_org: bool,
    metadata: &[u32],
    marker_end: usize,
    priority_start: usize,
    priority_end: usize,
) -> String {
    use block_regions::Range;
    use tine_text::render::authored::{body_lines, crumb_label};
    let mut ranges: Vec<_> = metadata
        .chunks_exact(2)
        .map(|p| Range(p[0] as usize, p[1] as usize))
        .collect();
    ranges.sort_by_key(|range| range.0);
    let byte = |at| editor_text::utf16_to_byte(raw, at);
    let lines: Vec<_> = body_lines(
        raw,
        is_org,
        byte(marker_end),
        Range(byte(priority_start), byte(priority_end)),
        ranges.into_iter(),
    )
    .collect();
    let label = crumb_label(std::borrow::Cow::Borrowed(&lines[0]));
    // Where the first line stands in `raw`; none when it was put together from two parts.
    let at = (lines[0].as_ptr() as usize).wrapping_sub(raw.as_ptr() as usize);
    let at = (at < raw.len()).then_some(at);
    json(&(&lines, (label != lines[0]).then_some(label), at))
}

/// Markdown page header (the parser's page properties, whether they are the
/// whole text and its first stray line; see `block_regions::page_header`).
/// O(preamble bytes); no I/O.
#[wasm_bindgen]
pub fn page_header_json(raw: &str) -> String {
    json(&block_regions::page_header(raw))
}

/// Shared native target classification on an accepted AST link. O(target).
/// `legacy_file_names`: the graph's `:file/name-format` is legacy (GraphMeta
/// `file_name_format`); only read with `filename_candidates`.
#[wasm_bindgen]
pub fn reference_target_name(
    kind: &str,
    value: &str,
    label: &str,
    org: bool,
    filename_candidates: bool,
    legacy_file_names: bool,
) -> Option<String> {
    tine_text::page_filename::reference_target_name(
        kind,
        value,
        label,
        org,
        filename_candidates,
        legacy_file_names,
    )
}

/// What a Favorites bullet stands for (`links::favorite_row`): `[[` and the page's
/// name, `((` and the block's id, or nothing for a label. One parse of the row.
#[wasm_bindgen]
pub fn favorite_row(raw: &str, org: bool) -> String {
    tine_text::links::favorite_row(raw, org).marked()
}

/// The names a nested link accepts, `[[start byte, end byte, name], ...]` in the
/// block (`block_regions::nested_targets`). O(content and emitted names).
#[wasm_bindgen]
pub fn nested_reference_ranges(content: &str, source: &str, start: usize, end: usize) -> String {
    json(&block_regions::nested_targets(content, source, start, end))
}

/// MIME from the final case-insensitive path extension; O(path bytes), no I/O.
/// Unknown extensions return application/octet-stream. Shared with native media.
#[wasm_bindgen]
pub fn mime_from_path(path: &str) -> String {
    tine_base::media_mime::from_path(path).to_string()
}

/// Read one block's stored text into lsdoc's render tree, serialized to JSON with
/// stored positions ([`BlockText::json`]).
///
/// Mirrors `tine_text::render::parse_block` exactly: both call the same read,
/// OG-compatible parsing plus Tine's deliberate correction for line-leading
/// Markdown inline code containing `::`.
#[wasm_bindgen]
pub fn parse_block_json(raw: &str, is_org: bool) -> String {
    BlockText::titled(raw, text_format(is_org)).json()
}

/// Render one de-bulleted block body to lsdoc's CANONICAL HTML skeleton (M3 render
/// contract — `lsdoc::render_html`): structural tags + classes + `data-*` hooks, no
/// ref/asset/math/macro resolution. Re-bullets EXACTLY like `parse_block_json` so the
/// rendered AST is identical, then renders it.
///
/// NOT on the app's render path — the frontend renders the AST reactively (interactive
/// DOM, resolved refs/assets), never lsdoc's HTML string. This exists ONLY so the
/// anti-drift gate (`src/render/skeleton-drift.test.tsx`) can compare lsdoc's canonical
/// skeleton against the frontend's reactive skeleton, from the SAME wasm the app ships —
/// catching drift between the two renderers (Option C2: both conform to one skeleton).
#[wasm_bindgen]
pub fn render_block_html(raw: &str, is_org: bool) -> String {
    let rfmt = if is_org {
        lsdoc::Format::Org
    } else {
        lsdoc::Format::Md
    };
    let mut text = BlockText::titled(raw, text_format(is_org));
    if !is_org {
        // The same swallowed-row strip as the bundle the app renders (GH #721).
        block_regions::strip_swallowed_rows(raw, &mut text);
    }
    lsdoc::render_html(text.tree(), &lsdoc::RenderOpts { format: rfmt })
}

#[wasm_bindgen]
pub fn logbook_apply_marker_transition(
    raw: &str,
    is_org: bool,
    old_raw: &str,
    enabled: bool,
    with_seconds: bool,
) -> String {
    logbook::apply_edit_transition_at(
        old_raw,
        raw,
        logbook_format(is_org),
        enabled,
        with_seconds,
        now_parts(),
    )
}

#[wasm_bindgen]
pub fn logbook_info_json(raw: &str, is_org: bool) -> String {
    let (rows, seconds) = logbook::clock_info(raw, is_org);
    let rows = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "type": r.kind,
                "start": r.start,
                "end": r.end,
                "span": r.span,
            })
        })
        .collect::<Vec<_>>();
    serde_json::json!({
        "seconds": seconds,
        "summary": logbook::format_compact_duration(seconds),
        "rows": rows,
    })
    .to_string()
}

fn logbook_format(is_org: bool) -> logbook::LogbookFormat {
    if is_org {
        logbook::LogbookFormat::Org
    } else {
        logbook::LogbookFormat::Markdown
    }
}

fn now_parts() -> logbook::TimestampParts {
    let d = js_sys::Date::new_0();
    logbook::TimestampParts {
        year: d.get_full_year() as i32,
        month: d.get_month() + 1,
        day: d.get_date(),
        weekday: d.get_day(),
        hour: d.get_hours(),
        minute: d.get_minutes(),
        second: d.get_seconds(),
    }
}

/// The lsdoc git tag this wasm was built against (set by `build:wasm` via the
/// `LSDOC_TAG` env, read from tine-index's Cargo.toml — the single source of truth).
/// Surfaced to the frontend for diagnostics; the hard stale-wasm guard lives in the
/// build:wasm script (it refuses to build if this crate's pin ≠ tine-index's pin).
/// See docs/wasm-parse-plan.md §7D.
/// What removing blocks does to block references (`tine_outline::outline::removal_refs`):
/// `blocks` is a JSON array of `[raw, isOrg]`. Returns `{targets, removed_with}`.
#[wasm_bindgen]
pub fn removal_refs_json(blocks: &str, with_content: bool) -> Result<String, JsValue> {
    let blocks: Vec<(String, bool)> = serde_json::from_str(blocks).map_err(refusal)?;
    let removed: Vec<(&str, bool)> = blocks
        .iter()
        .map(|(raw, org)| (raw.as_str(), *org))
        .collect();
    let refs = tine_outline::outline::removal_refs::removal_refs(&removed, with_content);
    Ok(json(&refs))
}

#[wasm_bindgen]
pub fn lsdoc_tag() -> String {
    option_env!("LSDOC_TAG").unwrap_or("unknown").to_string()
}

#[wasm_bindgen]
pub fn parse_block_bundle_json(raw: &str, is_org: bool, untitled: bool) -> String {
    let format = text_format(is_org);
    let mut text = if untitled {
        BlockText::untitled(raw, format)
    } else {
        BlockText::titled(raw, format)
    };
    let (regions, render_planning) = block_regions::from_blocks_with_planning(raw, is_org, &text);
    let own_numbered = block_text::own_numbered(block_text::declared_properties(&text));
    if !is_org {
        block_regions::strip_swallowed_rows(raw, &mut text);
    }
    let blocks = text.tree();
    // The sole macro as its place in the tree: [top-level block, inline].
    let sole_macro = text.sole_macro_at();
    let mut bundle = format!(
        "{{\"blocks\":{},\"regions\":{},\"fold\":{},\"render_planning\":{},\"sole_macro\":{}",
        text.json(),
        json(&regions),
        json(&regions.fold_state()),
        json(&render_planning),
        json(&sole_macro),
    );
    if own_numbered {
        bundle.push_str(",\"own_numbered\":true");
    }
    block_text::push_properties(&mut bundle, &text, &regions, (raw, is_org), false);
    // Hash tags and Org headline tags are the two ways to get a tag in these runs.
    if !untitled
        && raw
            .bytes()
            .any(|byte| byte == b'#' || (is_org && byte == b':'))
    {
        let positions = text.positions();
        let start = bundle.len();
        tine_text::render::visit_visible_tags(blocks, true, |name, span| {
            bundle.push_str(if bundle.len() == start {
                ",\"visible_tags\":[["
            } else {
                ",["
            });
            let span = span.map(|span| {
                let range = positions.covers(span);
                (range.start, range.end)
            });
            bundle.push_str(&json(name));
            bundle.push(',');
            bundle.push_str(&json(&span));
            bundle.push(']');
        });
        if bundle.len() != start {
            bundle.push(']');
        }
    }
    bundle.push('}');
    bundle
}

/// What a reader of a block's drawn text needs ([`block_text::shown_json`]). O(block bytes).
#[wasm_bindgen]
pub fn shown_block_json(raw: &str, is_org: bool) -> String {
    block_text::shown_json(raw, is_org)
}

/// Own numbered-list state of one block's ordered property pairs.
#[wasm_bindgen]
pub fn own_numbered(properties: &str) -> Result<bool, JsValue> {
    let pairs: Vec<(String, String)> = serde_json::from_str(properties).map_err(refusal)?;
    Ok(block_text::own_numbered(
        pairs
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    ))
}

/// Set or clear a block's own numbered-list property.
#[wasm_bindgen]
pub fn with_own_numbered(raw: &str, is_org: bool, enabled: bool) -> Result<String, JsValue> {
    editor_text::with_own_numbered(raw, is_org, enabled)
        .map_err(|_| JsValue::from_str("Structural edit refused: block cannot be parsed"))
}
/// The window's cached regions for exactly `raw`, as the structural editors take them:
/// everything an edit reads (`src/editor/rowDoors.test.ts`). Every field is named, so a
/// new one is a decision here.
fn regions_from_js(raw: &str, regions: &JsValue) -> Result<block_regions::BlockRegions, JsValue> {
    use block_regions::{BlockRegions, Drawer, Header, Planning, Property, Range, TransientRegion};
    fn get(v: &JsValue, key: &str) -> JsValue {
        js_sys::Reflect::get(v, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
    }
    fn text(v: &JsValue, key: &str) -> String {
        get(v, key).as_string().unwrap_or_default()
    }
    fn offset(raw: &str, v: &JsValue) -> Result<usize, JsValue> {
        let at = v.as_f64().map(|at| at as usize);
        at.filter(|at| raw.is_char_boundary(*at))
            .ok_or_else(|| JsValue::from_str("Invalid region"))
    }
    fn range_of(raw: &str, v: &JsValue) -> Result<Range, JsValue> {
        let a = js_sys::Array::from(v);
        let (start, end) = (offset(raw, &a.get(0))?, offset(raw, &a.get(1))?);
        if start > end {
            return Err(JsValue::from_str("Invalid region"));
        }
        Ok(Range(start, end))
    }
    fn ranges(raw: &str, v: &JsValue, key: &str) -> Result<Vec<Range>, JsValue> {
        let items = js_sys::Array::from(&get(v, key));
        items.iter().map(|v| range_of(raw, &v)).collect()
    }
    fn property(raw: &str, p: &JsValue) -> Result<Property, JsValue> {
        let flag = |key| get(p, key).as_bool();
        Ok(Property {
            key: text(p, "key"),
            value: text(p, "value"),
            line: range_of(raw, &get(p, "line"))?,
            key_range: range_of(raw, &get(p, "key_range"))?,
            value_range: range_of(raw, &get(p, "value_range"))?,
            region: get(p, "region").as_f64().unwrap_or(0.0) as usize,
            primary: flag("primary").unwrap_or(false),
            directive: flag("directive").unwrap_or(false),
            applicable: flag("applicable").unwrap_or(true),
            sheet_field: flag("sheet_field").unwrap_or(true),
        })
    }
    let array = |key| js_sys::Array::from(&get(regions, key));
    let given = |key| Some(get(regions, key)).filter(|v| !v.is_null() && !v.is_undefined());
    let head = get(regions, "header");
    let property_regions = ranges(raw, regions, "property_regions")?;
    let swallowed = get(regions, "swallowed_region").as_f64();
    let swallowed = swallowed.map(|at| at as usize);
    // Omitted from the JSON when no region is opaque.
    let opaque = given("opaque_regions").map(|v| js_sys::Array::from(&v).to_vec());
    let opaque = opaque.unwrap_or_default();
    let properties = array("properties");
    let properties = properties.iter().map(|p| property(raw, &p));
    let mut planning = Vec::new();
    for p in array("planning").iter() {
        planning.push(Planning {
            kind: text(&p, "kind"),
            line: range_of(raw, &get(&p, "line"))?,
            timestamp: range_of(raw, &get(&p, "timestamp"))?,
            // No edit reads the parsed date.
            date: serde_json::Value::Null,
        });
    }
    let mut drawers = Vec::new();
    for d in array("drawers").iter() {
        drawers.push(Drawer {
            name: text(&d, "name"),
            range: range_of(raw, &get(&d, "range"))?,
            close: get(&d, "close").as_f64().unwrap_or(0.0) as usize,
            clocks: ranges(raw, &d, "clocks")?,
        });
    }
    let id = given("id").map(|v| property(raw, &v)).transpose()?;
    Ok(BlockRegions {
        header: Header {
            marker: get(&head, "marker").as_string(),
            priority: get(&head, "priority").as_string(),
            heading: get(&head, "heading").as_f64().map(|n| n as u32),
            // No edit reads where the marks stand.
            marker_range: None,
            priority_range: None,
        },
        literals: ranges(raw, regions, "literals")?,
        swallowed_region: TransientRegion(swallowed.filter(|at| *at < property_regions.len())),
        property_regions,
        properties: properties.collect::<Result<_, _>>()?,
        planning,
        drawers,
        id: id.map(Box::new),
        quarantined: get(regions, "quarantined").as_bool().unwrap_or(true),
        // No edit reads these two.
        literal_blocks: Vec::new(),
        open_fence: None,
        headline_end: given("headline_end").map(|v| offset(raw, &v)).transpose()?,
        opaque_regions: (opaque.iter().filter_map(JsValue::as_f64))
            .map(|at| at as usize)
            .collect(),
    })
}

#[wasm_bindgen]
pub fn edit_block_regions_json(
    raw: &str,
    is_org: bool,
    regions: &JsValue,
    request: &JsValue,
) -> Result<String, JsValue> {
    use block_regions::Edit;
    fn get(v: &JsValue, key: &str) -> JsValue {
        js_sys::Reflect::get(v, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
    }
    fn text(v: &JsValue, key: &str) -> String {
        get(v, key).as_string().unwrap_or_default()
    }
    fn optional(v: &JsValue, key: &str) -> Option<String> {
        get(v, key).as_string()
    }
    let r = regions_from_js(raw, regions)?;
    if text(request, "kind") == "reattach_properties" {
        return r
            .reattach_org_properties(raw, &text(request, "hidden"))
            .map_err(|e| JsValue::from_str(&e));
    }
    let edit = match text(request, "kind").as_str() {
        "fold" => Edit::Fold {
            value: get(request, "value").as_bool(),
        },
        "property" => Edit::Property {
            key: text(request, "key"),
            value: optional(request, "value"),
            exact: get(request, "exact").as_bool().unwrap_or(false),
        },
        "planning" => Edit::Planning {
            which: text(request, "which"),
            value: optional(request, "value"),
        },
        "strip_copy" => Edit::StripCopy {
            template: get(request, "template").as_bool().unwrap_or(false),
        },
        "visible" => Edit::Visible,
        "normalize_planning" => Edit::NormalizePlanning,
        "drawer_row" => Edit::DrawerRow {
            name: text(request, "name"),
            value: text(request, "value"),
        },
        _ => return Err(JsValue::from_str("Invalid structural operation")),
    };
    r.apply(raw, is_org, edit)
        .map_err(|e| JsValue::from_str(&e))
}

/// The editor's view of one block (outline kernel `editor_text`, twin 13):
/// `{visible, hidden}` from the window's cached regions for exactly `raw`.
/// `policy` is a kernel `HidePolicy` as JSON. O(block bytes), no parse.
#[wasm_bindgen]
pub fn editor_text_json(
    raw: &str,
    is_org: bool,
    regions: &JsValue,
    policy: &str,
) -> Result<String, JsValue> {
    let r = regions_from_js(raw, regions)?;
    let p = hide_policy(policy)?;
    Ok(json(&editor_text::split_with(raw, is_org, &r, &p)))
}

/// The editor (UTF-16) offset of raw UTF-16 offset `raw_utf16`.
#[wasm_bindgen]
pub fn editor_offset_of_raw(
    raw: &str,
    is_org: bool,
    regions: &JsValue,
    policy: &str,
    raw_utf16: usize,
) -> Result<usize, JsValue> {
    let r = regions_from_js(raw, regions)?;
    let p = hide_policy(policy)?;
    let at = editor_text::utf16_to_byte(raw, raw_utf16);
    Ok(editor_text::caret_with(raw, is_org, &r, &p, at))
}

/// The raw UTF-8 byte offset (the kernel verbs' unit) of editor offset `editor_utf16`.
#[wasm_bindgen]
pub fn raw_byte_of_editor(
    raw: &str,
    is_org: bool,
    regions: &JsValue,
    policy: &str,
    editor_utf16: usize,
) -> Result<usize, JsValue> {
    let r = regions_from_js(raw, regions)?;
    let p = hide_policy(policy)?;
    let visible = editor_text::split_with(raw, is_org, &r, &p).visible;
    Ok(editor_text::visible_to_raw_with(
        raw,
        is_org,
        &r,
        &p,
        editor_text::utf16_to_byte(&visible, editor_utf16),
    ))
}

/// Parser-boundary negative-only prefilter; true still needs drawer ownership.
#[wasm_bindgen]
pub fn block_may_have_logbook(raw: &str) -> bool {
    block_regions::may_have_logbook(raw)
}

/// Editor text plus hidden lines back to raw (`editor_text::join_with`), with
/// optional exact source for metadata-preserving text-only edits.
#[wasm_bindgen]
pub fn editor_text_join(
    visible: &str,
    hidden: &str,
    is_org: bool,
    visible_regions: &JsValue,
    source: Option<String>,
    policy: Option<String>,
) -> Result<String, JsValue> {
    if let Some(source) = source {
        // The policy that split `hidden` from `source` (the built-ins when absent).
        let hide = match policy {
            Some(p) => hide_policy(&p)?,
            None => editor_text::HidePolicy::Builtin,
        };
        return editor_text::join_preserving(visible, hidden, is_org, &source, &hide)
            .map_err(|e| JsValue::from_str(&e));
    }
    let r = if !hidden.is_empty() && (is_org || !visible_regions.is_null()) {
        regions_from_js(visible, visible_regions)?
    } else {
        block_regions::BlockRegions::default()
    };
    editor_text::join_with(visible, hidden, is_org, &r).map_err(|e| JsValue::from_str(&e))
}

/// One editor-session commit (`editor_text::join_session`; `joined`, a text the
/// code view joined itself, is only checked: `editor_text::keep_identity`), returning JSON
/// `[raw, replaced, typedDrawer, authoredId, assigning]`.
#[wasm_bindgen]
pub fn editor_text_join_session(
    visible: &str,
    hidden: &str,
    is_org: bool,
    source: &str,
    policy: &str,
    replaced: bool,
    assigning: bool,
    joined: Option<String>,
) -> Result<String, JsValue> {
    let hide = hide_policy(policy)?;
    let (raw, replaced, typed, assigning) = match joined {
        Some(raw) => editor_text::keep_identity(source, &raw, is_org, assigning)
            .map(|assigning| (raw, replaced, false, assigning)),
        None => {
            editor_text::join_session(visible, hidden, is_org, source, &hide, replaced, assigning)
        }
    }
    .map_err(|e| JsValue::from_str(&e))?;
    let id =
        block_regions::from_blocks(&raw, is_org, &BlockText::titled(&raw, text_format(is_org)))
            .id
            .map(|p| p.value);
    Ok(json(&(raw, replaced, typed, id, assigning)))
}

/// Whether hide `policy` hides property `key` (`HidePolicy::hides`).
#[wasm_bindgen]
pub fn hide_policy_hides(policy: &str, key: &str, properties: &str) -> Result<bool, JsValue> {
    let properties: Vec<(String, String)> = serde_json::from_str(properties).map_err(refusal)?;
    Ok(hide_policy(policy)?.hides_properties(
        key,
        properties.iter().map(|(k, v)| (k.as_str(), v.as_str())),
    ))
}

/// The same own-property discriminator that editor_text uses to hide comment metadata.
#[wasm_bindgen]
pub fn comment_quote(properties: &str) -> Result<Option<String>, JsValue> {
    let properties: Vec<(String, String)> = serde_json::from_str(properties).map_err(refusal)?;
    Ok(
        editor_text::comment_quote(properties.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .map(str::to_owned),
    )
}

/// Whether the nodes fit under the depth cap with their roots at depth
/// `first` (`outline::fits`); an unreadable or over-nested request does not.
#[wasm_bindgen]
pub fn outline_fits(nodes: &str, first: usize) -> bool {
    outline_request::<Vec<outline::OutlineNode>>(nodes).is_ok_and(|n| outline::fits(&n, first))
}

/// IDs the nodes may claim, in their source formats. Returns null if quarantined.
#[wasm_bindgen]
pub fn paste_ids_json(nodes: &str, is_org: bool) -> Result<String, JsValue> {
    let nodes: Vec<outline::OutlineNode> = outline_request(nodes)?;
    Ok(json(&outline::paste_ids(&nodes, is_org)))
}

/// Parse clipboard text (`plain` false: outline; true: plain-text admission; absent: sheet-cell admission).
#[wasm_bindgen]
pub fn paste_outline_json(text: &str, is_org: bool, plain: Option<bool>) -> String {
    json(&tine_text::paste_outline(text, text_format(is_org), plain))
}

fn hide_policy(policy: &str) -> Result<editor_text::HidePolicy, JsValue> {
    serde_json::from_str(policy).map_err(|_| JsValue::from_str("Invalid hide policy"))
}

/// Run one outline-kernel verb (`outline::apply`). `request` is
/// `{pages, verb, keys}`; the answer is `{"ok": Change, "editor_offset"}` (the
/// focus caret in the editor's UTF-16 units) or `{"refused": Reason}`. O(blocks
/// of the pages passed) to read them, plus the verb's own work.
#[wasm_bindgen]
pub fn outline_apply_json(request: &str) -> Result<String, JsValue> {
    #[derive(serde::Deserialize)]
    struct Request {
        pages: Vec<outline::OutlinePage>,
        verb: outline::Verb,
        keys: outline::KeySource,
        #[serde(default)]
        hide: Option<editor_text::HidePolicy>,
    }
    let req: Request = outline_request(request)?;
    let hide = req.hide.unwrap_or(editor_text::HidePolicy::Builtin);
    Ok(
        match outline::apply_with_policy(&req.pages, &req.verb, &req.keys, &hide) {
            Err(reason) => serde_json::json!({ "refused": reason }).to_string(),
            Ok(change) => {
                let editor_offset = outline::editor_offset(&change, &req.pages, &hide);
                serde_json::json!({ "ok": change, "editor_offset": editor_offset }).to_string()
            }
        },
    )
}

/// The blocks an outline verb reads (`Verb::reads`), as `[{key, subtree}]`, so
/// the window can send only those (DESIGN §5.3, §8).
#[wasm_bindgen]
pub fn outline_reads_json(verb: &str) -> Result<String, JsValue> {
    let verb: outline::Verb = outline_request(verb)?;
    serde_json::to_string(&verb.reads()).map_err(refusal)
}

/// An imported forest has two JSON containers per outline level. Serde's
/// default 128-container ceiling would reject valid 128-block pastes. Bound
/// nesting before deserialization, then let the kernel enforce outline depth.
fn outline_request<'a, T: serde::Deserialize<'a>>(input: &'a str) -> Result<T, JsValue> {
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    for byte in input.bytes() {
        if quoted {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                quoted = false;
            }
        } else {
            match byte {
                b'"' => quoted = true,
                b'{' | b'[' => {
                    depth += 1;
                    if depth > 2 * outline::OUTLINE_MAX_DEPTH + 16 {
                        return Err(JsValue::from_str(
                            "Invalid outline request: excessive JSON nesting",
                        ));
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    let mut decoder = serde_json::Deserializer::from_str(input);
    decoder.disable_recursion_limit();
    let invalid = |e| JsValue::from_str(&format!("Invalid outline request: {e}"));
    let value = T::deserialize(&mut decoder).map_err(invalid)?;
    decoder.end().map_err(invalid)?;
    Ok(value)
}

/// Shared comparison form; O(text bytes), no graph access.
#[wasm_bindgen]
pub fn search_fold(text: &str, remove_accents: bool) -> String {
    tine_base::search_fold::fold(text, remove_accents)
}

/// Bounded original UTF-16 evidence, O(text × needle scalars).
#[wasm_bindgen]
pub fn search_substring_spans_json(
    text: &str,
    needle: &str,
    limit: usize,
    remove_accents: bool,
) -> String {
    json(&tine_query::search_query::substring_spans(
        text,
        needle,
        limit,
        remove_accents,
    ))
}

/// Compile once per hot query (four retained matchers maximum). No raw handles
/// cross into JS, so a parser re-instantiation also safely resets this cache.
fn with_search<T>(
    query: &str,
    remove_accents: bool,
    f: impl FnOnce(&tine_query::search_query::Matcher) -> T,
) -> T {
    use std::cell::RefCell;
    thread_local! { static CACHE: RefCell<Vec<(String, bool, tine_query::search_query::Matcher)>> = const { RefCell::new(Vec::new()) }; }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache
            .iter()
            .position(|(q, p, _)| q == query && *p == remove_accents);
        let at = at.unwrap_or_else(|| {
            if cache.len() == 4 {
                cache.remove(0);
            }
            cache.push((
                query.to_owned(),
                remove_accents,
                tine_query::search_query::Matcher::parse_with_policy(query, remove_accents),
            ));
            cache.len() - 1
        });
        f(&cache[at].2)
    })
}

/// Parse metadata for UI builders. Same grammar, errors and folds as native.
#[wasm_bindgen]
pub fn search_query_json(query: &str, remove_accents: bool) -> String {
    use tine_query::search_query::Matcher;
    with_search(query, remove_accents, |matcher| {
        let mut value = match matcher {
            Matcher::Empty => serde_json::json!({"kind":"empty"}),
            Matcher::InvalidRegex(error) => serde_json::json!({"kind":"invalid","error":error}),
            Matcher::Regex(re) => serde_json::json!({"kind":"regex","pattern":re.as_str()}),
            Matcher::Boolean(groups) => {
                serde_json::json!({"kind":"boolean","groups":groups.iter().map(|group| group.iter().map(|term| serde_json::json!({"text":term.text,"negated":term.negated,"quoted":term.quoted})).collect::<Vec<_>>()).collect::<Vec<_>>()})
            }
        };
        value["simple"] = serde_json::json!(matcher.simple_term());
        value.to_string()
    })
}

/// Membership against a policy-matched pre-folded body; O(text × terms).
#[wasm_bindgen]
pub fn search_matches(query: &str, remove_accents: bool, lower: &str, original: &str) -> bool {
    with_search(query, remove_accents, |m| m.matches(lower, original))
}

/// UTF-16 search evidence, capped by limit. First mode retains zero-width hits
/// and considers all positive terms; multi-range mode uses the satisfied group.
#[wasm_bindgen]
pub fn search_spans_json(
    query: &str,
    remove_accents: bool,
    text: &str,
    limit: usize,
    first: bool,
) -> String {
    with_search(query, remove_accents, |m| {
        let spans = if first {
            m.first_span(text, remove_accents).into_iter().collect()
        } else {
            m.spans(text, limit, remove_accents)
        };
        json(&spans)
    })
}

/// Query source and EDN reads/splices from the native readers.
/// O(source bytes), with EDN bounded to 1 MiB / 128 levels. Title edits
/// preserve all unrelated bytes. No I/O or graph state.
#[wasm_bindgen]
pub fn query_edn_json(source: &str, operation: &str, value: &str) -> String {
    match operation {
        #[cfg(feature = "edn-oracle")]
        "observe-first" | "observe-stream" | "observe-strict" => {
            tine_base::edn::observe(source, operation)
        }
        "begin_query" => json(&tine_query::query_edn::inspect_begin_query(source)),
        "begin_query_payload" => match tine_query::begin_query_payload(source) {
            Some(payload) => {
                // Both skipped edges are ASCII, so the byte counts also index
                // the caller's UTF-16 string from either end.
                let start = payload.as_ptr().addr() - source.as_ptr().addr();
                let end = source.len() - start - payload.len();
                format!("[{start},{end}]")
            }
            None => "null".into(),
        },
        "options" => json(&tine_query::query_edn::options(source)),
        "title" => json(&tine_query::query_edn::edit_title(source, value)),
        "read" => {
            use tine_base::edn;
            json(&edn::read(source, edn::QUERY_BYTES, edn::Mode::SpanCodec))
        }
        "image_meta" => json(&tine_base::edn::read_image_metadata(source)),
        "split" => {
            let (file, title) = value.split_once('\0').unwrap_or(("", ""));
            with_journal_format(file, title, |format| {
                json(&tine_query::query_edn::split_trailing_map(source, format))
            })
        }
        "quote" => json(&tine_base::edn::quote(source)),
        "unquote" => json(&tine_base::edn::read_string(source)),
        _ => "null".into(),
    }
}

/// Query raw extents from the native reader. O(raw bytes), no parser or I/O;
/// JSON offsets are UTF-8 bytes. Unterminated candidates are omitted.
#[wasm_bindgen]
pub fn query_macro_extents_json(raw: &str) -> String {
    json(&tine_query::query_macro_extents(raw))
}

/// Whether a parser-tokenized macro name is a query; O(name bytes), no I/O.
#[wasm_bindgen]
pub fn is_query_macro_name(name: &str) -> bool {
    tine_base::macro_names::is_query_macro_name(name)
}

/// Renderer dispatch for a parser-tokenized macro name, O(name bytes).
#[wasm_bindgen]
pub fn builtin_macro(name: &str) -> String {
    String::from(tine_text::render::builtin_macro(name, false).unwrap_or(""))
}

/// The raw reader's literal grammar for a macro name; O(name bytes), no I/O.
#[wasm_bindgen]
pub fn query_macro_is_tql(name: &str) -> bool {
    tine_query::macro_dialect(name) == tine_query::FormFamily::Tql
}

thread_local! {
    static DATE_FORMATS: std::cell::RefCell<Vec<(String, tine_config::date::Format)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn with_date_format<T>(pattern: &str, f: impl FnOnce(&tine_config::date::Format) -> T) -> T {
    DATE_FORMATS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some((_, format)) = cache.iter().find(|(key, _)| key == pattern) {
            return f(format);
        }
        if cache.len() == 16 {
            cache.remove(0);
        }
        cache.push((
            pattern.to_owned(),
            tine_config::date::Format::compile(pattern),
        ));
        f(&cache.last().unwrap().1)
    })
}

/// Native calendar format grammar, cached (16 patterns). O(title + pattern) on
/// cold compile, O(title) warm; null means invalid. No clock, graph or I/O.
#[wasm_bindgen]
pub fn parse_journal_format_json(text: &str, pattern: &str) -> String {
    with_date_format(pattern, |format| {
        json(
            &format
                .parse(text)
                .map(|d| serde_json::json!({"y":d.year,"m":d.month,"d":d.day})),
        )
    })
}

thread_local! {
    static JOURNAL_FORMAT: std::cell::RefCell<Option<(String, String, tine_config::date::JournalFormat)>> = const { std::cell::RefCell::new(None) };
}

/// The graph's journal date answerer for (file, title) format strings ("" =
/// default), cached for the last pair: the frontend asks with one graph's
/// formats at a time.
fn with_journal_format<T>(
    file: &str,
    title: &str,
    f: impl FnOnce(&tine_config::date::JournalFormat) -> T,
) -> T {
    JOURNAL_FORMAT.with(|cell| {
        let mut cell = cell.borrow_mut();
        if !matches!(&*cell, Some((cf, ct, _)) if cf == file && ct == title) {
            *cell = Some((
                file.to_owned(),
                title.to_owned(),
                tine_config::date::JournalFormat::new(Some(file), Some(title)),
            ));
        }
        f(&cell.as_ref().unwrap().2)
    })
}

/// Is `name` a journal date, and which day: `tine_config::date::JournalFormat::parse`
/// (the one list, D-20261102-JDL). `{"y","m","d"}` or null. O(name) warm.
#[wasm_bindgen]
pub fn journal_day_json(name: &str, file_format: &str, title_format: &str) -> String {
    with_journal_format(file_format, title_format, |format| {
        let day = (format.parse_written(name)).map(|d| (d.year, d.month, d.day));
        serde_json::json!(day.map(|(y, m, d)| serde_json::json!({"y":y,"m":m,"d":d}))).to_string()
    })
}

/// Same head selection for a held feed as for a fresh page.
#[wasm_bindgen]
pub fn missing_feed_head(today: i32, first: Option<i32>) -> Option<i32> {
    tine_names::Day::missing_feed_head(today.into(), first.map(i64::from)).map(|d| d as i32)
}

/// The kind of a link target nothing claims: `JournalFormat::absent_link_is_journal`.
#[wasm_bindgen]
pub fn absent_link_is_journal(name: &str, file_format: &str, title_format: &str) -> bool {
    with_journal_format(file_format, title_format, |format| {
        format.absent_link_is_journal(name)
    })
}

/// Native date formatter over explicit civil parts; same bounded format cache.
#[wasm_bindgen]
pub fn format_journal_date(year: i32, month: u32, day: u32, pattern: &str) -> String {
    with_date_format(pattern, |format| {
        format.format(tine_config::date::JournalDate { year, month, day })
    })
}

/// Native date-token grammar (`tine_config::date::JournalFormat::resolve_token`):
/// the `yyyymmdd` ordinal the token names on `(year, month, day)`, or `None`.
#[wasm_bindgen]
pub fn resolve_date_token(
    tok: &str,
    year: i32,
    month: u32,
    day: u32,
    file: Option<String>,
    title: Option<String>,
) -> Option<i32> {
    with_journal_format(
        file.as_deref().unwrap_or(""),
        title.as_deref().unwrap_or(""),
        |fmt| {
            fmt.resolve_token(tok, tine_config::date::JournalDate { year, month, day })
                .and_then(|d| i32::try_from(d.ordinal_key()).ok())
        },
    )
}

/// Parse a bounded query suffix in O(suffix bytes), mapping positions to its source. Null on refusal.
#[wasm_bindgen]
pub fn query_suffix_json(raw: &str, is_org: bool, base: usize) -> String {
    let Some(inline) = bound::parse_inline_bounded(raw, if is_org { "org" } else { "md" }) else {
        return "null".into();
    };
    let paragraph = lsdoc::ast::Block::Paragraph { inline, span: None };
    lsdoc::blocks_to_json_mapped(&[paragraph], &|at| base + at).unwrap()
}

/// Inline-only parsing for property values: bounded by the same shared native
/// tree admission. O(value bytes); null refuses excessive depth, no I/O.
#[wasm_bindgen]
pub fn parse_inline_json(raw: &str, is_org: bool) -> String {
    json(&bound::parse_inline_bounded(
        raw,
        if is_org { "org" } else { "md" },
    ))
}

/// How a tag naming `name` is written (`tine_text::tags::tag_for`).
#[wasm_bindgen]
pub fn tag_for(name: &str) -> String {
    tine_text::tags::tag_for(name)
}

/// Whether `id` has the one shape a block reference can name (`AuthoredId::parse`).
#[wasm_bindgen]
pub fn is_block_id(id: &str) -> bool {
    tine_text::authored::AuthoredId::parse(id).is_some()
}

/// PDF reader/writer asset identity. O(path bytes), no parse or filesystem I/O.
#[wasm_bindgen]
pub fn pdf_asset_file(path: &str) -> String {
    tine_names::link::pdf_asset_file(path)
}

/// The one scheme-route rule's bound (`tine_names::link`): callers pass
/// at most this many leading bytes, as every answer depends only on them.
#[wasm_bindgen]
pub fn link_scheme_prefix_bytes() -> u32 {
    tine_names::link::ROUTE_PREFIX_BYTES as u32
}

/// The anchor route of a destination (relative, web, mail, file, drive,
/// defer, drop as 0–6). A number: no allocation back. O(prefix bytes).
#[wasm_bindgen]
pub fn link_anchor_route(dest: &str) -> u32 {
    tine_names::link::anchor_route_code(dest)
}

/// The one owner of "which local target does this destination name". A parser
/// link node arrives as its `url` fields (`v` carries `full` for Complex /
/// mode 9; `protocol` carries optional `root` for modes 0..=5). `url_type` is
/// 0 for plain text in `v`, else the Url tag (1..=6); `origin` indexes the
/// list below. Mode 7 (Search/Org PageRef) and 8 (Org File) with PageIcon bind
/// `v` to the owner in `link`, returning a name or "". With `origin == 0`:
/// mode 9 formats a Complex URL (`link_destination`), 10 formats a `file:` URL
/// (`file_path_url`), 11 writes `../assets/<encoded>` (`asset_destination`),
/// 12 writes a published asset URL (`AssetName::export_url`, "" on None), and
/// 13 resolves a file route (`v` = path, `protocol` = kind, `link` = root).
/// Invalid requests return `null`.
#[wasm_bindgen]
pub fn local_target_json(
    url_type: u32,
    v: String,
    mut protocol: Option<String>,
    link: Option<String>,
    origin: u32,
) -> String {
    use std::mem::take;
    use tine_names::link::{classify_in, complex_destination, Destination, Origin, Route};
    if origin == 0 {
        match url_type {
            9 => {
                let full = (!v.is_empty()).then_some(v.as_str());
                return complex_destination(protocol.as_deref(), link.as_deref(), full);
            }
            10 => return tine_names::link::file_path_url(&v),
            11 => return tine_names::link::asset_destination(&v),
            12 => return tine_names::link::AssetName::export_url(&v).unwrap_or_default(),
            13 => {
                if matches!(protocol.as_deref(), Some("drive" | "absolute")) {
                    return v;
                }
                return tine_names::link::resolve_file(
                    &Route::GraphFile { path: v },
                    link.as_deref().unwrap_or(""),
                )
                .unwrap_or_default();
            }
            _ => {}
        }
    }
    // The order `src/names/link.ts` sends.
    const ORIGINS: [Origin; 7] = [
        Origin::MdLink,
        Origin::MdEmbed,
        Origin::OrgLink,
        Origin::OrgBare,
        Origin::ImgMacro,
        Origin::HtmlResource,
        Origin::PageIcon,
    ];
    let Some(&origin) = ORIGINS.get(origin as usize) else {
        return "null".into();
    };
    if let (7 | 8, Origin::PageIcon, None, Some(page)) = (url_type, origin, &protocol, &link) {
        if !page.is_empty()
            && (url_type == 7
                || tine_base::format::Format::from_path(page.as_str().as_ref()).is_org())
        {
            return tine_names::link::icon_asset(&v, page, url_type == 8).unwrap_or_default();
        }
    }
    let root = if url_type <= 5 {
        take(&mut protocol)
    } else {
        None
    };
    let dest = match url_type {
        0 | 4 => Destination::Text(&v),
        1 => Destination::PageRef(&v),
        2 => Destination::BlockRef(&v),
        3 => Destination::Search(&v),
        5 => Destination::Text(if origin == Origin::PageIcon { "" } else { &v }),
        6 => Destination::Complex(
            protocol.as_deref(),
            link.as_deref(),
            (!v.is_empty()).then_some(v.as_str()),
        ),
        _ => return "null".into(),
    };
    classify_in(dest, origin, root.as_deref().unwrap_or("")).to_json()
}

#[wasm_bindgen]
pub fn link_has_web_prefix(dest: &str) -> bool {
    tine_names::link::has_web_url_prefix(dest)
}

#[wasm_bindgen]
pub fn link_media_http_allowed(value: &str, protocol: &str, has_host: bool) -> bool {
    tine_names::link::media_http_allowed(value, protocol, has_host)
}

#[wasm_bindgen]
pub fn link_browser_handoff(
    dest: &str,
    confirmed_scheme: Option<String>,
    same_origin: bool,
    resolved_href: Option<String>,
    valid_url: bool,
) -> String {
    tine_names::link::browser_handoff(
        dest,
        confirmed_scheme.as_deref(),
        same_origin,
        resolved_href.as_deref(),
        valid_url,
    )
    .err()
    .unwrap_or_default()
}

#[wasm_bindgen]
pub fn link_preview_resource(dest: &str) -> u32 {
    tine_names::link::preview_resource(dest) as u32
}

#[wasm_bindgen]
pub fn link_scheme_name(dest: &str) -> Option<String> {
    tine_names::link::link_scheme(dest)
}

#[wasm_bindgen]
pub fn link_refused_scheme(scheme: &str) -> bool {
    tine_names::link::refused_scheme(scheme)
}
/// Ordered-list label without surface punctuation; O(label bytes), no parse/I/O.
#[wasm_bindgen]
pub fn ordered_list_glyph(index: u32, depth: u32) -> String {
    tine_render::ordinal::glyph(index, depth)
}

/// PDF identity with the existing preview/native suffix policy. O(filename bytes).
#[wasm_bindgen]
pub fn pdf_asset_key(filename: &str, preview: bool) -> String {
    tine_ops::pdf_key::asset_key(filename, preview)
}

/// Rebase optimistic edits using the sidecar merge. Linear in supplied bytes.
#[wasm_bindgen]
pub fn replay_highlights(json: &str) -> Result<String, JsValue> {
    tine_ops::pdf::replay(json).map_err(refusal)
}

/// Deduplicate JS-trimmed visible tag candidates in one batch via `tine_text::tags::members`.
#[wasm_bindgen]
pub fn tag_members(candidates: Vec<String>) -> Vec<String> {
    tine_text::tags::members(candidates.iter().map(String::as_str))
}

/// Fold a JS-trimmed tag spelling for facet/sheet membership via `tine_text::tags::fold`.
#[wasm_bindgen]
pub fn tag_member_key(trimmed: &str) -> String {
    tine_text::tags::fold(trimmed)
}

/// The key two authored ids are compared under (`AuthoredId::folded`).
#[wasm_bindgen]
pub fn authored_id_key(raw: &str) -> String {
    tine_text::authored::AuthoredId::folded(raw)
}

/// First trimmed non-empty authored `id` property from flat `[k0, v0, ...]` DTO properties.
#[wasm_bindgen]
pub fn dto_authored_id(entries: Vec<String>) -> Option<String> {
    tine_text::authored::AuthoredId::of_flat_properties(&entries).map(|id| id.folded_key())
}

/// Compose a PDF highlight annotation page name (`hls__<asset-key>`) via `tine_names::HighlightName`.
#[wasm_bindgen]
pub fn highlight_page_name(asset_key: &str) -> String {
    tine_names::HighlightName::from_asset(asset_key).into_string()
}

/// Strip the `hls__` prefix from a highlight page name, or return `None`.
#[wasm_bindgen]
pub fn highlight_page_asset(page_name: &str) -> Option<String> {
    tine_names::HighlightName::parse(page_name).map(|h| h.asset().to_owned())
}

/// Non-empty namespace ancestor prefixes of `name` in ascending length order
/// (`tine_names::namespace_prefixes`).
#[wasm_bindgen]
pub fn namespace_ancestors(name: &str) -> Vec<String> {
    tine_names::namespace_prefixes(name)
        .map(str::to_owned)
        .collect()
}
#[cfg(feature = "core")]
mod browser_graph;
#[cfg(feature = "core")]
pub use browser_graph::BrowserGraph;
