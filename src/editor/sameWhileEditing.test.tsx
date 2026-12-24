// A block looks the same while you edit it: emoji and symbols (#1079, #1113) and calculator results (#1067).
// jsdom has no layout; the pictures and positions were checked in WebKitGTK and Chromium.
import fs from "node:fs";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { Block } from "../render/BlockView";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { endEdit, startEditing } from "../document/editorController";
import { editorIn } from "../tests/editorDriver";
import { preloadCm6Editor } from "./EditorGate";
import { selectedTextForSearch } from "../references/blockRefActions";
import { closeInPageFind, inPageFindQuery, openInPageFind } from "../inpageFind";

beforeAll(preloadCm6Editor);
beforeEach(() => {
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
});
let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); document.body.innerHTML = "";
  delete document.documentElement.dataset.editableEmoji;
  vi.restoreAllMocks();
});

function mount(raw: string) {
  loadSingle({ name: "Same", title: "Same", kind: "page", pre_block: null, blocks: [{ id: "same", raw, collapsed: false, children: [] }] });
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <For each={loadedPage("Same")!.roots}>{id => <Block id={id} />}</For>, root);
  return {
    root,
    async edit(caret = 0) {
      startEditing("same", caret);
      await vi.waitFor(() => expect(root.querySelector(".cm-content")).not.toBeNull());
      return root.querySelector<HTMLElement>(".cm-content")!;
    },
  };
}

const TEXT = "a 🛠️ b 🛠 c 👨‍👩‍👧 d 🇨🇿 e 👍🏽 f ♠ g ♠️ h © 1 # end";
const images = (host: Element) => [...host.querySelectorAll<HTMLImageElement>("img.emoji")].map(img => `${img.alt} ${img.getAttribute("src")}`);
const natives = (host: Element) => [...host.querySelectorAll(".emoji-native")].map(span => span.textContent);

it("draws the same emoji images edited as shown, and keeps the characters", async () => {
  const view = mount(TEXT);
  const shown = images(view.root);
  expect(shown).toHaveLength(8);
  const content = await view.edit();
  expect(images(content)).toEqual(shown);
  expect(editorIn(view.root).value()).toBe(TEXT);
});

it.each(["windows", "apple"])("sets the same runs in the emoji font list on %s", async platform => {
  document.documentElement.dataset.editableEmoji = platform;
  const view = mount(TEXT);
  const shown = natives(view.root);
  expect(shown).toContain("♠");
  const content = await view.edit();
  expect(natives(content)).toEqual(shown);
  expect(content.textContent).toBe(TEXT);
});

it("leaves code as typed, as the view does", async () => {
  const view = mount("`🛠️ x` then ♠");
  const shown = images(view.root);
  expect(shown).toHaveLength(1);
  const content = await view.edit("`🛠️ x` then ♠".length);
  // Reveal the code source too: the view draws no image inside it either.
  editorIn(view.root).select(2);
  expect(images(content)).toEqual(shown);
});

it("draws an emoji inside a construct once, concealed and revealed", async () => {
  const raw = "x **bold 🛠️** [label ♠](https://example.org) y";
  const view = mount(raw);
  const shown = images(view.root);
  expect(shown).toHaveLength(2);
  const content = await view.edit(raw.length);
  expect(images(content)).toEqual(shown);
  editorIn(view.root).select(4); // the caret in the bold run shows its source
  expect(images(content)).toEqual(shown);
  expect(editorIn(view.root).value()).toBe(raw);
});

it.each([["red😀blue", "red😀blue"], ["😀", "😀"], ["**bold 🛠️** ♠", "**bold 🛠️** ♠"]])(
  "seeds Find and Search with the emoji selected in the editor: %s", async (raw, seed) => {
    const view = mount(raw);
    const content = await view.edit(raw.length);
    editorIn(view.root).select(0, raw.length);
    await vi.waitFor(() => expect(content.querySelector("img.emoji")).not.toBeNull());
    const range = document.createRange(); range.selectNodeContents(content);
    window.getSelection()!.removeAllRanges(); window.getSelection()!.addRange(range);
    expect(selectedTextForSearch()).toBe(seed);
    openInPageFind();
    expect(inPageFindQuery()).toBe(seed);
    closeInPageFind({ restoreFocus: false });
  });

it("seeds Find and Search with the emoji selected in shown text", () => {
  const view = mount("red😀blue");
  const range = document.createRange(); range.selectNodeContents(view.root.querySelector("img.emoji")!.parentElement!);
  window.getSelection()!.removeAllRanges(); window.getSelection()!.addRange(range);
  expect(selectedTextForSearch()).toBe("red😀blue");
});

it("wraps a calculator line as the view does and gives its number and result that height", async () => {
  vi.spyOn(EditorView.prototype, "lineBlockAt").mockImplementation(function (this: EditorView, at: number) {
    return { height: this.state.doc.lineAt(at).length > 10 ? 46 : 23 } as ReturnType<EditorView["lineBlockAt"]>;
  });
  const view = mount("```calc\nFoo\n2\n\n1000000 + 1000000\n5 /\n```");
  const content = await view.edit(8);
  expect(content.classList.contains("cm-lineWrapping")).toBe(true);
  const heights = (selector: string) => [...view.root.querySelectorAll<HTMLElement>(selector)].map(row => row.style.height);
  const expected = ["23px", "23px", "23px", "46px", "23px"];
  await vi.waitFor(() => expect(heights(".calc-out")).toEqual(expected));
  expect(heights(".calc-gutter .gutter-row")).toEqual(expected);
});

it("keeps a line without a result as tall as its text in the result column", () => {
  const app = fs.readFileSync("src/styles/app.css", "utf8");
  expect(app).toMatch(/\.calc-wrap \.calc-out \{\s*min-height: 1\.6em;/);
  const cm6 = fs.readFileSync("src/components/cm6-editor.css", "utf8");
  expect(cm6).toMatch(/\.cm6-block-editor\.calc-wrap \.cm-content \{ padding: 0; min-height: 0; \}/);
});
