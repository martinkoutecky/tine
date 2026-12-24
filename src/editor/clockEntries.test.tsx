// GH #975: "Edit clock entries" opens a block with its LOGBOOK in the editor's text.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import ".";
import "../sheet";
import { installKeybindings } from "../actions/keybindings";
import { ContextMenu } from "../actions/ContextMenu";
import { paletteCommands } from "../actions/keybindings";
import { initParser } from "../text/parse";
import { isDirty, loadedPage, resetStore, undo, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { Block } from "../render/BlockView";
import { closeContextMenu, openContextMenu } from "../ui";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { maybeEditorIn, type EditorDriver } from "../tests/editorDriver";
import { setToasts } from "../toasts";
import { setCm6EditorEnabled } from "./cm6Setting";
import { preloadCm6Editor } from "./EditorGate";
import type { BlockDto } from "../types";

const ID = "11111111-1111-4111-8111-111111111111";
const LABEL = "Edit clock entries";
const FIRST = "CLOCK: [2026-10-21 Wed 08:00:00]--[2026-10-21 Wed 09:00:00] =>  01:00:00";
const SECOND = "CLOCK: [2026-10-22 Thu 08:00:00]--[2026-10-22 Thu 08:10:00] =>  00:10:00";
const DRAWER = `:LOGBOOK:\n${FIRST}\n${SECOND}\n:END:`;
const raws = {
  md: `DONE write é🙂\nid:: ${ID}\ncollapsed:: true\n${DRAWER}\nnotes`,
  org: `DONE write é🙂\n:PROPERTIES:\n:id: ${ID}\n:collapsed: true\n:END:\n${DRAWER}\nnotes`,
} as const;
const shownAfterwards = "DONE write é🙂\nnotes";
const inSession = `DONE write é🙂\n${DRAWER}\nnotes`;
type Format = keyof typeof raws;

let dispose: (() => void) | undefined;
let root: HTMLElement;
beforeAll(async () => { await initParser(); await preloadCm6Editor(); installKeybindings(); });
beforeEach(() => {
  setCm6EditorEnabled(true);
  if (!Range.prototype.getClientRects) Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  if (!Range.prototype.getBoundingClientRect) Range.prototype.getBoundingClientRect = () => new DOMRect();
});
afterEach(() => {
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); closeContextMenu(); clearTransientLayersForTest();
  resetStore(); setToasts([]); document.body.innerHTML = ""; vi.restoreAllMocks();
});

// The header facts a loaded page carries, so the block shows its marker chips as in the app.
const block = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [],
  marker: raw.startsWith("DONE") ? "DONE" : undefined });
function mount(format: Format, raw: string = raws[format], readOnly = false) {
  loadSingle({ name: "P", kind: "page", title: "P", format, pre_block: null, read_only: readOnly,
    blocks: [block("before", "before"), block(ID, raw)] });
  root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => <><For each={loadedPage("P")?.roots ?? []}>{id => <Block id={id} />}</For><ContextMenu /></>, root);
}
const stored = () => doc.byId[ID].raw;
const editor = () => maybeEditorIn(root) as EditorDriver;
const menuRow = () => [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(el => el.textContent?.trim() === LABEL);
function chooseFromMenu() {
  openContextMenu(10, 10, ID);
  expect(menuRow(), "menu row").toBeDefined();
  menuRow()!.click();
  expect(editingId()).toBe(ID);
}
const exit = () => editor().keydown({ key: "Escape" });
const replaceIn = (from: string, to: string) => {
  const e = editor(), at = e.value().indexOf(from);
  expect(at).toBeGreaterThanOrEqual(0);
  e.select(at, at + from.length);
  e.type(to);
};
const clocks = (raw: string) => raw.split("\n").filter(line => line.startsWith("CLOCK:"));
const clockLines = () => doc.byId[ID] ? clocks(stored()) : [];
const allRaw = () => loadedPage("P")!.roots.map(id => doc.byId[id].raw);
const everyClock = () => allRaw().flatMap(clocks);

describe.each(["md", "org"] as const)("Edit clock entries (%s)", format => {
  it("is offered in the menu and the palette for a writable block with a LOGBOOK", () => {
    mount(format);
    openContextMenu(10, 10, ID);
    expect(menuRow()).toBeDefined();
    closeContextMenu();
    startEditing(ID, 0);
    expect(paletteCommands().map(c => c.label)).toContain(LABEL);
  });

  it("is not offered without a LOGBOOK or on a read-only block", () => {
    mount(format, "TODO nothing to see");
    openContextMenu(10, 10, ID);
    expect(menuRow()).toBeUndefined();
    startEditing(ID, 0);
    expect(paletteCommands().map(c => c.label)).not.toContain(LABEL);
    endEdit("page-navigation"); closeContextMenu(); dispose?.(); document.body.innerHTML = ""; resetStore();
    mount(format, raws[format], true);
    openContextMenu(10, 10, ID);
    expect(menuRow()).toBeUndefined();
  });

  it("runs from the palette after the edit has ended", () => {
    mount(format);
    startEditing(ID, 0);
    const command = paletteCommands().find(c => c.label === LABEL)!;
    endEdit("page-navigation");
    command.run();
    expect(editor().value()).toBe(inSession);
  });

  it("opens with the LOGBOOK at its place, the caret on the first CLOCK line, and writes nothing when left untouched", () => {
    mount(format);
    chooseFromMenu();
    expect(editor().value()).toBe(inSession);
    expect(editor().selection()).toEqual([inSession.indexOf(FIRST), inSession.indexOf(FIRST)]);
    exit();
    expect(editingId()).toBeNull();
    expect(stored()).toBe(raws[format]);
    expect(isDirty("P")).toBe(false);
  });

  it("with the block open in a second pane, one editor changes the history and both show the new total", () => {
    mount(format);
    const second = document.createElement("div");
    document.body.append(second);
    const disposeSecond = render(() => <Block id={ID} />, second);
    try {
      chooseFromMenu();
      // An edit opened from the menu has an editor in every place that shows the block.
      for (const pane of [root, second]) expect(maybeEditorIn(pane)?.value()).toBe(inSession);
      replaceIn("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00");
      expect(stored()).toBe(raws[format].replace("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00"));
      endEdit("page-navigation");
      for (const pane of [root, second]) expect(pane.querySelector(`[data-block-id="${ID}"] .clock-badge-label`)?.textContent).toBe("1h40m");
    } finally { disposeSecond(); }
  });

  it("changes exactly the edited characters, one Undo restores them, and the badge follows", () => {
    mount(format);
    const badge = () => root.querySelector(`[data-block-id="${ID}"] .clock-badge-label`)?.textContent;
    const before = badge();
    expect(before).toBeTruthy();
    chooseFromMenu();
    replaceIn("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00");
    const fixed = raws[format].replace("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00");
    expect(stored()).toBe(fixed);
    exit();
    expect(stored()).toBe(fixed);
    expect(badge()).not.toBe(before);
    undo();
    expect(stored()).toBe(raws[format]);
    endEdit("page-navigation"); // Undo puts the caret back in the block
    expect(badge()).toBe(before);
  });

  it("hides the LOGBOOK again when the block is opened normally", () => {
    mount(format);
    chooseFromMenu();
    exit();
    startEditing(ID, 0);
    expect(editor().value()).toBe(shownAfterwards);
  });

  it.each([
    ["the end of the title", "é🙂"],
    ["inside a CLOCK line", "08:00:00]--"],
    ["the end of the drawer", ":END:"],
  ])("Enter at %s adds a line and keeps the history in this block", (_where, anchor) => {
    mount(format);
    chooseFromMenu();
    const at = editor().value().indexOf(anchor) + anchor.length;
    editor().select(at);
    editor().keydown({ key: "Enter" });
    expect(loadedPage("P")!.roots).toHaveLength(2);
    expect(editor().value()).toBe(`${inSession.slice(0, at)}\n${inSession.slice(at)}`);
    expect(clockLines().join("")).toContain("CLOCK: [2026-10-22 Thu");
    expect(stored().match(/:LOGBOOK:/g)).toHaveLength(1);
  });

  it("Enter after the drawer splits and leaves the history where it was", () => {
    mount(format);
    chooseFromMenu();
    editor().select(editor().value().length);
    editor().keydown({ key: "Enter" });
    expect(loadedPage("P")!.roots).toHaveLength(3);
    expect(clockLines()).toEqual([FIRST, SECOND]);
    expect(everyClock()).toEqual([FIRST, SECOND]);
  });

  it("merging backwards keeps one copy of the history", () => {
    mount(format);
    chooseFromMenu();
    editor().select(0);
    editor().keydown({ key: "Backspace" });
    expect(loadedPage("P")!.roots).toEqual(["before"]);
    expect(everyClock()).toEqual([FIRST, SECOND]);
    expect(doc.byId.before.raw.match(/:LOGBOOK:/g)).toHaveLength(1);
  });

  it("merging forwards keeps one copy of the history", () => {
    loadSingle({ name: "P", kind: "page", title: "P", format, pre_block: null,
      blocks: [block(ID, raws[format]), block("after", "after")] });
    root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <><For each={loadedPage("P")?.roots ?? []}>{id => <Block id={id} />}</For><ContextMenu /></>, root);
    chooseFromMenu();
    editor().select(editor().value().length);
    editor().keydown({ key: "Delete" });
    expect(loadedPage("P")!.roots).toEqual([ID]);
    expect(everyClock()).toEqual([FIRST, SECOND]);
    expect(stored().match(/:LOGBOOK:/g)).toHaveLength(1);
  });

  it("indenting keeps the history", () => {
    mount(format);
    chooseFromMenu();
    editor().keydown({ key: "Tab" });
    expect(doc.byId.before.children).toEqual([ID]);
    expect(stored()).toBe(raws[format]);
  });

  it("pasting an outline while the caret is in the drawer leaves the history in this block", async () => {
    mount(format);
    chooseFromMenu();
    const at = editor().value().indexOf(FIRST);
    editor().select(at);
    editor().paste({ text: format === "org" ? "* one\n* two" : "- one\n- two" });
    await vi.waitFor(() => expect(loadedPage("P")!.roots).toHaveLength(4));
    expect(stored()).toBe(raws[format]);
    expect(everyClock()).toEqual([FIRST, SECOND]);
  });

  it("cutting everything removes only what was cut, and Undo restores it", () => {
    mount(format);
    chooseFromMenu();
    editor().select(0, editor().value().length);
    editor().type("");
    expect(clockLines()).toEqual([]);
    expect(stored()).toContain(ID);
    undo();
    expect(stored()).toBe(raws[format]);
  });

  it("keeps a clock started while the entries are open", () => {
    mount(format);
    chooseFromMenu();
    const running = "CLOCK: [2026-10-23 Fri 10:00:00]";
    setRaw(ID, stored().replace("\n:END:\nnotes", `\n${running}\n:END:\nnotes`), { timetracking: false });
    expect(editor().value()).toContain(running);
    replaceIn("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00");
    expect(clockLines()).toEqual([FIRST.replace("09:00:00] =>  01:00:00", "09:30:00] =>  01:30:00"), SECOND, running]);
  });
});

it("is not offered on a sheet cell", () => {
  loadSingle({ name: "S", kind: "page", title: "S", format: "md", pre_block: null, blocks: [
    { id: "grid", raw: "Grid\ntine.view:: grid", properties: [["tine.view", "grid"]], collapsed: false, children: [
      { id: "row", raw: "", collapsed: false, children: [block(ID, raws.md)] },
    ] },
  ] });
  root = document.createElement("div");
  document.body.append(root);
  dispose = render(() => <ContextMenu />, root);
  openContextMenu(10, 10, ID);
  expect(menuRow()).toBeUndefined();
});
