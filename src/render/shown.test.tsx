import { expect, it, vi } from "vitest";
import { BUILTIN_HIDE } from "../text/properties";
import { ShownText } from "./shown";
import { editorOffsetFromRenderedRange, encodeSpanMap, exactEditorOffsetFromRenderedRange, renderedPointFromEditorOffset } from "./spans";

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
  const point = { startContainer: leaf.firstChild!, startOffset: 1 };
  expect(exactEditorOffsetFromRenderedRange(root, point, "ab", BUILTIN_HIDE)).toBe(owned ? 1 : null);
  expect(reads).toBe(owned ? 2 : 0);
  reads = 0;
  const back = renderedPointFromEditorOffset(root, "ab", BUILTIN_HIDE, "md", 1, "start");
  expect(back?.node ?? null).toBe(owned ? leaf.firstChild : null);
  // One candidate read for both incident segments, plus independent verification.
  expect(reads).toBe(owned ? 4 : 0);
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
  expect(editorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE)).toBe(click);
  expect(exactEditorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE)).toBe(start);
  expect(exactEditorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE, "md", "end")).toBe(end);
});

it("checks an implicit click against the span end after addition", () => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="0">aaa</span>';
  const leaf = root.firstElementChild as HTMLElement;
  const point = { startContainer: leaf.firstChild!, startOffset: 1 };
  expect(editorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE)).toBeNull();
  leaf.dataset.so = leaf.dataset.se = "9007199254740992";
  expect(editorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE)).toBe(5);
  expect(exactEditorOffsetFromRenderedRange(root, point, "aaaaa", BUILTIN_HIDE)).toBeNull();
});

it("allocates inverse slots only on an incident read and rechecks the chosen point independently", () => {
  const root = document.createElement("div");
  root.innerHTML = '<span data-so="0" data-se="4" data-sm="0:0:1;1:1:1">ab</span>';
  const read = vi.spyOn(ShownText, "read");
  const encode = vi.spyOn(TextEncoder.prototype, "encode");
  try {
    expect(renderedPointFromEditorOffset(root, "abcd", BUILTIN_HIDE, "md", 3, "start")).toBeNull();
    expect(read).not.toHaveBeenCalled();
    const point = renderedPointFromEditorOffset(root, "abcd", BUILTIN_HIDE, "md", 1, "start");
    expect(point?.node).toBe(root.firstChild!.firstChild);
    expect(read.mock.calls.map(([, request]) => request === "inverse")).toEqual([true, false]);
    // The candidate's byte-to-UTF16 conversion encodes the text once more
    // between the inverse read and the independent forward check.
    const [inverse, verification] = read.mock.invocationCallOrder;
    const full = encode.mock.invocationCallOrder.filter((_, i) => encode.mock.calls[i][0] === "ab");
    expect(full.map(order => order < inverse ? "miss" : order < verification ? "inverse" : "verification"))
      .toEqual(["inverse", "inverse", "verification"]);
  } finally {
    read.mockRestore();
    encode.mockRestore();
  }
});
