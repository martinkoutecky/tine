import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { Cm6BlockEditor } from "../editor/Cm6BlockEditor";
import { CaptureCtx, type CaptureApi } from "./BlockView";
import { Editor } from "../editor/ClassicBlockEditor";
import { backend } from "../interface/backend";
import { blockProperty, isDirty, node, loadedPage, resetStore, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { endEdit, startEditing } from "../document/editorController";
import { setToasts, toasts } from "../toasts";
import { editorIn, type EditorKind } from "../tests/editorDriver";
import { commandDefaults, installKeybindings } from "../actions/keybindings";
import { setSpellcheckEnabled, spellcheckEnabled } from "../prefs/spellcheckSettings";
import { blockRegions, initParser } from "../text/parse";
import { setAutoPairing, setTypographyMode } from "../ui";
import { cellOwner } from "../actions";
import { SheetCellContext } from "../sheet/context";
import * as cm6Commands from "../editor/cm6Commands";

// Old editor: it is one side of the parity comparison, and its mount goes through
// EditorGate. The CodeMirror mount is explicit.
vi.mock("../editor/cm6Setting", async importOriginal => ({
  ...await importOriginal<typeof import("../editor/cm6Setting")>(),
  cm6EditorEnabled: () => false,
}));

// These paired scenarios originated in the independent milestone review. Both
// editors are real mounts; CaptureCtx and configured key dispatch stay live.
let dispose: (() => void) | undefined;
let uninstall: (() => void) | undefined;
beforeAll(() => initParser());
beforeEach(() => {
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
  setAutoPairing(false);
  setTypographyMode("render");
  vi.spyOn(backend(), "applySpellcheck").mockResolvedValue(undefined);
  vi.spyOn(backend(), "setAppBool").mockResolvedValue(undefined);
  setSpellcheckEnabled(true);
  uninstall = installKeybindings();
});
afterEach(async () => {
  dispose?.(); dispose = undefined;
  uninstall?.(); uninstall = undefined;
  endEdit("page-navigation"); resetStore(); setToasts([]); document.body.innerHTML = "";
  setSpellcheckEnabled(true);
  // Let preference writes finish before restoring the fake backend boundary.
  await Promise.resolve(); await Promise.resolve();
  vi.restoreAllMocks();
});

function remap(id: string, key = "alt+shift+k") {
  uninstall?.();
  uninstall = installKeybindings({ [id]: key });
}

function mount(kind: EditorKind, raw = "captured thought", options: { capture?: boolean; enterFiles?: boolean; neighbors?: boolean; sheet?: boolean; caret?: number } = {}) {
  loadSingle({ name: "Parity", title: "Parity", kind: "page", pre_block: null, blocks: [
    ...(options.neighbors ? [{ id: "previous", raw: "previous", collapsed: false, children: [] }] : []),
    { id: "parity", raw, collapsed: false, children: [],
      properties: blockRegions(raw, "md").properties.filter(p => p.primary).map(p => [p.key, p.value] as [string, string]) },
    ...(options.neighbors ? [{ id: "next", raw: "next", collapsed: false, children: [] }] : []),
  ] });
  const cell = options.sheet ? { gridId: "grid", surfaceId: "main", row: 0, col: 0 } : null;
  startEditing("parity", options.caret ?? raw.length, cell ? cellOwner(cell) : null);
  const root = document.createElement("div"); document.body.append(root);
  const api = { submit: vi.fn(), cancel: vi.fn(), enterFiles: () => options.enterFiles ?? true, quickSwitch: vi.fn<CaptureApi["quickSwitch"]>(async () => []) };
  dispose = render(() => <CaptureCtx.Provider value={options.capture ? api : null}>
    <SheetCellContext.Provider value={cell}>
      {kind === "cm6" ? <Cm6BlockEditor id="parity" surface="main" scope={null} /> : <Editor id="parity" />}
    </SheetCellContext.Provider>
  </CaptureCtx.Provider>, root);
  const editor = editorIn(root);
  expect(editor.kind).toBe(kind);
  return { editor, api };
}

const highlight = "Highlighted text\nid:: 12345678-1234-1234-1234-123456789abc\nls-type:: annotation\nhl-page:: 2\nhl-color:: yellow";
const motions = [
  { id: "editor/clear-block", key: "l", text: "", caret: 0 },
  { id: "editor/kill-line-before", key: "u", text: "second", caret: 0 },
  { id: "editor/kill-line-after", key: "k", text: "first ", caret: 6 },
  { id: "editor/backward-word", key: "b", text: "first second", caret: 0 },
  { id: "editor/forward-word", key: "f", text: "first second", caret: 12 },
  { id: "editor/backward-kill-word", key: "w", text: "second", caret: 0 },
  { id: "editor/forward-kill-word", key: "d", text: "first ", caret: 6 },
  { id: "editor/beginning-of-block", key: "a", text: "first second", caret: 0 },
  { id: "editor/end-of-block", key: "e", text: "first second", caret: 12 },
];

describe.each<EditorKind>(["textarea", "cm6"])("editor parity: %s", kind => {
  it.each([{ raw: "[]", pairing: false }, { raw: "()", pairing: true }])(
    "leaves modified Backspace on $raw to the platform word-delete binding", async ({ raw, pairing }) => {
      setAutoPairing(pairing);
      const { editor } = mount(kind, raw);
      editor.select(1);
      const key = editor.keydown({ key: "Backspace", ctrlKey: true });
      await Promise.resolve();
      // jsdom omits the native textarea deletion. CodeMirror can do its own word deletion.
      expect(editor.value()).toBe(kind === "textarea" ? raw : raw[1]);
      expect(node("parity").raw).toBe(editor.value());
      if (kind === "textarea") expect(key.defaultPrevented).toBe(false);
    },
  );

  it("does not wrap the selection on the keydown when a command bound to a delimiter declines", async () => {
    remap("editor/select-block-up", "alt+[");
    const { editor } = mount(kind, "first\nsecond\nthird");
    editor.select(7, 11);
    editor.keydown({ key: "[", altKey: true });
    await Promise.resolve();
    expect(editor.value()).toBe("first\nsecond\nthird");
    expect(editor.selection()).toEqual([7, 11]);
    expect(isDirty("Parity")).toBe(false);
  });

  it("looks up custom commands on the chord before applying the navigation alias", async () => {
    remap("editor/clear-block", "up");
    const raw = "first\nsecond\nthird";
    const { editor } = mount(kind, raw);
    editor.select(9);
    editor.keydown({ key: "p", ctrlKey: true });
    await Promise.resolve();
    expect(editor.value()).toBe(raw);
    expect(node("parity").raw).toBe(raw);
  });

  it.each([
    ["Backspace", "start", "middle"],
    ["Delete", "end", "middle"],
    ["Backspace", "marker", "Intro\n  + [x] item"],
    ["Backspace", "start", "logseq.order-list-type:: number"],
  ] as const)("keeps Ctrl+%s inside the editor at the %s of %j", (key, location, raw) => {
    const { editor } = mount(kind, raw, { neighbors: true });
    const caret = location === "start" ? 0 : location === "end" ? raw.length : raw.indexOf("item");
    editor.select(caret);
    editor.keydown({ key, ctrlKey: true });
    expect(loadedPage("Parity")!.roots).toEqual(["previous", "parity", "next"]);
    expect(node("previous").raw).toBe("previous");
    expect(node("next").raw).toBe("next");
    // At a list marker, CodeMirror can apply word deletion inside the block.
    // It must not invoke the outline's list-marker removal, which removes "+ ".
    if (location === "marker") expect(editor.value()).toContain("+");
    else expect(node("parity").raw).toBe(raw);
  });

  it("keeps the outline intact when Alt+Enter's sibling command is rebound", () => {
    remap("editor/new-sibling-after-subtree");
    const { editor } = mount(kind, "first second", { neighbors: true });
    editor.select(6);
    editor.keydown({ key: "Enter", altKey: true });
    expect(loadedPage("Parity")!.roots).toEqual(["previous", "parity", "next"]);
    expect(node("parity").raw).toBe("first second");
  });

  it("keeps the normal typing caret after a double colon in a sheet cell", () => {
    const { editor } = mount(kind, "", { sheet: true });
    editor.type(":");
    editor.type(":");
    expect(editor.value()).toBe("::");
    expect(editor.selection()).toEqual([2, 2]);
    expect(node("parity").raw).toBe("::");
  });

  it.each(["```calc\n2", "```calc\n2+2\n```\nThen a"])("keeps punctuation literal in a pasted calculator buffer: %s", raw => {
    setTypographyMode("type");
    const { editor } = mount(kind, "");
    editor.input(raw + "-", raw.length + 1, { inputType: "insertFromPaste", data: null });
    editor.type(">");
    expect(editor.value()).toBe(raw + "->");
    expect(node("parity").raw).toBe(raw + "->");
  });

  it.each([
    { raw: "", typed: "[[", text: "[[]]", caret: 2, pairing: false },
    { raw: "", typed: "(", text: "()", caret: 1, pairing: true },
    { raw: "", typed: "【【", text: "[[]]", caret: 2, pairing: false },
    { raw: "", typed: "```", text: "```\n\n```", caret: 3, pairing: false },
    { raw: "", typed: "1. ", text: "", caret: 0, pairing: false, numbered: true },
    { raw: "", typed: "::", text: "::", caret: 0, pairing: false },
    { raw: "a", typed: "->", text: "a→", caret: 2, pairing: false },
  ])("types $typed into '$raw' at the same caret", async ({ raw, typed, text, caret, pairing, numbered }) => {
    setAutoPairing(pairing);
    setTypographyMode("type");
    const { editor } = mount(kind, raw);
    editor.select(raw.length);
    for (const ch of typed) editor.type(ch);
    await Promise.resolve();
    expect(editor.value()).toBe(text);
    expect(editor.selection()).toEqual([caret, caret]);
    expect(node("parity").raw).toBe(numbered ? "logseq.order-list-type:: number" : text);
    expect(blockProperty("parity", "logseq.order-list-type")).toBe(numbered ? "number" : null);
  });

  it.each([false, true])("Enter preserves highlight text, hidden metadata and identity (selection=%s)", selected => {
    const { editor } = mount(kind, highlight, { neighbors: true });
    expect(editor.value()).toBe("Highlighted text");
    editor.select(5, selected ? 10 : 5);
    editor.keydown({ key: "Enter" });
    const roots = loadedPage("Parity")!.roots;
    expect(roots.slice(0, 2)).toEqual(["previous", "parity"]);
    expect(roots[3]).toBe("next");
    expect(roots).toHaveLength(4);
    expect(node("parity").raw).toBe(highlight);
    expect(node(roots[2]).raw).toBe("");
    expect(node("previous").raw).toBe("previous");
    expect(node("next").raw).toBe("next");
  });

  it.each(["Backspace", "Delete"])("%s at a highlight boundary preserves all adjacent blocks", key => {
    const { editor } = mount(kind, highlight, { neighbors: true });
    editor.select(key === "Backspace" ? 0 : editor.value().length);
    editor.keydown({ key });
    expect(loadedPage("Parity")!.roots).toEqual(["previous", "parity", "next"]);
    expect(node("parity").raw).toBe(highlight);
    expect(node("previous").raw).toBe("previous");
    expect(node("next").raw).toBe("next");
    expect(isDirty("Parity")).toBe(false);
  });

  it("files on plain Enter in Enter-files mode", () => {
    const { editor, api } = mount(kind, undefined, { capture: true });
    editor.input("file this thought");
    editor.keydown({ key: "Enter" });
    expect(api.submit).toHaveBeenCalledOnce();
    expect(node("parity").raw).toBe("file this thought");
    expect(loadedPage("Parity")!.roots).toEqual(["parity"]);
  });

  it("keeps ordinary Enter splitting in new-block mode", () => {
    const { editor, api } = mount(kind, "first second", { capture: true, enterFiles: false });
    editor.select(6);
    editor.keydown({ key: "Enter" });
    expect(api.submit).not.toHaveBeenCalled();
    const roots = loadedPage("Parity")!.roots;
    expect(roots).toHaveLength(2);
    expect(roots.map(id => node(id).raw)).toEqual(["first ", "second"]);
  });

  it.each([false, true])("files with the default chord in either Enter mode (enterFiles=%s)", enterFiles => {
    const { editor, api } = mount(kind, undefined, { capture: true, enterFiles });
    editor.keydown({ key: "Enter", ctrlKey: true, shiftKey: true });
    expect(api.submit).toHaveBeenCalledOnce();
    expect(loadedPage("Parity")!.roots).toEqual(["parity"]);
  });

  it.each([false, true])("honors a remapped file chord in either Enter mode (enterFiles=%s)", enterFiles => {
    remap("editor/quick-capture-file");
    const { editor, api } = mount(kind, undefined, { capture: true, enterFiles });
    editor.keydown({ key: "K", altKey: true, shiftKey: true });
    expect(api.submit).toHaveBeenCalledOnce();
    expect(loadedPage("Parity")!.roots).toEqual(["parity"]);
  });

  it("cancels the capture on Escape", () => {
    const { editor, api } = mount(kind, undefined, { capture: true });
    editor.keydown({ key: "Escape" });
    expect(api.cancel).toHaveBeenCalledOnce();
  });

  it.each(["Enter", "Escape"])("gives completion ownership of %s before capture intent", async key => {
    const { editor, api } = mount(kind, "", { capture: true });
    api.quickSwitch.mockResolvedValue([{ name: "Target", kind: "page", date_key: null, path: "pages/Target.md" }]);
    editor.input("[[Tar]]", 5);
    await vi.waitFor(() => expect(document.querySelector(".autocomplete .ac-item")).not.toBeNull());
    editor.keydown({ key });
    expect(api.submit).not.toHaveBeenCalled();
    expect(api.cancel).not.toHaveBeenCalled();
    if (key === "Enter") expect(editor.value().trim()).toBe("[[Target]]");
    else expect(document.querySelector(".autocomplete")).toBeNull();
  });

  it.each(["Enter", "Escape"])("leaves composing/229 %s to the IME", key => {
    const { editor, api } = mount(kind, undefined, { capture: true });
    editor.keydown({ key }, { isComposing: true });
    editor.keydown({ key }, { keyCode: 229 });
    editor.keydown({ key: "Enter", ctrlKey: true, shiftKey: true }, { isComposing: true });
    expect(api.submit).not.toHaveBeenCalled();
    expect(api.cancel).not.toHaveBeenCalled();
    expect(node("parity").raw).toBe("captured thought");
    expect(loadedPage("Parity")!.roots).toEqual(["parity"]);
  });

  it.each(motions.flatMap(motion => [false, true].map(remapped => ({ ...motion, remapped }))))(
    "dispatches $id with its configured binding (remapped=$remapped)", async ({ id, key, text, caret, remapped }) => {
      if (remapped) remap(id);
      const { editor } = mount(kind, "first second");
      editor.select(6);
      editor.keydown(remapped ? { key: "K", altKey: true, shiftKey: true } : { key, altKey: true });
      await Promise.resolve(); // textarea restores its buffer/selection after commit
      expect(editor.value()).toBe(text);
      expect(node("parity").raw).toBe(text);
      expect(editor.selection()).toEqual([caret, caret]);
      if (/-word$|-of-block$/.test(id) && !id.includes("kill")) expect(isDirty("Parity")).toBe(false);
    },
  );

  it("moves to the first and last character of a block with several lines", async () => {
    const raw = "first line\nsecond\n\nlast line";
    const { editor } = mount(kind, raw);
    editor.select(13);
    editor.keydown({ key: "a", altKey: true });
    expect(editor.selection()).toEqual([0, 0]);
    editor.keydown({ key: "e", altKey: true });
    expect(editor.selection()).toEqual([raw.length, raw.length]);
    expect(editor.value()).toBe(raw);
    expect(isDirty("Parity")).toBe(false);
  });

  it.each([["a", "before"], ["e", "after"]])("leaves a code view for the block's own edge (Alt+%s)", (key, side) => {
    const raw = "intro\n```js\ncode\n```\noutro";
    const { editor } = mount(kind, raw, { caret: raw.indexOf("code") + 2 });
    expect(editor.value()).toBe("code");
    editor.keydown({ key, altKey: true });
    const edge = side === "before" ? 0 : raw.length;
    expect(editor.value()).toBe(raw);
    expect(editor.selection()).toEqual([edge, edge]);
    expect(node("parity").raw).toBe(raw);
    expect(isDirty("Parity")).toBe(false);
  });

  it("stays in the body of a block that is only code", () => {
    const raw = "```js\nfirst\nsecond\n```";
    const { editor } = mount(kind, raw, { caret: raw.indexOf("second") });
    editor.keydown({ key: "a", altKey: true });
    expect([editor.value(), editor.selection()]).toEqual(["first\nsecond", [0, 0]]);
    editor.keydown({ key: "e", altKey: true });
    expect(editor.selection()).toEqual([12, 12]);
  });

  // A code body is held when the block around it changed under a composition; the change is then taken back.
  it.each([
    ["Alt+A", { key: "a", altKey: true }, "start"], ["Alt+E", { key: "e", altKey: true }, "end"],
    ["ArrowLeft", { key: "ArrowLeft" }, "start"], ["ArrowUp", { key: "ArrowUp" }, "start"],
    ["ArrowRight", { key: "ArrowRight" }, "end"], ["ArrowDown", { key: "ArrowDown" }, "end"],
    ["Backspace", { key: "Backspace" }, "start"],
  ] as const)("keeps a refused code draft on screen: %s", async (_name, key, side) => {
    const raw = "intro\n```js\nx\n```\noutro\nid:: 12345678-1234-1234-1234-123456789abc";
    const { editor } = mount(kind, raw, { caret: raw.indexOf("\nx\n") + 1, neighbors: true });
    const compose = (value: string) =>
      editor.input(value, value.length, { inputType: "insertCompositionText", data: value.slice(-1), isComposing: true });
    editor.compositionStart();
    compose("xy");
    const stored = node("parity").raw;
    setRaw("parity", stored.replace("intro", "changed").replace("xy", "other"));
    // The refusal is reported and thrown to the event door; jsdom and CodeMirror print it.
    vi.spyOn(console, "error").mockImplementation(() => {});
    const swallow = (event: ErrorEvent) => event.preventDefault();
    window.addEventListener("error", swallow);
    try {
      try { compose("xyz"); } catch { /* as above */ }
      try { editor.compositionEnd(); } catch { /* as above */ }
      await new Promise(resolve => setTimeout(resolve, 0));
      setRaw("parity", stored);
      const at = side === "start" ? 0 : 3;
      editor.select(at);
      editor.keydown(key);
      await Promise.resolve();
      expect([editor.value(), editor.selection()]).toEqual(["xyz", [at, at]]);
      expect(node("parity").raw).toBe(stored);
      expect(toasts().map(toast => toast.copyText)).toEqual(["xyz"]);
      // The block takes the text again, so leaving it stores the draft.
      editor.blur();
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(node("parity").raw).toBe(stored.replace("xy", "xyz"));
    } finally { window.removeEventListener("error", swallow); }
  });

  it("binds spellcheck initially and reacts to preference changes on the same editor", async () => {
    const { editor } = mount(kind);
    expect(spellcheckEnabled()).toBe(true);
    expect(editor.element.getAttribute("spellcheck")).toBe("true");
    setSpellcheckEnabled(false);
    expect(editor.element.getAttribute("spellcheck")).toBe("false");
    setSpellcheckEnabled(true);
    expect(editor.element.getAttribute("spellcheck")).toBe("true");
    expect(editor.value()).toBe("captured thought");
  });
});

it("registers a CM6 handler for every editor-scoped command", () => {
  const registration = vi.spyOn(cm6Commands, "cm6CommandHandlers");
  mount("cm6");
  const registry = registration.mock.results[0].value as ReturnType<typeof cm6Commands.cm6CommandHandlers>;
  const missing = commandDefaults().filter(command => command.scope === "editor" && typeof registry[command.id] !== "function");
  expect(missing.map(command => command.id)).toEqual([]);
});
