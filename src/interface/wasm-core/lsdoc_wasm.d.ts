/* tslint:disable */
/* eslint-disable */

export class BrowserGraph {
    free(): void;
    [Symbol.dispose](): void;
    capture_quick_switch_json(query: string, limit: number, transliteration: boolean): string;
    /**
     * The config read problem of the desktop `load_graph` answer, or null.
     */
    config_problem_json(): string;
    create_written_page_json(text: string): string;
    /**
     * Delete the page file `key`, typed on `version`, under the rule
     * `submit_page_json` applies (a stale version is `not-admitted`), in
     * this one call. Answers `{"deleted": {answers, pages}}` (as
     * `replace_files`), or `{"refused": {"reason": "not-admitted"}}` (the
     * desktop host's refusal shape, as a stale submit's), writing nothing:
     * a stale version, or no page file at `key`. Cost: one page lookup and
     * the incremental capture of the deleted path.
     */
    delete_file_json(key: string, version: bigint): string;
    /**
     * Delete the page or journal `name` (`journal`): the one file the
     * desktop's delete by name takes (`pages::delete_target`), at its
     * current version, resolved and deleted in this one call. Answers as
     * `delete_file_json`, or `{"deleted": null}` for a name no file claims
     * (nothing to delete, as on the desktop). Refuses (`invalid-target`) a
     * name several files claim, a claimant that differs from the expected
     * path or its absence, or an expected path that still holds a page when
     * no file claims the name. Cost: one name resolution, then
     * `delete_file_json`'s.
     */
    delete_page_json(name: string, journal: boolean, expected_path?: string | null): string;
    /**
     * The desktop `export_query_subtrees` answer for its `specs` JSON.
     */
    export_query_subtrees_json(specs_json: string): string;
    get_backlink_filter_context_json(name: string, targets_json: string): string;
    get_backlinks_json(name: string): string;
    get_block_ref_counts_json(): string;
    get_block_referrers_json(uuid: string): string;
    get_page_by_path_json(path: string, day?: bigint | null): string;
    /**
     * `journal` absent: the written name.
     */
    get_page_json(name: string, journal?: boolean | null): string;
    get_unlinked_refs_json(name: string): string;
    /**
     * The effective metadata of the desktop `load_graph` answer.
     */
    graph_meta_json(): string;
    journal_content_days_json(): string;
    journal_feed_page_json(limit: number, before_day: bigint | null | undefined, wait_for_references: boolean, through_day?: bigint | null): string;
    /**
     * The desktop `list_template_names` answer.
     */
    list_template_names_json(): string;
    /**
     * The desktop `list_templates` answer: every template, or the first
     * named `name`.
     */
    list_templates_json(name?: string | null): string;
    name_snapshot_json(binding: bigint): string;
    /**
     * `files[i]` holds the bytes of the graph-relative `paths[i]`,
     * `logseq/config.edn` among them. Options: `share` (a quick share's
     * admission), `times`, a modification time in Unix seconds per path
     * (absent: no time), which `page_modified_json` and recency answer from,
     * and `editable` (default false). This constructor alone decides whether
     * the graph takes edits: a share never does, whatever `editable` says.
     * Only an editable graph keeps its files for `replace_files` and
     * `submit_page_json`; a read-only one (a published export, a quick
     * share) keeps its read view alone, and `replace_files` throws and
     * `submit_page_json` refuses (`failed`) there.
     * Throws (a string) what the desktop open refuses, for arrays of
     * different lengths and for a time of no given path (whatever the time;
     * a pre-epoch time is then no recency row, as on disk); a config read
     * problem is `config_problem_json`. Cost: one read and parse of each
     * file and the initial index capture, as a desktop open has.
     */
    constructor(paths: string[], files: Uint8Array[], options_json?: string | null);
    page_alias_group_json(name: string): string;
    page_backlink_counts_json(): string;
    page_icons_json(names_json: string): string;
    page_inventory_json(): string;
    page_modified_json(): string;
    /**
     * `dialect` uses the desktop wire names. Properties are a JSON array of pairs.
     */
    parse_query_json(text: string, dialect: string, block_properties_json?: string | null): string;
    preview_block_json(uuid: string, max_nodes: number): string;
    published_page_json(title: string): string;
    /**
     * The desktop `query_explain_empty` answer; the view is accepted for
     * its command shape and ignored, as there.
     */
    query_explain_empty_json(query_json: string, view_json: string, context_json?: string | null): string;
    /**
     * `scope_json` is `{"keys":true}` or `{"key":"property name"}`.
     */
    query_facets_json(scope_json: string): string;
    /**
     * Query, view and optional execution context use the desktop JSON shapes.
     */
    query_run_json(query_json: string, view_json: string, context_json?: string | null): string;
    /**
     * The desktop `read_journal_file` answer (a JSON string): one top-level
     * journal file's text, from an editable graph's files. Throws what the
     * desktop refuses (a bad name, no such file, too large, not UTF-8), and
     * in a read-only graph, which keeps no files.
     */
    read_journal_file_json(name: string): string;
    /**
     * Replace files: `files[i]` (bytes, or null to delete) at the
     * graph-relative `paths[i]`, under the constructor's path rules, then
     * recapture the changed pages (`WholeGraph::replace_files`). Answers
     * `{answers, pages}`: the publication's answer signal (the `answers`
     * the desktop's publication events carry, the new `rev` among it) and
     * the desktop `graph-changed` payloads of the pages that moved. Throws (a
     * string) a refused change, which leaves the graph unchanged. Cost: one
     * parse per changed page and the incremental capture of those paths.
     */
    replace_files(paths: string[], files: any[]): string;
    resolve_blocks_json(uuids_json: string): string;
    resolve_page_json(name: string, journal: boolean): string;
    /**
     * Options are the desktop search fields `explain`, `scope`,
     * `pageMatchScope`, `pageView`, `blockView`, and `transliteration`.
     */
    run_graph_search_json(source: string, page_limit: number, block_limit: number, options_json?: string | null): string;
    /**
     * Literal block search. Synchronous browser calls share no search lane.
     */
    search_json(query: string, limit: number): string;
    /**
     * Whether a share document nests within the viewer's limit, checked on its
     * bytes before any JSON decoding; O(bytes).
     */
    static share_depth(bytes: Uint8Array): boolean;
    /**
     * Submit a page DTO (the desktop `PageDto` JSON) for the page file
     * `key`, typed on `version` (a key starts at 1; each write moves it).
     * Serializes over the file's current text with the store's one page
     * serializer (the desktop page host's bytes), then replaces the file
     * (`WholeGraph::submit_page`). Answers `{"written": {path, text,
     * version, exact, answers, pages}}` (the key's new version; `exact` false
     * when the bytes parse to another outline than the DTO, K09, so the
     * caller must take the page; and the payloads
     * `replace_files` answers), or `{"refused": PageRefusal}` (the desktop
     * host's refusal shape; a stale version is `not-admitted`). Writes
     * nothing on a refusal.
     */
    submit_page_json(key: string, dto_json: string, version: bigint): string;
    /**
     * The desktop `tagged_pages` answer.
     */
    tagged_pages_json(name: string): string;
    /**
     * The version of the file `key`: 1 until its first write, then moved by
     * every write of it (a submit, a delete, `replace_files`). The browser
     * preview's host names its revisions from this answer.
     */
    version(key: string): bigint;
    written_proposal_json(name: string): string;
}

/**
 * One bound window's read-only copy of the captured name inputs.
 */
export class NameIndex {
    free(): void;
    [Symbol.dispose](): void;
    apply(delta: string): number;
    /**
     * What makes two written names one thing; `undefined` before a snapshot.
     */
    identity(name: string): string | undefined;
    load(snapshot: string): number;
    constructor(binding: bigint);
    resolve(name: string, journal: boolean): string;
}

/**
 * The kind of a link target nothing claims: `JournalFormat::absent_link_is_journal`.
 */
export function absent_link_is_journal(name: string, file_format: string, title_format: string): boolean;

/**
 * Authored display lines from the window's already parsed source offsets.
 * The metadata pairs are UTF-8 bytes; the window header offsets are UTF-16.
 * O(block bytes and metadata ranges), no parse.
 */
export function authored_body_json(raw: string, is_org: boolean, metadata: Uint32Array, marker_end: number, priority_start: number, priority_end: number): string;

/**
 * Parser-boundary negative-only prefilter; true still needs drawer ownership.
 */
export function block_may_have_logbook(raw: string): boolean;

/**
 * Every page name one block's source references, in source order (may
 * repeat): the reference evidence's own walk (`reference_evidence/walk.rs`)
 * over the same block parse, under the default parse config. O(block bytes)
 * plus one inline parse per property value or macro argument; no I/O.
 */
export function block_reference_names(raw: string, is_org: boolean): string[];

/**
 * Renderer dispatch for a parser-tokenized macro name, O(name bytes).
 */
export function builtin_macro(name: string): string;

/**
 * Native group-field grammar: O(value bytes), no I/O; invalid tokens return null.
 */
export function canonical_group_field(value: string): string | undefined;

/**
 * The colour declarations each note `style` keeps in rendered output ("" if
 * none): the export sanitizer's rule, so app and export agree. One call per
 * sanitized fragment: `values` concatenated with their UTF-16 `lengths` in;
 * the kept declarations concatenated out, their UTF-16 lengths written to
 * `kept_lengths` (the same count as `lengths`). O(total bytes).
 */
export function color_only_styles(values: string, lengths: Uint32Array, kept_lengths: Uint32Array): string;

/**
 * The same own-property discriminator that editor_text uses to hide comment metadata.
 */
export function comment_quote(properties: string): string | undefined;

/**
 * First trimmed non-empty authored `id` property from flat `[k0, v0, ...]` DTO properties.
 */
export function dto_authored_id(entries: string[]): string | undefined;

export function edit_block_regions_json(raw: string, is_org: boolean, regions: any, request: any): string;

/**
 * The editor (UTF-16) offset of raw UTF-16 offset `raw_utf16`.
 */
export function editor_offset_of_raw(raw: string, is_org: boolean, regions: any, policy: string, raw_utf16: number): number;

/**
 * Editor text plus hidden lines back to raw (`editor_text::join_with`), with
 * optional exact source for metadata-preserving text-only edits.
 */
export function editor_text_join(visible: string, hidden: string, is_org: boolean, visible_regions: any, source?: string | null, policy?: string | null): string;

/**
 * One editor-session commit (`editor_text::join_session`), returning JSON
 * `[raw, replaced, typedDrawer, authoredId, assigning]`.
 */
export function editor_text_join_session(visible: string, hidden: string, is_org: boolean, source: string, policy: string, replaced: boolean, assigning: boolean): string;

/**
 * The editor's view of one block (outline kernel `editor_text`, twin 13):
 * `{visible, hidden}` from the window's cached regions for exactly `raw`.
 * `policy` is a kernel `HidePolicy` as JSON. O(block bytes), no parse.
 */
export function editor_text_json(raw: string, is_org: boolean, regions: any, policy: string): string;

/**
 * What a Favorites bullet stands for (`links::favorite_row`): `[[` and the page's
 * name, `((` and the block's id, or nothing for a label. One parse of the row.
 */
export function favorite_row(raw: string, org: boolean): string;

/**
 * Comparison identities, then an ASCII mask string in input order. Each
 * character is `b'0'` plus the literal format bits and the fallback bits at 2–3.
 */
export function fold_property_keys(keys: string[]): string[];

/**
 * Native date formatter over explicit civil parts; same bounded format cache.
 */
export function format_journal_date(year: number, month: number, day: number, pattern: string): string;

/**
 * Accepted marker/priority of one block with their byte spans (`block_regions::header_tokens`).
 * O(block bytes); no regions walk.
 */
export function header_tokens_json(raw: string, is_org: boolean): string;

/**
 * Whether All pages leaves this name out (a UUID, a drawing, an OG built-in
 * page; I-12: the one answerer, `tine_text::reference_evidence::hidden_from_all_pages`, shared
 * with tine-index).
 */
export function hidden_from_all_pages(name: string): boolean;

/**
 * Whether hide `policy` hides property `key` (`HidePolicy::hides`).
 */
export function hide_policy_hides(policy: string, key: string, properties: string): boolean;

/**
 * Strip the `hls__` prefix from a highlight page name, or return `None`.
 */
export function highlight_page_asset(page_name: string): string | undefined;

/**
 * Compose a PDF highlight annotation page name (`hls__<asset-key>`) via `tine_names::HighlightName`.
 */
export function highlight_page_name(asset_key: string): string;

/**
 * The picture, width, height and class of an `{{img}}` macro's arguments.
 */
export function img_args(args: string[]): string[];

export function install_panic_hook(): void;

/**
 * Whether `id` has the one shape a block reference can name (`AuthoredId::parse`).
 */
export function is_block_id(id: string): boolean;

/**
 * OG built-ins excluded from default query-table property columns.
 */
export function is_og_built_in_property(key: string): boolean;

/**
 * Whether a parser-tokenized macro name is a query; O(name bytes), no I/O.
 */
export function is_query_macro_name(name: string): boolean;

/**
 * Whether a block property key is hidden from rendered chips (I-12: the one
 * answerer the static export also asks). O(key bytes + hidden keys), no I/O.
 */
export function is_render_hidden_prop(key: string, user_hidden: string[], pre_block: boolean): boolean;

export function is_render_hidden_property_identity(key: string): boolean;

/**
 * Is `name` a journal date, and which day: `tine_config::date::JournalFormat::parse`
 * (the one list, D-20261102-JDL). `{"y","m","d"}` or null. O(name) warm.
 */
export function journal_day_json(name: string, file_format: string, title_format: string): string;

/**
 * The message of the most recent panic in this instance ("" if none). A trapped
 * instance still answers small calls; the glue reads this before reinstantiating.
 */
export function last_panic(): string;

/**
 * The anchor route of a destination (relative, web, mail, file, drive,
 * defer, drop as 0–6). A number: no allocation back. O(prefix bytes).
 */
export function link_anchor_route(dest: string): number;

export function link_browser_handoff(dest: string, confirmed_scheme: string | null | undefined, same_origin: boolean, resolved_href: string | null | undefined, valid_url: boolean): string;

export function link_has_web_prefix(dest: string): boolean;

export function link_media_http_allowed(value: string, protocol: string, has_host: boolean): boolean;

export function link_preview_resource(dest: string): number;

export function link_refused_scheme(scheme: string): boolean;

export function link_scheme_name(dest: string): string | undefined;

/**
 * The one scheme-route rule's bound (`tine_names::link`): callers pass
 * at most this many leading bytes, as every answer depends only on them.
 */
export function link_scheme_prefix_bytes(): number;

/**
 * OG property tokens, shared with native property atomization. O(value bytes).
 */
export function linkable_property_names(value: string, is_org: boolean): string[];

/**
 * The one owner of "which local target does this destination name". A parser
 * link node arrives as its `url` fields (`v` carries `full` for Complex /
 * mode 9; `protocol` carries optional `root` for modes 0..=5). `url_type` is
 * 0 for plain text in `v`, else the Url tag (1..=6); `origin` indexes the
 * list below. Mode 7 (Search/Org PageRef) and 8 (Org File) with PageIcon bind
 * `v` to the owner in `link`, returning a name or "". With `origin == 0`:
 * mode 9 formats a Complex URL (`link_destination`), 10 formats a `file:` URL
 * (`file_path_url`), 11 writes `../assets/<encoded>` (`asset_destination`),
 * 12 writes a published asset URL (`AssetName::export_url`, "" on None), and
 * 13 resolves a file route (`v` = path, `protocol` = kind, `link` = root).
 * Invalid requests return `null`.
 */
export function local_target_json(url_type: number, v: string, protocol: string | null | undefined, link: string | null | undefined, origin: number): string;

export function logbook_apply_marker_transition(raw: string, is_org: boolean, old_raw: string, enabled: boolean, with_seconds: boolean): string;

export function logbook_info_json(raw: string, is_org: boolean): string;

export function lsdoc_tag(): string;

/**
 * MIME from the final case-insensitive path extension; O(path bytes), no I/O.
 * Unknown extensions return application/octet-stream. Shared with native media.
 */
export function mime_from_path(path: string): string;

/**
 * Same head selection for a held feed as for a fresh page.
 */
export function missing_feed_head(today: number, first?: number | null): number | undefined;

/**
 * Non-empty namespace ancestor prefixes of `name` in ascending length order
 * (`tine_names::namespace_prefixes`).
 */
export function namespace_ancestors(name: string): string[];

/**
 * The names a nested link accepts, `[[start byte, end byte, name], ...]` in the
 * block (`block_regions::nested_targets`). O(content and emitted names).
 */
export function nested_reference_ranges(content: string, source: string, start: number, end: number): string;

/**
 * Ordered-list label without surface punctuation; O(label bytes), no parse/I/O.
 */
export function ordered_list_glyph(index: number, depth: number): string;

/**
 * Run one outline-kernel verb (`outline::apply`). `request` is
 * `{pages, verb, keys}`; the answer is `{"ok": Change, "editor_offset"}` (the
 * focus caret in the editor's UTF-16 units) or `{"refused": Reason}`. O(blocks
 * of the pages passed) to read them, plus the verb's own work.
 */
export function outline_apply_json(request: string): string;

/**
 * Whether the nodes fit under the depth cap with their roots at depth
 * `first` (`outline::fits`); an unreadable or over-nested request does not.
 */
export function outline_fits(nodes: string, first: number): boolean;

/**
 * The blocks an outline verb reads (`Verb::reads`), as `[{key, subtree}]`, so
 * the window can send only those (DESIGN §5.3, §8).
 */
export function outline_reads_json(verb: string): string;

/**
 * Own numbered-list state of one block's ordered property pairs.
 */
export function own_numbered(properties: string): boolean;

/**
 * The alias spellings a page declares (census Q7): the store's own answer,
 * `tine_text::page_header::page_alias_spellings` (the pre-block, else a
 * properties-only first root; keys `alias`/`aliases`; quoted values skipped;
 * one spelling per page identity). The page header's alias list shows this.
 * O(header bytes).
 */
export function page_alias_spellings(pre_block: string | null | undefined, first_root: string | null | undefined, is_org: boolean): string[];

/**
 * The native file-format answer, including mixed-case Org extensions.
 */
export function page_file_format(path: string): string;

/**
 * Markdown page header (the parser's page properties, whether they are the
 * whole text and its first stray line; see `block_regions::page_header`).
 * O(preamble bytes); no I/O.
 */
export function page_header_json(raw: string): string;

/**
 * Native page-name key: O(name bytes), no I/O; Rust trim/lowercase/slashes/NFC.
 */
export function page_identity_key(name: string): string;

/**
 * Opening text's pieces `[[is group, text], ...]` in source order; empty body
 * text is a blank line (I-12: the one answerer, `page_preamble::opening_pieces`).
 */
export function page_opening_groups_json(text: string, is_org: boolean): string;

/**
 * The same page-property edit used by the native owner and the page form.
 */
export function page_parts_with_property(parts_json: string, is_org: boolean, key: string, value?: string | null): string;

/**
 * The prose of a page preamble after its page header, as UTF-8 byte
 * offsets, and the header text left without it: `[start, end, header]`, or
 * `null` (I-12: the one answerer, `page_preamble::preamble_split`, whose
 * range the store's reference answer reads too).
 */
export function page_preamble_content_json(raw: string, is_org: boolean): string;

/**
 * `[fields, icon]` of a page header: its property ownership, with parser-owned literals
 * excluded, and the `[property, value]` in force as its icon, or null. O(preamble bytes); no block wrapper or I/O.
 */
export function page_regions_json(parts: string[], is_org: boolean, authored: boolean): string;

export function parse_block_bundle_json(raw: string, is_org: boolean, untitled: boolean): string;

/**
 * Read one block's stored text into lsdoc's render tree, serialized to JSON with
 * stored positions ([`BlockText::json`]).
 *
 * Mirrors `tine_text::render::parse_block` exactly: both call the same read.
 */
export function parse_block_json(raw: string, is_org: boolean): string;

/**
 * Inline-only parsing for property values: bounded by the same shared native
 * tree admission. O(value bytes); null refuses excessive depth, no I/O.
 */
export function parse_inline_json(raw: string, is_org: boolean): string;

/**
 * Native calendar format grammar, cached (16 patterns). O(title + pattern) on
 * cold compile, O(title) warm; null means invalid. No clock, graph or I/O.
 */
export function parse_journal_format_json(text: string, pattern: string): string;

/**
 * The blocks of a plain text pasted into a page (`tine_text::paste_blocks`).
 */
export function paste_blocks_json(text: string, is_org: boolean): string;

/**
 * IDs the nodes may claim, in their source formats. Returns null if quarantined.
 */
export function paste_ids_json(nodes: string, is_org: boolean): string;

/**
 * Parse captured, HTML or grid text (`plain` false: outline; true: a plain paste in Quick Capture; absent: sheet-cell admission).
 */
export function paste_outline_json(text: string, is_org: boolean, plain?: boolean | null): string;

/**
 * PDF reader/writer asset identity. O(path bytes), no parse or filesystem I/O.
 */
export function pdf_asset_file(path: string): string;

/**
 * PDF identity with the existing preview/native suffix policy. O(filename bytes).
 */
export function pdf_asset_key(filename: string, preview: boolean): string;

/**
 * The date a picker of kind `which` starts from ([`block_regions::BlockRegions::picked_over_date`]).
 */
export function picked_over_json(raw: string, is_org: boolean, which: string): string;

/**
 * Accepted single Markdown property line, using the native borrowed grammar.
 * O(line bytes), no parse or I/O; malformed input serializes as null.
 */
export function property_line_json(line: string): string;

/**
 * Query source and EDN reads/splices from the native readers.
 * O(source bytes), with EDN bounded to 1 MiB / 128 levels. Title edits
 * preserve all unrelated bytes. No I/O or graph state.
 */
export function query_edn_json(source: string, operation: string, value: string): string;

/**
 * Query raw extents from the native reader. O(raw bytes), no parser or I/O;
 * JSON offsets are UTF-8 bytes. Unterminated candidates are omitted.
 */
export function query_macro_extents_json(raw: string): string;

/**
 * The raw reader's literal grammar for a macro name; O(name bytes), no I/O.
 */
export function query_macro_is_tql(name: string): boolean;

/**
 * Parse a bounded query suffix in O(suffix bytes), mapping positions to its source. Null on refusal.
 */
export function query_suffix_json(raw: string, is_org: boolean, base: number): string;

/**
 * The raw UTF-8 byte offset (the kernel verbs' unit) of editor offset `editor_utf16`.
 */
export function raw_byte_of_editor(raw: string, is_org: boolean, regions: any, policy: string, editor_utf16: number): number;

/**
 * Shared native target classification on an accepted AST link. O(target).
 * `legacy_file_names`: the graph's `:file/name-format` is legacy (GraphMeta
 * `file_name_format`); only read with `filename_candidates`.
 */
export function reference_target_name(kind: string, value: string, label: string, org: boolean, filename_candidates: boolean, legacy_file_names: boolean): string | undefined;

/**
 * The lsdoc git tag this wasm was built against (set by `build:wasm` via the
 * `LSDOC_TAG` env, read from tine-index's Cargo.toml — the single source of truth).
 * Surfaced to the frontend for diagnostics; the hard stale-wasm guard lives in the
 * build:wasm script (it refuses to build if this crate's pin ≠ tine-index's pin).
 * See docs/wasm-parse-plan.md §7D.
 * What removing blocks does to block references (`tine_outline::outline::removal_refs`):
 * `blocks` is a JSON array of `[raw, isOrg]`. Returns `{targets, removed_with}`.
 */
export function removal_refs_json(blocks: string, with_content: boolean): string;

/**
 * Render one de-bulleted block body to lsdoc's CANONICAL HTML skeleton (M3 render
 * contract — `lsdoc::render_html`): structural tags + classes + `data-*` hooks, no
 * ref/asset/math/macro resolution. Re-bullets EXACTLY like `parse_block_json` so the
 * rendered AST is identical, then renders it.
 *
 * NOT on the app's render path — the frontend renders the AST reactively (interactive
 * DOM, resolved refs/assets), never lsdoc's HTML string. This exists ONLY so the
 * anti-drift gate (`src/render/skeleton-drift.test.tsx`) can compare lsdoc's canonical
 * skeleton against the frontend's reactive skeleton, from the SAME wasm the app ships —
 * catching drift between the two renderers (Option C2: both conform to one skeleton).
 */
export function render_block_html(raw: string, is_org: boolean): string;

export function __tineReinstantiate(): void;
export function __tineOnRestart(listener: (name: string, reason: string, first: boolean) => void): void;

/**
 * Rebase optimistic edits using the sidecar merge. Linear in supplied bytes.
 */
export function replay_highlights(json: string): string;

/**
 * Native date-token grammar (`tine_config::date::JournalFormat::resolve_token`):
 * the `yyyymmdd` ordinal the token names on `(year, month, day)`, or `None`.
 */
export function resolve_date_token(tok: string, year: number, month: number, day: number, file?: string | null, title?: string | null): number | undefined;

/**
 * Shared comparison form; O(text bytes), no graph access.
 */
export function search_fold(text: string, remove_accents: boolean): string;

/**
 * Membership against a policy-matched pre-folded body; O(text × terms).
 */
export function search_matches(query: string, remove_accents: boolean, lower: string, original: string): boolean;

/**
 * Parse metadata for UI builders. Same grammar, errors and folds as native.
 */
export function search_query_json(query: string, remove_accents: boolean): string;

/**
 * UTF-16 search evidence, capped by limit. First mode retains zero-width hits
 * and considers all positive terms; multi-range mode uses the satisfied group.
 */
export function search_spans_json(query: string, remove_accents: boolean, text: string, limit: number, first: boolean): string;

/**
 * Bounded original UTF-16 evidence, O(text × needle scalars).
 */
export function search_substring_spans_json(text: string, needle: string, limit: number, remove_accents: boolean): string;

/**
 * What a reader of a block's drawn text needs ([`block_text::shown_json`]). O(block bytes).
 */
export function shown_block_json(raw: string, is_org: boolean): string;

/**
 * Split already-parsed linkable property values with the native separator.
 * O(value bytes), without parsing or I/O. Empty members retain their position.
 */
export function split_linkable_property(value: string): string[];

/**
 * How a tag naming `name` is written (`tine_text::tags::tag_for`).
 */
export function tag_for(name: string): string;

/**
 * Fold a JS-trimmed tag spelling for facet/sheet membership via `tine_text::tags::fold`.
 */
export function tag_member_key(trimmed: string): string;

/**
 * Deduplicate JS-trimmed visible tag candidates in one batch via `tine_text::tags::members`.
 */
export function tag_members(candidates: string[]): string[];

/**
 * The checkbox a task marker draws: true checked, false empty, undefined none.
 */
export function task_checkbox_state(marker: string): boolean | undefined;

/**
 * Set or clear a block's own numbered-list property.
 */
export function with_own_numbered(raw: string, is_org: boolean, enabled: boolean): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_browsergraph_free: (a: number, b: number) => void;
    readonly __wbg_nameindex_free: (a: number, b: number) => void;
    readonly absent_link_is_journal: (a: number, b: number, c: number, d: number, e: number, f: number) => number;
    readonly authored_body_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number];
    readonly block_may_have_logbook: (a: number, b: number) => number;
    readonly block_reference_names: (a: number, b: number, c: number) => [number, number];
    readonly browsergraph_capture_quick_switch_json: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly browsergraph_config_problem_json: (a: number) => [number, number, number, number];
    readonly browsergraph_create_written_page_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_delete_file_json: (a: number, b: number, c: number, d: bigint) => [number, number, number, number];
    readonly browsergraph_delete_page_json: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly browsergraph_export_query_subtrees_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_get_backlink_filter_context_json: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly browsergraph_get_backlinks_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_get_block_ref_counts_json: (a: number) => [number, number, number, number];
    readonly browsergraph_get_block_referrers_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_get_page_by_path_json: (a: number, b: number, c: number, d: number, e: bigint) => [number, number, number, number];
    readonly browsergraph_get_page_json: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly browsergraph_get_unlinked_refs_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_graph_meta_json: (a: number) => [number, number, number, number];
    readonly browsergraph_journal_content_days_json: (a: number) => [number, number, number, number];
    readonly browsergraph_journal_feed_page_json: (a: number, b: number, c: number, d: bigint, e: number, f: number, g: bigint) => [number, number, number, number];
    readonly browsergraph_list_template_names_json: (a: number) => [number, number, number, number];
    readonly browsergraph_list_templates_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_name_snapshot_json: (a: number, b: bigint) => [number, number, number, number];
    readonly browsergraph_new: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly browsergraph_page_alias_group_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_page_backlink_counts_json: (a: number) => [number, number, number, number];
    readonly browsergraph_page_icons_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_page_inventory_json: (a: number) => [number, number, number, number];
    readonly browsergraph_page_modified_json: (a: number) => [number, number, number, number];
    readonly browsergraph_parse_query_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly browsergraph_preview_block_json: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly browsergraph_published_page_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_query_explain_empty_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly browsergraph_query_facets_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_query_run_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly browsergraph_read_journal_file_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_replace_files: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly browsergraph_resolve_blocks_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_resolve_page_json: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly browsergraph_run_graph_search_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly browsergraph_search_json: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly browsergraph_share_depth: (a: number, b: number) => number;
    readonly browsergraph_submit_page_json: (a: number, b: number, c: number, d: number, e: number, f: bigint) => [number, number, number, number];
    readonly browsergraph_tagged_pages_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly browsergraph_version: (a: number, b: number, c: number) => bigint;
    readonly browsergraph_written_proposal_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly builtin_macro: (a: number, b: number) => [number, number];
    readonly canonical_group_field: (a: number, b: number) => [number, number];
    readonly color_only_styles: (a: number, b: number, c: number, d: number, e: number, f: number, g: any) => [number, number];
    readonly comment_quote: (a: number, b: number) => [number, number, number, number];
    readonly dto_authored_id: (a: number, b: number) => [number, number];
    readonly edit_block_regions_json: (a: number, b: number, c: number, d: any, e: any) => [number, number, number, number];
    readonly editor_offset_of_raw: (a: number, b: number, c: number, d: any, e: number, f: number, g: number) => [number, number, number];
    readonly editor_text_join: (a: number, b: number, c: number, d: number, e: number, f: any, g: number, h: number, i: number, j: number) => [number, number, number, number];
    readonly editor_text_join_session: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number, j: number, k: number) => [number, number, number, number];
    readonly editor_text_json: (a: number, b: number, c: number, d: any, e: number, f: number) => [number, number, number, number];
    readonly favorite_row: (a: number, b: number, c: number) => [number, number];
    readonly fold_property_keys: (a: number, b: number) => [number, number];
    readonly format_journal_date: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly header_tokens_json: (a: number, b: number, c: number) => [number, number];
    readonly hidden_from_all_pages: (a: number, b: number) => number;
    readonly hide_policy_hides: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly highlight_page_asset: (a: number, b: number) => [number, number];
    readonly highlight_page_name: (a: number, b: number) => [number, number];
    readonly img_args: (a: number, b: number) => [number, number];
    readonly install_panic_hook: () => void;
    readonly is_block_id: (a: number, b: number) => number;
    readonly is_og_built_in_property: (a: number, b: number) => number;
    readonly is_query_macro_name: (a: number, b: number) => number;
    readonly is_render_hidden_prop: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly is_render_hidden_property_identity: (a: number, b: number) => number;
    readonly journal_day_json: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly last_panic: () => [number, number];
    readonly link_anchor_route: (a: number, b: number) => number;
    readonly link_browser_handoff: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number];
    readonly link_has_web_prefix: (a: number, b: number) => number;
    readonly link_media_http_allowed: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly link_preview_resource: (a: number, b: number) => number;
    readonly link_refused_scheme: (a: number, b: number) => number;
    readonly link_scheme_name: (a: number, b: number) => [number, number];
    readonly link_scheme_prefix_bytes: () => number;
    readonly linkable_property_names: (a: number, b: number, c: number) => [number, number];
    readonly local_target_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number) => [number, number];
    readonly logbook_apply_marker_transition: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number];
    readonly logbook_info_json: (a: number, b: number, c: number) => [number, number];
    readonly lsdoc_tag: () => [number, number];
    readonly mime_from_path: (a: number, b: number) => [number, number];
    readonly missing_feed_head: (a: number, b: number) => number;
    readonly nameindex_apply: (a: number, b: number, c: number) => [number, number, number];
    readonly nameindex_identity: (a: number, b: number, c: number) => [number, number];
    readonly nameindex_load: (a: number, b: number, c: number) => [number, number, number];
    readonly nameindex_new: (a: bigint) => number;
    readonly nameindex_resolve: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly namespace_ancestors: (a: number, b: number) => [number, number];
    readonly nested_reference_ranges: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly ordered_list_glyph: (a: number, b: number) => [number, number];
    readonly outline_apply_json: (a: number, b: number) => [number, number, number, number];
    readonly outline_fits: (a: number, b: number, c: number) => number;
    readonly outline_reads_json: (a: number, b: number) => [number, number, number, number];
    readonly own_numbered: (a: number, b: number) => [number, number, number];
    readonly page_alias_spellings: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly page_file_format: (a: number, b: number) => [number, number];
    readonly page_header_json: (a: number, b: number) => [number, number];
    readonly page_identity_key: (a: number, b: number) => [number, number];
    readonly page_opening_groups_json: (a: number, b: number, c: number) => [number, number];
    readonly page_parts_with_property: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly page_preamble_content_json: (a: number, b: number, c: number) => [number, number];
    readonly page_regions_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly parse_block_bundle_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly parse_block_json: (a: number, b: number, c: number) => [number, number];
    readonly parse_inline_json: (a: number, b: number, c: number) => [number, number];
    readonly parse_journal_format_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly paste_blocks_json: (a: number, b: number, c: number) => [number, number];
    readonly paste_ids_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly paste_outline_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly pdf_asset_file: (a: number, b: number) => [number, number];
    readonly pdf_asset_key: (a: number, b: number, c: number) => [number, number];
    readonly picked_over_json: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly property_line_json: (a: number, b: number) => [number, number];
    readonly query_edn_json: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly query_macro_extents_json: (a: number, b: number) => [number, number];
    readonly query_macro_is_tql: (a: number, b: number) => number;
    readonly query_suffix_json: (a: number, b: number, c: number, d: number) => [number, number];
    readonly raw_byte_of_editor: (a: number, b: number, c: number, d: any, e: number, f: number, g: number) => [number, number, number];
    readonly reference_target_name: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => [number, number];
    readonly removal_refs_json: (a: number, b: number, c: number) => [number, number, number, number];
    readonly render_block_html: (a: number, b: number, c: number) => [number, number];
    readonly replay_highlights: (a: number, b: number) => [number, number, number, number];
    readonly resolve_date_token: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => number;
    readonly search_fold: (a: number, b: number, c: number) => [number, number];
    readonly search_matches: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => number;
    readonly search_query_json: (a: number, b: number, c: number) => [number, number];
    readonly search_spans_json: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number];
    readonly search_substring_spans_json: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number];
    readonly shown_block_json: (a: number, b: number, c: number) => [number, number];
    readonly split_linkable_property: (a: number, b: number) => [number, number];
    readonly tag_for: (a: number, b: number) => [number, number];
    readonly tag_member_key: (a: number, b: number) => [number, number];
    readonly tag_members: (a: number, b: number) => [number, number];
    readonly task_checkbox_state: (a: number, b: number) => number;
    readonly with_own_numbered: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
