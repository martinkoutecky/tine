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

import { blockRegions, isQuarantined, parseBlock, parseInlineValue, propertyValueInline, type BlockRegions, type RegionProperty } from "./parse";
import { calloutParts } from "./previewItems";
import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL, MAX_MACRO_EXPANSION_DEPTH } from "./expansionBudget";
import { typographic } from "./typography";
import { isLinkablePropertyKey, isQuotedPagePropertyValue, isRenderHiddenProp, propertyKeyNorm } from "./block";
import { linkable_property_names } from "./wasm/lsdoc_wasm.js";
import { formatMacroLiteral } from "../text";
import type { Block, Format, Inline, ListItem, Span, SpanMap, TimestampInline, TimestampPoint } from "./ast";

const UTF8 = new TextEncoder();

/** Symmetric delimiter body span for inline code/verbatim/math; shared with spans.ts. */
export function literalBodySpan(text: string, span: Span | undefined): Span | undefined {
  if (!span) return undefined;
  const extra = span[1] - span[0] - UTF8.encode(text).length;
  if (extra < 2 || extra % 2 !== 0) return undefined;
  const delimiter = extra / 2;
  return [span[0] + delimiter, span[1] - delimiter];
}

export type RenderedPieceMeta =
  | { kind: "plain"; span: Span; spanMap?: SpanMap }
  | { kind: "coarse"; span?: Span; fallbackSelector?: string; writeSpan?: Span; writeSpanMap?: SpanMap }
  | { kind: "chrome"; selector: string; writeSpan?: Span; writeSpanMap?: SpanMap };

export interface RenderedPiece { start: number; end: number; text: string; meta: RenderedPieceMeta }

interface PieceCollector {
  buf: RenderedPiece[]; quarantined: boolean; regions: BlockRegions;
  forceCoarse?: { span?: Span; keepWrite: boolean };
  forceChrome?: { selector: string; base?: number };
  calloutLead?: Inline; calloutSpan?: Span;
}

let collector: PieceCollector | null = null;
let activeFormat: Format = "md";

function emit(text: string, meta: RenderedPieceMeta): string {
  if (collector && text) {
    const fc = collector.forceCoarse;
    let resolved: RenderedPieceMeta = !fc ? meta
      : fc.keepWrite && meta.kind === "plain" ? { kind: "coarse", span: fc.span, writeSpan: meta.span, writeSpanMap: meta.spanMap }
      : fc.keepWrite && meta.kind === "coarse" && meta.writeSpan ? { kind: "coarse", span: fc.span, writeSpan: meta.writeSpan, writeSpanMap: meta.writeSpanMap }
      : { kind: "coarse", span: fc.span };
    const ch = collector.forceChrome;
    if (ch) {
      const base = ch.base;
      resolved = base != null && resolved.kind === "plain"
        ? { kind: "chrome", selector: ch.selector, writeSpan: [resolved.span[0] + base, resolved.span[1] + base],
            writeSpanMap: resolved.spanMap?.map(([t, s, n]) => [t, s + base, n]) }
        : { kind: "chrome", selector: ch.selector };
    }
    collector.buf.push({ start: 0, end: 0, text, meta: resolved });
  }
  return text;
}
const coarse = (text: string, span?: Span, fallbackSelector?: string, writeSpan?: Span) =>
  emit(text, { kind: "coarse", span, fallbackSelector, writeSpan });

function withCoarse<T>(span: Span | undefined, keepWrite: boolean, fn: () => T): T {
  if (!collector) return fn();
  const prev = collector.forceCoarse;
  collector.forceCoarse = { span: prev?.span ?? span, keepWrite: (prev?.keepWrite ?? true) && keepWrite };
  try { return fn(); } finally { collector.forceCoarse = prev; }
}

function withChrome<T>(selector: string, base: number | undefined, fn: () => T): T {
  if (!collector) return fn();
  const prev = collector.forceChrome;
  collector.forceChrome = { selector, base };
  try { return fn(); } finally { collector.forceChrome = prev; }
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
  linkableProperties?: readonly string[]; // `:property/separated-by-commas` + built-in linkable keys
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
const style: Record<import("./ast").EmphKind, Style> = { Bold: "strong", Italic: "em", Strike_through: "del", Highlight: "mark", Underline: "u" };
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
        const lead = !!collector && s === collector.calloutLead;
        out += emit(literal ? s.text : typographic(s.text), literal && s.span && !collector?.quarantined && !lead
          ? { kind: "plain", span: s.span, spanMap: s.span_map }
          : { kind: "coarse", span: lead ? collector!.calloutSpan : s.span, ...(lead ? { fallbackSelector: ".callout-title" } : {}) });
        break;
      }
      case "code":
      case "verbatim": {
        if (!o) return p!.literal(context!, s);
        const body = collector && !collector.quarantined ? literalBodySpan(s.text, s.span) : undefined;
        out += emit(s.text, body ? { kind: "plain", span: body } : { kind: "coarse", span: s.span });
        break;
      }
      case "inline_html": if (!o) return p!.inline_html(context!, s); out += coarse(s.text, s.span); break;
      case "target": if (!o) return p!.target(context!, s); out += coarse(s.text, s.span); break;
      case "break":
      case "hardbreak": if (!o) return p!.br(context!, s); out += coarse("\n", s.span); break;
      case "tag":
        if (!o) return p!.tag(context!, s);
        if (o.removeTags) break;
        out += coarse("#", s.span) + withCoarse(s.span, false, () => shownInline(s.children, o));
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
            : !s.image && s.url.type !== "block_ref" ? shownInline(s.label, o)
            : withCoarse(s.span, true, () => shownInline(s.label!, o)))
          : "";
        if (label) out += label;
        else {
          if (collector) collector.buf.length = mark;
          out += coarse(s.url.type === "page_ref" ? (o.stripLinks ? s.url.v : `[[${s.url.v}]]`)
            : s.url.type === "block_ref" ? resolvedBlockRefText(s.url.v, o) : linkDestination(s.url, s.full), s.span);
        }
        break;
      }
      case "nested_link": if (!o) return p!.nested_link(context!, s); out += coarse(o.stripLinks ? s.content : `[[${s.content}]]`, s.span); break;
      case "macro": if (!o) return p!.macro(context!, s); out += coarse(resolvedMacroText(s.name, s.args, o), s.span); break;
      case "latex": if (!o) return p!.latex(context!, s); out += coarse(latexInlineText(s, o), s.span); break;
      case "timestamp": if (!o) return p!.timestamp(context!, s); out += coarse(timestampText(s).text, s.span, ".date-chip"); break;
      case "fnref": if (!o) return p!.fnref(context!, s); out += coarse(`[${s.name}]`, s.span); break;
      case "email": if (!o) return p!.email(context!, s); out += coarse(typeof s.text === "string" ? s.text : emailText(s.text), s.span); break;
      case "entity": if (!o) return p!.entity(context!, s); out += coarse(s.unicode, s.span); break;
      case "hiccup": if (!o) return p!.hiccup(context!, s); out += coarse(s.v, s.span); break;
      default: if (!o) return undefined;
    }
    next = xs[i++];
  }
  return out;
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
  if (collector) {
    for (const p of collector.buf.splice(bodyMark)) {
      if (!p.text.includes("\n")) { collector.buf.push(p); continue; }
      p.text.split("\n").forEach((part, k) => {
        if (k > 0) coarse(`\n${pad}  `);
        if (part) emit(part, p.meta.kind === "plain" || (p.meta.kind === "coarse" && p.meta.writeSpan) ? { kind: "coarse", span: p.meta.span } : p.meta);
      });
    }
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
      const lang = "lang" in b ? b.lang.toLowerCase() : "";
      const body = b.code.replace(/\n$/, "");
      const lb = collector && !collector.quarantined && b.span
        ? collector.regions.literal_blocks.find(l => l.range[0] === b.span![0] && l.range[1] === b.span![1] && l.open_end < l.close_start) : undefined;
      const lines: string[] = [];
      if (lang && lang !== "calc") {
        lines.push(coarse(lang, b.span, ".code-language"));
        if (body) coarse("\n");
      }
      const code = coarse(body, b.span, lang === "calc" ? undefined : "code", lb && [lb.open_end, Math.min(lb.close_start, lb.open_end + UTF8.encode(body).length)]);
      if (body || !lines.length) lines.push(...code.split("\n"));
      return lines;
    }
    case "quote": {
      if (!o) return p!.quote(context!, b);
      const prevLead = collector?.calloutLead, prevSpan = collector?.calloutSpan;
      const parts = collector ? calloutParts(b) : undefined;
      if (collector && parts) { collector.calloutLead = parts.lead; collector.calloutSpan = b.span; }
      try { return joinBlockLines(b.children, o); }
      finally { if (collector) { collector.calloutLead = prevLead; collector.calloutSpan = prevSpan; } }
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
      const rps = collector && !collector.quarantined && b.span
        ? collector.regions.properties.filter(rp => rp.line[0] >= b.span![0] && rp.line[1] <= b.span![1]) : [];
      const rows = new Map<string, { value: string; rp?: RegionProperty }>();
      let ri = 0;
      for (const [k, v] of b.props) {
        const norm = propertyKeyNorm(k);
        const j = rps.findIndex((rp, idx) => idx >= ri && propertyKeyNorm(rp.key) === norm);
        const rp = j >= 0 ? rps[(ri = j + 1) - 1] : undefined;
        rows.set(norm, { value: v, rp });
      }
      let emitted = 0;
      const out: string[] = [];
      for (const [norm, { value, rp }] of rows) {
        if (isRenderHiddenProp(norm, o.hiddenProperties)) continue;
        if (emitted++) coarse("\n");
        const keyText = emit(norm, { kind: "chrome", selector: ".block-properties .prop-key" }) + coarse(":: ");
        const linkNames = o.linkableProperties?.length && isLinkablePropertyKey(norm, o.linkableProperties) && !isQuotedPagePropertyValue(value)
          ? linkable_property_names(value, activeFormat === "org") : [];
        let valText: string;
        if (linkNames.length) {
          valText = emit(linkNames.join(", "), { kind: "chrome", selector: ".block-properties .prop-value" });
        } else if (isQuotedPagePropertyValue(value)) {
          valText = emit(value, { kind: "chrome", selector: ".block-properties .prop-value" });
        } else {
          let inlines: Inline[] | null = null;
          try { inlines = rp && rp.value === value ? propertyValueInline(rp, activeFormat) : parseInlineValue(value, activeFormat); }
          catch { inlines = null; }
          valText = inlines?.length
            ? withChrome(".block-properties .prop-value", rp && rp.value === value ? rp.value_range[0] : undefined, () => shownInline(inlines!, o))
            : emit(value, { kind: "chrome", selector: ".block-properties .prop-value" });
        }
        out.push(keyText + valText);
      }
      return out;
    }
    case "hr": return o ? [coarse("---", b.span)] : p!.hr(context!, b);
    case "displayed_math": return o ? coarse(`$$\n${b.text}\n$$`, b.span).split("\n") : p!.displayed_math(context!, b);
    case "raw_html": return o ? coarse(b.text, b.span).split("\n") : p!.raw_html(context!, b);
    case "latex_env": return o ? coarse(`\\begin{${b.name}}\n${b.content.replace(/\n$/, "")}\n\\end{${b.name}}`, b.span).split("\n") : p!.latex_env(context!, b);
    case "footnote_def": return o ? [coarse(`[${b.name}] `, b.span) + shownInline(b.inline, o)] : p!.footnote_def(context!, b);
    case "hiccup": return o ? [coarse(b.v, b.span)] : p!.hiccup(context!, b);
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
  const prev = collector, prevFormat = activeFormat;
  const active = output === "pieces" ? { buf: [] as RenderedPiece[], quarantined: isQuarantined(blocks), regions: blockRegions(raw, format) } : null;
  collector = active;
  activeFormat = format;
  try {
    const lines: string[] = [];
    let firstProps: Extract<Block, { kind: "properties" }> | undefined;
    const appendBlock = (b: Block) => {
      const mark = active?.buf.length ?? 0;
      const ls = shownBlock(b, o);
      if (!ls.length || (isInlineFlow(b) && ls.every(l => !l.trim()))) {
        if (active) active.buf.length = mark;
        return null;
      }
      if (isInlineFlow(b) && blocks.length === 1 && ls.length === 1) return ls;
      if (active && lines.length) active.buf.splice(mark, 0, { start: 0, end: 0, text: "\n", meta: { kind: "coarse" } });
      lines.push(...ls);
      return null;
    };
    for (const b of blocks) {
      if (b.kind === "properties") { firstProps ??= b; continue; }
      const single = appendBlock(b);
      if (single) {
        if (active) return { text: single[0], pieces: finalizePieces(active.buf, single[0].length) };
        return output === "lines" ? single : single[0];
      }
    }
    if (firstProps) appendBlock(firstProps);
    while (lines.length > 1 && !lines[lines.length - 1].trim()) lines.pop();
    const text = lines.join("\n");
    if (active) return { text, pieces: finalizePieces(active.buf, text.length) };
    return output === "lines" ? text.split("\n") : text;
  } finally {
    collector = prev;
    activeFormat = prevFormat;
  }
}

function finalizePieces(buf: RenderedPiece[], limit: number): RenderedPiece[] {
  const out: RenderedPiece[] = [];
  let pos = 0;
  for (const p of buf) {
    if (pos >= limit) break;
    const take = Math.min(p.text.length, limit - pos);
    if (take > 0) {
      out.push({ start: pos, end: pos + take, text: take === p.text.length ? p.text : p.text.slice(0, take), meta: take === p.text.length ? p.meta : { kind: "coarse" } });
      pos += take;
    }
  }
  return out;
}
