import type { OutlineNode } from "./outline";

/** The kernel's depth cap (`outline::OUTLINE_MAX_DEPTH`), as tests build outlines against it. */
export const outlineMaxDepth = (): number => 128;

/** Depth of an outline forest (1 for a flat list, 0 for none), for test assertions. */
export function outlineDepth(nodes: readonly OutlineNode[]): number {
  return nodes.reduce((max, node) => Math.max(max, 1 + outlineDepth(node.children)), 0);
}
