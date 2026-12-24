// GH #975: "Edit clock entries" opens a block with its LOGBOOK in the editor's text.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import ".";
import "../sheet";
import { installKeybindings, paletteCommands, runGlobalCommand } from "../actions/keybindings";
import { ContextMenu } from "../actions/ContextMenu";
import { initParser } from "../text/parse";
import { AstBody } from "../render/body";
import { backend } from "../interface/backend";
import { isDirty, loadedPage, resetStore, undo, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { editingId, endEdit, startEditing } from "../document/editorController";
import { Block, SurfaceContext } from "../render/BlockView";
import { instanceOwnerOf } from "../render/renderedSelection";
import { closeContextMenu, closeSwitcher, openContextMenu, setSwitcherPluginBlock } from "../ui";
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
      // A menu that names no drawn copy of the block opens it like a keyboard edit: in every pane.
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

  it.each([["Backspace", "start", "\nnotes"], ["Delete", "end", "\nnotes"], ["Backspace", "start", ""], ["Delete", "end", ""]])(
    "%s at its %s joins nothing (block tail %j)", (key, edge, tail) => {
      const raw = raws[format].replace("\nnotes", tail);
      loadSingle({ name: "P", kind: "page", title: "P", format, pre_block: null,
        blocks: [block("before", "before"), block(ID, raw), block("after", "after")] });
      root = document.createElement("div");
      document.body.append(root);
      dispose = render(() => <><For each={loadedPage("P")?.roots ?? []}>{id => <Block id={id} />}</For><ContextMenu /></>, root);
      chooseFromMenu();
      const text = editor().value(), at = edge === "start" ? 0 : text.length;
      editor().select(at);
      expect(editor().keydown({ key }).defaultPrevented).toBe(true);
      expect(allRaw()).toEqual(["before", raw, "after"]);
      expect(editor().value()).toBe(text);
      expect(editor().selection()).toEqual([at, at]);
      expect(editingId()).toBe(ID);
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

const tick = () => new Promise<void>(done => setTimeout(done, 0));

describe.each(["md", "org"] as const)("Edit clock entries on a copy of the block (%s)", format => {
  // Linked References, query results and embeds draw a block on a surface of its own.
  function mountCopies(surfaces: readonly string[]) {
    loadSingle({ name: "P", kind: "page", title: "P", format, pre_block: null, blocks: [block(ID, raws[format])] });
    root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <><For each={surfaces}>{surface => <div data-surface={surface}>
      <SurfaceContext.Provider value={surface}><Block id={ID} /></SurfaceContext.Provider></div>}</For><ContextMenu /></>, root);
  }
  const pane = (surface: string) => root.querySelector<HTMLElement>(`[data-surface="${surface}"]`)!;
  const rightClick = (surface: string) => pane(surface).querySelector(".block-main")!
    .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));

  it.each([["ref:x", ["ref:x"]], ["ref:x", ["main", "ref:x"]], ["embed:x", ["main", "embed:x"]], ["pane:2", ["main", "pane:2"]]] as const)(
    "the menu of the row on %s opens its editor there (drawn on %j)", (surface, surfaces) => {
      mountCopies(surfaces);
      rightClick(surface);
      menuRow()!.click();
      expect(maybeEditorIn(pane(surface))?.value()).toBe(inSession);
      for (const other of surfaces.filter(s => s !== surface)) expect(maybeEditorIn(pane(other))).toBeNull();
    });

  it("a press on another copy afterwards opens it with the LOGBOOK hidden", () => {
    mountCopies(["main", "ref:x"]);
    rightClick("main");
    menuRow()!.click();
    startEditing(ID, 0, instanceOwnerOf(pane("ref:x").querySelector(".ls-block")!)!);
    expect(maybeEditorIn(pane("ref:x"))?.value()).toBe(shownAfterwards);
  });

  it("Undo of an entry corrected in a reference row reopens that row with the drawer", async () => {
    mountCopies(["main", "ref:x"]);
    rightClick("ref:x");
    menuRow()!.click();
    const row = () => maybeEditorIn(pane("ref:x")) as EditorDriver;
    row().focus();
    const at = row().value().indexOf("09:00:00") + 1;
    row().select(at, at + 1);
    row().type("8");
    undo();
    await tick();
    expect(stored()).toBe(raws[format]);
    expect(row().value()).toBe(inSession);
    expect(maybeEditorIn(pane("main"))).toBeNull();
  });

  it("is not offered by the menu of a row that draws no editor", () => {
    mountCopies(["main"]);
    openContextMenu(10, 10, ID, null);
    expect(menuRow()).toBeUndefined();
  });

  it("the palette opened from an editor in a reference row reopens that row", () => {
    mountCopies(["main", "ref:x"]);
    startEditing(ID, 0, instanceOwnerOf(pane("ref:x").querySelector(".ls-block")!)!);
    (maybeEditorIn(pane("ref:x")) as EditorDriver).focus();
    runGlobalCommand("command-palette/toggle");
    // The palette holds the block it was opened from, as the plugin source captures it in the app.
    setSwitcherPluginBlock({ owner: { graphRoot: "", generation: "" }, block: { id: ID, raw: raws[format], parentId: null, depth: 0, format } });
    expect(paletteCommands().map(c => c.label)).toContain(LABEL);
    endEdit("blur");
    // Typing in the palette lists the commands again, after the editor has gone.
    const command = paletteCommands().find(c => c.label === LABEL)!;
    closeSwitcher();
    command.run();
    expect(maybeEditorIn(pane("ref:x"))?.value()).toBe(inSession);
    expect(maybeEditorIn(pane("main"))).toBeNull();
  });
});

describe.each(["md", "org"] as const)("Edit clock entries, offsets and other writers (%s)", format => {
  it.each(["while editing", "after leaving"])("Undo %s returns to the clock editor at the same place", async when => {
    mount(format);
    chooseFromMenu();
    const at = editor().value().indexOf("09:00:00") + 1;
    editor().select(at, at + 1);
    editor().type("8");
    if (when === "after leaving") exit();
    undo();
    await tick();
    expect(stored()).toBe(raws[format]);
    expect(editor().value()).toBe(inSession);
    expect(editor().selection()).toEqual([at + 1, at + 1]); // after the typed digit, as in any editor
  });

  it.each([":LOGBOOK:", ":END:"])("breaking and repairing %s on a running task starts no clock", line => {
    mount(format, raws[format].replace("DONE", "DOING"));
    chooseFromMenu();
    const at = editor().value().indexOf(line);
    editor().select(at, at + 1);
    editor().type("");
    editor().select(at);
    editor().type(":");
    exit();
    expect(stored()).toBe(raws[format].replace("DONE", "DOING"));
  });

  it("a marker typed in the clock editor still starts a clock", () => {
    mount(format, raws[format].replace("DONE", "TODO"));
    chooseFromMenu();
    replaceIn("TODO", "DOING");
    exit();
    expect(clockLines()).toHaveLength(3);
    expect(stored().match(/:LOGBOOK:/g)).toHaveLength(1);
  });
});

// What an input method does for one composed character at the caret.
function compose(e: EditorDriver, text: string) {
  const [at] = e.selection();
  e.input(e.value().slice(0, at) + text + e.value().slice(at), at + text.length, { isComposing: true });
}

describe.each(["md", "org"] as const)("Edit clock entries during a composition (%s)", format => {
  const running = "CLOCK: [2026-10-23 Fri 10:00:00]";
  const doing = raws[format].replace("DONE", "DOING").replace(SECOND, `${SECOND}\n${running}`);

  it.each([["the title", "é🙂"], ["a CLOCK row", "08:10:00"], ["the drawer's last line", "00:10:00\n:END:"], ["the notes", "notes"]])(
    "composing in %s keeps the editor open", (_where, anchor) => {
      mount(format);
      chooseFromMenu();
      const e = editor();
      e.select(e.value().indexOf(anchor) + anchor.length);
      e.compositionStart();
      compose(e, "k");
      compose(e, " ");
      e.compositionEnd();
      expect(editingId()).toBe(ID);
      expect(stored()).toBe(raws[format].replace(anchor, `${anchor}k `));
    });

  it("a checkbox ticked in a block reference keeps both, and later input reaches no CLOCK row", async () => {
    vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([{ page: "P", kind: "page", blocks: [block(ID, doing)] }]);
    mount(format, doing);
    const reference = document.createElement("div");
    document.body.append(reference);
    const disposeReference = render(() => <AstBody raw={`((${ID}))`} />, reference);
    try {
      const box = await vi.waitFor(() => {
        const el = reference.querySelector(".block-ref .block-task-checkbox");
        expect(el).not.toBeNull();
        return el!;
      });
      chooseFromMenu();
      const e = editor();
      e.focus();
      e.select(e.value().indexOf("é🙂") + "é🙂".length);
      e.compositionStart();
      compose(e, "k");
      box.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
      await vi.waitFor(() => expect(stored().startsWith("DONE")).toBe(true));
      const ticked = stored();
      expect(ticked).toContain("é🙂k\n");
      expect(clockLines()).toHaveLength(3);
      expect(clockLines()[2]).toContain(`${running}--[`);
      await tick();
      compose(e, "a");
      e.type("z");
      e.compositionEnd();
      await tick();
      expect(stored()).toBe(ticked);
      expect(editingId()).toBeNull();
    } finally { disposeReference(); }
  });
});

describe.each(["md", "org"] as const)("Keys and menus of other editors (%s)", format => {
  function mountPage(blocks: BlockDto[]) {
    loadSingle({ name: "P", kind: "page", title: "P", format, pre_block: null, blocks });
    root = document.createElement("div");
    document.body.append(root);
    dispose = render(() => <><For each={loadedPage("P")?.roots ?? []}>{id => <Block id={id} />}</For><ContextMenu /></>, root);
  }

  it.each(format === "md" ? ["heading:: true", "collapsed:: true"] : [":PROPERTIES:\n:heading: true\n:END:"])(
    "Delete after typing %j leaves the caret at the join", async property => {
      mountPage([block(ID, "title"), block("after", "a long line of the following block")]);
      startEditing(ID, 0);
      editor().select("title".length);
      editor().type(`\n${property}`);
      editor().keydown({ key: "Delete" });
      await tick();
      expect(loadedPage("P")!.roots).toEqual([ID]);
      editor().type("!");
      expect(editor().value()).toContain("title!a long line");
    });

  const code = format === "md" ? "```js\nlet a = 1\n```" : "#+BEGIN_SRC js\nlet a = 1\n#+END_SRC";
  const menuOfCodeEditor = () => {
    startEditing(ID, code.indexOf("let"));
    editor().focus();
    expect(editor().value()).toBe("let a = 1");
    editor().contextmenu(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    return [...document.querySelectorAll<HTMLElement>(".ctx-item")];
  };

  it.each([code, `${code}\n${DRAWER}`])("the first click in the menu of a focused code block acts (%#)", raw => {
    mountPage([block(ID, raw)]);
    const item = menuOfCodeEditor().find(el => el.textContent?.trim() === "Insert block above")!;
    expect(item).toBeDefined();
    item.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    vi.spyOn(document, "hasFocus").mockReturnValue(true); // the window keeps the focus, the editor loses it
    editor().blur(); // the press takes the focus, which ends the edit, before the click
    expect(editingId()).toBeNull();
    expect(item.isConnected).toBe(true);
    item.click();
    expect(loadedPage("P")!.roots).toHaveLength(2);
  });

  it("the palette offers the command from a focused code block", () => {
    mountPage([block(ID, `${code}\n${DRAWER}`)]);
    startEditing(ID, 0);
    paletteCommands().find(c => c.label === LABEL)!.run();
    expect(editor().value()).toContain(FIRST);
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
