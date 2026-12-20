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

import { blockRegions, isQuarantined, parseBlock, type BlockRegions } from "../text/parse";
import { calloutParts } from "./previewItems";
import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL, MAX_MACRO_EXPANSION_DEPTH } from "../text/expansionBudget";
import { typographic } from "./typography";
import { isRenderHiddenProp, propertyKeyNorm, propertyValueFace } from "./block";
import { isAnnotationProperties } from "./facets";
import { formatMacroLiteral } from "../text";
import type { Block, Format, Inline, ListItem, Span, SpanMap, TimestampInline, TimestampPoint } from "../text/ast";

const UTF8 = new TextEncoder();

/** Single owner of "is this fenced code block a calc block?". Matches develop's renderer. */
export const isCalcLang = (lang: string) => lang === "calc";

/** Symmetric delimiter body span for inline code/verbatim; shared with spans.ts. */
export function literalBodySpan(text: string, span: Span | undefined): Span | undefined {
  if (!span) return undefined;
  const extra = span[1] - span[0] - UTF8.encode(text).length;
  if (extra < 2 || extra % 2 !== 0) return undefined;
  const delimiter = extra / 2;
  return [span[0] + delimiter, span[1] - delimiter];
}

export type RenderedPieceMeta =
  | { kind: "plain"; span: Span; spanMap?: SpanMap; hostSpan?: Span }
  | { kind: "coarse"; span?: Span; fallbackSelector?: string; writeSpan?: Span; writeSpanMap?: SpanMap; noWrite?: true; hostSpan?: Span; /** Text is source: only the drawing proves it. */ drawn?: true }
  | { kind: "chrome"; selector: string; writeSpan?: Span };

export interface RenderedPiece { start: number; end: number; text: string; meta: RenderedPieceMeta }

interface PieceCollector {
  buf: RenderedPiece[]; quarantined: boolean; format: Format; regions: () => BlockRegions; rawBytes: () => Uint8Array;
  forceCoarse?: { span?: Span; keepWrite: boolean }; hostSpan?: Span; callout?: { lead: Inline; span?: Span; text: string; empty: boolean };
}

let collector: PieceCollector | null = null;

function emit(text: string, meta: RenderedPieceMeta): string {
  if (collector && text) {
    const fc = collector.forceCoarse, deny = collector.quarantined || (fc && !fc.keepWrite), hs = collector.hostSpan;
    const w = !deny && (meta.kind === "plain" ? { writeSpan: meta.span, writeSpanMap: meta.spanMap }
      : meta.kind === "coarse" && meta.writeSpan ? { writeSpan: meta.writeSpan, writeSpanMap: meta.writeSpanMap } : undefined);
    const drawn = meta.kind === "coarse" && meta.drawn ? { drawn: true as const } : undefined;
    const resolved: RenderedPieceMeta = fc ? { kind: "coarse", span: fc.span, ...(deny ? { noWrite: true as const } : w), ...drawn }
      : deny && meta.kind === "coarse" ? { kind: "coarse", span: meta.span, fallbackSelector: meta.fallbackSelector, noWrite: true } : meta;
    collector.buf.push({ start: 0, end: 0, text, meta: hs && (resolved.kind === "plain" || resolved.kind === "coarse") ? { ...resolved, hostSpan: hs } : resolved });
  }
  return text;
}
const coarse = (text: string, span?: Span, fallbackSelector?: string, writeSpan?: Span, writeSpanMap?: SpanMap) =>
  emit(text, { kind: "coarse", span, fallbackSelector, writeSpan, writeSpanMap });
const noWrite = (text: string, span?: Span, fallbackSelector?: string) =>
  emit(text, { kind: "coarse", span, fallbackSelector, noWrite: true });

/** Byte equality of drawn text with its source runs: the one proof that drawn text is written text. */
export function proveRuns(textBytes: Uint8Array, rawBytes: Uint8Array, span: Span, spanMap?: SpanMap): SpanMap | null {
  const runs: SpanMap = spanMap?.length ? spanMap : [[0, span[0], span[1] - span[0]]];
  for (const [t, s, len] of runs) {
    if (t + len > textBytes.length || s + len > rawBytes.length) return null;
    for (let i = 0; i < len; i++) if (textBytes[t + i] !== rawBytes[s + i]) return null;
  }
  return runs;
}

/** Where `sub` sits in `hay[s0..s1]` when it occurs there exactly once, else -1: the one locator inside a coarse span. */
export function findUniqueBytes(hay: Uint8Array, sub: Uint8Array, s0: number, s1: number): number {
  let found = -1;
  for (let i = Math.max(0, s0), end = Math.min(hay.length, s1) - sub.length; sub.length && i <= end; i++) {
    if (sub.every((b, j) => hay[i + j] === b)) { if (found >= 0) return -1; found = i; }
  }
  return found;
}

/** Markup (HTML and hiccup) Find text is the source, so only the mounted drawing proves a hit is drawn text;
 *  single Replace writes it where the block's own drawing proves it, Replace All and an open editor skip it. */
const markup = (text: string, span?: Span, writeSpan?: Span) =>
  emit(text, { kind: "coarse", span, writeSpan, drawn: true });

function emitHtml(text: string, span: Span | undefined): string {
  if (!collector || !text) return text;
  let base = -1;
  if (span && !collector.quarantined) {
    const tb = UTF8.encode(text);
    base = span[1] - span[0] === tb.length ? span[0] : findUniqueBytes(collector.rawBytes(), tb, span[0], span[1]);
  }
  let i = 0, textStart = 0, byteOff = 0;
  const flush = (end: number) => {
    if (end <= textStart) return;
    const seg = text.slice(textStart, end), len = UTF8.encode(seg).length;
    if (base >= 0) markup(seg, span, [base + byteOff, base + byteOff + len]);
    else noWrite(seg, span);
    byteOff += len;
  };
  while (i < text.length) {
    if (text[i] === "<" && (text.startsWith("<!--", i) || (i + 1 < text.length && /[A-Za-z/?!]/.test(text[i + 1])))) {
      flush(i);
      let end = text.length;
      if (text.startsWith("<!--", i)) { const close = text.indexOf("-->", i + 4); if (close >= 0) end = close + 3; }
      else for (let j = i + 2, q = ""; j < text.length; j++) {
        const ch = text[j];
        if (q) { if (ch === q) q = ""; } else if (ch === '"' || ch === "'") q = ch; else if (ch === ">") { end = j + 1; break; }
      }
      const tag = text.slice(i, end);
      noWrite(tag, span);
      byteOff += UTF8.encode(tag).length;
      i = textStart = end;
      continue;
    }
    i++;
  }
  flush(text.length);
  return text;
}

function footnoteNameSpan(span: Span | undefined, name: string): Span | undefined {
  if (!collector || !span || !name) return undefined;
  const rb = collector.rawBytes(), len = UTF8.encode(name).length;
  let i = span[0];
  while (i < span[1] && (rb[i] === 32 || rb[i] === 9)) i++;
  const pre = rb[i] === 91 && rb[i + 1] === 94 ? 2
    : rb[i] === 91 && rb[i + 1] === 102 && rb[i + 2] === 110 && rb[i + 3] === 58 ? 4 : 0;
  return pre && i + pre + len <= span[1] ? [i + pre, i + pre + len] : undefined;
}

function withCoarse<T>(span: Span | undefined, keepWrite: boolean, fn: () => T): T {
  if (!collector) return fn();
  const prev = collector.forceCoarse;
  collector.forceCoarse = { span: prev?.span ?? span, keepWrite: (prev?.keepWrite ?? true) && keepWrite };
  try { return fn(); } finally { collector.forceCoarse = prev; }
}

function withHostSpan<T>(span: Span | undefined, fn: () => T): T {
  if (!collector || !span || collector.hostSpan) return fn();
  collector.hostSpan = span;
  try { return fn(); } finally { collector.hostSpan = undefined; }
}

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

function resolvedMacroText(name: string, args: string[], o: RenderedTextOptions): string {
  const fallback = formatMacroLiteral(name, args.length ? args.join(", ") : undefined);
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
        if (literal && collector?.callout?.lead === s) {
          const { span, text, empty } = collector.callout, pre = s.text.slice(0, s.text.length - text.length), preBytes = UTF8.encode(pre).length;
          const wMap = s.span_map?.flatMap(([t, src, len]) => {
            const cut = Math.max(0, preBytes - t);
            return cut < len ? [[t + cut - preBytes, src + cut, len - cut] as [number, number, number]] : [];
          });
          out += noWrite(pre, empty ? span : undefined, empty ? ".callout-title" : undefined)
            + (text ? coarse(text, span, ".callout-title", s.span && [s.span[0] + preBytes, s.span[1]], wMap) : "");
          break;
        }
        out += literal && s.span && !collector?.quarantined
          ? emit(s.text, { kind: "plain", span: s.span, spanMap: s.span_map }) : noWrite(literal ? s.text : typographic(s.text), s.span);
        break;
      }
      case "code":
      case "verbatim": {
        if (!o) return p!.literal(context!, s);
        const body = collector && !collector.quarantined ? literalBodySpan(s.text, s.span) : undefined;
        out += body ? emit(s.text, { kind: "plain", span: body }) : noWrite(s.text, s.span);
        break;
      }
      case "inline_html": if (!o) return p!.inline_html(context!, s); out += emitHtml(s.text, s.span); break;
      case "target": if (!o) return p!.target(context!, s); out += coarse(s.text, s.span); break;
      case "break":
      case "hardbreak": if (!o) return p!.br(context!, s); out += noWrite("\n", s.span); break;
      case "tag":
        if (!o) return p!.tag(context!, s);
        if (o.removeTags) break;
        out += noWrite("#", s.span) + withCoarse(s.span, false, () => shownInline(s.children, o));
        break;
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
        const label = s.label?.length
          ? (!explicit ? withCoarse(s.span, false, () => shownInline(s.label!, o))
            : !s.image && s.url.type !== "block_ref" ? withHostSpan(s.span, () => shownInline(s.label!, o))
            : withCoarse(s.span, true, () => shownInline(s.label!, o)))
          : "";
        if (label) out += label;
        else {
          if (collector) collector.buf.length = mark;
          out += noWrite(s.url.type === "page_ref" ? (o.stripLinks ? s.url.v : `[[${s.url.v}]]`)
            : s.url.type === "block_ref" ? resolvedBlockRefText(s.url.v, o) : linkDestination(s.url, s.full), s.span);
        }
        break;
      }
      case "nested_link": if (!o) return p!.nested_link(context!, s); out += noWrite(o.stripLinks ? s.content : `[[${s.content}]]`, s.span); break;
      case "macro": if (!o) return p!.macro(context!, s); out += noWrite(resolvedMacroText(s.name, s.args, o), s.span); break;
      case "latex": if (!o) return p!.latex(context!, s); out += noWrite(latexInlineText(s, o), s.span); break;
      case "timestamp": if (!o) return p!.timestamp(context!, s); out += noWrite(timestampText(s).text, s.span, ".date-chip"); break;
      case "fnref": if (!o) return p!.fnref(context!, s); out += noWrite("[") + coarse(s.name, s.span, undefined, footnoteNameSpan(s.span, s.name)) + noWrite("]"); break;
      case "email": if (!o) return p!.email(context!, s); out += coarse(typeof s.text === "string" ? s.text : emailText(s.text), s.span); break;
      case "entity": if (!o) return p!.entity(context!, s); out += noWrite(s.unicode, s.span); break;
      case "hiccup": if (!o) return p!.hiccup(context!, s); out += markup(s.v, s.span); break;
      default: if (!o) return undefined;
    }
    next = xs[i++];
  }
  return out;
}

/** A property value's pieces: its text is the source, and only the text its row draws as plain text is written. */
function propertyValue(key: string, value: string, base: number | undefined, o: RenderedTextOptions): string {
  const c = collector!, selector = ".block-properties .prop-value", bytes = UTF8.encode(value), text = new TextDecoder();
  const face = base === undefined ? [] : propertyValueFace(key, value, c.format, o.linkableProperties ?? []);
  const runs: [number, number][] = face === "literal" ? [[0, bytes.length]] : face !== "inline" ? []
    : renderedBlockText(value, c.format, o, "pieces").pieces.flatMap(p => {
      const proved = p.meta.kind === "plain" ? proveRuns(UTF8.encode(p.text), bytes, p.meta.span, p.meta.spanMap) : null;
      return (proved ?? []).map(([, s, len]): [number, number] => [s, s + len]);
    }).sort((a, b) => a[0] - b[0]);
  let pos = 0;
  for (const [s, e] of [...runs, [bytes.length, bytes.length]]) {
    emit(text.decode(bytes.subarray(pos, s)), { kind: "chrome", selector });
    emit(text.decode(bytes.subarray(s, e)), { kind: "chrome", selector, writeSpan: [base! + s, base! + e] });
    pos = e;
  }
  return value;
}

function emailText(v: unknown): string {
  if (v && typeof v === "object") {
    const r = v as { local_part?: string; domain?: string };
    if (r.local_part && r.domain) return `${r.local_part}@${r.domain}`;
  }
  return "";
}

function joinBlockLines(blocks: Block[], o: RenderedTextOptions): string[] {
  const out: string[] = [];
  for (const b of blocks) {
    const mark = collector?.buf.length ?? 0;
    const ls = shownBlock(b, o);
    if (!ls.length) { if (collector) collector.buf.length = mark; continue; }
    if (collector && out.length) collector.buf.splice(mark, 0, { start: 0, end: 0, text: "\n", meta: { kind: "coarse" } });
    out.push(...ls);
  }
  return out;
}

function listItemLines(item: ListItem, depth: number, o: RenderedTextOptions, index: number): string[] {
  const pad = "  ".repeat(depth), bullet = item.ordered ? `${item.number ?? index + 1}. ` : "- ";
  coarse(`${pad}${bullet}`);
  const bodyMark = collector?.buf.length ?? 0;
  const head = item.name?.length ? shownInline(item.name, o) + coarse(": ") : "";
  const body = joinBlockLines(item.content, o).join("\n");
  if (collector) for (const p of collector.buf.splice(bodyMark)) {
    if (!p.text.includes("\n")) { collector.buf.push(p); continue; }
    const splitMeta: RenderedPieceMeta = p.meta.kind === "chrome" ? p.meta : { kind: "coarse", span: p.meta.span, noWrite: true };
    p.text.split("\n").forEach((part, k) => { if (k) coarse(`\n${pad}  `); if (part) emit(part, splitMeta); });
  }
  const bodyLines = (head + body).split("\n");
  const lines = [`${pad}${bullet}${bodyLines[0] ?? ""}`, ...bodyLines.slice(1).map(l => `${pad}  ${l}`)];
  item.items.forEach((child, i) => { coarse("\n"); lines.push(...listItemLines(child, depth + 1, o, i)); });
  return lines;
}

type Flow = "paragraph" | "heading" | "bullet";
export type Blocks<C> = { [K in Exclude<Block["kind"], Flow | "src" | "example" | "drawer" | "directive" | "comment">]: (context: C, item: Extract<Block, { kind: K }>) => JSX.Element } & {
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
        : (b.marker ? emit(b.marker, { kind: "chrome", selector: ".block-marker" }) + coarse(" ") : "")
          + (b.priority ? emit(`[#${b.priority}]`, { kind: "chrome", selector: ".block-priority" }) + coarse(" ") : "");
      return (prefix + shownInline(b.inline, o)).split("\n");
    }
    case "src":
    case "example": {
      if (!o) return p!.fence(context!, b, "lang" in b ? b.lang : "");
      const body = b.code.replace(/\n$/, "");
      const lb = collector && !collector.quarantined && b.span
        ? collector.regions().literal_blocks.find(l => l.range[0] === b.span![0] && l.range[1] === b.span![1] && l.open_end < l.close_start) : undefined;
      return coarse(body, b.span, isCalcLang("lang" in b ? b.lang : "") ? ".calc-in" : "code", lb && [lb.open_end, Math.min(lb.close_start, lb.open_end + UTF8.encode(body).length)]).split("\n");
    }
    case "quote": {
      if (!o) return p!.quote(context!, b);
      const prev = collector?.callout, parts = collector ? calloutParts(b) : undefined;
      if (collector && parts) { const { text, empty } = parts.split(); collector.callout = { lead: parts.lead, span: b.span, text, empty }; }
      try { return joinBlockLines(b.children, o); } finally { if (collector) collector.callout = prev; }
    }
    case "custom": return o ? (b.name.toLowerCase() === "query" ? withCoarse(b.span, false, () => joinBlockLines(b.children, o)) : joinBlockLines(b.children, o)) : p!.custom(context!, b);
    case "list": return o ? b.items.flatMap((item, i) => { if (i) coarse("\n"); return listItemLines(item, 0, o, i); }) : p!.list(context!, b);
    case "table": {
      if (!o) return p!.table(context!, b);
      const row = (cells: Inline[][]) => cells.map((c, idx) => (idx ? coarse(" | ") : "") + shownInline(c, o)).join("");
      const lines: string[] = [];
      if (b.header) lines.push(row(b.header));
      for (const r of b.rows) { if (lines.length) coarse("\n"); lines.push(row(r)); }
      return lines;
    }
    case "properties": {
      if (!o) return p!.properties(context!, b);
      if (o.removeProperties) return [];
      const c = collector, [s0, s1] = b.span ?? [0, 0];
      const rows = c && !c.quarantined && !c.regions().quarantined && !isAnnotationProperties(b.props)
        ? c.regions().properties.filter(rp => rp.line[0] >= s0 && rp.line[1] <= s1) : [];
      // Find reads the rows PropertyRows draws: one per key, at its first place, with its last value.
      const drawn = c ? [...new Map(b.props.map(([k], i) => [propertyKeyNorm(k), i])).values()] : b.props.map((_, i) => i);
      let emitted = 0;
      return drawn.flatMap(i => {
        const [k, v] = b.props[i];
        if (isRenderHiddenProp(k, o.hiddenProperties)) return [];
        if (emitted++) coarse("\n");
        if (!c) return [`${k}:: ${v}`];
        const base = rows[i]?.key.toLowerCase() === k.toLowerCase() ? rows[i].value_range[0] : undefined;
        return [emit(k, { kind: "chrome", selector: ".block-properties .prop-key" }) + emit(":: ", { kind: "coarse" }) + propertyValue(k, v, base, o)];
      });
    }
    case "hr": return o ? [noWrite("---", b.span)] : p!.hr(context!, b);
    case "displayed_math": return o ? noWrite(`$$\n${b.text}\n$$`, b.span).split("\n") : p!.displayed_math(context!, b);
    case "raw_html": return o ? emitHtml(b.text, b.span).split("\n") : p!.raw_html(context!, b);
    case "latex_env": return o ? noWrite(`\\begin{${b.name}}\n${b.content.replace(/\n$/, "")}\n\\end{${b.name}}`, b.span).split("\n") : p!.latex_env(context!, b);
    case "footnote_def": return o ? [noWrite("[") + coarse(b.name, b.span, ":scope > .footnote-ref:first-child", footnoteNameSpan(b.span, b.name)) + noWrite("] ") + shownInline(b.inline, o)] : p!.footnote_def(context!, b);
    case "hiccup": return o ? [markup(b.v, b.span)] : p!.hiccup(context!, b);
    case "drawer":
    case "directive":
    case "comment": return o ? [] : null;
  }
}

export function isInlineFlow(b: Block): b is Extract<Block, { kind: Flow }> {
  const k = b.kind;
  return k === "paragraph" || k === "bullet" || k === "heading";
}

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
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output: "pieces"): { text: string; pieces: RenderedPiece[] };
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output?: "lines" | "pieces"): string | string[] | { text: string; pieces: RenderedPiece[] } {
  renderedBlockTextCallCount++;
  const blocks = parseBlock(raw, format === "org");
  const prev = collector;
  let regionsCache: BlockRegions | undefined, rawBytesCache: Uint8Array | undefined;
  const active: PieceCollector | null = output === "pieces"
    ? { buf: [], quarantined: isQuarantined(blocks), format, regions: () => regionsCache ??= blockRegions(raw, format), rawBytes: () => rawBytesCache ??= UTF8.encode(raw) } : null;
  collector = active;
  try {
    const lines: string[] = [];
    for (const b of blocks) {
      const mark = active?.buf.length ?? 0;
      const ls = shownBlock(b, o);
      if (!ls.length || (isInlineFlow(b) && ls.every(l => !l.trim()))) { if (active) active.buf.length = mark; continue; }
      if (isInlineFlow(b) && blocks.length === 1 && ls.length === 1) {
        return active ? { text: ls[0], pieces: finalizePieces(active.buf, ls[0].length) } : output === "lines" ? ls : ls[0];
      }
      if (active && lines.length) active.buf.splice(mark, 0, { start: 0, end: 0, text: "\n", meta: { kind: "coarse" } });
      lines.push(...ls);
    }
    while (lines.length > 1 && !lines[lines.length - 1].trim()) lines.pop();
    const text = lines.join("\n");
    return active ? { text, pieces: finalizePieces(active.buf, text.length) } : output === "lines" ? text.split("\n") : text;
  } finally { collector = prev; }
}

function finalizePieces(buf: RenderedPiece[], limit: number): RenderedPiece[] {
  const out: RenderedPiece[] = [];
  for (let i = 0, pos = 0; i < buf.length && pos < limit; i++) {
    const p = buf[i], take = Math.min(p.text.length, limit - pos);
    if (take > 0) { out.push({ start: pos, end: pos + take, text: take === p.text.length ? p.text : p.text.slice(0, take), meta: take === p.text.length ? p.meta : { kind: "coarse" } }); pos += take; }
  }
  return out;
}
