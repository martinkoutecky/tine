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

import { parseBlock } from "./parse";
import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL, MAX_MACRO_EXPANSION_DEPTH } from "./expansionBudget";
import { typographic } from "./typography";
import { isRenderHiddenProp } from "./block";
import { formatMacroLiteral } from "../text";
import type { Block, Format, Inline, ListItem, TimestampInline, TimestampPoint } from "./ast";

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
      case "plain":
        if (literal) out += s.text;
        else if (o) out += typographic(s.text);
        else return p!.plain(context!, s);
        break;
      case "code":
      case "verbatim": if (!o) return p!.literal(context!, s); out += s.text; break;
      case "inline_html": if (!o) return p!.inline_html(context!, s); out += s.text; break;
      case "target": if (!o) return p!.target(context!, s); out += s.text; break;
      case "break":
      case "hardbreak":
        if (!o) return p!.br(context!, s);
        out += "\n";
        break;
      case "tag":
        if (!o) return p!.tag(context!, s);
        if (o.removeTags) break;
        out += "#";
        // fall through to the same child read
      // A tag reaches the group arms only in text mode: the screen returned above.
      case "emphasis": if (!o) return p!.group(context!, s, style[(s as Extract<Inline, { k: "emphasis" }>).emph]);
      // fall through
      case "subscript": if (!o) return p!.group(context!, s, "sub");
      // fall through
      case "superscript": {
        if (!o) return p!.group(context!, s, "sup");
        const children = s.children;
        if (children.length === 1) {
          next = children[0];
          continue;
        }
        out += shownInline(children, o);
        break;
      }
      case "link": {
        if (!o) return p!.link(context!, s);
        const label = s.label?.length ? shownInline(s.label, o) : "";
        if (label) out += label;
        else if (s.url.type === "page_ref") out += o.stripLinks ? s.url.v : `[[${s.url.v}]]`;
        else out += s.url.type === "block_ref" ? resolvedBlockRefText(s.url.v, o) : linkDestination(s.url, s.full);
        break;
      }
      case "nested_link":
        if (!o) return p!.nested_link(context!, s);
        out += o.stripLinks ? s.content : `[[${s.content}]]`;
        break;
      case "macro":
        if (!o) return p!.macro(context!, s);
        out += resolvedMacroText(s.name, s.args, o);
        break;
      case "latex":
        if (!o) return p!.latex(context!, s);
        out += latexInlineText(s, o);
        break;
      case "timestamp":
        if (!o) return p!.timestamp(context!, s);
        out += timestampText(s).text;
        break;
      case "fnref":
        if (!o) return p!.fnref(context!, s);
        out += `[${s.name}]`;
        break;
      case "email":
        if (!o) return p!.email(context!, s);
        out += typeof s.text === "string" ? s.text : emailText(s.text);
        break;
      case "entity":
        if (!o) return p!.entity(context!, s);
        out += s.unicode;
        break;
      case "hiccup":
        if (!o) return p!.hiccup(context!, s);
        out += s.v;
        break;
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

function listItemLines(item: ListItem, depth: number, o: RenderedTextOptions, index: number): string[] {
  const pad = "  ".repeat(depth);
  const bullet = item.ordered ? `${item.number ?? index + 1}. ` : "- ";
  const head = item.name && item.name.length ? `${shownInline(item.name, o)}: ` : "";
  const body = item.content.flatMap((b) => shownBlock(b, o)).join("\n");
  const bodyLines = (head + body).split("\n");
  const lines = [`${pad}${bullet}${bodyLines[0] ?? ""}`];
  for (const l of bodyLines.slice(1)) lines.push(`${pad}  ${l}`);
  item.items.forEach((child, i) => lines.push(...listItemLines(child, depth + 1, o, i)));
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
    case "bullet":
      if (!o) return p!.flow(context!, b);
      const prefix = b.kind === "paragraph" ? "" :
        (b.marker ? b.marker + " " : "") + (b.priority ? `[#${b.priority}] ` : "");
      return (prefix + shownInline(b.inline, o)).split("\n");
    case "src":
    case "example":
      return o ? b.code.replace(/\n$/, "").split("\n") : p!.fence(context!, b, "lang" in b ? b.lang : "");
    case "quote": return o ? b.children.flatMap(c => shownBlock(c, o)) : p!.quote(context!, b);
    case "custom": return o ? b.children.flatMap(c => shownBlock(c, o)) : p!.custom(context!, b);
    case "list": return o ? b.items.flatMap((item, i) => listItemLines(item, 0, o, i)) : p!.list(context!, b);
    case "table": {
      if (!o) return p!.table(context!, b);
      const row = (cells: Inline[][]) => cells.map(c => shownInline(c, o)).join(" | ");
      const lines: string[] = [];
      if (b.header) lines.push(row(b.header));
      for (const r of b.rows) lines.push(row(r));
      return lines;
    }
    case "properties":
      if (!o) return p!.properties(context!, b);
      return o.removeProperties ? [] : b.props.filter(([k]) => !isRenderHiddenProp(k)).map(([k, v]) => `${k}:: ${v}`);
    case "hr": return o ? ["---"] : p!.hr(context!, b);
    case "displayed_math": return o ? ["$$", ...b.text.split("\n"), "$$"] : p!.displayed_math(context!, b);
    case "raw_html": return o ? b.text.split("\n") : p!.raw_html(context!, b);
    case "latex_env": return o ? [`\\begin{${b.name}}`, ...b.content.replace(/\n$/, "").split("\n"), `\\end{${b.name}}`] : p!.latex_env(context!, b);
    case "footnote_def": return o ? [`[${b.name}] ${shownInline(b.inline, o)}`] : p!.footnote_def(context!, b);
    case "hiccup": return o ? [b.v] : p!.hiccup(context!, b);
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
export function renderedBlockText(raw: string, format: Format, o: RenderedTextOptions, output?: "lines"): string | string[] {
  renderedBlockTextCallCount++;
  const blocks = parseBlock(raw, format === "org");
  const lines: string[] = [];
  for (const b of blocks) {
    const ls = shownBlock(b, o);
    if (!ls.length) continue;
    if (isInlineFlow(b)) {
      if (ls.every(l => !l.trim())) continue;
      if (blocks.length === 1 && ls.length === 1) return output ? ls : ls[0];
    }
    lines.push(...ls);
  }
  while (lines.length > 1 && !lines[lines.length - 1].trim()) lines.pop();
  const text = lines.join("\n");
  return output ? text.split("\n") : text;
}
