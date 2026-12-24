import { beforeAll, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { BUILTIN_HIDE } from "../text/properties";
import { AstBody } from "./body";
import { initParser } from "../text/parse";
import { clickBeyondRenderedEnd, editorProjection } from "./spans";
import { pressedPlace } from "./renderedSelection";
import { focusPane, paneRouter, resetPaneLayoutToSingle, splitPane } from "../navigation/panes";
import { PaneContext } from "../navigation/paneContext";

beforeAll(async () => {
  await initParser();
});

function mountedBody(raw: string): { root: HTMLElement; dispose: () => void } {
  const host = document.createElement("div");
  const dispose = render(() => (
    <div class="block-content" data-rendered-block="host">
      <AstBody raw={raw} />
    </div>
  ), host);
  return { root: host.firstElementChild as HTMLElement, dispose };
}

function textRange(root: Node, needle: string, offset: number): Range {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let node: Text | null;
  while ((node = walker.nextNode() as Text | null)) {
    // A click never lands in aria-hidden layout copies (the code gutter mirror
    // is pointer-events: none), so skip them like the browser would.
    if (node.parentElement?.closest('[aria-hidden="true"]')) continue;
    const idx = (node.textContent ?? "").indexOf(needle);
    if (idx !== -1) {
      const range = document.createRange();
      range.setStart(node, idx + offset);
      return range;
    }
  }
  throw new Error(`text node not found: ${needle}`);
}

function elementRange(el: Element, offset: number): Range {
  const range = document.createRange();
  range.setStart(el, offset);
  return range;
}

describe("the place a press names", () => {
  /** Press `target` where the browser finds the caret at `range`. */
  function press(root: HTMLElement, raw: string, range: Range, target: Element) {
    const doc = root.ownerDocument as { caretRangeFromPoint?: unknown };
    doc.caretRangeFromPoint = () => range;
    const event = new MouseEvent("mousedown", { clientX: 1, clientY: 1 });
    Object.defineProperty(event, "target", { value: target });
    try { return pressedPlace(root, raw, "md", event); } finally { delete doc.caretRangeFromPoint; }
  }

  it("is exact only on a character of the block's own text", () => {
    const raw = "some **bold** and {{unknownmacro x}}";
    const { root, dispose } = mountedBody(raw);
    try {
      const bold = textRange(root, "bold", 2), macro = textRange(root, "unknownmacro", 1);
      const at = raw.indexOf("bold") + 2;
      expect(press(root, raw, bold, bold.startContainer.parentElement!)).toEqual({ offset: at, exact: true });
      // The browser names the nearest character also for a press beside the text.
      expect(press(root, raw, bold, root)).toEqual({ offset: at, exact: false });
      expect(press(root, raw, macro, macro.startContainer.parentElement!)).toEqual({ offset: raw.indexOf("{{"), exact: false });
    } finally { dispose(); }
  });

  it("is asked of the text's own window", () => {
    const { root, dispose } = mountedBody("Caret now");
    try {
      document.implementation.createHTMLDocument("popup").body.appendChild(root);
      const range = root.ownerDocument.createRange(), text = textRange(root, "Caret", 0).startContainer;
      range.setStart(text, 3);
      expect(press(root, "Caret now", range, text.parentElement!)).toEqual({ offset: 3, exact: true });
    } finally { dispose(); }
  });
});

describe("click-to-caret span mapping", () => {
  it.each([
    ["a\\*b", "a*b", 1, 2, 2, 1],
    ["a -- b", "a – b", 2, 4, 2, 2],
  ] as const)("distinguishes snapping and both sides of %s", async (raw, text, at, snap, start, end) => {
    const { root, dispose } = mountedBody(raw);
    try {
      const point = textRange(root, text, at);
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(point, "click")).toBe(snap);
      for (const edge of ["start", "end"] as const) {
        const offset = edge === "start" ? start : end;
        expect(editorProjection(root, raw, BUILTIN_HIDE).at(point, edge)).toBe(offset);
        const back = editorProjection(root, raw, BUILTIN_HIDE).point(offset, edge);
        expect(back?.node).toBe(point.startContainer);
        expect(back?.offset).toBe(at);
        const missing = start === end ? 3 : edge === "start" ? end : start;
        expect(editorProjection(root, raw, BUILTIN_HIDE).point(missing, edge)).toBeNull();
      }
    } finally { dispose(); }
  });

  it("maps marked-up block regions back to exact editor offsets", () => {
    const raw = "**bold** and [[link]] text";
    const { root, dispose } = mountedBody(raw);
    try {
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, "bold", 2), "click"))
        .toBe(raw.indexOf("bold") + 2);
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, " and ", 3), "click"))
        .toBe(raw.indexOf(" and ") + 3);

      const link = root.querySelector("a.page-ref");
      expect(link).toBeTruthy();
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(elementRange(link!, 0), "click"))
        .toBe(raw.indexOf("[[link]]"));

      expect(editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, " text", 2), "click"))
        .toBe(raw.indexOf(" text") + 2);
    } finally {
      dispose();
    }
  });

  it("maps clicks inside inline code to the corresponding source character (GH #114)", () => {
    const raw = "before `a literal block` after";
    const { root, dispose } = mountedBody(raw);
    try {
      const codeStart = raw.indexOf("a literal block");
      for (const offset of [0, 2, 8, "a literal block".length]) {
        expect(
          editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, "a literal block", offset), "click"),
        ).toBe(codeStart + offset);
      }
    } finally {
      dispose();
    }
  });

  it("puts the caret AFTER a trailing link when clicked to its right (GH #34)", () => {
    // Clicking past the end of a block that ends in a link used to snap to the
    // span START (caret before the first `[`); it must land after `]]` instead.
    const raw = "asd [[xyz]]";
    const { root, dispose } = mountedBody(raw);
    try {
      const link = root.querySelector("a.page-ref");
      expect(link).toBeTruthy();
      // A click on the right edge resolves into the link's text at its end.
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(elementRange(link!, link!.childNodes.length), "click"))
        .toBe(raw.length);
      // ...while a click on the left edge still lands before it.
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(elementRange(link!, 0), "click"))
        .toBe(raw.indexOf("[[xyz]]"));
    } finally {
      dispose();
    }
  });

  // GH #465. This is the case that forced the geometric rule: unlike the
  // trailing link above, the span map here answers, and answers plausibly, so
  // no "mapping failed" fallback can rescue it. The block ends `…italics.*` and
  // the caret lands on byte 22, one before the closing delimiter.
  it("maps the end of trailing italic text to a spot BEFORE the invisible `*`", () => {
    const raw = "*some text in italics.*";
    const { root, dispose } = mountedBody(raw);
    try {
      const em = root.querySelector("em");
      expect(em).toBeTruthy();
      const end = editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, "some text in italics.", "some text in italics.".length), "click");
      expect(end).toBe(raw.length - 1);
      // ...which is why a click past the final glyph must be recognised by where
      // it landed rather than by what the span map says. Interior precision has
      // to survive that: a deliberate click inside the italic text still maps
      // exactly, and must not be swept to the end.
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, "some", 2), "click"))
        .toBe(raw.indexOf("some") + 2);
    } finally {
      dispose();
    }
  });

  // Regression: the GH #465 geometric probe called Range.getClientRects, which
  // jsdom does not implement, so it THREW out of the click handler and took the
  // whole rendered-block edit gesture with it. With no layout engine there are
  // no line boxes to ask about, so it must decline and let the span mapping
  // answer, exactly as before #465.
  it("declines instead of throwing where the environment has no layout", () => {
    const { root, dispose } = mountedBody("*some text in italics.*");
    try {
      expect(clickBeyondRenderedEnd(root, 10_000, 10)).toBe(false);
    } finally {
      dispose();
    }
  });

  // GH #465: a `{{img … right}}` wrapper is `float: right`, so it is drawn hard
  // against the block's right edge, and being taller than the line it rides it
  // owns the bottom band. A single range over the whole block picks that box up
  // and then answers "where does the text end?" with the full content width,
  // which killed the past-the-end caret in that block. Measured in the running
  // app: wrapper right 1080 / bottom 545.2 against text right 665.5 / bottom
  // 542.2. jsdom has no layout, so the geometry here is supplied in the same
  // shape; what the test pins is that out-of-flow children are excluded.
  it("ignores a floated decoration when deciding where the text ends", () => {
    const root = document.createElement("div");
    root.className = "block-content";
    const badge = document.createElement("span");
    badge.style.float = "right";
    badge.textContent = "img";
    root.append(badge, document.createTextNode("some text in italics."));
    document.body.appendChild(root);

    const rects = new Map<Node, DOMRect>([
      [badge, new DOMRect(585.8, 10, 22.2, 26)],
      [root.lastChild!, new DOMRect(8, 13, 156.6, 19)],
    ]);
    const original = Range.prototype.getClientRects;
    // Only `selectNode` is used, so the range's start container/offset names the
    // node being measured.
    Range.prototype.getClientRects = function (this: Range) {
      const node = this.startContainer.childNodes[this.startOffset];
      const rect = rects.get(node);
      return [rect ?? new DOMRect(0, 0, 0, 0)] as unknown as DOMRectList;
    };
    try {
      // A click in the run-out after "italics." on the block's only line.
      expect(clickBeyondRenderedEnd(root, 300, 22)).toBe(true);
      // ...but a click still over the glyphs is not past the end.
      expect(clickBeyondRenderedEnd(root, 100, 22)).toBe(false);
      // Without the filter the float owns the bottom band and the same click is
      // not past the end — the pre-fix behaviour, and the necessity control.
      badge.style.float = "";
      expect(clickBeyondRenderedEnd(root, 300, 22)).toBe(false);
    } finally {
      Range.prototype.getClientRects = original;
      root.remove();
    }
  });

  it("accounts for hidden property lines between rendered regions", () => {
    const raw = "**bold**\nid:: abc\nplain";
    const { root, dispose } = mountedBody(raw);
    try {
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(textRange(root, "plain", 2), "click"))
        .toBe("**bold**\npl".length);
    } finally {
      dispose();
    }
  });
});

// GH #42: shift+click a [[page]] / block-ref opens it in the sidebar; the anchor
// must suppress the browser's native shift-range-selection (preventDefault on the
// shift mousedown) so text in the main editor isn't selected as a side effect.
describe("shift+click ref suppresses native selection (GH #42)", () => {
  // Solid delegates `mousedown` on `document`, so the host must be attached to
  // the live document tree for the handler to fire when we dispatch.
  function mountAttached(raw: string): { root: HTMLElement; dispose: () => void } {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => (
      <div class="block-content"><AstBody raw={raw} /></div>
    ), host);
    return { root: host, dispose: () => { dispose(); host.remove(); } };
  }
  function shiftMouseDefaultPrevented(el: Element, shift: boolean): boolean {
    const ev = new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0, shiftKey: shift });
    el.dispatchEvent(ev);
    return ev.defaultPrevented;
  }

  it("preventDefaults a shift+mousedown on a page-ref, but not a plain one", () => {
    const { root, dispose } = mountAttached("see [[Some Page]] now");
    try {
      const link = root.querySelector("a.page-ref");
      expect(link).toBeTruthy();
      expect(shiftMouseDefaultPrevented(link!, true)).toBe(true);
      expect(shiftMouseDefaultPrevented(link!, false)).toBe(false);
    } finally {
      dispose();
    }
  });

  it("preventDefaults a shift+mousedown on a #tag", () => {
    const { root, dispose } = mountAttached("tagged #project here");
    try {
      const tag = root.querySelector("a.tag");
      expect(tag).toBeTruthy();
      expect(shiftMouseDefaultPrevented(tag!, true)).toBe(true);
      expect(shiftMouseDefaultPrevented(tag!, false)).toBe(false);
    } finally {
      dispose();
    }
  });
});

describe("split-pane link navigation", () => {
  it("opens a middle-clicked page ref in the already-active pane, not the source pane (GH #87)", () => {
    resetPaneLayoutToSingle();
    const sourcePaneId = splitPane("main", "row", { focusNew: false })!;
    focusPane("main");
    const host = document.createElement("div");
    document.body.appendChild(host);
    const source = paneRouter(sourcePaneId);
    const active = paneRouter("main");
    const sourceTabsBefore = source.tabs().length;
    const activeTabsBefore = active.tabs().length;
    const dispose = render(() => (
      <PaneContext.Provider value={{ paneId: sourcePaneId, router: source }}>
        <div class="block-content"><AstBody raw="see [[Target]]" /></div>
      </PaneContext.Provider>
    ), host);
    try {
      const link = host.querySelector("a.page-ref");
      expect(link).toBeTruthy();
      link!.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 }));
      expect(source.tabs()).toHaveLength(sourceTabsBefore);
      expect(active.tabs()).toHaveLength(activeTabsBefore + 1);
      const opened = active.tabs().find(tab => tab.history.some(route => route.kind === "written" && route.text === "Target"))!;
      expect(opened.history).toEqual([{ kind: "written", text: "Target" }]);
      expect(active.activeId()).not.toBe(opened.id);
    } finally {
      dispose();
      host.remove();
      resetPaneLayoutToSingle();
    }
  });
});

describe("code-card click-to-caret mapping (GH #489)", () => {
  // A whole-block code fence renders as highlight.js markup, which carries none
  // of the lsdoc span attributes the general mapper reads. Its own mapper has
  // to answer from rendered text position instead, and must decline anything
  // outside the card so ordinary blocks keep using the general path.
  const raw = ["```js", "const a = 1;", "const b = 2;", "```"].join("\n");

  it("maps a click inside the highlighted body to its offset in the code", () => {
    const { root, dispose } = mountedBody(raw);
    try {
      expect(root.querySelector("pre.code-block > code")).toBeTruthy();
      const body = "const a = 1;\nconst b = 2;";
      const slot = editorProjection(root, raw, BUILTIN_HIDE).card(root.querySelector("pre")!)!;
      expect(slot.offset(textRange(root, "const a", 3))).toBe(3);
      expect(slot.offset(textRange(root, "const b", 5))).toBe(body.indexOf("const b") + 5);
    } finally {
      dispose();
    }
  });

  it("counts unbound predecessors but never binds a clone, transplant or retired card", () => {
    const raw = Array(3).fill("```js\nconst abc = 1;\n```").join("\n");
    const { root, dispose } = mountedBody(raw);
    const other = mountedBody(raw);
    const [first, second, third] = root.querySelectorAll("pre");
    const slot = (pre: Element) => editorProjection(root, raw, BUILTIN_HIDE).card(pre);
    try {
      const clone = first.cloneNode(true) as Element;
      root.prepend(clone);
      expect(slot(clone)).toBeNull();
      expect(slot(second)?.bodyStart).toBe(56);
      clone.remove();
      expect(slot(second)?.bodyStart).toBe(31);
      first.before(second);
      expect(slot(second)?.bodyStart).toBe(6);
      first.append(second);
      expect(slot(third)?.bodyStart).toBe(31);
      expect(slot(second)?.bodyStart).toBe(56);
      root.prepend(second);
      second.dataset.foreignSource = "embed";
      expect(slot(first)?.bodyStart).toBe(6);
      delete second.dataset.foreignSource;
      expect(slot(first)?.bodyStart).toBe(31);
      const stranger = other.root.querySelector("pre")!;
      root.prepend(stranger);
      expect(slot(stranger)).toBeNull();
      const code = first.querySelector("code")!;
      second.append(code);
      expect(slot(first)).toBeNull();
      expect(slot(second)?.offset(textRange(code, "abc", 1))).toBe(14);
    } finally {
      other.dispose();
      dispose();
    }
    root.prepend(second);
    expect(slot(second)).toBeNull();
  });

  it("declines a range that is not inside a code card", () => {
    const { root, dispose } = mountedBody("plain **text** here");
    try {
      expect(editorProjection(root, "plain **text** here", BUILTIN_HIDE).card(textRange(root, "text", 2).startContainer.parentElement!)).toBeNull();
    } finally {
      dispose();
    }
  });
});

describe("rendered point from editor offset (GH #375 re-selection)", () => {
  it("inverts the click mapping on byte-exact leaves and declines coarse ones", async () => {
    const raw = "see [[Target]] and **bold** text — ü";
    const { root, dispose } = mountedBody(raw);
    try {
      for (const needle of ["bold", " and ", " text", "ü"]) {
        for (const edge of ["start", "end"] as const) {
          const offset = raw.indexOf(needle) + (edge === "end" ? needle.length : 0);
          const point = editorProjection(root, raw, BUILTIN_HIDE).point(offset, edge);
          expect(point, `${needle} ${edge}`).not.toBeNull();
          expect(editorProjection(root, raw, BUILTIN_HIDE).at({ startContainer: point!.node, startOffset: point!.offset }, "click")).toBe(offset);
        }
      }
      // Inside a page link's label there is no exact rendered position.
      expect(editorProjection(root, raw, BUILTIN_HIDE).point(raw.indexOf("Target") + 2, "start")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("exact selection mapping takes only the host's own plain spans; clicks keep snapping (GH #375 review)", async () => {
    // Hand-built: stamps are UTF-8 positions in raw.
    const raw = "prefix [[Target]] tail";
    const root = document.createElement("div");
    root.innerHTML =
      `<span data-so="0" data-se="7">prefix </span>` +
      `<a data-so="7" data-sce="17">Target</a>` +
      `<div data-foreign-source="macro"><span data-so="0" data-se="7">prefix </span></div>` +
      `<span data-so="0" data-se="7">zzzzzz </span>`;
    document.body.append(root);
    const [own, link, foreign, mismatched] = Array.from(root.children);
    const at = (el: Element, offset: number) => ({ startContainer: el.firstChild!, startOffset: offset });
    try {
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(at(own, 3), "start")).toBe(3);
      // A coarse construct: the click snaps to an edge, the selection declines.
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(at(link, 4), "click")).toBe(raw.indexOf(" tail"));
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(at(link, 4), "start")).toBeNull();
      // Another source's spans: by its marker, and by content when unmarked.
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(at(foreign.firstElementChild!, 3), "start")).toBeNull();
      expect(editorProjection(root, raw, BUILTIN_HIDE).at(at(mismatched, 3), "start")).toBeNull();
    } finally {
      root.remove();
    }
  });

  it("exact source mapping declines a rendered gap that a click snaps across (GH #375 review r2)", async () => {
    const { PlainRuns } = await import("./shown");
    // `alpha -> x` rendered `alpha → x`: runs "alpha " (text 0..6 → source 10..16)
    // and " x" (text 9..11 → source 18..20); the glyph's 3 bytes are uncovered.
    const span: [number, number] = [10, 20];
    const map: [number, number, number][] = [[0, 10, 6], [9, 18, 2]];
    const arrow = new PlainRuns({ kind: "plain", span, spanMap: map });
    const text = new TextEncoder().encode("alpha → x");
    const rawBytes = new TextEncoder().encode("0123456789alpha -> x");
    expect(arrow.locate(text, 3, { rawBytes, edge: "start" })?.byte).toBe(13);
    expect(arrow.locate(text, 6, { rawBytes, edge: "end" })?.byte).toBe(16);
    expect(arrow.locate(text, 6, { rawBytes, edge: "start" })?.byte).toBe(16);
    expect(arrow.locate(text, 9, { rawBytes, edge: "start" })?.byte).toBe(18);
    expect(arrow.locate(text, 7, { rawBytes, edge: "end" })?.byte).toBeNull();
    expect(arrow.locate(text, 7, { rawBytes, edge: "start" })?.byte).toBeNull();
    // The click mapper snaps the same gap forward, past the arrow.
    expect(arrow.locate(text, 7)?.byte).toBe(18);
    expect(arrow.locate(text, 6)?.byte).toBe(18);
    // Adjacent runs with hidden source between: a start takes the later run, an end the earlier.
    const joined: [number, number, number][] = [[0, 10, 3], [3, 15, 3]];
    const join = new PlainRuns({ kind: "plain", span: [10, 18], spanMap: joined });
    const bytes = new Uint8Array(18);
    expect(join.locate(bytes.subarray(0, 6), 3, { rawBytes: bytes, edge: "start" })?.byte).toBe(15);
    expect(join.locate(bytes.subarray(0, 6), 3, { rawBytes: bytes, edge: "end" })?.byte).toBe(13);
  });
});
