import { blockRegions, outlineMaxDepth as kernelOutlineMaxDepth } from "../render/parse";
import { utf8ToUtf16Cursor } from "../render/utf16Cursor";
import type { Format } from "../render/ast";

// Parse pasted text into an outline tree (paste-as-blocks). Handles both a
// Logseq outline (every line a `- ` bullet, indentation = nesting, continuation
// lines indented to the bullet's content column) AND arbitrary markdown / plain
// text where headings, paragraphs and `- ` list items are intermixed.
//
// The guiding rule is LOSSLESS: every non-blank line ends up in some block,
// never silently dropped or merged into an unrelated one. A non-bullet line is
// treated as a *continuation* of the preceding bullet only when it is indented
// to at least that bullet's content column with no blank line in between
// (matching how Logseq writes multi-line block bodies); otherwise it becomes
// its own block at its own indentation depth.

export interface OutlineNode {
  key?: string;
  format?: Format;
  raw: string;
  children: OutlineNode[];
}

/** One-based outline nesting ceiling: the outline kernel's
 *  `outlineMaxDepth()`, which tine-store page admission also uses (twin 4).
 *  Inserters, indent and reparenting refuse a deeper result. Callouts, quote
 *  markers and inline delimiters have independent parser safety ceilings. Read
 *  from the kernel once; structural edits need the parser, so before it is
 *  ready this refuses as they do. */
let maxDepth: number | null = null;
export function outlineMaxDepth(): number {
  if (maxDepth === null) {
    const depth = kernelOutlineMaxDepth();
    if (depth === null) throw new Error("Structural edit refused: parser is not ready");
    maxDepth = depth;
  }
  return maxDepth;
}
/** Longest outline text parsed (UTF-16 units). A UTF-8 file is never shorter in
 *  bytes, so this cannot refuse anything the 64 MiB file admission accepts. */
export const OUTLINE_MAX_SOURCE_CHARS = 64 * 1024 * 1024;

/** Depth of an outline forest (1 for a flat list, 0 for none). Iterative. */
export function outlineDepth(nodes: readonly OutlineNode[]): number {
  let max = 0;
  const pending = nodes.map((node) => ({ node, depth: 1 }));
  while (pending.length) {
    const { node, depth } = pending.pop()!;
    max = Math.max(max, depth);
    for (const child of node.children) pending.push({ node: child, depth: depth + 1 });
  }
  return max;
}

function leadingWs(line: string): number {
  let i = 0;
  while (i < line.length && (line[i] === " " || line[i] === "\t")) i++;
  return i;
}

// The outline reader. One marker definition per format serves both roles: a plain paste opens an outline at a
// whitespace-terminated marker (OG paste.cljs:101-107), and inside an outline an item may also be numbered or end
// at its marker. Markdown hash runs only open (headings stay text); Org minus and plus only list.
function reader(common: string, openOnly: string, listOnly: string) {
  return {
    opening: new RegExp(`^\\s*(?:${common}${openOnly})\\s+`, "gm"),
    item: new RegExp(`^(?:${common}${listOnly}|\\d+[.)])(?:\\s+|$)`),
  };
}
const READERS = { md: reader("[-+*]", "|#+", ""), org: reader("\\*+", "", "|[-+]") };
// Both global expressions are shared: each scan sets lastIndex before its first exec.
const PARAGRAPH_BREAK = /(?:\r?\n){2,}/g;

/** The reader's one literal query: the literal source (lsdoc's sorted, merged ranges) holding UTF-16 offset `at`
 *  of `text`, as a half-open span, or undefined. Spans are converted only as far as the queries reach; a smaller
 *  offset than the last starts a new pass over the converted ones. `trimEnds` ends each span at its last non-blank
 *  character. Null when there is no literal; the parser is asked first either way, so a cold parser refuses. */
function literalSource(text: string, format: Format, trimEnds: boolean) {
  const ranges = blockRegions(text, format).literals;
  if (!ranges.length) return null;
  const at = utf8ToUtf16Cursor(text);
  const spans: [number, number][] = [];
  let i = 0, last = 0;
  return (offset: number): [number, number] | undefined => {
    if (offset < last) i = 0;
    for (last = offset; i < ranges.length; i++) {
      if (i === spans.length) {
        const start = at(ranges[i][0]), end = at(ranges[i][1]);
        spans.push([start, trimEnds ? start + text.slice(start, end).trimEnd().length : end]);
      }
      if (spans[i][1] > offset) return spans[i][0] <= offset ? spans[i] : undefined;
    }
  };
}

function tableDelimiter(line: string): boolean {
  const cells = line.trim().replace(/^\|/, "").replace(/\|$/, "").split("|");
  return cells.length >= 2 && cells.every((cell) => /^\s*:?-{3,}:?\s*$/.test(cell));
}

function tableRow(line: string): boolean {
  return line.includes("|") && line.trim().length > 1;
}

function stripWs(line: string, n: number): string {
  let i = 0;
  while (i < n && i < line.length && (line[i] === " " || line[i] === "\t")) i++;
  return line.slice(i);
}

interface Frame {
  col: number; // indentation of this node's marker / first char
  contentStart: number; // column a continuation line must reach to join this node
  kind: "bullet" | "block";
  node: OutlineNode;
}

/** Returns no nodes for text over `OUTLINE_MAX_SOURCE_CHARS` (callers treat an
 *  empty outline as nothing to insert). */
export function parseOutline(text: string, format: Format = "md"): OutlineNode[] {
  if (text.length > OUTLINE_MAX_SOURCE_CHARS) return [];
  const normalized = text.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  const lines = normalized.split("\n");
  const literalAt = literalSource(normalized, format, false);
  const starts = [0];
  if (literalAt) for (const line of lines) starts.push(starts.at(-1)! + line.length + 1);
  const items = READERS[format === "org" ? "org" : "md"].item;
  const roots: OutlineNode[] = [];
  const stack: Frame[] = [];
  let sawBlank = false;

  // Attach `node` at indentation `col`: pop deeper/equal frames, then nest under
  // the remaining top (or make it a root).
  const place = (col: number, node: OutlineNode) => {
    while (stack.length && stack[stack.length - 1].col >= col) stack.pop();
    if (stack.length) stack[stack.length - 1].node.children.push(node);
    else roots.push(node);
  };

  for (let lineIndex = 0; lineIndex < lines.length; lineIndex++) {
    const line = lines[lineIndex];
    // Test the first content character, so an inline literal after a list marker
    // does not hide that marker. Extents, including blank lines, are parser-owned.
    const indent = leadingWs(line);
    const literal = literalAt?.(starts[lineIndex] + indent);
    if (literal) {
      let next = lineIndex + 1;
      while (next < lines.length && starts[next] < literal[1]) next++;
      const raw = lines.slice(lineIndex, next).join("\n");
      const top = stack.at(-1);
      if (top?.kind === "bullet" && !sawBlank && indent >= top.contentStart) {
        top.node.raw += "\n" + raw;
      } else {
        const node: OutlineNode = { raw, children: [] };
        place(indent, node);
        stack.push({ col: indent, contentStart: indent, kind: "block", node });
      }
      lineIndex = next - 1;
      sawBlank = false;
      continue;
    }
    // A GFM table is one Markdown content unit. Keeping its contiguous rows in a
    // single block prevents the generic line parser from turning every row into
    // unrelated sibling blocks (GH #58).
    if (tableRow(line) && lineIndex + 1 < lines.length && tableDelimiter(lines[lineIndex + 1])) {
      const table = [line.trim()];
      let next = lineIndex + 1;
      while (next < lines.length && !literalAt?.(starts[next] + leadingWs(lines[next])) && tableRow(lines[next])) {
        table.push(lines[next].trim());
        next += 1;
      }
      const node: OutlineNode = { raw: table.join("\n"), children: [] };
      place(indent, node);
      stack.push({ col: indent, contentStart: indent, kind: "block", node });
      lineIndex = next - 1;
      sawBlank = false;
      continue;
    }
    const mark = items.exec(line.slice(indent));
    if (mark) {
      // An Org headline's level is its stars, not its indentation (OG parses the paste with mldoc).
      const col = mark[0][1] === "*" && format === "org" ? indent + mark[0].trimEnd().length - 1 : indent;
      const contentStart = indent + mark[0].length;
      const node: OutlineNode = { raw: line.slice(contentStart), children: [] };
      place(col, node);
      stack.push({ col, contentStart, kind: "bullet", node });
      sawBlank = false;
      continue;
    }
    if (line.trim().length === 0) {
      sawBlank = true;
      continue;
    }
    const top = stack.length ? stack[stack.length - 1] : null;
    // Continuation of the current bullet: indented into its body, no blank gap.
    if (top && top.kind === "bullet" && !sawBlank && indent >= top.contentStart) {
      top.node.raw += "\n" + stripWs(line, top.contentStart);
      continue;
    }
    // Otherwise its own block (heading / paragraph line / loose text). Like a
    // flat plain-text paste, a block never absorbs the lines that follow it.
    const node: OutlineNode = { raw: line.trim(), children: [] };
    place(indent, node);
    stack.push({ col: indent, contentStart: indent, kind: "block", node });
    sawBlank = false;
  }
  return roots;
}

// --- Plain-text paste classification. ONE module answers "what outline does pasted text hold", so the
// decision, the outline parse and the paragraph split agree on which text is literal (a bullet-looking
// or blank line inside a fenced payload is code, not structure; I-12). The classifier is OG's:
// 6e7afa8eb src/main/frontend/handler/paste.cljs:101-107 (Markdown: -, +, *, ATX headings; Org: stars),
// paragraphs split on blank lines and trimmed, paste.cljs:34-47,173-174. NAMED OG DIVERGENCE: OG applies
// both to the raw text; here a line or break inside literal source (lsdoc's answer) is not counted.

/** The blocks pasted plain text makes, or null when it should be inserted as text: an outline when a
 *  non-literal line starts a bullet/heading, else the blank-line-separated paragraphs when a break
 *  lies outside literal source, else null. At most `OUTLINE_MAX_SOURCE_CHARS` is considered. */
export function pastedPlainBlocks(text: string, format: Format): OutlineNode[] | null {
  const literalAt = literalSource(text, format, true);
  const opening = READERS[format === "org" ? "org" : "md"].opening;
  opening.lastIndex = PARAGRAPH_BREAK.lastIndex = 0;
  // A protected marker resumes the search at the end of its literal: no marker inside it is matched again.
  for (let hit = opening.exec(text); hit; hit = opening.exec(text)) {
    const literal = literalAt?.(hit.index + hit[0].length - hit[0].trimStart().length);
    if (!literal) return parseOutline(text, format);
    opening.lastIndex = literal[1];
  }
  const paragraphs: OutlineNode[] = [];
  let from = 0;
  for (let hit = PARAGRAPH_BREAK.exec(text); hit; hit = PARAGRAPH_BREAK.exec(text)) {
    const literal = literalAt?.(hit.index);
    if (literal && literal[0] < hit.index) continue;
    paragraphs.push({ raw: text.slice(from, hit.index).trim(), children: [] });
    from = PARAGRAPH_BREAK.lastIndex;
  }
  if (!paragraphs.length) return null;
  paragraphs.push({ raw: text.slice(from).trim(), children: [] });
  return paragraphs;
}
