import { msg, render } from "../i18n/index";
// Parser helpers for reading/editing a block's properties or a page pre-block.
// Standard editor policies additionally read the current graph's hidden keys.

import { displayMathOpenAfter, closesDisplayMath, fenceExitTrim } from "./fences";
import type { Format } from "./ast";
import { blockRegions, editorOffsetOfRaw, editorText, editorTextJoin, editorTextJoinSession, mayHaveLogbook, hidePolicyHides, parserReady, rawByteOfEditor } from "./parse";
import { utf8ToUtf16Cursor } from "./utf16Cursor";
import { reportUiFailure } from "../uiFailure";
import { graphConfig } from "../graphSession";

import { property_line_json, page_regions_json, page_header_json, page_preamble_content_json, page_opening_groups_json, page_parts_with_property } from "../interface/wasm/lsdoc_wasm.js";
import { propertiesByIdentity, propertyKeyCanCreate, propertyKeyIdentities } from "./propertyKey";

// Deferred catalog messages; property getters resolve in the consuming computation.
const UI_MESSAGES = {
  "editor-aliases": msg("editor-aliases"),
  "editor-other-names-this-page-answers-to-in-links-comma-separated": msg("editor-other-names-this-page-answers-to-in-links-comma-separated"),
  "editor-tags": msg("editor-tags"),
  "editor-page-level-tags-comma-separated": msg("editor-page-level-tags-comma-separated"),
  "editor-display-title": msg("editor-display-title"),
  "editor-the-page-s-name-links-follow": msg("editor-the-page-s-name-links-follow"),
  "editor-icon": msg("editor-icon"),
  "editor-an-emoji-character-shown-with-the-title": msg("editor-an-emoji-character-shown-with-the-title"),
  "editor-public": msg("editor-public"),
  "editor-include-this-page-when-exporting-publishing-public-pages": msg("editor-include-this-page-when-exporting-publishing-public-pages"),
};

/** Native accepted line grammar; callers choose placement and authoring policy. */
export function acceptedPropertyLine(line: string): { key: string; value: string } | null {
  if (!line) return null;
  const pair = JSON.parse(property_line_json(line)) as [string, string] | null;
  return pair ? { key: pair[0], value: pair[1] } : null;
}

/** Markdown value position accepted by the persisted line parser. The caller
 * excludes fenced lines. Org has no OG value-search trigger (6e7afa8eb,
 * handler/editor.cljs:1907-1924,2211-2226), so drawer authoring stays literal.
 * Intentional OG difference: Markdown values need no prior name selection.
 * Parse only the current line, never the whole block on each keystroke. */
export function propertyValuePosition(raw: string, before: string, lineStart: number, format: Format): { key: string; start: number } | null {
  if (format !== "md") return null;
  const delimiter = before.indexOf("::");
  if (delimiter === -1 || before.length <= delimiter + 2) return null;
  // The parser also accepts a tab-only empty value. Only that form depends on
  // the rest of the line, since a nonempty value must begin with a space.
  let property = acceptedPropertyLine(before);
  if (property && property.value === "" && before[delimiter + 2] !== " ") {
    const newline = raw.indexOf("\n", lineStart + before.length);
    property = acceptedPropertyLine(raw.slice(lineStart, newline === -1 ? raw.length : newline));
  }
  if (!property || !before.startsWith(property.key) || !isEditablePropertyKey(property.key)) return null;
  return { key: property.key, start: lineStart + property.key.length + 2 };
}

/** Whether a property key is admitted for authoring (`key-admission`, M1):
 *  delegates to the single core owner (`property_keys::block_property_key_formats`)
 *  via `propertyKeyCanCreate`. Cost O(key) on first lookup, O(1) cached. */
export function isEditablePropertyKey(key: string, format: Format = "md"): boolean {
  return parserReady() && propertyKeyCanCreate(key, format);
}

/** A Markdown page header as the parser's one owner answers it (Rust `page_preamble::page_header`,
 * from `block_regions::mapped_regions`): the property lines of the first property node, when only
 * blank lines precede it, up to its first line that is no property; everything else is prose.
 * Offsets here are UTF-16: `end` is the end of the last header line (newline excluded), `line` is
 * the 0-based line index. */
interface PageHeader {
  end: number;
  entries: { key: string; value: string; line: number }[];
  /** Every line is a page property (Rust `PageHeader::whole`). */
  whole: boolean;
  /** The first non-blank line that is no page property (Rust `PageHeader::stray`). */
  stray: number | null;
  /** `whole` and no block-scoped key, untrimmed (Rust `PageHeader::candidate`). */
  candidate: boolean;
}
const NO_HEADER: PageHeader = { end: 0, entries: [], whole: false, stray: null, candidate: false };
let lastHeader: { raw: string; header: PageHeader } | undefined;

function pageHeader(raw: string): PageHeader {
  // Every header line holds `::`; without one there is nothing to parse.
  if (!raw.includes("::") || !parserReady()) return NO_HEADER;
  if (lastHeader?.raw === raw) return lastHeader.header;
  let json: string;
  try {
    json = page_header_json(raw);
  } catch (error) {
    // A parser trap (the glue already recovered a fresh instance) must not take the page down:
    // read it as "no header" for this text, the same answer as before the parser is ready, and say so (I-9).
    reportUiFailure("page-header-read", error);
    return NO_HEADER;
  }
  const parsed = JSON.parse(json) as PageHeader;
  const header = { end: utf8ToUtf16Cursor(raw)(parsed.end), entries: parsed.entries.map(({ key, value, line }) => ({ key, value, line })), whole: parsed.whole, stray: parsed.stray, candidate: parsed.candidate };
  lastHeader = { raw, header };
  return header;
}

/** A complete page header: every line is a page property (Rust `page_header_only`; an empty
 * line ends the header, as in Logseq). */
export function isPageHeaderPropertiesOnly(raw: string): boolean {
  return pageHeader(raw).whole;
}

/** The first line that keeps `raw` from being a complete page header, as
 * `{ line, text }` (1-based line number, trimmed text), or null when `raw` is a
 * complete header or has no such line: the parser's first non-blank line that is
 * no page property (Rust `PageHeader::stray`, the line
 * {@link isPageHeaderPropertiesOnly} refuses), so a message built from it names
 * what that predicate refused. Unread (no `::`, or no parser) it is the first non-blank line.
 * `afterBlank`: the line is itself a `key:: value` property, kept out only by the blank line
 * before it, which ends the page properties. */
function pageHeaderBadLine(raw: string): { line: number; text: string; afterBlank: boolean } | null {
  const header = pageHeader(raw);
  if (header.whole) return null;
  const lines = raw.split("\n");
  const bad = header === NO_HEADER ? lines.findIndex((line) => line.trim() !== "") : header.stray;
  if (bad === null || bad < 0) return null;
  const afterBlank = bad > 0 && lines[bad - 1].trim() === "" && acceptedPropertyLine(lines[bad].replace(/\r$/, "")) !== null;
  return { line: bad + 1, text: lines[bad].trim(), afterBlank };
}

/** The ONE predicate for "this first root's raw is a page header" (Rust:
 * `PageHeader::candidate` / `is_page_header_candidate`, untrimmed). Display
 * (`firstPropertiesId`, Block), edit (`headerSources`, `beginPageHeaderEdit`,
 * `setRaw` title intent) and save-time promotion (`headerForFold`) all call it. */
export function isPropertiesOnly(raw: string): boolean {
  return pageHeader(raw).candidate;
}

type HeaderResult = string | null | { kind: "children" | "invalid" }
  | { kind: "line"; line: number; text: string; afterBlank: boolean };

/** A string is the header text, null leaves a bullet. Only a fold can refuse a marked draft or erase it with the exact empty string.
 * Enter's edge blanks belong to the editor. An unmarked bullet loses terminal
 * newlines only for projection, never for display. O(raw bytes). */
function firstHeader(raw: string, marked: boolean, fold = false): HeaderResult {
  if (marked && raw === "" && fold) return "";
  let text = marked ? withoutLeadingBlankLines(raw) : raw;
  if ((marked || fold) && text.endsWith("\n")) text = text.replace(/\n+$/, "");
  if (marked ? isPageHeaderPropertiesOnly(text) : isPropertiesOnly(text)) return text;
  if (!marked || !fold) return null;
  const bad = pageHeaderBadLine(text);
  return bad ? { kind: "line", ...bad } : { kind: "invalid" };
}

export function rendersAsPageHeader(raw: string, originatedFromPageHeader: boolean | undefined): boolean {
  return typeof firstHeader(raw, !!originatedFromPageHeader) === "string";
}

export function headerForFold(root: { raw: string; originatedFromPageHeader?: boolean; children: readonly string[] }): HeaderResult {
  if (root.children.length) return root.originatedFromPageHeader ? { kind: "children" } : null;
  return firstHeader(root.raw, !!root.originatedFromPageHeader, true);
}

/** Keep the trailing caret line while reading or leaving a live draft. */
export function withoutLeadingBlankLines(raw: string): string {
  return raw.replace(/^(?:[ \t]*\r?\n)+/, "");
}

/** Whether the textarea caret is on a complete `key:: value` line. This is
 * deliberately line-local: an empty line after a run of page properties is the
 * double-Enter exit sentinel, not another property line. The line is lsdoc's accepted
 * property line, under an editor-gesture policy of its own (column zero, no `#` key) that
 * decides only what Enter does; where the page header ends is `pageHeader`'s answer. */
export function caretOnPropertyLine(raw: string, caret: number): boolean {
  const c = Math.max(0, Math.min(caret, raw.length));
  const lineStart = raw.lastIndexOf("\n", c - 1) + 1;
  const nextNewline = raw.indexOf("\n", c);
  const line = raw.slice(lineStart, nextNewline === -1 ? raw.length : nextNewline);
  const property = acceptedPropertyLine(line);
  return property !== null && line.startsWith(property.key) && !property.key.startsWith("#");
}

/** Whether Enter at the caret adds a line to the block instead of splitting it, outside code and math:
 *  on a property line of a page header block, or in a `#+BEGIN_…` box, from after its start to before the
 *  end of its closer line (OG `thingatpt.cljs` `org-admonition&src-at-point`): note, tip, quote, query, export. */
export function enterAddsLine(raw: string, offset: number, format: Format, header: boolean): boolean {
  if (header && caretOnPropertyLine(raw, offset)) return true;
  if (!raw.includes("#+") || !parserReady()) return false;
  const at = utf8ToUtf16Cursor(raw);
  return blockRegions(raw, format).literal_blocks.some(b => {
    const from = at(b.range[0]), end = at(b.range[1]);
    const start = from + raw.slice(from, end).search(/\S/);
    return raw.startsWith("#+", start) && start < offset && offset < raw.slice(0, end).trimEnd().length;
  });
}

/** Split a Markdown page preamble into real page-property lines and ordinary
 * content. Property-looking text inside a fenced code block stays content.
 * `content` is the prose the page shows as its first block row: the Rust
 * answer (`page_preamble::preamble_content_range`), which the store's Linked
 * References, All pages counts and rename read as that block too (CM step 2
 * batch 8, I-12). */
export function splitPagePreamble(raw: string | null | undefined, format: Format = "md"): {
  properties: string | null;
  content: string | null;
  /** Exact suffix following the canonical header, including separator newlines.
   * Re-concatenating `properties + remainder` reproduces the original bytes. */
  remainder: string | null;
} {
  if (!raw) return { properties: null, content: null, remainder: null };
  if (format === "org") {
    if (!parserReady()) return { properties: raw, content: null, remainder: null };
    // Page properties can follow the prose (REG-CM-ORG-TEXT-BETWEEN-DIRECTIVES):
    // the owner's header is then the pre-block without it, so promoting the
    // prose keeps every header line.
    const split = JSON.parse(page_preamble_content_json(raw, true)) as [number, number, string] | null;
    if (!split) return { properties: raw, content: null, remainder: null };
    const at = utf8ToUtf16Cursor(raw);
    const [start, end] = [at(split[0]), at(split[1])];
    return { properties: split[2] || null, content: raw.slice(start, end), remainder: raw.slice(start) };
  }
  const { end, entries } = pageHeader(raw);
  const remainder = entries.length ? raw.slice(end) || null : raw;
  return {
    properties: entries.length ? raw.slice(0, end) : null,
    content: preambleContent(raw, entries.length > 0, remainder),
    remainder,
  };
}

/** A page's opening text split at its property nodes (D-20261119-PG):
 *  `group` pieces are top-level `key:: value` groups or `#+key: value`
 *  lines, whole source lines; the pieces between are block text, an empty one
 *  per blank line. In source order. The parser's answer
 *  (`page_preamble::opening_pieces`); without a parser, one text piece.
 *  O(text bytes). */
export function openingSegments(text: string, format: Format): { text: string; group: boolean }[] {
  if (!parserReady()) return [{ text, group: false }];
  const pieces: [boolean, string][] = JSON.parse(page_opening_groups_json(text, format === "org"));
  return pieces.map(([group, text]) => ({ group, text }));
}

/** The preamble prose (see {@link splitPagePreamble}). Without a parser (not
 * yet ready, or a trap) the header is unread, and the whole text, trimmed of
 * edge newlines, shows as ordinary text, the answer an unparseable header
 * has in Rust too. */
function preambleContent(raw: string, headed: boolean, remainder: string | null): string | null {
  const unread = () => (headed ? null : remainder?.replace(/^\n+|\n+$/g, "") || null);
  if (!parserReady()) return unread();
  let json: string;
  try {
    json = page_preamble_content_json(raw, false);
  } catch (error) {
    reportUiFailure("page-header-read", error);
    return unread();
  }
  const range = JSON.parse(json) as [number, number] | null;
  if (!range) return null;
  const at = utf8ToUtf16Cursor(raw);
  return raw.slice(at(range[0]), at(range[1]));
}

/** Which accepted primary properties an editor hides: the outline kernel's
 *  `editor_text::HidePolicy` (twin 13). The kernel owns the key lists. */
export type HidePolicy =
  | { readonly kind: "builtin" | "sheet_cell" | "all" | "form_managed" | "structural" }
  | { readonly kind: "configured"; readonly keys: readonly string[]; readonly sheet_cell?: boolean }
  | { readonly kind: "keys"; readonly keys: readonly string[]; readonly norm?: boolean };
/** A normal block editor: LOGBOOK, OG hidden built-ins and tine.author;
 *  comment context only when its own primary properties include quote. */
export const BUILTIN_HIDE: HidePolicy = Object.freeze({ kind: "builtin" });
/** Properties with dedicated controls; other metadata remains editable in the form. */
export const FORM_MANAGED: HidePolicy = Object.freeze({ kind: "form_managed" });
const STRUCTURAL_HIDE: HidePolicy = Object.freeze({ kind: "structural" });
/** Hidden clocks still count as content for deletion and trailing-block reuse. */
export function hasLogbookDrawer(raw: string, format: Format = "md"): boolean {
  // Negative-only prefilter: accepted ownership still comes from the parser.
  // Ordinary property-only buffers must keep their existing parse budget.
  if (!mayHaveLogbook(raw)) return false;
  return blockRegions(raw, format).drawers.some(d => d.name.toLowerCase() === "logbook");
}
/** Opaque accepted history, separate from property syntax for rich transfers
 * and active authoring. Hidden Org transport rows have no PROPERTIES wrapper;
 * use Markdown ownership for that transport, as the kernel join does. */
export function splitLogbook(raw: string, format: Format): { text: string; drawers: string } {
  if (!mayHaveLogbook(raw)) return { text: raw, drawers: "" };
  const regions = blockRegions(raw, format);
  if (regions.quarantined) throw new Error("Drawer transfer refused: block parsing is quarantined");
  const bytes = new TextEncoder().encode(raw);
  const decoder = new TextDecoder();
  let start = 0;
  const text: string[] = [];
  const drawers: string[] = [];
  for (const drawer of regions.drawers.filter(d => d.name.toLowerCase() === "logbook")) {
    text.push(decoder.decode(bytes.subarray(start, drawer.range[0])));
    drawers.push(decoder.decode(bytes.subarray(drawer.range[0], drawer.range[1])).replace(/[\r\n]+$/, ""));
    start = drawer.range[1];
  }
  text.push(decoder.decode(bytes.subarray(start)));
  return { text: text.join("").replace(/[\r\n]+$/, ""), drawers: drawers.join("\n") };
}

/** A destructive empty-host decision must account for opaque history too. */
export function isEditorEmpty(raw: string, hide: HidePolicy, format: Format): boolean {
  // Newly hidden values are still authored data. A metadata-only block cannot
  // become a disposable trailing block or paste host merely because it hides
  // more lines now. Identity/fold/list metadata retain their previous behavior.
  return !hasLogbookDrawer(raw, format) && splitProps(raw, hide, format).visible.trim() === ""
    && splitProps(raw, STRUCTURAL_HIDE, format).visible.trim() === "";
}
/** A sheet cell: the built-ins plus every `tine.*` key. */
export const SHEET_CELL_HIDE: HidePolicy = Object.freeze({ kind: "sheet_cell" });
/** Every property (annotation blocks edit only their text). */
export const HIDE_ALL: HidePolicy = Object.freeze({ kind: "all" });
/** Only the block's `id::` (copies and pastes that must not duplicate it). */
export const HIDE_ID: HidePolicy = Object.freeze({ kind: "keys", keys: ["id"] });
/** Exactly `keys` (lower-cased); `norm` compares through `propertyKeyNorm`. */
export const hideKeys = (keys: readonly string[], norm = false): HidePolicy => Object.freeze({ kind: "keys", keys, norm });
const policyJson = new WeakMap<HidePolicy, string>();
// One slot per kind: a sheet-cell projection must not evict the editor's policy,
// whose identity keys the property session's cache.
const configured: Partial<Record<"builtin" | "sheet_cell", { signature: string; policy: HidePolicy }>> = {};
/** Snapshot current graph config for projections, session caches and kernel verbs.
 * Config is read reactively, including when an editor is already mounted. */
export function editorHidePolicy(policy: HidePolicy = BUILTIN_HIDE): HidePolicy {
  if (policy.kind !== "builtin" && policy.kind !== "sheet_cell") return policy;
  const keys = graphConfig().block_hidden_properties;
  if (!keys.length) return policy;
  const signature = JSON.stringify([policy.kind, keys]);
  const slot = configured[policy.kind];
  if (slot?.signature === signature) return slot.policy;
  const next = { signature, policy: Object.freeze({ kind: "configured", keys: [...keys], sheet_cell: policy.kind === "sheet_cell" }) as HidePolicy };
  configured[policy.kind] = next;
  return next.policy;
}
function policyText(policy: HidePolicy): string {
  policy = editorHidePolicy(policy);
  let json = policyJson.get(policy);
  if (json === undefined) policyJson.set(policy, (json = JSON.stringify(policy)));
  return json;
}
/** Whether `policy` hides `key`, given this block's parsed own primary properties. */
export function hides(policy: HidePolicy, key: string, properties: readonly (readonly [string, string])[]): boolean {
  return hidePolicyHides(policyText(policy), key, properties);
}

/** For a multi-line editor that normally keeps Enter inside it, return the text
 * with its trailing sentinel blank line removed when the caret is on the
 * double-Enter exit line. Blank lines in the middle remain ordinary content. */
export function multilineExitTrim(
  text: string,
  caret: number,
  kind: "calc" | "fence" | "math" | "properties",
  format: Format = "md",
): string | null {
  const c = Math.max(0, Math.min(caret, text.length));
  const lineStart = text.lastIndexOf("\n", c - 1) + 1;
  let lineEnd = text.indexOf("\n", c);
  if (lineEnd === -1) lineEnd = text.length;
  if (text.slice(lineStart, lineEnd).trim() !== "" || lineStart === 0) return null;

  if (kind === "calc" || kind === "properties") {
    if (text.slice(lineEnd).trim() !== "") return null;
    return text.slice(0, lineStart - 1);
  }
  if (kind === "fence") return fenceExitTrim(text, lineStart, lineEnd, format);

  const after = text.slice(lineEnd + 1);
  const nextNewline = after.indexOf("\n");
  const nextLine = nextNewline === -1 ? after : after.slice(0, nextNewline);
  if (!displayMathOpenAfter(text.slice(0, lineStart), format) || !closesDisplayMath(nextLine)) return null;
  const afterClosing = nextNewline === -1 ? "" : after.slice(nextNewline + 1);
  if (afterClosing.trim() !== "") return null;
  return text.slice(0, lineStart - 1) + text.slice(lineEnd);
}

/** Where the words of a block's title line stand in `raw` (UTF-16, from and to): its first nonblank line that is
 *  no property and in no drawer, as the parser tells them, trimmed. `[0, 0]` without such a line. O(block bytes). */
export function titleSpan(raw: string, format: Format): [from: number, to: number] {
  let words = raw;
  if (raw.includes("\n") || raw.includes(":")) { // else it is one line and no property: no parse
    const { property_regions, drawers } = blockRegions(raw, format), at = utf8ToUtf16Cursor(raw);
    for (const range of [...property_regions, ...drawers.map((drawer) => drawer.range)]) {
      const [from, to] = range.map(at);
      words = words.slice(0, from) + "\n".repeat(to - from) + words.slice(to);
    }
  }
  const title = /\S(?:.*\S)?/.exec(words);
  return title ? [title.index, title.index + title[0].length] : [0, 0];
}

/** The two on-disk block formats. Markdown keeps built-in props as trailing
 *  `key:: value` lines; org keeps them inside a `:PROPERTIES:`/`:END:` drawer. */
export type PropFormat = "md" | "org";

/** Split a block's raw into the editor-visible text and the hidden property
 *  lines (the kernel's `editor_text`). Which lines are metadata is the parser's
 *  answer: a `key:: value` line inside a code fence stays visible content. Org
 *  drops a `:PROPERTIES:` wrapper whose every entry is hidden. Before the parser
 *  is ready nothing is hidden. Inverse of {@link joinProps}. */
export function splitProps(
  raw: string,
  hide: HidePolicy,
  format: PropFormat = "md"
): { visible: string; hidden: string } {
  if (!parserReady()) return { visible: raw, hidden: "" };
  return editorText(raw, format, policyText(hide));
}

/** Map a UTF-16 offset in raw block text into the textarea's visible buffer,
 *  using the same split as {@link splitProps}. When the raw offset falls inside
 *  a hidden property line, it maps to the edit point where that removed line
 *  would have appeared. */
export function rawOffsetToVisibleOffset(
  raw: string,
  rawOffset: number,
  hide: HidePolicy,
  format: PropFormat = "md"
): number {
  if (!parserReady()) return Math.max(0, Math.min(rawOffset, raw.length));
  return editorOffsetOfRaw(raw, format, policyText(hide), rawOffset);
}

/** The raw UTF-8 byte offset of a textarea offset (the kernel verbs' unit). */
export function visibleOffsetToRawByte(raw: string, visibleOffset: number, hide: HidePolicy, format: PropFormat = "md"): number {
  return rawByteOfEditor(raw, format, policyText(hide), visibleOffset);
}

/** Reattach hidden property lines to visible text. With a source, text edits
 *  preserve its layout; a cleared Markdown block keeps its empty title line.
 *  Structural replacements use the kernel's canonical property placement. */
export function joinProps(visible: string, hidden: string, format: PropFormat = "md", source?: string, hide: HidePolicy = BUILTIN_HIDE): string {
  // `hide` is the policy that split `hidden` from `source`: the splice re-splits with it.
  if (source !== undefined) return editorTextJoin(visible, hidden, format, source, policyText(hide));
  // The kernel places the rows: at the end of the block's own property group, else
  // at the end of the block where its reader finds them, else after the title, or before
  // the content of a block without one (REG-HIDDEN-PROPS-STAY-IN-THE-GROUP, GH #684, #721 F3).
  return editorTextJoin(visible, hidden, format);
}
/** Save an edit session's `visible` text over `source` with its `hidden` part, and say what the session shows next.
 *  `buffer` is present when a plain split of the saved `raw` would show something else than what was typed:
 *  - a hidden property or drawer typed by hand stays in the text until exit; reentry splits and hides it;
 *  - saving gathered later Markdown properties into the first group OG reads. That layout stays out of the live
 *    text and caret, as in OG `handler/editor.cljs::wrap-parse-block` / `editor-on-change!`;
 *  - an Org block keeps its hidden rows beside its visible ones.
 *  `hiddenFacts` are the source's hidden properties (`retained` when the session already holds them) and `count` the
 *  visible text's own ones. O(text bytes); the rejoined Org text is not parsed again. */
export function joinSession(visible: string, hidden: string, format: PropFormat, source: string, hide: HidePolicy, replaced: boolean, assigning: boolean, retained?: [string, string][]) {
  const [raw, now, drawer, id, next] = editorTextJoinSession(visible, hidden, format, source, policyText(hide), replaced, assigning);
  const own = visible.includes(format === "org" ? ":" : "::") ? blockRegions(visible, format).properties.filter(p => p.primary) : [];
  const result = { raw, replaced: now, id, assigning: next };
  if (!own.length && !drawer) return result;
  if (!retained) {
    const prior = blockRegions(source, format).properties.filter(p => p.primary).map((p): [string, string] => [p.key, p.value]);
    retained = prior.filter(([key]) => hides(hide, key, prior));
  }
  const properties = [...own.map((p): [string, string] => [p.key, p.value]), ...retained];
  const typed = drawer || own.some(p => hides(hide, p.key, properties));
  if (!typed && (!hidden || (format === "md" && splitProps(raw, hide, format).visible === visible))) return result;
  const split = typed || format === "md" ? { visible, hidden: "" } : splitProps(visible, hide, format);
  const parts = { visible: split.visible, hidden: [split.hidden, hidden].filter(Boolean).join("\n") };
  return { ...result, buffer: { parts, hiddenFacts: retained, count: own.length } };
}

/** One field in a page header or projected block. O(keys) cold, O(1) cached. */
export function readPropertyValue(block: string | null | readonly (readonly [string, string])[], key: string): string | null {
  if (!block?.length) return null;
  const rows = typeof block === "string" ? pagePropertyEntries(block, "md").map((p): [string, string] => [p.key, p.value]) : block;
  return propertiesByIdentity(rows).get(propertyKeyIdentities([key])[0])?.[1] ?? null;
}

type PageFields = [fields: [string, string][], icon: [property: string, value: string] | null];
/** As {@link NO_HEADER}: before the parser is ready, and after a trap that was reported. */
const NO_FIELDS: PageFields = [[], null];
let lastPage: { key: string; fields: PageFields } | undefined;

/** One field per identity from the parser-owned header parts. Cost as {@link pageFields}. */
export function pagePropertyEntries(text: string | null | undefined | string[], format: PropFormat, authored = false) {
  return pageFields(text, format, authored)[0].map(([key, value]) => ({ key, value }));
}

/** The property in force as the page's icon, and its value; the core picks both. Cost as {@link pageFields}. */
export const pageIconEntry = (parts: string[], format: PropFormat) => pageFields(parts, format, false)[1];

/** The core's read of a page header (`BlockRegions::page_values`). O(header bytes), one parse for repeated
 *  reads of the same parts; none (reported) when the parser traps. */
function pageFields(text: string | null | undefined | string[], format: PropFormat, authored: boolean): PageFields {
  const parts = typeof text === "string" ? [text] : text;
  if (!parts?.some(Boolean) || !parserReady()) return NO_FIELDS;
  const key = JSON.stringify([parts, format, authored]);
  if (lastPage?.key !== key) {
    try {
      lastPage = { key, fields: JSON.parse(page_regions_json(parts, format === "org", authored)) };
    } catch (error) {
      reportUiFailure("page-header-read", error);
      return NO_FIELDS;
    }
  }
  return lastPage!.fields;
}

/** Refill or clear every matching page row in place, or prepend a missing
 * field to the first part. False: refused. O(total text). */
export function pagePartsWithProperty(parts: string[], format: PropFormat, key: string, value: string | null): string[] | false {
  try {
    return JSON.parse(page_parts_with_property(JSON.stringify(parts), format === "org", key, value ?? undefined));
  } catch (error) {
    // The shared Rust edit refuses an invalid key/value or an unparseable header (and a parser
    // trap lands here too): the caller writes nothing, and the user is told (I-9).
    reportUiFailure("page-property-edit", error);
    return false;
  }
}

/** `header` with the title lines of `from` in place of its own, every other line as it is: line for line; one that
 *  `header` has no line for goes where it stands in `from`. O(both headers), three parses. */
export function withTitleLines(header: string, from: string, format: PropFormat): string {
  const split = (text: string) => {
    const at = utf8ToUtf16Cursor(text), lines = text.match(/[^\n]*\n|[^\n]+$/g) ?? [];
    const starts = new Set(blockRegions(text, format).properties
      .filter((p) => propertyKeyIdentities([p.key])[0] === "title" && (p.directive || (p.primary && p.region === 0))).map((p) => at(p.line[0])));
    let start = 0;
    return { lines, titles: lines.flatMap((line, i) => { const here = start; start += line.length; return starts.has(here) ? [i] : []; }) };
  };
  const title = (text: string) => readPropertyValue(pagePropertyEntries(text, format).map((entry): [string, string] => [entry.key, entry.value]), "title");
  const cleared = () => (pagePartsWithProperty([header], format, "title", null) || [header])[0];
  const theirs = split(from);
  if (!theirs.titles.length) return cleared();
  const { lines, titles } = split(header), bare = (line: string) => line.replace(/\r?\n$/, "");
  titles.forEach((at, i) => {
    const line = theirs.lines[theirs.titles[i]];
    lines[at] = line === undefined ? "" : bare(line) + lines[at].slice(bare(lines[at]).length);
  });
  for (const at of theirs.titles.slice(titles.length)) {
    const before = Math.min(at, lines.length), ended = before < lines.length;
    if (!ended && before && !lines[before - 1].endsWith("\n")) lines[before - 1] += "\n";
    lines.splice(before, 0, bare(theirs.lines[at]) + (ended ? "\n" : ""));
  }
  const out = lines.join("");
  // A line that is no title where it now stands (its Org drawer is gone): the title as a new line.
  return title(out) === title(from) ? out : (pagePartsWithProperty([header], format, "title", title(from)) || [header])[0];
}

/** The page-level properties we surface in the page-properties panel, with a
 *  one-line description and whether the value is a boolean toggle. */
export interface PagePropSpec {
  key: string;
  label: string;
  hint: string;
  kind: "text" | "bool" | "list";
}
export const PAGE_PROP_SPECS: PagePropSpec[] = [
  { key: "alias", get label() { return render(UI_MESSAGES["editor-aliases"]); }, get hint() { return render(UI_MESSAGES["editor-other-names-this-page-answers-to-in-links-comma-separated"]); }, kind: "list" },
  { key: "tags", get label() { return render(UI_MESSAGES["editor-tags"]); }, get hint() { return render(UI_MESSAGES["editor-page-level-tags-comma-separated"]); }, kind: "list" },
  { key: "title", get label() { return render(UI_MESSAGES["editor-display-title"]); }, get hint() { return render(UI_MESSAGES["editor-the-page-s-name-links-follow"]); }, kind: "text" },
  { key: "icon", get label() { return render(UI_MESSAGES["editor-icon"]); }, get hint() { return render(UI_MESSAGES["editor-an-emoji-character-shown-with-the-title"]); }, kind: "text" },
  { key: "public", get label() { return render(UI_MESSAGES["editor-public"]); }, get hint() { return render(UI_MESSAGES["editor-include-this-page-when-exporting-publishing-public-pages"]); }, kind: "bool" },
];

/** Trimmed physical first line, retaining all authored syntax. */
export const literalBlockLine = (raw: string): string => raw.split("\n", 1)[0].trim();

/** First nonblank authored line after applying the supplied property policy. */
export function firstBlockSourceLine(raw: string, format: PropFormat, hide: HidePolicy): string {
  return literalBlockLine(splitProps(raw, hide, format).visible.trimStart());
}
