import type { Inline } from "../text/ast";
import { linkDestination } from "../names";

/** Read a label from parsed inline nodes in O(nodes and text), using full
 * destinations and hash-prefixed tags for drawn labels, or the bare spelling
 * used by names and tab summaries. */
export function inlineLabel(inlines: readonly Inline[], spelling: "drawn" | "bare"): string {
  let out = "";
  for (const node of inlines) {
    switch (node.k) {
      case "plain": case "code": case "verbatim": case "target": out += node.text; break;
      case "emphasis": case "subscript": case "superscript": out += inlineLabel(node.children, spelling); break;
      case "tag":
        if (spelling === "drawn") out += "#";
        out += inlineLabel(node.children, spelling);
        break;
      case "link":
        if (node.label?.length) out += inlineLabel(node.label, spelling);
        else out += spelling === "bare" && node.url.type === "complex" ? node.url.link ?? "" : linkDestination(node.url, node.full);
        break;
      case "nested_link": out += node.content; break;
      case "entity": out += node.unicode; break;
      case "latex": out += node.body; break;
      case "hiccup": out += node.v; break;
    }
  }
  return out;
}
