import { outlineMaxDepth as kernelOutlineMaxDepth, pasteOutline, pastedPlainBlocks } from "../render/parse";
import type { Format } from "../render/ast";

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

export { pasteOutline as parseOutline, pastedPlainBlocks };
