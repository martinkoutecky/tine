// In-browser block parser — synchronous, via lsdoc compiled to WebAssembly.
// ===========================================================================
// Replaces the old Tauri `parse_blocks` IPC + the async `astParse.ts` batch cache.
// `lsdoc` (the same Rust parser the backend index uses) is compiled to wasm and
// vendored under ./wasm/ by `npm run build:wasm`. The wasm exposes
// `parse_block_json(raw, is_org) -> string` — the SAME `serde_json` encoding the
// IPC path used, which `./ast.ts` mirrors 1:1 — so `JSON.parse` yields `Block[]`
// with zero re-verification.
//
// Production loads the pinned binary beside this chunk. Other builds
// keep explicit bytes, including the self-contained published viewer.
declare const __TINE_PARSER__: { name: string; integrity: string };

import { createSignal } from "solid-js";
import init, { parse_block_bundle_json, shown_block_json, parse_inline_json, edit_block_regions_json, editor_text_json, editor_offset_of_raw, raw_byte_of_editor, editor_text_join, editor_text_join_session, block_may_have_logbook, hide_policy_hides, outline_apply_json, outline_reads_json, outline_fits, paste_ids_json, paste_outline_json, removal_refs_json, lsdoc_tag, __tineReinstantiate } from "../interface/wasm/lsdoc_wasm.js";
import { WASM_B64, LSDOC_TAG } from "../interface/wasm/lsdoc_wasm_bytes";
import type { Block, MacroInline, Inline } from "./ast";
import type { OutlineNode } from "./outline";
import { ParseRetention } from "./parseRetention";
import { base64ToBytes } from "../interface/wasmBytes";

// `ready` is a Solid signal so components (AstBody) reactively render once the
// parser is loaded. In the normal flow init is awaited before mount, so it's
// already true at first paint (no flash); the signal is the safety net for any
// path that renders before init resolves.
const [ready, setReady] = createSignal(false);
const [failed, setFailed] = createSignal(false);
let initPromise: Promise<void> | null = null;

/** Instantiate the wasm parser once (idempotent). Main awaits it before paint;
 *  Capture starts it before paint and defers structural reads until ready.
 *  Async (not `initSync`) so the vendored module compiles off the
 *  synchronous-compile size limit some engines enforce on the main thread. */
export function initParser(): Promise<void> {
  if (ready()) return Promise.resolve();
  if (!initPromise) {
    const bytes = import.meta.env.MODE === "production"
      ? fetch(new URL(__TINE_PARSER__.name, import.meta.url), { integrity: __TINE_PARSER__.integrity, redirect: "error" }).then(r => r.arrayBuffer())
      : base64ToBytes(WASM_B64);
    initPromise = init({ module_or_path: bytes })
      .then(() => {
        setReady(true);
        // DOM marker so verification (and a human) can confirm the wasm parser is
        // live in WebKitGTK — NOT silently masked by the fallback renderer. The
        // init-failure banner (plan §4) keys off the "failed" state too.
        if (typeof document !== "undefined") document.documentElement.dataset.lsdocParser = "ready";
        // Diagnostic only — the hard stale-wasm guard is in build-wasm.mjs.
        if (lsdoc_tag() !== LSDOC_TAG) {
          console.warn("lsdoc-wasm tag mismatch");
        }
      })
      .catch((e) => {
        setFailed(true);
        if (typeof document !== "undefined") document.documentElement.dataset.lsdocParser = "failed";
        throw e;
      });
  }
  return initPromise;
}

/** True (reactive) once the wasm parser is loaded and `parseBlock` is safe to
 *  call. Read inside JSX so a component re-renders when init resolves. */
export function parserReady(): boolean {
  return ready();
}

/** True (reactive) if the wasm parser failed to load — drives the app-level
 *  "renderer failed" banner so a failure isn't a silently degraded app. */
export function parserFailed(): boolean {
  return failed();
}

// Byte-bounded history; weak reuse keeps current ASTs warm without owning text.
const cache = new ParseRetention();
export const parseCacheStats = () => cache.stats();
export const clearParseCache = () => cache.clear();
const quarantined = new WeakSet<Block[]>();
let anyRefused = false; // until a block read is refused, no reader pays for looking
export type ByteRange = [number, number];
export interface RegionProperty {
  key: string; value: string; line: ByteRange; key_range: ByteRange; value_range: ByteRange; region: number; primary: boolean;
  /** Only `false`, on a line that belongs to a quote or a list item, not to the block's own properties. */
  sheet_field?: false;
  /** Only where unusual: a `#+key:` line, a row of a legacy drawer. The core reads both back. */
  directive?: true; applicable?: false;
}
/** A block-level literal container lsdoc accepted; offsets are UTF-8 bytes. `close_start` begins the
 * container's last non-blank line (its closer); `delim_end` ends the opener's delimiter token. */
export interface RegionLiteralBlock {
  kind: "src" | "example" | "quote" | "other"; lang: string; range: ByteRange; open_end: number; close_start: number; delim_end: number;
}
/** The editor-state policy for a fence still being typed (named policy in `block_regions.rs`). */
export interface RegionOpenFence { lang: string; start: number; open_end: number; delim_end: number }
type FoldState = "absent" | "authored" | "expanded" | "collapsed";
export interface BlockRegions {
  header: {
    marker: string | null; priority: string | null; heading: number | null;
    marker_range: ByteRange | null; priority_range: ByteRange | null;
  };
  literals: ByteRange[];
  property_regions: ByteRange[];
  properties: RegionProperty[];
  planning: { kind: string; line: ByteRange; timestamp: ByteRange; date: unknown }[];
  drawers: { name: string; range: ByteRange; close: number; clocks: ByteRange[] }[];
  id: RegionProperty | null;
  quarantined: boolean;
  literal_blocks: RegionLiteralBlock[];
  open_fence: RegionOpenFence | null;
  /** lsdoc's headline end when it is not the first line's end (Rust `BlockRegions::headline_end`). */
  headline_end: number | null;
  /** Where each heading's text begins (Rust `BlockRegions::headings`). */
  headings: number[];
  /** Org property regions shown as text (Rust `BlockRegions::opaque_regions`); absent when none. */
  opaque_regions?: number[];
}
/** An accepted identity value carried with the exact editor buffer that owns
 * it. Coordinates are deliberately absent: inserting hidden rows moves spans. */
export interface BlockIdentityFacts { raw: string; format: "md" | "org"; value: string | null }
const soleMacroCache = new WeakMap<Block[], MacroInline | null>();
const ownNumberedCache = new WeakSet<Block[]>();
export const parsedOwnNumbered = (blocks: Block[]): boolean => ownNumberedCache.has(blocks);
/** The core's answer for one field: `start`, the first byte of its value in the block's text, null when not known, and from
 *  {@link parseShown} the inline run of its value, null where the value is drawn as written. */
type Field = [key: string, value: string, start?: number | null, tree?: Inline[] | null];
const propertiesCache = new WeakMap<Block[], Field[]>();
const EMPTY_PROPERTIES: readonly Field[] = [];
export const parsedPropertiesOf = (blocks: Block[]): readonly Field[] => propertiesCache.get(blocks) ?? EMPTY_PROPERTIES;
const regionCache = new WeakMap<Block[], BlockRegions>();
const foldStateCache = new WeakMap<BlockRegions, FoldState>();
type VisibleTag = readonly [name: string, span: ByteRange | null];
const visibleTagCache = new WeakMap<Block[], VisibleTag[]>();
const NO_VISIBLE_TAGS: readonly VisibleTag[] = [];

/** Bare tag spellings and their raw UTF-8 spans from the titled block read. */
export function visibleTagsOf(blocks: Block[]): readonly VisibleTag[] {
  return visibleTagCache.get(blocks) ?? NO_VISIBLE_TAGS;
}

export interface RenderPlanning {
  kind: "Scheduled" | "Deadline";
  span_start: number;
  line_start: number;
  value: string | null;
  has_trailing_body: boolean;
  top_level: boolean;
  facet: boolean;
}
const renderPlanningCache = new WeakMap<Block[], RenderPlanning[]>();
const EMPTY_RENDER_PLANNING: readonly RenderPlanning[] = [];

export function renderPlanningOf(blocks: Block[]): readonly RenderPlanning[] {
  return renderPlanningCache.get(blocks) ?? EMPTY_RENDER_PLANNING;
}


function quarantine(key: string, text: string): Block[] {
  const blocks: Block[] = [{ kind: "paragraph", inline: [{ k: "plain", text }] }];
  quarantined.add(blocks);
  anyRefused = true;
  regionCache.set(blocks, { header: { marker: null, priority: null, heading: null, marker_range: null, priority_range: null },
    literals: [[0, new TextEncoder().encode(text).length]], property_regions: [], properties: [],
    planning: [], drawers: [], id: null, quarantined: true, literal_blocks: [], open_fence: null,
    headline_end: null, headings: [] });
  return cache.remember(key, blocks, text.length * 2 + 512);
}

export function isQuarantined(blocks: Block[]): boolean {
  return quarantined.has(blocks);
}

const readKey = (text: string, isOrg: boolean, untitled: boolean) => (untitled ? "u" : "") + (isOrg ? "o\n" : "m\n") + text;

/** What is shown for `text` if a block read of it, titled or untitled, has been refused. Every other reader of a
 *  block's text asks this first: the same text stops the parser again. */
export function refusedRead(text: string, isOrg: boolean): Block[] | undefined {
  if (!anyRefused) return;
  for (const untitled of [false, true]) {
    const hit = cache.get(readKey(text, isOrg, untitled));
    if (hit && quarantined.has(hit)) return hit;
  }
}

// A/B instrumentation: counts parseBlock calls (cold misses + warm hits) so the
// lazy-body virtualization win is measurable on a large page
// (`window.__tineParseStats`). On in dev always; in a PRODUCTION build (what the
// perf bench runs via `vite preview`) it stays off unless `window.__tineBench` is
// set before boot — `import.meta.env.DEV` is a compile-time constant, so for
// normal users the whole path is dead-code-eliminated and never runs.
function statsEnabled(): boolean {
  return (
    import.meta.env.DEV ||
    (typeof window !== "undefined" && (window as unknown as { __tineBench?: boolean }).__tineBench === true)
  );
}
function bumpParseStats(hit: boolean) {
  if (typeof window === "undefined") return;
  const w = window as unknown as { __tineParseStats?: { calls: number; hits: number; misses: number } };
  const s = (w.__tineParseStats ??= { calls: 0, hits: 0, misses: 0 });
  s.calls++;
  if (hit) s.hits++;
  else s.misses++;
}

/** Parse one block body (the blockView-stripped `view.lines.join("\n")`) into
 *  lsdoc's render AST. Synchronous — `initParser()` must have resolved first.
 *  `untitled`: text that is no block (a page's opening text), read with an
 *  empty title so nothing is lifted off its first line as a block header.
 *  `"line"`: a one-line text that is no block body (a property value, a breadcrumb,
 *  a preview line), read as inline markup alone: no marker, heading or other block
 *  opener, which whoever took the line out of its block has already read. */
export function parseBlock(text: string, isOrg: boolean, untitled: boolean | "line" = false): Block[] {
  if (!ready()) {
    throw new Error("parseBlock called before initParser() resolved");
  }
  if (untitled === "line") return readLine(text, isOrg);
  const key = readKey(text, isOrg, untitled);
  const hit = cache.get(key);
  if (hit !== undefined) {
    if (statsEnabled()) bumpParseStats(true);
    return hit;
  }
  if (statsEnabled()) bumpParseStats(false);
  if (refusedRead(text, isOrg)) return quarantine(key, text);
  let json: string;
  try {
    json = parse_block_bundle_json(text, isOrg, untitled);
  } catch {
    __tineReinstantiate();
    try {
      json = parse_block_bundle_json(text, isOrg, untitled);
    } catch {
      __tineReinstantiate();
      return quarantine(key, text);
    }
  }
  const bundle = JSON.parse(json) as { blocks: Block[]; regions: BlockRegions; fold: FoldState; render_planning: RenderPlanning[]; sole_macro: [number, number] | null; visible_tags?: VisibleTag[]; own_numbered?: boolean; properties?: Field[] };
  const at = bundle.sole_macro;
  soleMacroCache.set(bundle.blocks, at ? ((bundle.blocks[at[0]] as { inline: Inline[] }).inline[at[1]] as MacroInline) : null);
  if (bundle.fold !== "absent") foldStateCache.set(bundle.regions, bundle.fold);
  regionCache.set(bundle.blocks, bundle.regions);
  if (bundle.own_numbered) ownNumberedCache.add(bundle.blocks);
  if (bundle.properties) propertiesCache.set(bundle.blocks, bundle.properties);
  if (bundle.render_planning.length) renderPlanningCache.set(bundle.blocks, bundle.render_planning);
  if (bundle.visible_tags?.length) visibleTagCache.set(bundle.blocks, bundle.visible_tags);
  return cache.remember(key, bundle.blocks, json.length);
}

/** {@link parseBlock} of a line: one paragraph holding its inline run, empty when the parser refuses it. */
function readLine(text: string, isOrg: boolean): Block[] {
  const key = (isOrg ? "io\n" : "im\n") + text;
  const hit = cache.get(key);
  if (hit) return hit;
  let json = "null";
  try {
    json = parse_inline_json(text, isOrg);
  } catch {
    __tineReinstantiate();
  }
  const inline = (JSON.parse(json) as Inline[] | null) ?? [];
  return cache.remember(key, [{ kind: "paragraph", inline }], json.length);
}

/** {@link parseBlock} for a reader of the drawn text alone, over every block of a page: the same tree and fields, with the
 *  run of each field's value, and without what only an edit, a drawing or a place in the source asks for. Not kept. O(block bytes). */
export function parseShown(raw: string, isOrg: boolean): Block[] {
  const refusedKey = (isOrg ? "xo\n" : "xm\n") + raw, refused = cache.get(refusedKey) ?? refusedRead(raw, isOrg);
  if (refused) return refused;
  let read: { blocks: Block[]; properties?: Field[] };
  try {
    read = JSON.parse(shown_block_json(raw, isOrg));
  } catch {
    // A block or a value the parser refuses: `parseBlock` says what is shown instead. A refusal restarts the core
    // (and with it the names index), so the answer is kept and the text read is not asked again.
    return cache.remember(refusedKey, parseBlock(raw, isOrg), raw.length * 2 + 512);
  }
  if (read.properties) propertiesCache.set(read.blocks, read.properties);
  return read.blocks;
}

/** Raw UTF-8 regions from the render cache: O(block bytes) on a cold miss,
 * zero additional parses on a warm AST. Never call from a typing handler. */
export function blockRegions(raw: string, format: "md" | "org" = "md"): BlockRegions {
  if (!parserReady()) throw new Error("Structural edit refused: parser is not ready");
  return regionCache.get(parseBlock(raw, format === "org"))!;
}
/** Primary fold-row state from the cached Wasm block bundle. A cold read parses only this block. */
export function blockFoldState(raw: string, format: "md" | "org"): FoldState {
  return parserReady() ? foldStateCache.get(blockRegions(raw, format)) ?? "absent" : "absent";
}
/** What removing these blocks does to block references (`tine_outline::outline::removal_refs`,
 * shared with `tine delete`): the persisted `id::`s removed, and how many of their
 * referrers go with them (once per target). `withContent` false: the text survives
 * (a merge), so none does. O(removed bytes). */
export function removalRefs(blocks: readonly (readonly [raw: string, format: "md" | "org"])[], withContent: boolean): { targets: string[]; removed_with: number } {
  return JSON.parse(removal_refs_json(JSON.stringify(blocks.map(([raw, format]) => [raw, format === "org"])), withContent));
}
/** Parser-owned splice for one block. Warm regions avoid parsing; parse traps
 * refuse visibly by throwing. Callers must retain raw on refusal. */
export function editBlock(raw: string, format: "md" | "org", request: object): string {
  const regions = blockRegions(raw, format);
  if (regions.quarantined) throw new Error("Structural edit refused: block parsing is quarantined");
  return edit_block_regions_json(raw, format === "org", regions, request);
}

/** The editor's view of one block (outline kernel `editor_text`, twin 13):
 * `policy` is a kernel `HidePolicy` as JSON. O(block bytes) once per (raw,
 * policy) while the block's regions stay cached; warm calls are a map lookup. */
const editorTextCache = new WeakMap<BlockRegions, Map<string, { visible: string; hidden: string }>>();
export function editorText(raw: string, format: "md" | "org", policy: string): { visible: string; hidden: string } {
  const regions = blockRegions(raw, format);
  let byPolicy = editorTextCache.get(regions);
  if (!byPolicy) editorTextCache.set(regions, (byPolicy = new Map()));
  let text = byPolicy.get(policy);
  if (!text) byPolicy.set(policy, (text = JSON.parse(editor_text_json(raw, format === "org", regions, policy)) as { visible: string; hidden: string }));
  return { visible: text.visible, hidden: text.hidden };
}
/** The editor (UTF-16) offset of raw UTF-16 offset `rawUtf16` under `policy`. */
export function editorOffsetOfRaw(raw: string, format: "md" | "org", policy: string, rawUtf16: number): number {
  return editor_offset_of_raw(raw, format === "org", blockRegions(raw, format), policy, Math.max(0, rawUtf16));
}
/** The raw UTF-8 byte offset (the kernel verbs' unit) of editor offset `editorUtf16`. */
export function rawByteOfEditor(raw: string, format: "md" | "org", policy: string, editorUtf16: number): number {
  return raw_byte_of_editor(raw, format === "org", blockRegions(raw, format), policy, Math.max(0, editorUtf16));
}
/** Editor text plus its hidden lines back to raw (`editor_text::join_with`). */
export function mayHaveLogbook(raw: string): boolean {
  return parserReady() && block_may_have_logbook(raw);
}
export function editorTextJoin(visible: string, hidden: string, format: "md" | "org", source?: string, policy?: string): string {
  // Nothing hidden is the only case before the parser is ready (splitProps
  // hides nothing then), and joining it is the identity.
  if (!hidden) return visible;
  if (format !== "org" && !mayHaveLogbook(hidden)) return editor_text_join(visible, hidden, false, null, source, policy);
  const regions = blockRegions(visible, format);
  if (regions.quarantined) throw new Error("Structural edit refused: block parsing is quarantined");
  return editor_text_join(visible, hidden, format === "org", regions, source, policy);
}
export function editorTextJoinSession(visible: string, hidden: string, format: "md" | "org", source: string, policy: string, replaced: boolean, assigning = false): [string, boolean, boolean, string | null | undefined, boolean] {
  if (!hidden && (assigning || !source.includes(":")) && !mayHaveLogbook(visible)) return [visible, replaced, false, undefined, true];
  return JSON.parse(editor_text_join_session(visible, hidden, format === "org", source, policy, replaced, assigning));
}
/** Whether kernel hide `policy` (JSON) hides property `key`. */
export function hidePolicyHides(policy: string, key: string, properties: readonly (readonly [string, string])[]): boolean {
  return hide_policy_hides(policy, key, JSON.stringify(properties));
}
/** One outline-kernel verb (`outline::apply`); see `document/kernel.ts`. */
export function outlineApply(request: string): string {
  if (!parserReady()) throw new Error("Structural edit refused: parser is not ready");
  return outline_apply_json(request);
}
/** The blocks an outline verb (JSON) reads (`outline::Verb::reads`). */
export function outlineReads(verb: string): string {
  if (!parserReady()) throw new Error("Structural edit refused: parser is not ready");
  return outline_reads_json(verb);
}
/** Whether `nodes` fit under the kernel's depth cap with their roots at depth
 *  `first` (`outline::fits`, the insert's own rule). A forest too deep to
 *  serialize is far past the cap. O(nodes). */
export function fitsUnderDepthCap(first: number, nodes: readonly OutlineNode[]): boolean {
  if (!parserReady()) throw new Error("Structural edit refused: parser is not ready");
  let json: string;
  try { json = JSON.stringify(nodes); } catch { return false; }
  return outline_fits(json, first);
}

/** All pasted ID claims to look up, in each node's source format. O(pasted bytes). */
export function pasteIds(nodes: readonly OutlineNode[], format: "md" | "org"): string[] | null {
  if (!parserReady()) throw new Error("Structural edit refused: parser is not ready");
  return JSON.parse(paste_ids_json(JSON.stringify(nodes), format === "org"));
}

/** Parse pasted text into outline nodes (`tine_text::paste_outline`). A `sheet` cell takes only an indented
 *  outline: null is text to write as is, [] an outline past the size bound. */
export function pasteOutline(text: string, format: "sheet"): OutlineNode[] | null;
export function pasteOutline(text: string, format?: "md" | "org"): OutlineNode[];
export function pasteOutline(text: string, format: "md" | "org" | "sheet" = "md"): OutlineNode[] | null {
  return (format === "sheet" || text.length <= 64 * 1024 * 1024) && parserReady() ? JSON.parse(paste_outline_json(text, format === "org", format === "sheet" ? undefined : false)) : [];
}
/** Plain-text clipboard admission + parse (`tine_text::paste_outline`). */
export function pastedPlainBlocks(text: string, format: "md" | "org"): OutlineNode[] | null {
  return text.length <= 64 * 1024 * 1024 && parserReady() ? JSON.parse(paste_outline_json(text, format === "org", true)) : null;
}

/** Sole visible macro from the native AST policy (standalone_macro::sole_macro).
 * O(1) on a warm block; cold parsing is O(block bytes), with no second parse. */
export function soleBlockMacro(raw: string, format: "md" | "org" = "md"): MacroInline | null {
  // Candidate admission only: without an opening token there cannot be a macro.
  // Positive classification still belongs entirely to the native AST policy.
  if (!parserReady() || !raw.includes("{{")) return null;
  return soleMacroCache.get(parseBlock(raw, format === "org")) ?? null;
}

const propertyInlineCache = new WeakMap<RegionProperty, Inline[]>();
/** Inline syntax of one accepted property value, using lsdoc's bounded inline
 * door. O(value bytes) cold, O(1) warm; coordinates start at the value's byte 0.
 * Refusal throws, preserving source rather than dropping unreadable content. */
export function propertyValueInline(property: RegionProperty, format: "md" | "org"): Inline[] {
  const cached = propertyInlineCache.get(property);
  if (cached) return cached;
  const inline = JSON.parse(parse_inline_json(property.value, format === "org")) as Inline[] | null;
  if (!inline) throw new Error("Inline export refused: property value is too deep");
  propertyInlineCache.set(property, inline);
  return inline;
}
