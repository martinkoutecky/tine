import { beforeAll, expect, it, vi } from "vitest";
import { BUILTIN_HIDE, SHEET_CELL_HIDE } from "../text/properties";
import { setGraphMeta } from "../graphSession";
import { initParser } from "../text/parse";
import { buildBlockFindModel, findParts, locateHits, ShownText } from "./shown";
import { createRangeIn } from "../windowRealm";
import { editorProjection, encodeSpanMap } from "./spans";

beforeAll(() => initParser());

it("reads only admitted Find payloads, and every logical Text including empty slots", () => {
  const root = document.createElement("section");
  root.innerHTML = '<i hidden>a</i><b aria-hidden="true">b</b><button>c</button><em></em>';
  root.lastChild!.appendChild(new Text(""));
  const nodes = [...root.children].map(c => c.firstChild as Text);
  const reads = nodes.map(() => ({ payload: 0, length: 0 }));
  nodes.forEach((node, i) => Object.defineProperties(node, {
    textContent: { get() { reads[i].payload++; return node.data; } },
    length: { get() { reads[i].length++; return node.data.length; } },
  }));
  expect(findParts(root).text).toBe("a");
  expect(reads.map(r => [r.payload, r.length])).toEqual([[1, 1], [0, 1], [0, 1], [0, 1]]);
  const inverse = ShownText.read(root, "inverse");
  expect(inverse.text).toBe("abc");
  expect(inverse).toHaveProperty("slots.length", 4);
  const forward = ShownText.read(root, { startContainer: nodes[0], startOffset: 1 });
  expect(forward.caret).toBe(1);
  expect(Reflect.get(forward, "slots")).toBeUndefined();
  expect(reads.map(r => [r.payload, r.length])).toEqual([[3, 1], [2, 1], [2, 1], [2, 1]]);
});

it("rejects a detached leaf before probing its length or payload", () => {
  const root = document.createElement("div");
  const text = root.appendChild(new Text("detaching"));
  const probe = vi.fn();
  Object.defineProperties(text, {
    parentElement: { get() { text.remove(); return null; } },
    length: { get: probe },
    textContent: { get: probe },
  });
  expect(findParts(root).parts).toEqual([]);
  expect(probe).not.toHaveBeenCalled();
});

it("uses the nearest control even when another control or the root opts in", () => {
  const root = document.createElement("button");
  const inner = root.appendChild(document.createElement("button"));
  inner.innerHTML = '<i data-inpage-find-text>leaf</i>';
  expect(findParts(root).text).toBe("");
  inner.setAttribute("data-inpage-find-text", "");
  expect(findParts(root).text).toBe("leaf");
});

it("binds Find joins to their own realm and skips hidden content across a hit", () => {
  const frame = document.body.appendChild(document.createElement("iframe"));
  try {
    const doc = frame.contentDocument!;
    const outer = doc.createElement("div");
    outer.setAttribute("aria-hidden", "true");
    const root = outer.appendChild(doc.createElement("button"));
    root.innerHTML = '😀<b>nee</b><br><span aria-hidden="true">gap</span><img alt="alt"><i>dle</i>';
    const left = root.querySelector("b")!.firstChild!, right = root.lastChild!.firstChild!;
    const read = findParts(root);
    expect(read.text).toBe("😀needle");
    const [emoji, hit] = read.pieces([{ start: 0, end: 2 }, { start: 2, end: 8 }], bound => {
      expect(bound).toBe(root);
      return createRangeIn(bound);
    });
    expect(hit).toBeInstanceOf(doc.defaultView!.Range);
    expect(emoji.endContainer).toBe(root.firstChild);
    expect(emoji.endOffset).toBe(2);
    expect(hit.startContainer).toBe(left);
    expect(hit.endContainer).toBe(right);
    expect([hit.startOffset, hit.endOffset, hit.toString()]).toEqual([0, 3, "neegapdle"]);
    expect(findParts(root.querySelector("b")!).text).toBe("");
    root.setAttribute("data-inpage-find-text", "");
    left.textContent = "new";
    expect(findParts(root.querySelector("b")!).text).toBe("new");
    root.setAttribute("aria-hidden", "true");
    expect(findParts(root).text).toBe("");
  } finally {
    frame.remove();
  }
});

it("bounds both endpoint scans by two passes plus two probes per hit", () => {
  const root = document.createElement("div");
  root.append(...Array.from({ length: 256 }, () => new Text("a")));
  const { parts, pieces } = findParts(root);
  let probes = 0;
  const hits = parts.map(({ start, end }) => ({ start, end }));
  for (const part of parts) {
    const { end } = part;
    Object.defineProperty(part, "end", { get() { probes++; return end; } });
  }
  const ranges = pieces(hits, createRangeIn);
  expect(probes).toBeLessThanOrEqual(2 * (parts.length - 1 + hits.length));
  expect(ranges).toHaveLength(parts.length);
  ranges.forEach((range, i) => {
    expect(range.startContainer).toBe(parts[i].node);
    expect(range.endContainer).toBe(parts[i].node);
  });
  expect(pieces([{ start: -1, end: 1 }, { start: 255, end: 257 }], createRangeIn)).toEqual([]);
});

it("hits asked one at a time walk the slots once, and one before the last walks them again", () => {
  const root = document.createElement("div");
  root.append(...Array.from({ length: 256 }, () => new Text("ab")));
  const { parts, pieces } = findParts(root);
  let probes = 0;
  const hits = parts.map(({ start }) => ({ start, end: start + 1 }));
  for (const part of parts) {
    const { end } = part;
    Object.defineProperty(part, "end", { get() { probes++; return end; } });
  }
  const places = () => hits.map(hit => pieces([hit], createRangeIn)[0]?.startContainer);
  expect(places()).toEqual(parts.map(part => part.node));
  expect(probes).toBeLessThanOrEqual(2 * (parts.length - 1 + hits.length));
  expect(places()).toEqual(parts.map(part => part.node));
  // One start twice: the shorter hit after the longer one ends in its own slot.
  expect(pieces([{ start: 0, end: 4 }, { start: 0, end: 1 }], createRangeIn).map(range => range.endContainer)).toEqual([parts[1].node, parts[0].node]);
});

it("restores the first inclusive Text slot and leaves image and break holes", () => {
  const root = document.createElement("span");
  const empty = document.createTextNode("");
  const first = document.createTextNode("a");
  const image = document.createElement("img");
  image.alt = "😀";
  const br = document.createElement("br");
  root.append(empty, first, "b", image, br, "c");
  const shown = ShownText.read(root, "inverse");
  expect(shown.text).toBe("ab😀\nc");
  expect(shown.point(0)?.node).toBe(empty);
  expect(shown.point(1)?.node).toBe(first);
  expect(shown.point(1)?.offset).toBe(1);
  expect(shown.point(3)).toBeNull();
  expect(shown.point(4)).toBeNull();
  expect(shown.point(5)?.node).toBe(root.lastChild);
  const at = (startContainer: Node, startOffset: number) =>
    ShownText.read(root, { startContainer, startOffset }).caret;
  expect(at(image, 0)).toBe(2);
  expect(at(image, 1)).toBe(4);
  expect(at(br, 1)).toBe(4);
  expect(at(root, 5)).toBe(5);
  first.data = "longer";
  expect(shown.point(2)?.node).toBe(root.childNodes[2]);
  expect(at(image, 0)).toBe(7);
});

it.each([
  ["foreign", { foreignSource: "block-ref" }],
  ["malformed", { so: "?" }],
  ["outside", { so: "1", se: "2" }],
  ["owned", { so: "0", se: "2" }],
] as const)("checks %s ancestry before reading a leaf", (kind, attrs) => {
  const root = document.createElement("div");
  const outer = document.createElement("b");
  Object.assign(outer.dataset, attrs);
  root.append(outer);
  const leaf = document.createElement("span");
  Object.assign(leaf.dataset, { so: "0", se: "2", sm: encodeSpanMap([[0, 0, 1], [1, 1, 1]]) });
  outer.append(leaf);
  let reads = 0;
  for (const value of "ab") {
    const node = document.createTextNode(value);
    Object.defineProperty(node, "textContent", { get() { reads++; return node.data; } });
    leaf.append(node);
  }
  const owned = kind === "owned";
  const encode = vi.spyOn(TextEncoder.prototype, "encode");
  const point = { startContainer: leaf.firstChild!, startOffset: 1 };
  expect(editorProjection(root, "ab", BUILTIN_HIDE).at(point, "start")).toBe(owned ? 1 : null);
  expect(reads).toBe(owned ? 2 : 0);
  reads = 0;
  const back = editorProjection(root, "ab", BUILTIN_HIDE).point(1, "start");
  expect(back?.node ?? null).toBe(owned ? leaf.firstChild : null);
  // One candidate read for both incident segments, plus independent verification.
  expect(reads).toBe(owned ? 4 : 0);
  if (!owned) expect(encode).not.toHaveBeenCalled();
  encode.mockRestore();
});

it.each([
  ["0:0:1;1:3:0;1:4:1", 4, 3, 1],
  ["0:0:1;1:3:1;0:2:3", 3, 3, 3],
  ["0:0:1;2:5:1", 5, null, null],
  [":  :1e0;1:0x3:1", 3, 3, 1],
  ["0:0:1:", null, null, null],
  ["0:1", null, null, null],
  ["0:0:-1", null, null, null],
  ["0:0:1.5", null, null, null],
] as const)("keeps ordered snap and proved edge precedence for %s", (sm, click, start, end) => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="5">aaa</span>';
  const leaf = root.firstElementChild as HTMLElement;
  leaf.dataset.sm = sm;
  const point = { startContainer: leaf.firstChild!, startOffset: 1 };
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "click")).toBe(click);
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "start")).toBe(start);
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "end")).toBe(end);
});

it("checks an implicit click against the span end after addition", () => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="0">aaa</span>';
  const leaf = root.firstElementChild as HTMLElement;
  const point = { startContainer: leaf.firstChild!, startOffset: 1 };
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "click")).toBeNull();
  leaf.dataset.so = leaf.dataset.se = "9007199254740992";
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "click")).toBe(5);
  expect(editorProjection(root, "aaaaa", BUILTIN_HIDE).at(point, "start")).toBeNull();
});

it("allocates inverse slots only on an incident read and rechecks the chosen point independently", () => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="4" data-sm="0:0:1;1:1:1">ab</span>';
  const read = vi.spyOn(ShownText, "read");
  const encode = vi.spyOn(TextEncoder.prototype, "encode");
  try {
    expect(editorProjection(root, "abcd", BUILTIN_HIDE).point(3, "start")).toBeNull();
    expect(read).not.toHaveBeenCalled();
    expect(encode.mock.calls.filter(([value]) => value === "abcd")).toHaveLength(0);
    const point = editorProjection(root, "abcd", BUILTIN_HIDE).point(1, "start");
    expect(point?.node).toBe(root.firstChild!.firstChild);
    expect(read.mock.calls.map(([, request]) => request === "inverse")).toEqual([true, false]);
    // Local prefix decoding reuses candidate bytes. Verification reads the leaf afresh.
    expect(encode.mock.calls.filter(([value]) => value === "abcd")).toHaveLength(1);
    const [inverse, verification] = read.mock.invocationCallOrder;
    const full = encode.mock.invocationCallOrder.filter((_, i) => encode.mock.calls[i][0] === "ab");
    expect(full.map(order => order < inverse ? "miss" : order < verification ? "inverse" : "verification"))
      .toEqual(["inverse", "verification"]);
  } finally {
    read.mockRestore();
    encode.mockRestore();
  }
});

function scalarLeaves(raw: string) {
  const root = document.createElement("div");
  let byte = 0;
  const nodes = [...raw].map(char => {
    const leaf = document.createElement("span");
    leaf.dataset.so = String(byte);
    byte += new TextEncoder().encode(char).length;
    leaf.dataset.se = String(byte);
    leaf.append(char);
    root.append(leaf);
    return leaf.firstChild!;
  });
  return { root, nodes };
}

it("restores either side of the visible line end before a hidden property", () => {
  const raw = "alpha\nid:: 123\nbeta";
  const { root, nodes } = scalarLeaves(raw);
  const view = editorProjection(root, raw, BUILTIN_HIDE);
  expect(view.buffer()).toBe("alpha\nbeta");
  expect(view.toVisible(10)).toBe(5);
  expect(view.toVisible(15)).toBe(6);
  expect(view.point(5, "start")).toEqual({ node: nodes[5], offset: 0 });
  expect(view.point(5, "end")).toEqual({ node: nodes[4], offset: 1 });
});

it("keeps the decoded BOM prefix and rejects an inverse which cannot round-trip", () => {
  const raw = "\uFEFFaab";
  const { root, nodes } = scalarLeaves(raw);
  const view = editorProjection(root, raw, BUILTIN_HIDE);
  expect(view.at({ startContainer: nodes[0], startOffset: 1 }, "end")).toBe(0);
  expect(view.point(1, "start")).toBeNull();
  expect(view.point(1, "end")).toBeNull();
});

it("checks each candidate again and continues after a stale first copy", () => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="2">ab</span>'.repeat(2);
  let reads = 0;
  Object.defineProperty(root.firstChild!.firstChild!, "textContent", { get: () => ++reads === 1 ? "ab" : "ax" });
  expect(editorProjection(root, "ab", BUILTIN_HIDE).point(1, "start")?.node).toBe(root.lastChild!.firstChild);
  expect(reads).toBe(2);
});

it("binds hidden keys again on the next action", () => {
  const raw = "same\nsecret:: x\nsame";
  const { root, nodes } = scalarLeaves(raw);
  const start = () => editorProjection(root, raw, BUILTIN_HIDE).at({ startContainer: nodes[16], startOffset: 0 }, "start");
  expect(start()).toBe(16);
  try {
    setGraphMeta({ block_hidden_properties: ["secret"] } as Parameters<typeof setGraphMeta>[0]);
    expect(start()).toBe(5);
  } finally { setGraphMeta(null); }
});

it("keeps the sheet and block hide policies distinct at every emoji boundary", () => {
  const raw = "abc\nid:: 123\ntine.view:: grid\n😀abc";
  const root = document.createElement("div");
  const leaf = document.createElement("span");
  const end = new TextEncoder().encode(raw).length;
  Object.assign(leaf.dataset, { so: String(end - 7), se: String(end) });
  leaf.append("😀abc");
  root.append(leaf);
  for (const [policy, offsets] of [
    [BUILTIN_HIDE, [21, 21, 23, 24, 25, 26]],
    [SHEET_CELL_HIDE, [4, 4, 6, 7, 8, 9]],
  ] as const) {
    const view = editorProjection(root, raw, policy);
    expect(offsets.map((_, startOffset) => view.at({ startContainer: leaf.firstChild!, startOffset }, "click"))).toEqual(offsets);
  }
});

it("skips foreign-source chrome and fallback chips when locating own highlights", () => {
  const options = { stripLinks: false, hiddenProperties: [], linkableProperties: [] };
  const raw = "see {{embed ((6501f00a-0000-4000-8000-000000000001))}}\nSCHEDULED: <2026-10-22 Thu>\nkey:: needle";
  const root = document.createElement("div");
  root.setAttribute("data-rendered-block", "a");
  root.innerHTML = [
    '<span data-so="0" data-se="4">see </span>',
    '<div class="embed-block" data-foreign-source="embed">',
    '  <span class="date-chip scheduled">2026-10-22 Thu</span>',
    '  <span class="block-properties"><span class="block-property" data-property="key"><span class="prop-key">other</span>: <span class="prop-value">needle</span></span></span>',
    "</div>",
    '<span class="date-chip scheduled own-chip">2026-10-22 Thu</span>',
    '<span class="block-properties own-props"><span class="block-property" data-property="key"><span class="prop-key">key</span>: <span class="prop-value">needle</span></span></span>',
  ].join("");
  const findAll = (q: string) => (text: string) => {
    const out: { start: number; end: number }[] = [];
    for (let i = text.indexOf(q); i >= 0; i = text.indexOf(q, i + q.length)) out.push({ start: i, end: i + q.length });
    return out;
  };
  const model = buildBlockFindModel(raw, "md", options);
  const at = (q: string) => locateHits(root, "a", model, findAll(q)(model.text), findAll(q), createRangeIn)[0]?.range;
  const propRange = at("needle");
  expect(propRange?.startContainer.parentElement?.closest(".own-props")).not.toBeNull();
  const chipRange = at("2026-10-22");
  expect(chipRange?.startContainer.parentElement?.closest(".own-chip")).not.toBeNull();
});

it("paints 1000 visible property hits in one selector pass", () => {
  const root = document.createElement("div"), n = 1000, value = "x ".repeat(n);
  root.dataset.renderedBlock = "a";
  root.innerHTML = '<div class="block-properties"><span class="block-property" data-property="field"><span class="prop-value">' + value + "</span></span></div>";
  const raw = "hello\nfield:: " + value;
  const spans = (s: string) => Array.from(s.matchAll(/x/g), m => ({ start: m.index!, end: m.index! + 1 }));
  const model = buildBlockFindModel(raw, "md", { stripLinks: false, hiddenProperties: [], linkableProperties: [] }), hits = spans(model.text);
  expect(hits).toHaveLength(n);
  const q = vi.spyOn(root, "querySelectorAll");
  const drawn = locateHits(root, "a", model, hits, spans, createRangeIn);
  expect(drawn.every(d => d?.exact && d.range.toString() === "x")).toBe(true);
  expect(drawn[n - 1]?.range.startOffset).toBe(1998);
  expect(q.mock.calls.length).toBeLessThanOrEqual(1);
});

it("shares flattened ranges per coarse span without crossing into another target", () => {
  const root = document.createElement("div");
  root.dataset.renderedBlock = "a";
  root.innerHTML = '<span data-so="0" data-sce="3">x x</span><span data-so="4" data-sce="7">x x</span>';
  const hosts = [{ span: [0, 3] as [number, number] }, { span: [4, 7] as [number, number] }];
  const pieces = [[0, "x x"], [3, " "], [4, "x x"]].map(([start, text], i) => ({ start: start as number, end: (start as number) + (text as string).length, text: text as string, write: "none" as const, host: i === 1 ? undefined : hosts[i / 2] }));
  const query = vi.spyOn(root, "querySelectorAll");
  const ranges = locateHits(root, "a", { raw: "x x x x", text: "x x x x", pieces, annotation: false, foldedLength: 7, redraws: () => false }, [0, 2, 4, 6].map(start => ({ start, end: start + 1 })),
    () => [{ start: 0, end: 1 }, { start: 2, end: 3 }], createRangeIn).map(d => d?.range);
  expect(ranges.map(r => [r?.startContainer.parentElement?.dataset.so, r?.startOffset])).toEqual([["0", 0], ["0", 2], ["4", 0], ["4", 2]]);
  expect(query).toHaveBeenCalledTimes(2);
});
