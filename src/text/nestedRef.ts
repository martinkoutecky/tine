import type { Inline } from "./ast";

/** The nested reference `[[a [[b]]]]` these nodes are (the node itself, or a `#` tag's whole text): its source and the
 *  page it names, its text without its own brackets, as `tine_text::render::tag_text` answers. */
export function nestedRef(nodes: readonly Inline[]): { content: string; name: string } | undefined {
  const node = nodes.length === 1 ? nodes[0] : undefined;
  return node?.k === "nested_link" ? { content: node.content, name: node.content.slice(2, -2) } : undefined;
}
