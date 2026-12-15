import type { Span, SpanMap } from "./ast";

type Slot = { node: Text; start: number; end: number };
export type PlainClaim = { kind: "plain"; span: Span; spanMap?: SpanMap };
export type Boundary = Pick<Range, "startContainer" | "startOffset">;

/** Logical UTF-16 text of one mounted subtree for one synchronous request.
 * A leaf's claim still needs source validation. */
export class ShownText {
  private constructor(
    readonly text: string, readonly caret: number | null,
    readonly claim?: PlainClaim, private readonly slots?: Slot[],
  ) {}

  /** One DOM pass. Only restoration needs Text intervals. */
  static read(root: Node, request: Boundary | "inverse", claim?: PlainClaim): ShownText {
    const slots: Slot[] | undefined = request === "inverse" ? [] : undefined;
    const container = request === "inverse" ? null : request.startContainer;
    let text = "";
    let caret: number | null = null;
    const walk = (node: Node) => {
      const offset = node === container && request !== "inverse" ? request.startOffset : null;
      const start = text.length;
      if (node.nodeType === Node.TEXT_NODE) {
        text += node.textContent ?? "";
        if (offset != null) caret = Math.min(text.length, start + Math.max(0, offset));
        slots?.push({ node: node as Text, start, end: text.length });
      } else if (node.nodeType === Node.ELEMENT_NODE) {
        const el = node as Element;
        const tag = el.tagName;
        if (tag === "BR" || tag === "IMG") {
          text += tag === "BR" ? "\n" : el.getAttribute("alt") ?? "";
          if (offset != null) caret = tag === "BR" || offset <= 0 ? start : text.length;
          return;
        }
        let count = 0;
        if (offset != null && offset <= 0) caret = start;
        for (let child = node.firstChild; child; child = child.nextSibling) {
          walk(child);
          if (offset != null && offset === ++count) caret = text.length;
        }
        if (offset != null && caret == null) caret = text.length;
      }
    };
    walk(root);
    return new ShownText(text, caret, claim, slots);
  }

  /** First inclusive Text interval, or null in an image or break gap. */
  point(at: number) {
    const slot = this.slots?.find(s => s.start <= at && at <= s.end);
    return slot ? { node: slot.node, offset: at - slot.start } : null;
  }
}
