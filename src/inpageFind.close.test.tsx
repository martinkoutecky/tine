// Closing Find gives the keyboard to the text field Ctrl+F was pressed in; pressed anywhere else, to the editor of the
// block edited then, else to the place it was pressed.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createSignal, For } from "solid-js";
import { render } from "solid-js/web";
import { InPageFind } from "./references/view/InPageFind";
import { closeInPageFind, openInPageFind } from "./inpageFind";
import { Block, SurfaceContext } from "./render/BlockView";
import { endEdit, resetStore, startEditing } from "./document";
import { loadSingle } from "./document/workingSet";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { initParser } from "./text/parse";
import { editorIn, maybeEditorIn, editorsIn } from "./tests/editorDriver";
import { onBothEditors } from "./tests/editorKind";

beforeAll(async () => {
  await initParser();
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

let dispose: (() => void) | undefined;
afterEach(() => {
  closeInPageFind({ restoreFocus: false });
  dispose?.(); dispose = undefined;
  endEdit("page-navigation"); resetStore(); document.body.innerHTML = "";
  vi.restoreAllMocks();
});

const tick = () => new Promise(resolve => setTimeout(resolve, 0));

/** Find over one page of blocks "a" and "b", drawn in the pane beside a filter field and a button. `copy` draws the
 *  blocks a second time, in another surface or ("same") in the pane's own, as a reference group does.
 *  `redraw` draws every block again, as a reload does. */
function mount(copy: boolean | "same" = false) {
  // jsdom answers false in the middle of a blur, where a browser says the window still has the focus.
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  resetPaneLayoutToSingle({ tabs: [{ history: [{ kind: "page", name: "Close", pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
  loadSingle({ name: "Close", title: "Close", kind: "page", pre_block: null, blocks: [
    { id: "a", raw: "first block", collapsed: false, children: [] },
    { id: "b", raw: "second block", collapsed: false, children: [] },
    { id: "c", raw: "folded", collapsed: true, children: [{ id: "d", raw: "first hidden", collapsed: false, children: [] }] },
  ] });
  const root = document.createElement("div"); document.body.append(root);
  const [drawing, setDrawing] = createSignal(1);
  const rows = () => <For each={[drawing()]}>{() => <><Block id="a" /><Block id="b" /><Block id="c" /></>}</For>;
  dispose = render(() => <>
    <div data-pane-id="main" id="page" tabindex="-1"><div id="main">{rows()}{copy === "same" ? rows() : null}</div>
      <input id="filter" />
      <div class="floating-box" data-at="point"><button id="menu">menu</button></div>
      <div class="switcher"><input id="switcher" /></div>
      {copy === true ? <div id="other"><SurfaceContext.Provider value="other">{rows()}</SurfaceContext.Provider></div> : null}
    </div>
    <InPageFind />
  </>, root);
  const at = (selector: string) => root.querySelector<HTMLElement>(selector)!;
  return {
    main: at("#main"),
    other: () => at("#other"),
    redraw: () => setDrawing(value => value + 1),
    async find() {
      openInPageFind(); await tick();
      expect(document.activeElement).toBe(at(".inpage-find-input"));
    },
    at,
    /** The user goes back to Find's field, as after working in the page with Find open. */
    back: () => at(".inpage-find-input").focus(),
    async close(by: "Escape" | "button") {
      if (by === "Escape") at(".inpage-find-input").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
      else at(".inpage-find-bar .icon-btn[title^='Close']").click();
      await tick();
      expect(root.querySelector(".inpage-find-bar")).toBeNull();
    },
  };
}

async function edit(root: HTMLElement, id: string) {
  startEditing(id, 0);
  await vi.waitFor(() => expect(maybeEditorIn(root, id)).not.toBeNull());
  await tick();
  return editorIn(root, id);
}

onBothEditors(() => {
  for (const by of ["Escape", "button"] as const) it(`${by} gives back the editor and its selection`, async () => {
    const view = mount();
    const editor = await edit(view.main, "a");
    editor.select(2, 5);
    await view.find();
    await view.close(by);
    expect(document.activeElement).toBe(editor.element);
    expect(editor.selection()).toEqual([2, 5]);
  });

  it("gives the block the keyboard back after a click on blank page space", async () => {
    const view = mount();
    const editor = await edit(view.main, "a");
    editor.select(2, 5);
    await view.find();
    view.at("#page").focus();
    view.back();
    await view.close("Escape");
    expect(document.activeElement).toBe(editor.element);
    expect(editor.selection()).toEqual([2, 5]);
  });

  for (const between of ["nothing", "a menu", "the quick switcher", "Ctrl+F in Find's field"] as const) {
    it(`goes back to the field Ctrl+F was pressed in (${between} in between)`, async () => {
      const view = mount();
      await edit(view.main, "a");
      view.at("#filter").focus();
      await view.find();
      if (between === "a menu") view.at("#menu").focus();
      if (between === "the quick switcher") view.at("#switcher").focus();
      view.back();
      if (between === "Ctrl+F in Find's field") await view.find();
      await view.close("Escape");
      expect(document.activeElement).toBe(view.at("#filter"));
    });
  }

  it("goes back to that field also when a block was clicked while Find was open", async () => {
    const view = mount();
    view.at("#filter").focus();
    await view.find();
    await edit(view.main, "b");
    await view.close("button");
    expect(document.activeElement).toBe(view.at("#filter"));
  });

  it("goes back to the block when a field was clicked without pressing Ctrl+F there", async () => {
    const view = mount();
    const editor = await edit(view.main, "a");
    await view.find();
    view.at("#filter").focus();
    await view.close("button");
    expect(document.activeElement).toBe(editor.element);
  });

  it("gives nobody the keyboard when the field Ctrl+F was pressed in is gone", async () => {
    const view = mount();
    await edit(view.main, "a");
    view.at("#filter").focus();
    await view.find();
    view.at("#filter").remove();
    await view.close("Escape");
    expect(document.activeElement).toBe(document.body);
  });

  for (const clicked of [false, true]) it(`gives the second of two copies in one surface the keyboard back (clicked while Find was open: ${clicked})`, async () => {
    const view = mount("same");
    startEditing("a", 0);
    await vi.waitFor(() => expect(editorsIn(view.main)).toHaveLength(2));
    await tick();
    const [first, second] = editorsIn(view.main);
    (clicked ? first : second).focus();
    if (!clicked) second.select(4);
    await view.find();
    if (clicked) { second.focus(); await tick(); second.select(4); view.back(); }
    await view.close("Escape");
    expect(document.activeElement).toBe(second.element);
    expect(second.selection()).toEqual([4, 4]);
  });

  it("gives the keyboard to the editor of a block that was drawn again, leaving its caret", async () => {
    const view = mount();
    const before = await edit(view.main, "a");
    before.select(2, 5);
    await view.find();
    view.redraw();
    await vi.waitFor(() => expect(maybeEditorIn(view.main, "a")?.element).not.toBe(before.element));
    await tick();
    const after = editorIn(view.main, "a");
    after.select(1);
    view.back();
    await view.close("Escape");
    expect(document.activeElement).toBe(after.element);
    expect(after.selection()).toEqual([1, 1]);
  });

  it("leaves another block that was opened meanwhile focused", async () => {
    const view = mount();
    await edit(view.main, "a");
    await view.find();
    const second = await edit(view.main, "b");
    second.select(3);
    view.back();
    await view.close("Escape");
    expect(document.activeElement).toBe(second.element);
    expect(second.selection()).toEqual([3, 3]);
  });

  it("leaves another copy of the block that was used meanwhile focused", async () => {
    const view = mount(true);
    const first = await edit(view.main, "a");
    first.focus();
    await view.find();
    const copy = editorIn(view.other(), "a");
    copy.focus();
    copy.select(4);
    view.back();
    await view.close("Escape");
    expect(document.activeElement).toBe(copy.element);
    expect(document.activeElement).not.toBe(first.element);
    expect(copy.selection()).toEqual([4, 4]);
  });

  it("gives the keyboard to a block opened while Find was open with nothing edited", async () => {
    const view = mount();
    await view.find();
    const editor = await edit(view.main, "a");
    view.back();
    await view.close("Escape");
    expect(document.activeElement).toBe(editor.element);
  });

  it.each([true, false])("opens no editor when none is open (edited before Find: %s)", async edited => {
    const view = mount();
    if (edited) await edit(view.main, "a");
    await view.find();
    endEdit("page-navigation");
    await view.close("Escape");
    expect(editorsIn(view.main)).toEqual([]);
    expect(document.activeElement).toBe(document.body);
  });

  it("does not ask the browser to scroll to the editor", async () => {
    const view = mount();
    const editor = await edit(view.main, "a");
    await view.find();
    const focused = vi.spyOn(editor.element, "focus");
    view.main.scrollTop = 40;
    await view.close("Escape");
    expect(view.main.scrollTop).toBe(40);
    // CodeMirror passes its own preventScroll, which jsdom never reads.
    if (editor.kind === "textarea") expect(focused).toHaveBeenCalledWith({ preventScroll: true });
  });
});
