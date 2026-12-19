import { maybeEditorIn, type EditorDriver } from "./tests/editorDriver";
// GH #208 / #338: the find panel's replace row, its keyboard-free door (the page
// header's "⋯" menu), and replace-all over a block that is open in an editor.
// UI-INPAGE-FIND-REPLACE-208, UI-INPAGE-FIND-MOBILE-ENTRY-338.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
// The keyboard-free page-menu entry belongs to a touch-first device (D-20261018-W1).
vi.mock("./inputCapability", async (original) => ({ ...(await original<typeof import("./inputCapability")>()), touchPrimary: () => true }));
import { For, Show } from "solid-js";
import { loadSingle } from "./document/workingSet";
import { pageByName, undo } from "./document";
import { doc } from "./document/model";
import { editingId, startEditing } from "./editorController";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "./inpageFind";
import { setInPageReplaceOpen, setInPageReplaceText } from "./inpageReplace";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { closeContextMenu, openPageContextMenu } from "./ui";
import { setToasts } from "./toasts";
import type { PaneSnapshot } from "./navigation/router";
import { Block } from "./render/BlockView";
import { ContextMenu } from "./render/ContextMenu";
import { InPageFind } from "./references/view/InPageFind";
import { blk, installBlockEditorLifecycle, mount, page } from "./tests/blockEditorTestkit";

installBlockEditorLifecycle();

const NAME = "Notes";
const pageSnapshot = (name: string): PaneSnapshot => ({ tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
const journalsSnapshot = (): PaneSnapshot => ({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
const raws = () => pageByName(NAME)!.roots.map((id) => doc.byId[id].raw);
const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

function typeInto(input: HTMLInputElement | EditorDriver, value: string) {
  if ("kind" in input) {
    input.input(value, undefined, { inputType: "", data: null });
  } else {
    input.value = value;
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
  }
}

beforeEach(() => {
  setToasts([]);
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  resetPaneLayoutToSingle(pageSnapshot(NAME));
});
afterEach(() => {
  setInPageFindQuery("");
  closeInPageFind({ restoreFocus: false });
  setInPageReplaceOpen(false);
  setInPageReplaceText("");
  closeContextMenu();
  resetPaneLayoutToSingle(journalsSnapshot());
  vi.restoreAllMocks();
});

describe("GH #338: Find opens without a keyboard", () => {
  it("the mobile page header menu opens Find, and its replace row replaces every match", async () => {
    loadSingle(page(NAME, [blk("a", "foo one"), blk("b", "two foo")]));
    const { root, dispose } = mount(() => <><ContextMenu /><InPageFind /></>);
    try {
      const trigger = document.createElement("button");
      document.body.appendChild(trigger);
      openPageContextMenu(10, 10, NAME, "page", true, trigger);
      await frame();
      const item = document.querySelector<HTMLButtonElement>('[data-page-action-id="find-in-page"]');
      expect(item?.textContent).toBe("Find in page");
      item!.click();
      await Promise.resolve();
      const find = root.querySelector<HTMLInputElement>(".inpage-find-input");
      expect(find).not.toBeNull();
      await vi.waitFor(() => expect(document.activeElement).toBe(find));

      const toggle = root.querySelector<HTMLButtonElement>(".inpage-replace-toggle")!;
      expect(toggle.getAttribute("aria-expanded")).toBe("false");
      expect(root.querySelector(".inpage-replace-input")).toBeNull();
      toggle.click();
      const replace = root.querySelector<HTMLInputElement>(".inpage-replace-input")!;
      expect(replace).not.toBeNull();
      expect(toggle.getAttribute("aria-expanded")).toBe("true");

      typeInto(find!, "foo");
      typeInto(replace, "bar");
      const replaceAll = [...root.querySelectorAll<HTMLButtonElement>(".inpage-replace-btn")].find((b) => b.textContent?.trim() === "Replace all")!;
      await vi.waitFor(() => expect(replaceAll.disabled).toBe(false)); // the find query's debounce
      replaceAll.click();
      expect(raws()).toEqual(["bar one", "two bar"]);
    } finally {
      dispose();
    }
  });

  it("Enter in the replace field replaces the active match only", async () => {
    loadSingle(page(NAME, [blk("a", "foo foo")]));
    const { root, dispose } = mount(() => <><main data-pane-id="main"><Block id="a" /></main><InPageFind /></>);
    try {
      openInPageFind();
      setInPageFindQuery("foo");
      setInPageReplaceOpen(true);
      await Promise.resolve();
      const replace = root.querySelector<HTMLInputElement>(".inpage-replace-input")!;
      typeInto(replace, "bar");
      replace.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
      expect(raws()).toEqual(["bar foo"]);
    } finally {
      dispose();
    }
  });
});

describe("GH #208 data safety: a block open in an editor", () => {
  it("replace-all keeps what was typed in the open editor, shows the result there, and undoes as one step", async () => {
    loadSingle(page(NAME, [blk("a", "foo alpha"), blk("b", "foo beta")]));
    startEditing("b", 0);
    const { root, dispose } = mount(() => (
      <>
        <Show when={pageByName(NAME)} keyed>{(p) => <For each={p.roots}>{(id) => <Block id={id} />}</For>}</Show>
        <InPageFind />
      </>
    ));
    try {
      const editor = maybeEditorIn(root)!;
      expect(editingId()).toBe("b");
      typeInto(editor, "foo beta typed");
      // Find takes focus: the editor stays open and commits what was typed.
      openInPageFind();
      editor.reportBlur();
      setInPageFindQuery("foo");
      expect(inPageFindMatches()).toHaveLength(2);

      setInPageReplaceText("bar");
      const { replaceAllInPageFindMatches } = await import("./inpageReplace");
      expect(replaceAllInPageFindMatches().replaced).toBe(2);
      expect(raws()).toEqual(["bar alpha", "bar beta typed"]);
      // The still-open editor shows the replaced text, and a later commit from
      // it (blur, more typing) cannot put the old text back.
      const live = maybeEditorIn(root)!;
      expect(live.value()).toBe("bar beta typed");
      closeInPageFind({ restoreFocus: false });
      live.reportBlur();
      expect(raws()).toEqual(["bar alpha", "bar beta typed"]);

      expect(undo()).toBe(true);
      expect(raws()).toEqual(["foo alpha", "foo beta typed"]);
    } finally {
      dispose();
    }
  });
});

it.each(["single", "all"].flatMap(action => [false, true].map(pending => ({ action, pending }))))(
  "Replace ($action) preserves the open parent's input with an expanded matching child, pending $pending", async ({ action, pending }) => {
  const parent = { ...blk("a", "foo parent"), children: [blk("b", "foo child")] };
  loadSingle(page(NAME, [parent]));
  startEditing("a", 0);
  const { root, dispose } = mount(() => (
    <main data-pane-id="main">
      <Block id="a" />
      <InPageFind />
    </main>
  ));
  try {
    const editor = maybeEditorIn(root)!;
    openInPageFind();
    typeInto(editor, "foo parent typed");
    editor.reportBlur();
    const suffix = pending ? " again" : "";
    if (pending) typeInto(editor, "foo parent typed again");
    setInPageFindQuery("foo");
    expect(inPageFindMatches().map(m => m.blockId)).toEqual(["a", "b"]);
    const { refreshInPageFindHighlights, findPub } = await import("./inpageFind");
    await refreshInPageFindHighlights();
    expect(findPub().active?.blockId).toBe("a");
    expect(root.querySelector("[data-block-id='a'] [data-block-id='b'] .block-content")?.textContent).toContain("foo child");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    if (action === "single") expect(replaceActiveInPageFindMatch("bar").replaced).toBe(1);
    else expect(replaceAllInPageFindMatches("bar").replaced).toBe(2);
    expect(maybeEditorIn(root)!.value()).toBe("bar parent typed" + suffix);
    closeInPageFind({ restoreFocus: false });
    maybeEditorIn(root)!.reportBlur();
    expect(doc.byId.a.raw).toBe("bar parent typed" + suffix);
    expect(doc.byId.b.raw).toBe(action === "single" ? "foo child" : "bar child");
    expect(undo()).toBe(true);
    expect(doc.byId.a.raw).toBe("foo parent typed" + suffix);
    expect(doc.byId.b.raw).toBe("foo child");
  } finally { dispose(); }
});

describe("F1: single Replace works without a data-rendered-block root (open editor & sheet-table title cell)", () => {
  it("replaces an active match in a block open in the editor (no rendered copy)", async () => {
    loadSingle(page(NAME, [blk("a", "foo parent"), blk("b", "foo sibling")]));
    startEditing("a", 0);
    const { root, dispose } = mount(() => (
      <main data-pane-id="main">
        <Block id="a" />
        <Block id="b" />
        <InPageFind />
      </main>
    ));
    try {
      expect(root.querySelector('[data-rendered-block="a"]')).toBeNull();
      openInPageFind();
      setInPageFindQuery("foo");
      const { refreshInPageFindHighlights } = await import("./inpageFind");
      const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("bar")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.a.raw).toBe("bar parent");
      expect(doc.byId.b.raw).toBe("foo sibling");
      expect(undo()).toBe(true);
      expect(doc.byId.a.raw).toBe("foo parent");
    } finally { dispose(); }
  });

  it("never writes another occurrence than the highlighted one when the read view draws a block ref differently (review db40c6974 F1)", async () => {
    const U = "6650f7a1-0000-4000-8000-000000000001";
    loadSingle(page(NAME, [blk("a", `[needle](((${U}))) and needle`), blk(U, "target")]));
    startEditing("a", 0);
    const { dispose } = mount(() => (
      <main data-pane-id="main">
        <Block id="a" />
        <InPageFind />
      </main>
    ));
    try {
      openInPageFind();
      setInPageFindQuery("needle");
      const { refreshInPageFindHighlights } = await import("./inpageFind");
      const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
      await refreshInPageFindHighlights();
      const outcome = replaceActiveInPageFindMatch("X");
      // Either the highlighted (first) occurrence is written, or nothing is.
      expect(doc.byId.a.raw).not.toBe(`[needle](((${U}))) and X`);
      if (outcome.replaced) expect(doc.byId.a.raw).toBe(`[X](((${U}))) and needle`);
      else expect(doc.byId.a.raw).toBe(`[needle](((${U}))) and needle`);
    } finally { dispose(); }
  });

  it.each([
    ["TODO foo bar", "TODO X bar"],
    ["foo [[p]] foo", "X [[p]] foo"],
    ["foo\nkey:: v", "X\nkey:: v"],
    ["needle $needle$ needle", "X $needle$ needle"],
  ])("still writes the highlighted occurrence of an ordinary block open in the editor: %j (check-wrender2-locator F1)", async (raw, after) => {
    const q = raw.startsWith("needle") ? "needle" : "foo";
    loadSingle(page(NAME, [blk("a", raw)]));
    startEditing("a", 0);
    const { dispose } = mount(() => (
      <main data-pane-id="main">
        <Block id="a" />
        <InPageFind />
      </main>
    ));
    try {
      openInPageFind();
      setInPageFindQuery(q);
      const { refreshInPageFindHighlights } = await import("./inpageFind");
      const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.a.raw).toBe(after);
    } finally { dispose(); }
  });

  it("replaces an active match in a sheet-table title cell (TitleBody/AstBody has no data-rendered-block)", async () => {
    const tbl = { ...blk("tbl", "Table\ntine.view:: table"), properties: [["tine.view", "table"]] as [string, string][], children: [blk("row1", "foo parent")] };
    loadSingle(page(NAME, [tbl]));
    const { root, dispose } = mount(() => (
      <main data-pane-id="main">
        <Block id="tbl" />
        <InPageFind />
      </main>
    ));
    try {
      const cell = root.querySelector('.sheet-cell.sheet-title-cell[data-block-id="row1"]');
      expect(cell).not.toBeNull();
      expect(cell!.querySelector('[data-rendered-block]')).toBeNull();
      openInPageFind();
      setInPageFindQuery("foo");
      const { refreshInPageFindHighlights } = await import("./inpageFind");
      const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("bar")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.row1.raw).toBe("bar parent");
      expect(undo()).toBe(true);
      expect(doc.byId.row1.raw).toBe("foo parent");
    } finally { dispose(); }
  });

  it("replaces an active match in a render-error fallback or mixed-code fragment without data-rendered-block", async () => {
    loadSingle(page(NAME, [blk("a", "foo fallback"), blk("b", "before foo\n```js\nconst x = 1;\n```\nafter foo")]));
    const { root, dispose } = mount(() => (
      <main data-pane-id="main">
        <div class="ls-block" data-block-id="a"><pre class="block-content block-render-raw">foo fallback</pre></div>
        <div class="ls-block" data-block-id="b"><div data-code-fragment="" class="block-content mixed-code-before">before foo</div></div>
      </main>
    ));
    try {
      expect(root.querySelector('[data-rendered-block]')).toBeNull();
      openInPageFind();
      setInPageFindQuery("foo");
      const { refreshInPageFindHighlights, activateInPageFindIndex } = await import("./inpageFind");
      const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("bar")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.a.raw).toBe("bar fallback");
      activateInPageFindIndex(0);
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("bar")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.b.raw).toBe("before bar\n```js\nconst x = 1;\n```\nafter foo");
    } finally { dispose(); }
  });
});
