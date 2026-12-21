// Presentation only: groups never change a thread's persisted parent or selector.
import { anchorQuote, type QuoteAnchor } from "./comments";
import { type QuoteSelector } from "../text";
import { node, type Node } from "../document";
import type { Format } from "../types";
import { commentChildOf, type CommentChild } from "./commentChildren";

export function passageKey(anchor: QuoteAnchor): string | null {
  return anchor.kind === "range" ? `${anchor.start}:${anchor.end}` : anchor.kind === "whole" ? "whole" : null;
}

/** Same-passage groups in passage order, with file order for ties and
 * unanchored threads at the start. `entries` are the comment roots to present. */
export function groupCommentEntries(parentRaw: string, entries: readonly CommentChild[], format: Format): string[][] {
  const ordered = entries.map(({ id, selector }) => {
    const anchor = anchorQuote(parentRaw, selector, format);
    return { id, anchor, at: anchor.kind === "range" ? anchor.start : -1 };
  }).sort((a, b) => a.at - b.at);
  const groups = new Map<string, string[]>();
  for (const { id, anchor } of ordered) {
    // Ambiguous and stale selectors have no resolved range: keep them separate.
    const key = passageKey(anchor) ?? `unresolved:${id}`;
    const group = groups.get(key);
    if (group) group.push(id); else groups.set(key, [id]);
  }
  return [...groups.values()];
}

/** Last thread on this passage in file order, including resolved threads. */
export function lastCommentOnPassage(parent: Node, selector: QuoteSelector, format: Format): string | undefined {
  const key = passageKey(anchorQuote(parent.raw, selector, format));
  if (key === null) return;
  for (let index = parent.children.length - 1; index >= 0; index--) {
    const id = parent.children[index];
    const child = node(id);
    const entry = child && commentChildOf(id, child.raw, format);
    if (entry && passageKey(anchorQuote(parent.raw, entry.selector, format)) === key) return id;
  }
}
