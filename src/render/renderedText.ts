import { linkDestination } from "../names";
import type { JSX } from "solid-js";
// Rendered-text flattening of a block body — what the block LOOKS like as plain
// text (typographic glyphs, entity unicode, no markup markers), for the
// Copy/Export modal's "Rendered" mode. Driven by the ONE lsdoc parse (never a
// regex re-scan of raw): parse the block, walk the AST, emit visible text.
//
// Fidelity notes (pragmatic, documented): graph-dependent leaves are resolved
// only when callers inject sync leaf resolvers; otherwise block refs emit their
// label or bare uuid and macros stay in `{{...}}` form. Math emits the TeX source
// with delimiters so the copy is re-parseable; the optional unicode path is only
// for trivial inline scripts. Properties honor the built-in render-hidden set but not the
// user's `:block-hidden-properties` (graph state).

import { blockRegions, isQuarantined, parseBlock, parsedPropertiesOf, parseShown, type BlockRegions } from "../text/parse";
import { calloutParts } from "./previewItems";
import { hiccupToHtml } from "./hiccup";
import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL, MAX_MACRO_EXPANSION_DEPTH } from "../text/expansionBudget";
import { nestedRef, typographic } from "../text";
import { authoredBlockLine, authoredLineStart, isRenderHiddenProp, propertyKeyNorm, propertyValueFace } from "./block";
import { isAnnotationProperties, isCalcLang } from "../text";
import type { Block, Format, Inline, ListItem, Span, SpanMap, TimestampInline, TimestampPoint } from "../text/ast";

const UTF8 = new TextEncoder();

/** Symmetric delimiter body span for inline code/verbatim; shared with spans.ts. */
export function literalBodySpan(text: string, span: Span | undefined): Span | undefined {
  if (!span) return undefined;
  const extra = span[1] - span[0] - UTF8.encode(text).length;
  if (extra < 2 || extra % 2 !== 0) return undefined;
  const delimiter = extra / 2;
  return [span[0] + delimiter, span[1] - delimiter];
}

/** Which Replace may write a piece: any; only a single one, at the drawn place ("html": when the HTML drawn again
 *  changes there alone, `BlockFindModel.redraws`); only Replace All; none. */
export type PieceWrite = "any" | "single" | "html" | "all" | "none";
/** The element that draws a run of pieces: the one with this source `span`, or this property's row; `selector` narrows it. */
export interface PieceHost { span?: Span; property?: string; selector?: string }
/** One run of the text Find searches: the block's bytes it copies (if any), who may write them, and what draws it. */
export interface RenderedPiece { start: number; end: number; text: string; write: PieceWrite; span?: Span; map?: SpanMap; host?: PieceHost }

interface PieceCollector {
  /** Without `pieces` the walk reads the same text and says nothing of its source. */
  pieces: boolean; buf: RenderedPiece[]; format: Format; regions: () => BlockRegions;
  /** The one row per field the block draws, in place of its first property group (`renderBlocks`). */
  fields: ReturnType<typeof parsedPropertiesOf>;
  /** `base`: the first byte in the block of the source being drawn. `unmarked`: a line drawn by itself (a property value,
   *  an annotation), so nothing in it marks its own element. `html`: the HTML drawn so far, before the sanitizer. */
  base: number; unmarked?: boolean; html: string[]; locked: boolean; host?: PieceHost;
}

let collector: PieceCollector | null = null;
/** The source being drawn (the block, or one property value), which the spans of its parts index. */
let source = (): Uint8Array => new Uint8Array();

function emit(text: string, write: PieceWrite = "none", span?: Span, host?: PieceHost, map?: SpanMap): string {
  if (collector?.pieces && text) {
    const { base, locked } = collector;
    collector.buf.push({ start: 0, end: 0, text, write: locked || !span ? "none" : write, host: collector.host ?? host,
      span: span && [base + span[0], base + span[1]], map: map?.length ? map.map(([t, s, n]) => [t, base + s, n]) : undefined });
  }
  return text;
}
/** Text whose drawing is not its source: found, never written. */
const drawn = (text: string, span?: Span, selector?: string) => emit(text, "none", undefined, { span, selector });

/** Collect `fn`'s pieces under an element (drawn by `outer`, when one is already open) or another source. */
function within<T>(scope: Partial<PieceCollector>, fn: () => T, outer: PieceHost | null | undefined = collector?.host, bytes = source): T {
  if (!collector || !collector.pieces && bytes === source) return fn();
  const prev = collector, prevSource = source;
  source = bytes;
  collector = { ...prev, ...scope, host: outer ?? scope.host, locked: prev.locked || !!scope.locked };
  try { return fn(); } finally { collector = prev; source = prevSource; }
}

/** Where `text` is written inside the construct at `span`: its only occurrence there. */
function sourceIn(text: string, span: Span | undefined): Span | undefined {
  if (!collector?.pieces || !span || !text) return undefined;
  const sub = UTF8.encode(text), hay = source();
  let found: Span | undefined;
  for (let i = span[0], end = Math.min(hay.length, span[1]) - sub.length; i <= end; i++) {
    if (sub.every((b, j) => hay[i + j] === b)) { if (found) return undefined; found = [i, i + sub.length]; }
  }
  return found;
}

/** What an HTML run draws no text for: comments, elements the sanitizer drops whole, tags. Then one character reference. */
const HTML_UNDRAWN = /<!--[\s\S]*?(?:-->|$)|<(style|script|title|template|noscript|iframe|svg|math|audio|video|noembed|noframes|xmp|plaintext)\b[\s\S]*?(?:<\/\1\s*>|$)|<[A-Za-z/?!](?:"[^"]*"|'[^']*'|[^"'>])*(?:>|$)|(&(?:#\w+|\w+);?)/gi;

/** The text `html` draws. Single Replace writes it where the drawing proves it; Replace All and an open editor skip it. */
function htmlText(html: string, span: Span | undefined): string {
  if (!collector) return html;
  collector.html.push(html);
  const host = { span }, whole = sourceIn(html, span);
  let out = "", from = 0, byte = 0;
  const text = (to: number) => {
    const run = html.slice(from, to), n = UTF8.encode(run).length;
    out += emit(run, "html", whole ? [whole[0] + byte, whole[0] + byte + n] : sourceIn(run, span), host);
    byte += n;
  };
  for (const m of html.matchAll(HTML_UNDRAWN)) {
    text(m.index);
    from = m.index + m[0].length;
    byte += UTF8.encode(m[0]).length;
    if (m[2]) out += emit(new DOMParser().parseFromString(m[2], "text/html").body.textContent ?? "", "none", undefined, host);
  }
  text(html.length);
  return out;
}

function footnoteNameSpan(span: Span | undefined, name: string): Span | undefined {
  if (!collector || !span || !name) return undefined;
  const rb = source(), len = UTF8.encode(name).length;
  let i = span[0];
  while (i < span[1] && (rb[i] === 32 || rb[i] === 9)) i++;
  const pre = rb[i] === 91 && rb[i + 1] === 94 ? 2
    : rb[i] === 91 && rb[i + 1] === 102 && rb[i + 2] === 110 && rb[i + 3] === 58 ? 4 : 0;
  return pre && i + pre + len <= span[1] ? [i + pre, i + pre + len] : undefined;
}
/** A footnote's name is written at its reference and its definition, so only Replace All, which changes both, writes it. */
const footnoteName = (b: { name: string; span?: Span }, selector?: string) =>
  emit("[") + emit(b.name, "all", footnoteNameSpan(b.span, b.name), { span: b.span, selector }) + emit("]");

/** The `<…>`(active) / `[…]`(inactive) display text of a timestamp inline —
 *  shared with the renderer (render/inline.tsx) so there is one formatter.
 *
 *  `s.date` is mldoc's raw record and its shape depends on `ts`: a point
 *  (`Date`/`Scheduled`/`Deadline`/`Closed`), `{start, stop}` (`Range`), or a
 *  `[kind, value]` pair (`Clock`: `["Started", point]` /
 *  `["Stopped", {start, stop}]`). A CLOCK line that is not inside a recognised
 *  :LOGBOOK: drawer reaches here as an inline (GH #741), so any shape this
 *  formatter does not know yields empty text instead of a throw: a render error
 *  here blanks the whole page. OG renders an unknown timestamp as "". */
export function timestampText(s: TimestampInline): { text: string; active: boolean } {
  const pad2 = (n: number) => String(n).padStart(2, "0");
  const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);
  const isNum = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);
  const asPoint = (v: unknown): TimestampPoint | null => {
    if (!isRecord(v) || !isRecord(v.date)) return null;
    const d = v.date;
    return isNum(d.year) && isNum(d.month) && isNum(d.day) ? (v as unknown as TimestampPoint) : null;
  };
  const point = (p: TimestampPoint): string => {
    const d = p.date;
    let out = `${d.year}-${pad2(d.month)}-${pad2(d.day)}`;
    if (typeof p.wday === "string" && p.wday) out += ` ${p.wday}`;
    const t = p.time as unknown;
    if (isRecord(t) && isNum(t.hour) && isNum(t.min)) out += ` ${pad2(t.hour)}:${pad2(t.min)}`;
    return out;
  };
  const range = (v: unknown): { start: TimestampPoint; stop: TimestampPoint } | null => {
    if (!isRecord(v)) return null;
    const start = asPoint(v.start);
    const stop = asPoint(v.stop);
    return start && stop ? { start, stop } : null;
  };
  // `Clock` carries a [kind, value] pair; unwrap it to the point or range it holds.
  let value: unknown = s.date;
  let isRange = s.ts === "Range";
  if (s.ts === "Clock") {
    const pair: unknown[] = Array.isArray(s.date) ? s.date : [];
    value = pair[1];
    isRange = pair[0] === "Stopped";
  }
  const unknown = { text: "", active: true };
  if (isRange) {
    const r = range(value);
    if (!r) return unknown;
    const active = r.start.active ?? true;
    const inner = `${point(r.start)}--${point(r.stop)}`;
    return { text: active ? `<${inner}>` : `[${inner}]`, active };
  }
  const p = asPoint(value);
  if (!p) return unknown;
  const active = p.active ?? true;
  const inner = point(p);
  return { text: active ? `<${inner}>` : `[${inner}]`, active };
}

export interface RenderedTextOptions {
  /** Apply the `->`→`→` glyph substitution (match the app's typography mode). */
  typographicGlyphs: boolean;
  stripLinks: boolean; // [[Foo]] → Foo
  removeTags: boolean; // drop #tag nodes
  removeProperties: boolean; // drop property blocks
  hiddenProperties?: readonly string[]; // user `:block-hidden-properties`
  linkableProperties?: readonly string[]; // the graph's linkable property keys
  wholeAnnotation?: boolean; // this place draws every line of a PDF highlight
  resolveBlockRefsFully?: boolean; // keep all resolved ref body lines instead of the inline first-line view
  mathAsUnicode?: boolean; // lossy only for trivial inline scripts; off by default
  resolveBlockRef?: (uuid: string) => RenderedTextResolvedLeaf | null;
  resolveMacro?: (name: string, args: string[]) => RenderedTextResolvedLeaf | null;
}

export interface RenderedTextResolvedLeaf {
  raw: string;
  format: Format;
  text?: string;
  /** Unexpanded user template: charge substitutions before allocating them. */
  templateArgs?: string[];
}

// Resolved block refs and macros share one gate: depth cap plus the per-tree
// expansion budget of the DOM renderer (expansionBudget.ts, I-22).
const resolveGate = createExpansionGate();

/** Expand one resolved leaf: `fallback` past the depth cap, `fallback` plus the
 *  visible limit marker past the tree's budget. */
function expandResolved(fallback: string, resolved: RenderedTextResolvedLeaf, o: RenderedTextOptions, shape: (text: string) => string): string {
  return resolveGate.expand(
    resolved.templateArgs ? templateExpansionSize(resolved.raw, resolved.templateArgs) : (resolved.text ?? resolved.raw).length,
    () => fallback,
    () => `${fallback} (${MACRO_EXPANSION_LIMIT_LABEL})`,
    () => shape(resolved.text ?? renderedBlockText(resolved.templateArgs ? expandTemplate(resolved.raw, resolved.templateArgs) : resolved.raw, resolved.format, o)),
  );
}

function resolvedBlockRefText(uuid: string, o: RenderedTextOptions): string {
  // No resolver: the caller asked for the id itself (byte-compatible text).
  if (resolveGate.depth() >= MAX_MACRO_EXPANSION_DEPTH || !o.resolveBlockRef) return uuid;
  const resolved = o.resolveBlockRef(uuid);
  // Unresolved: the reference's source text, as OG shows it (GH #589).
  if (!resolved) return `((${uuid}))`;
  return expandResolved(uuid, resolved, o, (text) => (o.resolveBlockRefsFully ? text : (text.split("\n")[0] ?? "")));
}

/** A macro nothing stands in for shows as it was written: its arguments are split
 *  at commas, which a query's text may itself hold. */
function resolvedMacroText({ name, args, span }: Extract<Inline, { k: "macro" }>, o: RenderedTextOptions): string {
  const fallback = new TextDecoder().decode(source().subarray(...span!));
  if (resolveGate.depth() >= MAX_MACRO_EXPANSION_DEPTH) return fallback;
  const resolved = o.resolveMacro?.(name, args);
  if (!resolved) return fallback;
  return expandResolved(fallback, resolved, o, (text) => text);
}

const SUPERSCRIPT: Record<string, string> = {
  "0": "⁰",
  "1": "¹",
  "2": "²",
  "3": "³",
  "4": "⁴",
  "5": "⁵",
  "6": "⁶",
  "7": "⁷",
  "8": "⁸",
  "9": "⁹",
  "+": "⁺",
  "-": "⁻",
  "=": "⁼",
  "(": "⁽",
  ")": "⁾",
};

const SUBSCRIPT: Record<string, string> = {
  "0": "₀",
  "1": "₁",
  "2": "₂",
  "3": "₃",
  "4": "₄",
  "5": "₅",
  "6": "₆",
  "7": "₇",
  "8": "₈",
  "9": "₉",
  "+": "₊",
  "-": "₋",
  "=": "₌",
  "(": "₍",
  ")": "₎",
};

function trivialInlineMathUnicode(body: string): string | null {
  if (!body || /\\|[{}]/.test(body)) return null;
  if (/[^A-Za-z0-9\s+\-*/=().,^_]/.test(body)) return null;
  let changed = false;
  let out = "";
  for (let i = 0; i < body.length; i++) {
    const ch = body[i];
    if (ch !== "^" && ch !== "_") {
      out += ch;
      continue;
    }
    const map = ch === "^" ? SUPERSCRIPT : SUBSCRIPT;
    const next = body[++i];
    if (!next || !(next in map)) return null;
    out += map[next];
    changed = true;
  }
  return changed ? out : null;
}

function latexInlineText(s: Extract<Inline, { k: "latex" }>, o: RenderedTextOptions): string {
  if (o.mathAsUnicode && s.mode === "Inline") {
    const unicode = trivialInlineMathUnicode(s.body);
    if (unicode) return unicode;
  }
  return s.mode === "Displayed" ? `$$${s.body}$$` : `$${s.body}$`;
}

type Style = "strong" | "em" | "del" | "mark" | "u" | "sub" | "sup";
const style: Record<import("../text/ast").EmphKind, Style> = { Bold: "strong", Italic: "em", Strike_through: "del", Highlight: "mark", Underline: "u" };
type Group = "emphasis" | "subscript" | "superscript";
export type Paint<C> = { [K in Exclude<Inline["k"], Group | "verbatim" | "hardbreak" | "code" | "break">]: (context: C, item: Extract<Inline, { k: K }>) => JSX.Element } & {
  literal(context: C, item: Extract<Inline, { k: "code" | "verbatim" }>): JSX.Element;
  br(context: C, item: Extract<Inline, { k: "break" | "hardbreak" }>): JSX.Element;
  group(context: C, item: Pick<Extract<Inline, { k: Group }>, "children" | "span">, tag: Style): JSX.Element;
};

export function shownInline(nodes: Inline[], o: RenderedTextOptions): string;
export function shownInline<C>(nodes: Inline, o: null, p: Paint<C>, context: C): JSX.Element;
export function shownInline<C>(nodes: Inline | Inline[], o: RenderedTextOptions | null, p?: Paint<C>, context?: C): JSX.Element {
  let out = "";
  const xs = nodes as Inline[];
  const literal = o && !o.typographicGlyphs;
  let i = 0, next = o ? xs[i++] : nodes as Inline;
  while (next) {
    const s = next;
    switch (s.k) {
      case "plain": {
        if (!o) return p!.plain(context!, s);
        out += literal ? emit(s.text, "any", s.span, undefined, s.span_map) : typographic(s.text);
        break;
      }
      case "code":
      case "verbatim": {
        if (!o) return p!.literal(context!, s);
        const body = literalBodySpan(s.text, s.span);
        out += body ? emit(s.text, "any", body) : drawn(s.text, s.span);
        break;
      }
      case "inline_html": if (!o) return p!.inline_html(context!, s); out += htmlText(s.text, s.span); break;
      case "target": if (!o) return p!.target(context!, s); out += emit(s.text, "any", sourceIn(s.text, s.span), { span: s.span }); break;
      case "break":
      case "hardbreak": if (!o) return p!.br(context!, s); out += emit("\n"); break;
      case "tag": {
        if (!o) return p!.tag(context!, s);
        if (o.removeTags) break;
        const nested = nestedRef(s.children);
        out += within({ host: { span: s.span }, locked: true }, () => emit("#") + (nested ? drawn(nested.name, s.span) : shownInline(s.children, o)));
        break;
      }
      case "emphasis": if (!o) return p!.group(context!, s, style[(s as Extract<Inline, { k: "emphasis" }>).emph]);
      // fall through
      case "subscript": if (!o) return p!.group(context!, s, "sub");
      // fall through
      case "superscript": {
        if (!o) return p!.group(context!, s, "sup");
        const children = s.children;
        if (children.length === 1) { next = children[0]; continue; }
        out += shownInline(children, o);
        break;
      }
      case "link": {
        if (!o) return p!.link(context!, s);
        const mark = collector?.buf.length ?? 0;
        const explicit = s.full.startsWith("![") || (s.full.startsWith("[") && (!s.full.startsWith("[[") || s.full.includes("][") || !s.full.endsWith("]]")));
        // A loaded image draws no caption, so only its own element may prove one; a property value marks no such element.
        const value = !!collector?.unmarked;
        const label = s.label?.length ? within({ host: { span: s.span }, locked: !explicit || (s.image && value) }, () => shownInline(s.label!, o),
          s.image && !value ? null : undefined) : "";
        if (label) out += label;
        else {
          if (collector) collector.buf.length = mark;
          out += drawn(s.url.type === "page_ref" ? (o.stripLinks ? s.url.v : `[[${s.url.v}]]`)
            : s.url.type === "block_ref" ? resolvedBlockRefText(s.url.v, o) : linkDestination(s.url, s.full), s.span);
        }
        break;
      }
      case "nested_link": if (!o) return p!.nested_link(context!, s); out += drawn(o.stripLinks ? nestedRef([s])!.name : s.content, s.span); break;
      case "macro": if (!o) return p!.macro(context!, s); out += drawn(resolvedMacroText(s, o), s.span); break;
      case "latex": if (!o) return p!.latex(context!, s); out += drawn(latexInlineText(s, o), s.span); break;
      case "timestamp": if (!o) return p!.timestamp(context!, s); out += drawn(timestampText(s).text, s.span, ".date-chip"); break;
      case "fnref": if (!o) return p!.fnref(context!, s); out += footnoteName(s); break;
      case "email": {
        if (!o) return p!.email(context!, s);
        const text = typeof s.text === "string" ? s.text : emailText(s.text);
        out += emit(text, "any", sourceIn(text, s.span), { span: s.span });
        break;
      }
      case "entity": if (!o) return p!.entity(context!, s); out += drawn(s.unicode, s.span); break;
      case "hiccup": if (!o) return p!.hiccup(context!, s); out += hiccupText(s); break;
      default: if (!o) return undefined;
    }
    next = xs[i++];
  }
  return out;
}

/** Hiccup is drawn as its HTML, or as written when it has none. */
const hiccupText = (s: { v: string; span?: Span }) => {
  const html = collector && hiccupToHtml(s.v);
  return html === null ? emit(s.v, "single", s.span, { span: s.span }) : htmlText(html, s.span);
};

/** The inline run of a one-line text (a property value, a breadcrumb), given the text or its tree; empty when it has none
 *  and is drawn as written. */
export function inlineRun(line: string | Block[], format: Format): Inline[] {
  return (typeof line === "string" ? parseBlock(line, format === "org") : line).flatMap(b => isInlineFlow(b) ? b.inline : []);
}

/** The text a line drawn by itself shows (`InlineText`): the inline run of `tree`, or its source. `base` is its first byte in
 *  the block; without one it is only read. */
function lineText(text: string, base: number | undefined, o: RenderedTextOptions, host?: PieceHost, tree: string | Block[] | null = text): string {
  const run = tree === null ? [] : inlineRun(tree, collector!.format);
  if (!run.length && !collector!.pieces) return text;
  let read: Uint8Array | undefined;
  const bytes = () => read ??= UTF8.encode(text);
  return within({ host, base: base ?? 0, locked: base === undefined, unmarked: true },
    () => run.length ? shownInline(run, o) : emit(text, "any", [0, bytes().length]), undefined, bytes);
}

/** The text a property row draws for its value (`propertyValueFace`). `base` is the value's first byte in the block, if known;
 *  `tree` the value's own, where the block's read gave it. */
function propertyValue(key: string, value: string, base: number | undefined, o: RenderedTextOptions, tree?: Block[] | null): string {
  const face = propertyValueFace(key, value, collector!.format, o.linkableProperties ?? []), host = { property: key, selector: ".prop-value" };
  // An icon's path names a file: Replace leaves it alone.
  return typeof face !== "string" ? emit(face.join(", "), "none", undefined, host)
    : lineText(value, face === "icon" && /\/|\.\w+$/.test(value) ? undefined : base, o, host, face === "inline" ? tree : null);
}

function emailText(v: unknown): string {
  if (v && typeof v === "object") {
    const r = v as { local_part?: string; domain?: string };
    if (r.local_part && r.domain) return `${r.local_part}@${r.domain}`;
  }
  return "";
}

function joinBlockLines(blocks: Block[], o: RenderedTextOptions, out: string[] = []): string[] {
  for (const b of blocks) {
    const mark = collector?.buf.length ?? 0;
    const ls = shownBlock(b, o);
    if (!ls.length) { if (collector) collector.buf.length = mark; continue; }
    if (collector && out.length) collector.buf.splice(mark, 0, newline());
    out.push(...ls);
  }
  return out;
}
const newline = (): RenderedPiece => ({ start: 0, end: 0, text: "\n", write: "none" });

function listItemLines(item: ListItem, depth: number, o: RenderedTextOptions, index: number): string[] {
  const pad = "  ".repeat(depth), bullet = item.ordered ? `${item.number ?? index + 1}. ` : "- ";
  emit(`${pad}${bullet}`);
  const bodyMark = collector?.buf.length ?? 0;
  const head = item.name?.length ? shownInline(item.name, o) + emit(": ") : "";
  const body = joinBlockLines(item.content, o).join("\n");
  if (collector) for (const p of collector.buf.splice(bodyMark)) {
    if (!p.text.includes("\n")) { collector.buf.push(p); continue; }
    p.text.split("\n").forEach((part, k) => { if (k) emit(`\n${pad}  `); if (part) collector!.buf.push({ ...p, text: part, write: "none", span: undefined }); });
  }
  const bodyLines = (head + body).split("\n");
  const lines = [`${pad}${bullet}${bodyLines[0] ?? ""}`, ...bodyLines.slice(1).map(l => `${pad}  ${l}`)];
  item.items.forEach((child, i) => { emit("\n"); lines.push(...listItemLines(child, depth + 1, o, i)); });
  return lines;
}

type Flow = "paragraph" | "heading" | "bullet";
export type Blocks<C> = { [K in Exclude<Block["kind"], Flow | "src" | "example" | "drawer" | "directive" | "comment" | "export" | "comment_block">]: (context: C, item: Extract<Block, { kind: K }>) => JSX.Element } & {
  flow(context: C, item: Extract<Block, { kind: Flow }>, size?: number | null): JSX.Element;
  fence(context: C, item: Extract<Block, { kind: "src" | "example" }>, lang: string): JSX.Element;
};

export function shownBlock(b: Block, o: RenderedTextOptions): string[];
export function shownBlock<C>(b: Block, o: null, p: Blocks<C>, context: C): JSX.Element;
export function shownBlock<C>(b: Block, o: RenderedTextOptions | null, p?: Blocks<C>, context?: C): JSX.Element {
  switch (b.kind) {
    case "heading": if (!o) return p!.flow(context!, b, b.size);
    // fall through
    case "paragraph":
    case "bullet": {
      if (!o) return p!.flow(context!, b);
      const prefix = b.kind === "paragraph" ? ""
        : (b.marker ? drawn(b.marker, undefined, ".block-marker") + emit(" ") : "")
          + (b.priority ? drawn(`[#${b.priority}]`, undefined, ".block-priority") + emit(" ") : "");
      return (prefix + shownInline(b.inline, o)).split("\n");
    }
    case "src":
    case "example": {
      if (!o) return p!.fence(context!, b, "lang" in b ? b.lang : "");
      const body = b.code.replace(/\n$/, "");
      const lb = collector?.pieces && b.span
        ? collector.regions().literal_blocks.find(l => l.range[0] === b.span![0] && l.range[1] === b.span![1] && l.open_end < l.close_start) : undefined;
      return emit(body, "any", lb && [lb.open_end, Math.min(lb.close_start, lb.open_end + UTF8.encode(body).length)],
        { span: b.span, selector: isCalcLang("lang" in b ? b.lang : "") ? ".calc-in" : "code" }).split("\n");
    }
    case "quote": {
      if (!o) return p!.quote(context!, b);
      const callout = collector && calloutParts(b)?.split();
      if (!callout) return joinBlockLines(b.children, o);
      return joinBlockLines(callout.body, o, [within({ host: { span: b.span, selector: ":scope > .callout-title" } }, () => shownInline([callout.head, ...callout.markup], o))]);
    }
    case "custom": return o ? (b.name.toLowerCase() === "query" ? within({ host: { span: b.span }, locked: true }, () => joinBlockLines(b.children, o)) : joinBlockLines(b.children, o)) : p!.custom(context!, b);
    case "list": return o ? b.items.flatMap((item, i) => { if (i) emit("\n"); return listItemLines(item, 0, o, i); }) : p!.list(context!, b);
    case "table": {
      if (!o) return p!.table(context!, b);
      const row = (cells: Inline[][]) => cells.map((c, idx) => (idx ? emit(" | ") : "") + shownInline(c, o)).join("");
      const lines: string[] = [];
      if (b.header) lines.push(row(b.header));
      for (const r of b.rows) { if (lines.length) emit("\n"); lines.push(row(r)); }
      return lines;
    }
    case "properties": {
      if (!o) return p!.properties(context!, b);
      if (o.removeProperties) return [];
      const c = collector, annotation = isAnnotationProperties(b.props);
      // Find reads the rows PropertyRows draws: one per key, at its first place, with its last value.
      const drawn = c ? [...new Map(b.props.map(([k], i) => [propertyKeyNorm(k), i])).values()] : b.props.map((_, i) => i);
      let emitted = 0;
      return drawn.flatMap(i => {
        const [k, v, start, tree]: [string, string, (number | null)?, (Block[] | null)?] = b.props[i]; // as the core answered the field
        if (isRenderHiddenProp(k, o.hiddenProperties)) return [];
        if (emitted++) emit("\n");
        if (!c) return [`${k}:: ${v}`];
        const key = propertyKeyNorm(k);
        return [emit(key, "none", undefined, { property: key, selector: ".prop-key" }) + emit(":: ") + propertyValue(key, v, annotation ? undefined : start ?? undefined, o, tree)];
      });
    }
    case "hr": return o ? [drawn("---", b.span)] : p!.hr(context!, b);
    case "displayed_math": return o ? drawn(`$$\n${b.text}\n$$`, b.span).split("\n") : p!.displayed_math(context!, b);
    case "raw_html": return o ? htmlText(b.text, b.span).split("\n") : p!.raw_html(context!, b);
    case "latex_env": return o ? drawn(`\\begin{${b.name}}\n${b.content.replace(/\n$/, "")}\n\\end{${b.name}}`, b.span).split("\n") : p!.latex_env(context!, b);
    case "footnote_def": return o ? [footnoteName(b, ":scope > .footnote-ref:first-child") + emit(" ") + shownInline(b.inline, o)] : p!.footnote_def(context!, b);
    case "hiccup": return o ? [hiccupText(b)] : p!.hiccup(context!, b);
    case "drawer":
    case "directive":
    case "export":
    case "comment_block":
    case "comment": return o ? [] : null;
  }
}

export function isInlineFlow(b: Block): b is Extract<Block, { kind: Flow }> {
  const k = b.kind;
  return k === "paragraph" || k === "bullet" || k === "heading";
}

/** What a place draws of one block. "find" leaves `pieces` empty: most blocks hold no hit, and those are asked again. */
interface FoundText { text: string; annotation: boolean; pieces: RenderedPiece[]; html: string[] }

let renderedBlockTextCallCount = 0;

export function resetRenderedBlockTextCallCountForTests() {
  renderedBlockTextCallCount = 0;
}

export function renderedBlockTextCallCountForTests(): number {
  return renderedBlockTextCallCount;
}

/** The visible plain text of one block body (multi-line). Mirrors the renderer:
 *  consecutive inline-flow blocks are newline-joined; structural blocks stack. */
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions): string;
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output: "lines"): string[];
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output: "find" | "pieces"): FoundText;
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output?: "lines" | "find" | "pieces"): string | string[] | FoundText {
  renderedBlockTextCallCount++;
  const blocks = (output === "find" ? parseShown : parseBlock)(raw, format === "org");
  const prev = collector, prevSource = source;
  let regions: BlockRegions | undefined, bytes: Uint8Array | undefined;
  const active: PieceCollector | null = output === "pieces" || output === "find"
    ? { pieces: output === "pieces", buf: [], locked: isQuarantined(blocks), format, regions: () => regions ??= blockRegions(raw, format), base: 0, html: [], fields: parsedPropertiesOf(blocks) } : null;
  const annotation = !!active && isAnnotationProperties(active.fields);
  const found = (text: string): FoundText => ({ text, annotation, pieces: active!.pieces ? finalizePieces(active!.buf, text.length) : [], html: active!.html });
  collector = active;
  source = () => bytes ??= UTF8.encode(raw);
  try {
    // Find reads what the place draws: every field at the first property group, and of a PDF annotation in the outline its first line alone.
    const group = blocks.find(b => b.kind === "properties");
    const line = annotation && !o.wholeAnnotation ? authoredBlockLine(raw, format, "") : null;
    const lines = line === null ? [] : [lineText(line, authoredLineStart(raw, format) ?? undefined, o)];
    for (const b of blocks) {
      if (active && (b.kind === "properties" ? b !== group : line !== null)) continue;
      const mark = active?.buf.length ?? 0;
      const ls = shownBlock(active?.fields.length && b.kind === "properties" ? { ...b, props: active.fields as [string, string][] } : b, o);
      if (!ls.length || (isInlineFlow(b) && ls.every(l => !l.trim()))) { if (active) active.buf.length = mark; continue; }
      if (isInlineFlow(b) && blocks.length === 1 && ls.length === 1) {
        return active ? found(ls[0]) : output === "lines" ? ls : ls[0];
      }
      if (active && lines.length) active.buf.splice(mark, 0, newline());
      lines.push(...ls);
    }
    while (lines.length > 1 && !lines[lines.length - 1].trim()) lines.pop();
    const text = lines.join("\n");
    return active ? found(text) : output === "lines" ? text.split("\n") : text;
  } finally { collector = prev; source = prevSource; }
}

function finalizePieces(buf: RenderedPiece[], limit: number): RenderedPiece[] {
  const out: RenderedPiece[] = [];
  for (let i = 0, pos = 0; i < buf.length && pos < limit; i++) {
    const p = buf[i], take = Math.min(p.text.length, limit - pos);
    if (take > 0) { out.push({ ...p, start: pos, end: pos + take, text: p.text.slice(0, take) }); pos += take; }
  }
  return out;
}
