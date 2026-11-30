// The texts the window fills into a block's shown text (shownText.ts): timestamps,
// resolved block refs and macros, math.
//
// Graph-dependent leaves are resolved only when callers inject sync leaf
// resolvers; otherwise block refs emit their label or bare uuid and macros stay in
// `{{...}}` form. Math emits the TeX source with delimiters so the copy is
// re-parseable; the optional unicode path is only for trivial inline scripts.

import { shownText } from "./shownText";
import { createExpansionGate, expandTemplate, templateExpansionSize, MACRO_EXPANSION_LIMIT_LABEL, MAX_MACRO_EXPANSION_DEPTH } from "./expansionBudget";
import type { Format, Inline, TimestampInline, TimestampPoint } from "./ast";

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

function macroLiteral(name: string, args: string[]): string {
  return args.length ? `{{${name} ${args.join(", ")}}}` : `{{${name}}}`;
}

/** Expand one resolved leaf: `fallback` past the depth cap, `fallback` plus the
 *  visible limit marker past the tree's budget. */
function expandResolved(fallback: string, resolved: RenderedTextResolvedLeaf, o: RenderedTextOptions, shape: (text: string) => string): string {
  return resolveGate.expand(
    resolved.templateArgs ? templateExpansionSize(resolved.raw, resolved.templateArgs) : (resolved.text ?? resolved.raw).length,
    () => fallback,
    () => `${fallback} (${MACRO_EXPANSION_LIMIT_LABEL})`,
    () => shape(resolved.text ?? shownText(resolved.templateArgs ? expandTemplate(resolved.raw, resolved.templateArgs) : resolved.raw, resolved.format, o).text),
  );
}

export function resolvedBlockRefText(uuid: string, o: RenderedTextOptions): string {
  // No resolver: the caller asked for the id itself (byte-compatible text).
  if (resolveGate.depth() >= MAX_MACRO_EXPANSION_DEPTH || !o.resolveBlockRef) return uuid;
  const resolved = o.resolveBlockRef(uuid);
  // Unresolved: the reference's source text, as OG shows it (GH #589).
  if (!resolved) return `((${uuid}))`;
  return expandResolved(uuid, resolved, o, (text) => (o.resolveBlockRefsFully ? text : (text.split("\n")[0] ?? "")));
}

export function resolvedMacroText(name: string, args: string[], o: RenderedTextOptions): string {
  const fallback = macroLiteral(name, args);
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

export function latexInlineText(s: Extract<Inline, { k: "latex" }>, o: RenderedTextOptions): string {
  if (o.mathAsUnicode && s.mode === "Inline") {
    const unicode = trivialInlineMathUnicode(s.body);
    if (unicode) return unicode;
  }
  return s.mode === "Displayed" ? `$$${s.body}$$` : `$${s.body}$`;
}
