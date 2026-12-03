import { orgImportFragments, parseUntitledWithRegions, readClipboardPage, outlineMaxDepth as kernelOutlineMaxDepth } from "../render/parse";
import { utf8ToUtf16Cursor } from "../render/utf16Cursor";
import type { Format } from "../render/ast";

export interface OutlineNode {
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

// Markdown clipboard list spellings that the page format does not use.
const FOREIGN_LIST = /^([ \t]*)([+*]|\d+[.)])(?:[ \t]+|$)/m;

function clipboardLiterals(text: string, format: Format) {
  // The untitled AST trims leading whitespace. Keep the clipboard columns.
  const framed = (format === "org" ? "*\n" : "-\n") + text;
  const { regions } = parseUntitledWithRegions(framed, format);
  const position = utf8ToUtf16Cursor(framed);
  return regions.literals.map(([start, end]) => {
    const a = position(start);
    const b = position(end);
    return [a - 2, a - 2 + framed.slice(a, b).trimEnd().length] as const;
  });
}

function readClipboard(text: string, format: Format, explicit: boolean): OutlineNode[] | null {
  const normalized = text.replace(/\r\n?/g, "\n");
  let source = normalized;
  let markers: Map<number, { opensPlain: boolean; extra: number }> | undefined;
  if (format === "md" && FOREIGN_LIST.test(source)) {
    const converted = markers = new Map();
    source = source.split("\n").map((line, index, lines) => {
      const match = FOREIGN_LIST.exec(line);
      if (match?.index !== 0) return line;
      const [prefix, indent, marker] = match;
      const width = prefix.length - indent.length;
      const opensPlain = (marker === "+" || marker === "*") && (width > 1 || index < lines.length - 1);
      converted.set(index, { opensPlain, extra: Math.max(0, width - 2) });
      return indent + "-" + " ".repeat(width - 1) + line.slice(prefix.length);
    }).join("\n");
  }

  const page = readClipboardPage(source, format, markers ? normalized : undefined);
  // Numbered lists only start an outline in explicit imports or mixed lists.
  if (page && page[1].some(([line]) => explicit || (markers?.get(line)?.opensPlain ?? true))) {
    const [preamble, blocks] = page;
    const roots: OutlineNode[] = [];
    const intro = preamble?.trim();
    if (intro) roots.push({ raw: intro, children: [] });
    const stack: { level: number; node: OutlineNode }[] = [];
    for (const [line, level, raw] of blocks) {
      while (stack.length && stack[stack.length - 1].level >= level) stack.pop();
      const node: OutlineNode = { raw: raw.slice(markers?.get(line)?.extra ?? 0), children: [] };
      (stack.at(-1)?.node.children ?? roots).push(node);
      stack.push({ level, node });
    }
    return roots;
  }

  if (!page) return explicit && normalized.trim() ? [{ raw: normalized, children: [] }] : null;
  const paragraphs: OutlineNode[] = [];
  let literals: ReturnType<typeof clipboardLiterals> | undefined;
  let from = 0;
  let literal = 0;
  for (const hit of normalized.matchAll(/\n{2,}/g)) {
    literals ??= clipboardLiterals(normalized, format);
    while (literal < literals.length && literals[literal][1] <= hit.index) literal++;
    if (literals[literal] && literals[literal][0] < hit.index) continue;
    paragraphs.push({ raw: normalized.slice(from, hit.index).trim(), children: [] });
    from = hit.index + hit[0].length;
  }
  if (!explicit && !paragraphs.length) return null;
  const remainder = normalized.slice(from);
  let tail = remainder.trim();
  if (explicit && !from && /^[ \t]/.test(remainder)) {
    literals ??= clipboardLiterals(normalized, format);
    const first = remainder.length - remainder.trimStart().length;
    if (literals[0] && literals[0][0] <= first && first < literals[0][1]) tail = remainder.trimEnd();
  }
  if (tail || paragraphs.length) paragraphs.push({ raw: tail, children: [] });
  return paragraphs;
}

/** Explicit outline import keeps headerless text as paragraphs. */
export function parseOutline(text: string, format: Format = "md"): OutlineNode[] {
  return text.length > OUTLINE_MAX_SOURCE_CHARS ? [] : readClipboard(text, format, true) ?? [];
}

/** Keep Markdown import text literal when an Org save would turn body lines
 * into headlines. Extra fragments precede existing children in the same
 * subtree to keep text in source order. Sheet cells keep that subtree even
 * without children so a continuation cannot shift the next column. O(imported bytes). */
export function outlineIntoOrg(nodes: OutlineNode[], sheetRows = false): OutlineNode[] {
  if (sheetRows) {
    return nodes.map(row => ({ ...row, children: row.children.map(cell => {
      const [first, ...rest] = outlineIntoOrg([cell]);
      return rest.length ? { ...first, children: [...rest, ...first.children] } : first;
    }) }));
  }
  return nodes.flatMap(node => {
    const children = node.children.length ? outlineIntoOrg(node.children) : node.children;
    const parts = node.raw.includes("\n*") ? orgImportFragments(node.raw) : undefined;
    if (!parts) return children === node.children ? node : { raw: node.raw, children };
    const [raw, ...rest] = parts;
    const fragments = rest.map(raw => ({ raw, children: [] }));
    return children.length ? [{ raw, children: [...fragments, ...children] }]
      : [{ raw, children }, ...fragments];
  });
}

/** Null lets the editor insert the unchanged clipboard as inline text. */
export function pastedPlainBlocks(text: string, format: Format): OutlineNode[] | null {
  return text.length > OUTLINE_MAX_SOURCE_CHARS ? [] : readClipboard(text, format, false);
}
