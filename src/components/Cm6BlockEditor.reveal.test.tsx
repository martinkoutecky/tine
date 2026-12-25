import { previewItems } from "../render/previewItems";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { EditorView } from "@codemirror/view";
import { Cm6BlockEditor } from "../editor/Cm6BlockEditor";
import { initParser } from "../text/parse";
import { node, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { startEditing, endEdit } from "../document/editorController";
import { editorIn } from "../tests/editorDriver";
import { cm6PreviewCases } from "../tests/cm6PreviewCases";


let dispose: (() => void) | undefined;
beforeAll(() => {
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
  return initParser();
});
afterEach(() => { dispose?.(); dispose = undefined; endEdit("page-navigation"); resetStore(); document.body.innerHTML = ""; });

function mount(raw: string, format: "md" | "org" = "md", caret = raw.length) {
  loadSingle({ name: "Reveal", title: "Reveal", kind: "page", format, pre_block: null,
    blocks: [{ id: "reveal", raw, collapsed: false, children: [] }] });
  startEditing("reveal", caret);
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <Cm6BlockEditor id="reveal" surface="main" scope={null} />, root);
  return { root, editor: editorIn(root) };
}

it("plain typing preserves editor configuration while publishing the draft", () => {
  const { editor } = mount("Typing target");
  const updates = vi.spyOn(EditorView.prototype, "update");
  try {
    editor.type("x");
    expect(node("reveal").raw).toBe("Typing targetx");
    expect(updates.mock.calls.flatMap(([transactions]) => transactions).filter(tr => tr.reconfigured)).toHaveLength(0);
  } finally { updates.mockRestore(); }
});

it.each(cm6PreviewCases)("$name renders outside, reveals inside/spanning, and preserves boundary bytes", async fixture => {
  const raw = fixture.raw ?? `before ${fixture.source} after`;
  const { root, editor } = mount(raw, fixture.format);
  const span = previewItems(raw, fixture.format).spans.find(s => s.kind === fixture.kind);
  expect(span, "lsdoc owns this construct").toBeDefined();
  const { from, to } = span!;
  // The hashes of a heading are hidden; its text needs no element of its own.
  const widget = () => fixture.kind === "bullet" ? Array.from(root.querySelectorAll(".cm-line")).find(line => line.textContent === "heading") ?? null
    : root.querySelector(`[data-cm6-construct="${fixture.kind}"]`);
  editor.select(from > 0 ? 0 : raw.length);
  if (fixture.kind === "src" || fixture.kind === "example") {
    expect(widget(), "raw code source keeps its delimiters visible").toBeNull();
    expect(root.querySelector(".cm-content")!.textContent).toContain(fixture.source.slice(0, fixture.source.indexOf("\n")));
  } else {
    expect(widget(), "caret elsewhere renders").not.toBeNull();
    if (fixture.selector) await vi.waitFor(() => expect(widget()!.matches(fixture.selector!) || widget()!.querySelector(fixture.selector!), "drawn as the view draws it").toBeTruthy());
  }
  expect(editor.value()).toBe(raw);
  expect(node("reveal").raw).toBe(raw);
  editor.select(Math.min(from + 1, to));
  expect(widget(), "caret inside reveals").toBeNull();
  editor.select(Math.max(0, from - 1), Math.min(raw.length, to + 1));
  expect(widget(), "selection spanning reveals").toBeNull();
  for (const boundary of [from, to]) {
    editor.select(boundary);
    expect(widget(), "boundary exposes source before typing").toBeNull();
    editor.type("文😀");
    const expected = raw.slice(0, boundary) + "文😀" + raw.slice(boundary);
    expect(editor.value()).toBe(expected);
    expect(node("reveal").raw).toBe(expected);
    editor.input(raw, raw.length);
    expect(node("reveal").raw).toBe(raw);
  }
});

// CM6-TASKMARKER (Martin, 2026-10-30): the concealed marker is the view's own chip group. The checkbox is a SIBLING of the marker
// chip (the view's checkbox colour is `.block-task-checkbox:has(+ .marker-x)`; nested, it took the chip's font size, tint and
// a grey border), CANCELED has no box, and the priority chip shows `[#A]` like the view.
it.each([["TODO", "block-task-checkbox"], ["DOING", "block-task-checkbox"], ["DONE", "block-task-checkbox checked"], ["CANCELED", null]] as const)(
  "%s marker renders as the view's chip group", (marker, boxClass) => {
    const raw = `${marker} [#A] after`;
    const { root, editor } = mount(raw);
    editor.select(raw.length);
    const chip = root.querySelector(".cm6-preview .block-marker") as HTMLElement;
    expect(chip.textContent).toBe(marker);
    expect(chip.querySelector(".block-task-checkbox"), "the chip does not wrap the box").toBeNull();
    const box = root.querySelector(".cm6-preview .block-task-checkbox") as HTMLElement | null;
    if (boxClass === null) { expect(box).toBeNull(); } else {
      expect(box!.className).toBe(boxClass);
      expect(box!.nextElementSibling, "the colour rule needs the chip as the next sibling").toBe(chip);
      expect(box!.nextSibling!.textContent, "a space joins box and chip, as in the view").toBe(" ");
    }
    expect(root.querySelector(".cm6-preview .block-priority")!.textContent).toBe("[#A]");
    expect(editor.value()).toBe(raw);
  });

it("reveals only the selected nested constructs and keeps a sibling rendered", () => {
  const raw = "中文😀 **bold *inner* tail** and `sibling` end";
  const { root, editor } = mount(raw);
  editor.select(raw.indexOf("bold") + 1);
  expect(root.querySelector('[data-cm6-construct="bold"]')).toBeNull();
  expect(root.querySelector('[data-cm6-construct="italic"]')).not.toBeNull();
  expect(root.querySelector('[data-cm6-construct="code"]')).not.toBeNull();
  editor.select(raw.indexOf("inner") + 1);
  expect(root.querySelector('[data-cm6-construct="italic"]')).toBeNull();
  expect(root.querySelector('[data-cm6-construct="code"]')).not.toBeNull();
  expect(node("reveal").raw).toBe(raw);
});

it("clicking rendered markup reveals its host source without following a link", () => {
  const raw = "before [[Target]] after";
  const { root, editor } = mount(raw);
  editor.select(0);
  root.querySelector('[data-cm6-construct="page"]')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, buttons: 1 }));
  expect(root.querySelector('[data-cm6-construct="page"]')).not.toBeNull();
  window.dispatchEvent(new MouseEvent("mouseup")); // which character: the browser cases
  expect(window.location.hash).toBe("");
  expect(node("reveal").raw).toBe(raw);
});

// CM6-CODEJUMP. A projected code or calc body is the whole editor text, so its caret is never on a wrapper line:
// the fence lines stay concealed (the card's language label and the line numbers say what they say), exactly as
// in the textarea editor and the view. Showing them made the block 78-92px taller than the view's card.
it.each([
  ["Markdown code", "md", "```js\ncode\n```", "js"],
  ["Org source", "org", "#+BEGIN_SRC js\ncode\n#+END_SRC", "js"],
  ["calculator", "md", "```calc\n1+1\n```", null],
] as const)("conceals the wrapper lines of a projected %s body and keeps their bytes", (_name, format, raw, lang) => {
  const { root, editor } = mount(raw, format, raw.indexOf("\n") + 1);
  expect(root.querySelector(".cm6-projected-source")).toBeNull();
  expect(root.querySelector(".cm-content")!.textContent).not.toMatch(/```|#\+(BEGIN|END)/);
  if (lang) expect(root.querySelector(".code-language")!.textContent).toBe(lang);
  const body = editor.value();
  expect(raw).toContain(body);
  expect(body).not.toMatch(/```|#\+(BEGIN|END)/);
  editor.select(0); editor.type("文😀");
  expect(node("reveal").raw).toBe(raw.replace(body, "文😀" + body));
});

it("keeps mixed source and fences visible as the caret enters and leaves code", () => {
  const raw = "before\n```js\ncode\n```\nafter";
  const { root, editor } = mount(raw);
  editor.selectByUser(raw.indexOf("code"));
  expect(editor.value()).toBe(raw);
  expect(root.querySelector(".cm6-projected-source")).toBeNull();
  expect(root.querySelector('[data-cm6-construct="src"]')).toBeNull();
  editor.select(0);
  expect(root.querySelector('[data-cm6-construct="src"]')).toBeNull();
  expect(root.querySelector(".cm-content")!.textContent).toContain("```js");
  expect(node("reveal").raw).toBe(raw);
});

// CM6-DEADLINE: the planning line is the view's date chip while the caret is elsewhere, and its source otherwise.
it("renders a DEADLINE line as the view's date chip and reveals its source only inside the line", async () => {
  const raw = "Pay the invoice\nDEADLINE: <2026-10-31 Fri +1w>";
  const { root, editor } = mount(raw);
  const chip = () => root.querySelector('[data-cm6-construct="planning"] .date-chip.deadline');
  editor.select(0);
  await vi.waitFor(() => expect(chip()).not.toBeNull());
  expect(chip()!.textContent!.trim()).toBe("2026-10-31 Fri +1w"); // the text Rendered.tsx puts in its chip
  expect(root.querySelectorAll(".cm-line")).toHaveLength(1); // the chip joins the header line, as in the view
  expect(editor.value()).toBe(raw);
  editor.select(15); // end of the header line: the usual place to keep typing a title
  expect(chip(), "the end of the header line is not inside the planning line").not.toBeNull();
  editor.select(16);
  expect(chip(), "the start of the planning line reveals its source").toBeNull();
  expect(root.querySelectorAll(".cm-line")).toHaveLength(2);
  editor.select(raw.length);
  expect(chip()).toBeNull();
  expect(node("reveal").raw).toBe(raw);
});

// CM6-SAMELINE: one line holding both keywords is two chips on the header line, like the view's two chips.
it("renders SCHEDULED and DEADLINE sharing a source line as two chips on the header line", async () => {
  const raw = "Review\nSCHEDULED: <2026-10-30 Thu> DEADLINE: <2026-11-02 Mon .+2d>";
  const { root, editor } = mount(raw);
  editor.select(0);
  await vi.waitFor(() => expect(root.querySelectorAll('[data-cm6-construct="planning"] .date-chip')).toHaveLength(2));
  expect([...root.querySelectorAll(".date-chip")].map(c => c.textContent!.trim())).toEqual(["2026-10-30 Thu", "2026-11-02 Mon .+2d"]);
  expect(root.querySelectorAll(".cm-line")).toHaveLength(1);
  expect(root.querySelector(".cm-content")!.textContent).not.toContain("<");
  expect(editor.value()).toBe(raw);
  expect(node("reveal").raw).toBe(raw);
});

// CM6-EMPTYCARET: WebKitGTK paints no native caret in an empty line, so an empty document gets CM's own caret layer and
// the native caret is hidden meanwhile; with text the native caret is the only one.
it("marks an empty document so its own caret layer shows, and unmarks it once there is text", () => {
  const { root, editor } = mount("");
  const cm = () => root.querySelector(".cm-editor")!;
  expect(cm().classList.contains("cm6-empty-doc")).toBe(true);
  expect(root.querySelector(".cm6-empty-caret-layer"), "the layer exists in the editor").not.toBeNull();
  editor.type("x");
  expect(cm().classList.contains("cm6-empty-doc")).toBe(false);
  expect(editor.value()).toBe("x");
});

it("does not mark a block that has text", () => {
  const { root } = mount("text");
  expect(root.querySelector(".cm-editor")!.classList.contains("cm6-empty-doc")).toBe(false);
});
