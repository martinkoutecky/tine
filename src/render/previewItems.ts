import { blockRegions, parseBlock, renderPlanningOf } from "../text/parse";
import { utf8ByteLength, utf8ToUtf16Cursor } from "../text/utf16Cursor";
import type { Block, Inline, ListItem, QuoteBlock } from "../text/ast";
import { typographicSegments } from "../text";
import { literalBodySpan } from "./literalBody";
import type { JSX } from "solid-js";

/** Preview excludes the lead by identity. Only the read view needs the title and body. */
export function calloutParts(b: QuoteBlock) {
  const head = b.children[0];
  const xs = head?.kind === "paragraph" ? head.inline : [];
  const lead = xs[0];
  const m = lead?.k === "plain" && /^\[!(\w+)\]\s*(.*)$/.exec(lead.text);
  if (!m) return;
  return { lead, split() {
    const cut = xs.findIndex(n => n.k === "break");
    const markup = xs.slice(1, cut < 0 ? xs.length : cut);
    const type = m[1].toLowerCase(), text = m[2], skip = utf8ByteLength(lead.text.slice(0, lead.text.length - text.length));
    // The title: the lead's text after its `[!TYPE]`, still at its own source bytes, or the type's name when there is none.
    const head: Extract<Inline, { k: "plain" }> = !text.trim() && !markup.length ? { k: "plain", text: type.toUpperCase() } : { k: "plain", text,
      span: lead.span && [lead.span[0] + skip, lead.span[1]],
      span_map: lead.span_map?.filter(([t, , n]) => t + n > skip).map(([t, s, n]) => { const by = Math.max(0, skip - t); return [t + by - skip, s + by, n - by]; }) };
    const body = b.children.slice(1);
    if (cut >= 0 && cut + 1 < xs.length) body.unshift({ kind: "paragraph", inline: xs.slice(cut + 1) });
    return { type, head, markup, body };
  } };
}

interface PreviewSpan {
  from: number;
  to: number;
  kind: string;
  inline?: Inline;
  block?: Block;
  headerTags?: string[];
  label?: string;
  /** A `typography` span: the glyph the view draws for this ASCII sequence (`render/typography.ts`). */
  glyph?: string;
  /** A standalone SCHEDULED/DEADLINE line, drawn as the view's date chip. */
  planning?: { ts: "Scheduled" | "Deadline"; value: string };
  /** Where the reveal test starts when it differs from `from`: the planning span also replaces the line break
   * before its line (so the chip sits at the end of the header line, as in the view), which must not reveal the
   * source when the caret is merely at the end of that header line. */
  revealFrom?: number;
  /** The part of the source the view draws as it stands, with markup only before and after it: the editor hides that
   *  markup and keeps this part as text. Absent for what the view draws otherwise (an image, a macro, a formula). */
  text?: { from: number; to: number; look?: () => InlineLook | null };
}

/** The view's own element for a construct: its tag, class and attributes. Null: only the view's renderer can draw it.
 *  `brackets`: the view draws the reference's own brackets too, in this class. */
export interface InlineLook { tagName: string; class?: string; attributes?: Record<string, string>; brackets?: string;
  /** What the view's link does beside its click, for the text `el` that stands for it: the preview, which `entered` calls
   *  for, and the middle button. Answers the preview's box. */
  reference?(el: HTMLElement, blockId: string, entered: PointerEvent): JSX.Element }

const cache = new WeakMap<Block[], { spans: PreviewSpan[]; glyphs: PreviewSpan[] }>();

/** UTF-16 widget and glyph ranges for one editor buffer, reused by parse identity. */
export function previewItems(raw: string, format: "md" | "org", look: (n: Inline, format: "md" | "org") => InlineLook | null = () => null): { spans: PreviewSpan[]; glyphs: PreviewSpan[] } {
  const blocks = parseBlock(raw, format === "org");
  const cached = cache.get(blocks);
  if (cached) return cached;
  const result: PreviewSpan[] = [], glyphs: PreviewSpan[] = [];
  const out = { spans: result, glyphs };
  // Tree spans and region ranges are UTF-8 positions in `raw`.
  const cursor = utf8ToUtf16Cursor(raw);
  const regions = blockRegions(raw, format);
  if (regions.quarantined) return out;
  const add = (span: PreviewSpan) => {
    if (span.from >= 0 && span.to <= raw.length && span.from < span.to) result.push(span);
  };
  for (const [kind, range, label] of [
    ["task", regions.header.marker_range, regions.header.marker],
    ["priority", regions.header.priority_range, regions.header.priority],
  ] as const) {
    if (range && label) add({ from: cursor(range[0]), to: cursor(range[1]), kind, label });
  }
  const chips = new Map(renderPlanningOf(blocks).map((p) => [p.span_start, p]));
  // A link or tag widget can draw its own glyphs. Suppress independent decorations
  // inside it and on the raw callout lead, while still visiting nested constructs.
  const textOf = (from: number, to: number, first?: number, last?: number) => {
    if (first === undefined || last === undefined || first >= last) return {};
    const text = { from: cursor(first), to: cursor(last) };
    // A hidden line end would join two lines.
    return /\n/.test(raw.slice(from, text.from) + raw.slice(text.to, to)) ? {} : { text };
  };
  const inlineText = (n: Inline, from: number, to: number) => {
    const inner = n.k === "code" || n.k === "verbatim" ? literalBodySpan(n.text, n.span)
      : n.k === "link" && !n.image && n.label?.length ? [n.label[0].span?.[0], n.label.at(-1)!.span?.[1]]
      : n.k === "link" && n.url.type === "page_ref" && !n.label?.length && raw.slice(from, to) === `[[${n.url.v}]]` ? [n.span![0] + 2, n.span![1] - 2]
      : n.k === "tag" ? raw.startsWith("#[[", from) ? undefined : n.span
      : "children" in n && n.children.length ? [n.children[0].span?.[0], n.children.at(-1)!.span?.[1]] : undefined;
    const { text } = textOf(from, to, inner?.[0], inner?.[1]);
    // A label draws its own glyphs (above), which only the view's renderer knows.
    const plain = n.k !== "link" && n.k !== "tag" || !text || !typographicSegments(raw.slice(text.from, text.to)).length;
    return plain && text ? { text: { ...text, look: () => look(n, format) } } : {};
  };
  const visit = (n: Inline | Block, typo = true, lead?: Inline): void => {
    if (n.span) {
      const from = cursor(n.span[0]);
      let to = cursor(n.span[1]);
      const chip = "k" in n && n.k === "timestamp" ? chips.get(n.span[0]) : undefined;
      if (chip?.value) {
        // The view draws a standalone planning line as a date chip after the first line, not as body text.
        // Take the line break (and indentation) before the line too, so edit mode keeps the chip there; a
        // line with trailing body text keeps its own line.
        let start = from, lineStart = from, end = to;
        if (!chip.has_trailing_body) {
          let k = from;
          while (k > 0 && (raw[k - 1] === " " || raw[k - 1] === "\t")) k--;
          if (k > 0 && raw[k - 1] === "\n") { start = raw[k - 2] === "\r" ? k - 2 : k - 1; lineStart = k; }
          while (end < raw.length && (raw[end] === " " || raw[end] === "\t")) end++;
        }
        to = end;
        add({ from: start, to, kind: "planning", planning: { ts: chip.kind, value: chip.value }, ...(start < from ? { revealFrom: lineStart } : {}) });
      } else if ("k" in n) {
        // Plain runs can own escapes. Only byte-identical plain text and
        // ordinary line breaks have nothing to conceal, except the glyphs the view substitutes in such a run
        // (an escaped run is concealed whole, and its widget is the view's plain renderer).
        const verbatimPlain = n.k === "plain" && raw.slice(from, to) === n.text;
        if (verbatimPlain && typo && n !== lead) {
          for (const seg of typographicSegments(n.text)) glyphs.push({ from: from + seg.start, to: from + seg.end, kind: "typography", glyph: seg.glyph });
        }
        if (n.k !== "break" && !verbatimPlain) {
          const kind = n.k === "emphasis" ? (n.emph === "Bold" ? "bold" : n.emph === "Italic" ? "italic" : n.emph)
            : n.k === "link" && n.url.type === "page_ref" ? "page" : n.k === "verbatim" ? "code" : n.k;
          add({ from, to, kind, inline: n, ...inlineText(n, from, to) });
        }
      } else if (n.kind !== "paragraph" && (n.kind !== "bullet" || n.size)) {
        // Leave the block's separator in the editor, including CRLF.
        while (to > from && (raw[to - 1] === "\n" || raw[to - 1] === "\r")) to--;
        // The heading of the block itself is its first line without the hashes.
        const { marker_range, priority_range } = regions.header, inline = n.kind === "bullet" ? n.inline : [];
        add({ from, to, kind: n.kind, block: n, ...textOf(from, to, marker_range?.[0] ?? priority_range?.[0] ?? inline[0]?.span?.[0], n.kind === "bullet" ? n.span![1] : undefined) });
      }
      if (!("k" in n) && (n.kind === "bullet" || n.kind === "heading") && n.htags?.length) {
        // lsdoc owns headline tags but stores them as header facets. Their
        // suffix starts where the final header inline ends, in the same AST.
        const end = n.inline.at(-1)?.span?.[1];
        if (end !== undefined) {
          let start = cursor(end);
          while (start < to && (raw[start] === " " || raw[start] === "\t")) start++;
          while (to > start && (raw[to - 1] === "\n" || raw[to - 1] === "\r")) to--;
          add({ from: start, to, kind: "header-tags", headerTags: n.htags });
        }
      }
    }
    if ("k" in n) {
      if ("children" in n) for (const child of n.children) visit(child, typo && n.k !== "tag");
      if (n.k === "link" && n.label) for (const child of n.label) visit(child, false);
    } else if ("inline" in n) {
      for (const child of n.inline) visit(child, typo, lead);
    } else if ("children" in n) {
      const title = n.kind === "quote" ? calloutParts(n)?.lead : undefined;
      for (const child of n.children) visit(child, typo, title);
    } else if (n.kind === "table") {
      if (n.header) for (const cell of n.header) for (const child of cell) visit(child);
      for (const row of n.rows) for (const cell of row) for (const child of cell) visit(child);
    } else if (n.kind === "list") list(n.items);
  };
  function list(items: ListItem[]) {
    for (const item of items) {
      for (const child of item.content) visit(child);
      list(item.items);
      if (item.name) for (const child of item.name) visit(child);
    }
  }
  for (const block of blocks) visit(block);
  result.sort((a, b) => a.from - b.from || b.to - a.to);
  glyphs.sort((a, b) => a.from - b.from);
  cache.set(blocks, out);
  return out;
}
