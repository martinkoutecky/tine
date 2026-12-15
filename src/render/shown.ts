import type { Span, SpanMap } from "./ast";

type Slot = { node: Text; start: number; end: number };
type PlainClaim = { kind: "plain"; span: Span; spanMap?: SpanMap };
export type Boundary = Pick<Range, "startContainer" | "startOffset">;

/** Logical UTF-16 text of one mounted subtree for one synchronous request.
 * A leaf's claim still needs source validation. */
export class ShownText {
  private constructor(
    readonly text: string, readonly caret: number | null,
    private readonly slots?: Slot[],
  ) {}

  /** One DOM pass. Only restoration needs Text intervals. */
  static read(root: Node, request: Boundary | "inverse"): ShownText {
    const slots: Slot[] | undefined = request === "inverse" ? [] : undefined;
    const container = request === "inverse" ? null : request.startContainer;
    let text = "";
    let caret: number | null = null;
    const { TEXT_NODE, ELEMENT_NODE } = Node;
    const walk = (node: Node) => {
      const offset = node === container && request !== "inverse" ? request.startOffset : null;
      const start = text.length;
      if (node.nodeType === TEXT_NODE) {
        text += node.textContent ?? "";
        if (offset != null) caret = Math.min(text.length, start + Math.max(0, offset));
        slots?.push({ node: node as Text, start, end: text.length });
      } else if (node.nodeType === ELEMENT_NODE) {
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
    return new ShownText(text, caret, slots);
  }

  /** First inclusive Text interval, or null in an image or break gap. */
  point(at: number) {
    const slot = this.slots?.find(s => s.start <= at && at <= s.end);
    return slot ? { node: slot.node, offset: at - slot.start } : null;
  }
}

export type SpanDomData = PlainClaim | { kind: "coarse"; start: number; end: number | null };
type Exact = { range: Boundary; edge: "start" | "end" };
type Proof = { rawBytes: Uint8Array } & (Pick<Exact, "edge"> | { sourceByte: number });
type Request = { range: Boundary } | ({ root: Element; rawBytes: Uint8Array } & (Exact | { sourceByte: number }));

function incident(source: number, length: number, byte: number) {
  return source <= byte && byte <= source + length;
}

/** Byte cursor for one claim. Production callers enter through the mounted reader. */
export class PlainRuns {
  private readonly runs: SpanMap;
  private readonly limit?: number;
  constructor({ span, spanMap }: PlainClaim) {
    if (!spanMap?.length) this.limit = span[1];
    this.runs = spanMap?.length ? spanMap : [[0, span[0], span[1] - span[0]]];
  }

  includes(byte: number) {
    return this.runs.some(([, source, length]) => incident(source, length, byte));
  }

  locate(text: Uint8Array, at: number, proof?: Proof): { byte: number | null; hits?: number[] } | null {
    const inverse = proof && "sourceByte" in proof;
    if (!inverse && (at < 0 || at > text.length)) return null;
    const hits: number[] | undefined = inverse ? [] : undefined;
    let interior = null, starting = null, ending = null, previous = null;
    for (const [start, source, length] of this.runs) {
      const end = start + length;
      if (proof) {
        if (end > text.length || source + length > proof.rawBytes.length) return null;
        for (let i = 0; i < length; i++) if (text[start + i] !== proof.rawBytes[source + i]) return null;
        if (inverse) {
          if (incident(source, length, proof.sourceByte)) hits!.push(start + (proof.sourceByte - source));
          continue;
        }
      }
      const byte = source + (at - start);
      if (!proof) {
        // First gap, half-open copy or shown-final end wins, in encounter order.
        if (this.limit != null) return byte <= this.limit ? { byte } : null;
        if (at < start) return { byte: source };
        if (at < end || (at === end && at === text.length)) return { byte };
        previous = source + length;
      } else {
        // Even a later strict interior beats an edge. Keep proving subsequent runs.
        if (start < at && at < end) interior ??= byte;
        if (at === start) starting ??= source;
        if (at === end) ending ??= source + length;
      }
    }
    if (!proof) return { byte: previous };
    const edge = !inverse && proof.edge === "start" ? starting ?? ending : ending ?? starting;
    return { byte: interior ?? edge, hits };
  }
}

/** Bind once per request. Reject impossible sources before walking the DOM. */
export function plainReader(
  attributes: (el: Element) => SpanDomData | null,
  foreign: (root: Element, el: Element, includeRoot: boolean) => boolean,
  utf8: TextEncoder, prefix: (text: string, offset: number) => number,
) {
  return (el: Element, claim: PlainClaim, request: Request) => {
    const runs = new PlainRuns(claim);
    if ("sourceByte" in request && !runs.includes(request.sourceByte)) return null;
    if ("root" in request) {
      const { root } = request;
      if (foreign(root, el, el === root)) return null;
      for (let up = el.parentElement; up && up !== root; up = up.parentElement) {
        if (!root.contains(up)) return null;
        if (!up.hasAttribute("data-so")) continue;
        const outer = attributes(up);
        if (!outer) return null;
        const [start, end] = outer.kind === "plain" ? outer.span : [outer.start, outer.end];
        if (claim.span[0] < start || (end != null && claim.span[1] > end)) return null;
      }
    }
    const shown = ShownText.read(el, "range" in request ? request.range : "inverse");
    const text = utf8.encode(shown.text);
    const at = shown.caret == null ? -1 : prefix(shown.text, shown.caret);
    const result = runs.locate(text, at, "root" in request ? request : undefined);
    return result && { shown, textLength: text.length, byte: result.byte, hits: result.hits };
  };
}
