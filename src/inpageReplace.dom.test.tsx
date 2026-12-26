import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { maybeEditorIn, type EditorDriver } from "./tests/editorDriver";
// GH #208 / #338: the find panel's replace row, its keyboard-free door (the page
// header's "⋯" menu), and replace-all over a block that is open in an editor.
// UI-INPAGE-FIND-REPLACE-208, UI-INPAGE-FIND-MOBILE-ENTRY-338.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
// The keyboard-free page-menu entry belongs to a touch-first device (D-20261018-W1).
vi.mock("./inputCapability", async (original) => ({ ...(await original<typeof import("./inputCapability")>()), touchPrimary: () => true }));
import { For, Show } from "solid-js";
import { loadSingle } from "./document/workingSet";
import { loadedPage, resetStore, undo } from "./document";
import { doc, setDoc } from "./document/model";
import { editingId, startEditing } from "./document/editorController";
import { closeInPageFind, inPageFindMatches, openInPageFind, setInPageFindQuery } from "./inpageFind";
import { setInPageReplaceOpen, setInPageReplaceText } from "./inpageReplace";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { closeContextMenu, openPageContextMenu } from "./ui";
import { setToasts } from "./toasts";
import type { PaneSnapshot } from "./navigation/router";
import { Block } from "./render/BlockView";
import { ContextMenu } from "./actions/ContextMenu";
import { InPageFind } from "./references/view/InPageFind";
import { blk, installBlockEditorLifecycle, mount, page } from "./tests/blockEditorTestkit";

installBlockEditorLifecycle();

const NAME = "Notes";
const pageSnapshot = (name: string): PaneSnapshot => ({ tabs: [{ history: [{ kind: "page", name, pageKind: "page" }], pos: 0, pinned: false }], activeIndex: 0 });
const journalsSnapshot = (): PaneSnapshot => ({ tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }], activeIndex: 0 });
const raws = () => loadedPage(NAME)!.roots.map((id) => doc.byId[id].raw);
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
    const { root, dispose } = mount(() => <InPageFind />);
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
        <Show when={loadedPage(NAME)} keyed>{(p) => <For each={p.roots}>{(id) => <Block id={id} />}</For>}</Show>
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
      <div class="ls-block" data-block-id="a"><div class="block-content">{doc.byId.a?.raw}</div></div>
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

describe("one-producer highlight and replace agreement across Read, Edit, and SheetTitle", () => {
  it("writes drawn content constructs on their highlighted occurrence while refusing inline math across Read, Edit, and SheetTitle", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { AstBody } = await import("./render/body");
    const { endEdit } = await import("./document/editorController");

    const refId = "6501f00a-0000-4000-8000-000000000001";
    const cases: { name: string; raw: string; format?: "md" | "org"; query: string; k: number; singleExpected?: string; allExpected: string; allReplaced: number; allSkipped: number; selector?: string }[] = [
      { name: "image alt", raw: "see ![image.png](../assets/image_1700000000000_0.png) image", query: "image", k: 0, singleExpected: "see ![X.png](../assets/image_1700000000000_0.png) image", allExpected: "see ![X.png](../assets/image_1700000000000_0.png) X", allReplaced: 2, allSkipped: 0, selector: ".inline-image-missing, .inline-image-unavailable" },
      { name: "labeled block-ref", raw: `[needle](((${refId}))) and needle`, query: "needle", k: 0, singleExpected: `[X](((${refId}))) and needle`, allExpected: `[X](((${refId}))) and X`, allReplaced: 2, allSkipped: 0, selector: ".block-ref" },
      { name: "inline math", raw: "needle $needle$ needle", query: "needle", k: 1, allExpected: "X $needle$ X", allReplaced: 2, allSkipped: 1, selector: ".math" },
      { name: "fenced code", raw: "foo\n```js\nfoo\n```\nfoo", query: "foo", k: 1, singleExpected: "foo\n```js\nX\n```\nfoo", allExpected: "X\n```js\nX\n```\nX", allReplaced: 3, allSkipped: 0, selector: "code" },
      { name: "md property value", raw: "needle\nkey:: needle", query: "needle", k: 1, singleExpected: "needle\nkey:: X", allExpected: "X\nkey:: X", allReplaced: 2, allSkipped: 0, selector: ".prop-value" },
      { name: "org property value", raw: "body needle\n:PROPERTIES:\n:note: needle\n:END:", format: "org", query: "needle", k: 1, singleExpected: "body needle\n:PROPERTIES:\n:note: X\n:END:", allExpected: "body X\n:PROPERTIES:\n:note: X\n:END:", allReplaced: 2, allSkipped: 0, selector: ".prop-value" },
    ];
    try {
      for (const mode of ["read", "edit", "title"] as const) {
        for (const c of cases) {
          registry.clear();
          resetStore();
          const fmt = c.format ?? "md";
          loadSingle({ ...page(NAME, [blk("a", c.raw)]), format: fmt });
          const { dispose } = mount(() => mode === "title" ? (
            <main data-pane-id="main">
              <div class="sheet-cell sheet-title-cell" data-block-id="a">
                <div class="sheet-cell-body"><span class="sheet-title-body"><AstBody raw={doc.byId.a.raw} blockId="a" format={fmt} /></span></div>
              </div>
            </main>
          ) : (
            <main data-pane-id="main"><Block id="a" /></main>
          ));
          try {
            if (mode === "edit") startEditing("a", 0);
            openInPageFind();
            setInPageFindQuery(c.query);
            activateInPageFindIndex(c.k);
            await frame();
            await refreshInPageFindHighlights();
            const activeRange = registry.get("tine-find-active")?.[0];
            if (mode === "read" || (mode === "title" && !c.name.includes("property"))) {
              expect(activeRange?.toString(), `${c.name} (${mode})`).toBe(c.query);
              if (c.selector) expect(activeRange!.startContainer.parentElement?.closest(c.selector), `${c.name} (${mode})`).not.toBeNull();
            } else if (mode === "title") {
              // SheetTitle's AstBody omits property chips (columns hold them), so k=1 never shifts onto body prose.
              expect(activeRange, `${c.name} (${mode})`).toBeUndefined();
            }
            if (c.singleExpected) {
              expect(replaceActiveInPageFindMatch("X"), `${c.name} single (${mode})`).toEqual({ replaced: 1, skipped: 0 });
              expect(doc.byId.a.raw, `${c.name} single (${mode})`).toBe(c.singleExpected);
              expect(undo()).toBe(true);
              expect(doc.byId.a.raw).toBe(c.raw);
              await frame();
              await refreshInPageFindHighlights();
            } else {
              // Non-writable constructs (e.g. inline math) refuse single Replace.
              expect(replaceActiveInPageFindMatch("X"), `${c.name} single (${mode})`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
              expect(doc.byId.a.raw, `${c.name} single (${mode})`).toBe(c.raw);
            }
            // Replace All writes content constructs and skips inline math.
            const allOut = replaceAllInPageFindMatches("X");
            expect({ replaced: allOut.replaced, skipped: allOut.skipped }, `${c.name} all (${mode})`).toEqual({ replaced: c.allReplaced, skipped: c.allSkipped });
            expect(doc.byId.a.raw, `${c.name} all (${mode})`).toBe(c.allExpected);
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }

      // Cloze stays unhighlighted/non-writable while trailing plain writes cleanly, and angle autolink URL stays untouched (R1).
      registry.clear();
      resetStore();
      loadSingle(page(NAME, [
        blk("a", "foo {{cloze foo}} foo"),
        blk("b", "go <https://a.com> https"),
      ]));
      const { dispose } = mount(() => <main data-pane-id="main"><Block id="a" /><Block id="b" /></main>);
      try {
        openInPageFind();
        setInPageFindQuery("foo");
        activateInPageFindIndex(1);
        await frame();
        await refreshInPageFindHighlights();
        expect(registry.get("tine-find-active")).toBeUndefined();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
        expect(doc.byId.a.raw).toBe("foo {{cloze foo}} foo");
        await frame();
        await refreshInPageFindHighlights();
        expect(registry.get("tine-find-active")?.[0]?.toString()).toBe("foo");
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("foo {{cloze foo}} X");
        setInPageFindQuery("https");
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 1, skipped: 1 });
        expect(doc.byId.b.raw).toBe("go <https://a.com> X");
      } finally {
        dispose();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });
});

describe("inline math, legacy property rows, and span-backed fenced code single Replace", () => {
  function domOffsetIn(range: Range, root: HTMLElement): number {
    const pre = root.ownerDocument.createRange();
    pre.selectNodeContents(root);
    pre.setEnd(range.startContainer, range.startOffset);
    return pre.toString().length;
  }

  async function mountAndFind(raw: string, query: string, mode: "read" | "edit" | "title", format: "md" | "org" = "md") {
    const { AstBody } = await import("./render/body");
    const { facetsOf } = await import("./text/facets");
    resetStore();
    // Loaded DTO facets are authoritative: supply the parsed properties a real host sends.
    loadSingle({ ...page(NAME, [{ ...blk("a", raw), properties: facetsOf(raw, format).properties }]), format });
    const mounted = mount(() => mode === "title" ? (
      <main data-pane-id="main">
        <div class="sheet-cell sheet-title-cell" data-block-id="a">
          <div class="sheet-cell-body"><span class="sheet-title-body"><AstBody raw={doc.byId.a.raw} blockId="a" format={format} /></span></div>
        </div>
      </main>
    ) : (
      <main data-pane-id="main"><Block id="a" /></main>
    ));
    if (mode === "edit") startEditing("a", 0);
    openInPageFind();
    setInPageFindQuery(query);
    await frame();
    return mounted;
  }

  it.each(["read", "edit"] as const)("skips inline math LaTeX on Replace All and single Replace (%s)", async mode => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const raw = "needle $\\needle{x}$";
    try {
      const { dispose } = await mountAndFind(raw, "needle", mode);
      try {
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 1, skipped: 1 });
        expect(doc.byId.a.raw).toBe("X $\\needle{x}$");
      } finally {
        endEdit("blur");
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        dispose();
      }
      const { dispose: disposeSingle } = await mountAndFind(raw, "needle", mode);
      try {
        activateInPageFindIndex(1);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
        expect(doc.byId.a.raw).toBe(raw);
        activateInPageFindIndex(0);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("X $\\needle{x}$");
      } finally {
        endEdit("blur");
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        disposeSingle();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it.each(["read", "edit", "title"] as const)("quoted property value replaces on single Replace and Replace All (%s)", async mode => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const raw = 'key:: "needle, x"';
    try {
      const { dispose } = await mountAndFind(raw, "needle", mode);
      try {
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe('key:: "X, x"');
        expect(undo()).toBe(true);
        expect(doc.byId.a.raw).toBe(raw);
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe('key:: "X, x"');
      } finally {
        endEdit("blur");
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        dispose();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("property rows and body text each highlight and write their own occurrence by offset", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const raw = "key:: needle\nbody needle";
    try {
      const first = await mountAndFind(raw, "needle", "read");
      try {
        const content = first.root.querySelector<HTMLElement>(".block-content")!;
        expect(inPageFindMatches()).toHaveLength(2);
        activateInPageFindIndex(0);
        await frame();
        await refreshInPageFindHighlights();
        const r0 = registry.get("tine-find-active")?.[0];
        expect(r0).toBeDefined();
        expect(r0!.startContainer.parentElement?.closest(".prop-value")).not.toBeNull();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("key:: X\nbody needle");
        expect(undo()).toBe(true);
        expect(doc.byId.a.raw).toBe(raw);

        activateInPageFindIndex(1);
        await frame();
        await refreshInPageFindHighlights();
        const r1 = registry.get("tine-find-active")?.[0];
        expect(r1).toBeDefined();
        expect(domOffsetIn(r1!, content)).toBe(content.textContent!.indexOf("body needle") + "body ".length);
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("key:: needle\nbody X");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        first.dispose();
      }
      const second = await mountAndFind(raw, "needle", "read");
      try {
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 2, skipped: 0 });
        expect(doc.byId.a.raw).toBe("key:: X\nbody X");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        second.dispose();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("single Replace writes every proven H1 input class across Read, Edit, and SheetTitle and refuses where proof fails", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const refId = "6501f00a-0000-4000-8000-000000000001";

    const writableClasses: {
      name: string; raw: string; format?: "md" | "org"; query: string; k: number;
      expected: string; selector: string; inTitle?: boolean;
    }[] = [
      { name: "md property", raw: "needle\nkey:: needle", query: "needle", k: 1, expected: "needle\nkey:: X", selector: ".prop-value" },
      { name: "case-folded key", raw: "Key:: Needle", query: "needle", k: 0, expected: "Key:: X", selector: ".prop-value" },
      { name: "quoted md property", raw: 'key:: "needle, x"', query: "needle", k: 0, expected: 'key:: "X, x"', selector: ".prop-value" },
      { name: "org property drawer", raw: "body needle\n:PROPERTIES:\n:note: needle\n:END:", format: "org", query: "needle", k: 1, expected: "body needle\n:PROPERTIES:\n:note: X\n:END:", selector: ".prop-value" },
      { name: "quoted org property", raw: ':PROPERTIES:\n:note: "needle, x"\n:END:', format: "org", query: "needle", k: 0, expected: ':PROPERTIES:\n:note: "X, x"\n:END:', selector: ".prop-value" },
      { name: "page pre-block title", raw: "title:: needle\nalias:: needle", query: "needle", k: 0, expected: "title:: X\nalias:: needle", selector: ".prop-value" },
      { name: "list-item property", raw: "- item\n  key:: needle", query: "needle", k: 0, expected: "- item\n  key:: X", selector: ".prop-value" },
      { name: "nested list-item property", raw: "intro\n- item\n  key:: needle", query: "needle", k: 0, expected: "intro\n- item\n  key:: X", selector: ".prop-value" },
      { name: "crlf md property", raw: "body\r\nkey:: needle", query: "needle", k: 0, expected: "body\r\nkey:: X", selector: ".prop-value" },
      { name: "crlf org property", raw: "body\r\n:PROPERTIES:\r\n:note: needle\r\n:END:", format: "org", query: "needle", k: 0, expected: "body\r\n:PROPERTIES:\r\n:note: X\r\n:END:", selector: ".prop-value" },
      { name: "drawn image alt", raw: "see ![image.png](../assets/image_1700000000000_0.png) image", query: "image", k: 0, expected: "see ![X.png](../assets/image_1700000000000_0.png) image", selector: ".inline-image-missing, .inline-image-unavailable", inTitle: true },
      { name: "labeled block-ref", raw: `[needle](((${refId}))) and needle`, query: "needle", k: 0, expected: `[X](((${refId}))) and needle`, selector: ".block-ref", inTitle: true },
      { name: "calc body first hit", raw: "before 1\n```calc\n1 + 1\n```\nafter 1", query: "1", k: 1, expected: "before 1\n```calc\nX + 1\n```\nafter 1", selector: ".calc-in", inTitle: true },
      { name: "calc body second hit", raw: "before 1\n```calc\n1 + 1\n```\nafter 1", query: "1", k: 2, expected: "before 1\n```calc\n1 + X\n```\nafter 1", selector: ".calc-in", inTitle: true },
    ];

    const refusedClasses: { name: string; raw: string; query: string; k: number; modes: readonly ("read" | "edit" | "title")[] }[] = [
      { name: "loaded external image alt", raw: "![needle](https://example.com/a.png) needle", query: "needle", k: 0, modes: ["read", "title"] },
      { name: "page pre-block alias", raw: "title:: needle\nalias:: needle", query: "needle", k: 1, modes: ["read", "edit", "title"] },
    ];

    try {
      for (const mode of ["read", "edit", "title"] as const) {
        for (const c of writableClasses) {
          registry.clear();
          const { dispose } = await mountAndFind(c.raw, c.query, mode, c.format ?? "md");
          try {
            activateInPageFindIndex(c.k);
            await frame();
            await refreshInPageFindHighlights();
            const activeRange = registry.get("tine-find-active")?.[0];
            if (mode === "read" || (mode === "title" && c.inTitle)) {
              expect(activeRange?.toString().toLowerCase(), `${c.name} (${mode}) highlight`).toBe(c.query.toLowerCase());
              expect(activeRange!.startContainer.parentElement?.closest(c.selector), `${c.name} (${mode}) selector`).not.toBeNull();
            }
            expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode}) single`).toEqual({ replaced: 1, skipped: 0 });
            expect(doc.byId.a.raw, `${c.name} (${mode}) raw`).toBe(c.expected);
            expect(undo(), `${c.name} (${mode}) undo`).toBe(true);
            expect(doc.byId.a.raw, `${c.name} (${mode}) restored`).toBe(c.raw);
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }

      for (const c of refusedClasses) {
        for (const mode of c.modes) {
          registry.clear();
          const { dispose } = await mountAndFind(c.raw, c.query, mode);
          try {
            activateInPageFindIndex(c.k);
            await frame();
            await refreshInPageFindHighlights();
            expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode}) refused`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
            expect(doc.byId.a.raw, `${c.name} (${mode}) unchanged`).toBe(c.raw);
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("property values skip references, tags, and undrawn duplicate rows across Read, Edit, SheetTitle, and non-span-backed roots", async () => {
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");

    const dupCases = [
      { name: "duplicate keys", raw: "body\na:: needle\na:: x\nb:: needle", count: 1, expected: "body\na:: needle\na:: x\nb:: X" },
      { name: "identical duplicate keys", raw: "body\na:: needle\na:: needle", count: 1, expected: "body\na:: needle\na:: X" },
      { name: "case-folded duplicate keys", raw: "body\nKey:: needle\nkey:: x", count: 0, expected: "body\nKey:: needle\nkey:: x" },
    ];
    dupCases.push({ name: "link target in property value", raw: "body\nkey:: [x](https://needle.com) needle", count: 1, expected: "body\nkey:: [x](https://needle.com) X" });
    const refCases = [
      { name: "page link in property value", raw: "body\nkey:: [[needle]], needle", expected: "body\nkey:: [[needle]], X" },
      { name: "tag in property value", raw: "body\nkey:: #needle needle", expected: "body\nkey:: #needle X" },
      { name: "standalone page link property", raw: "key:: [[needle]], needle", expected: "key:: [[needle]], X" },
      { name: "standalone tag property", raw: "key:: #needle needle", expected: "key:: #needle X" },
    ];
    for (const mode of ["read", "edit", "title"] as const) {
      for (const c of dupCases) {
        const { dispose } = await mountAndFind(c.raw, "needle", mode);
        try {
          expect(inPageFindMatches(), `${c.name} (${mode}) count`).toHaveLength(c.count);
          if (c.count > 0) {
            activateInPageFindIndex(0);
            await frame();
            await refreshInPageFindHighlights();
            expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode})`).toEqual({ replaced: 1, skipped: 0 });
          }
          expect(doc.byId.a.raw, `${c.name} (${mode}) raw`).toBe(c.expected);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
      for (const c of refCases) {
        const { dispose } = await mountAndFind(c.raw, "needle", mode);
        try {
          activateInPageFindIndex(0);
          await frame();
          await refreshInPageFindHighlights();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} ref (${mode})`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
          expect(doc.byId.a.raw, `${c.name} ref unchanged (${mode})`).toBe(c.raw);
          activateInPageFindIndex(1);
          await frame();
          await refreshInPageFindHighlights();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} plain (${mode})`).toEqual({ replaced: 1, skipped: 0 });
          expect(doc.byId.a.raw, `${c.name} plain raw (${mode})`).toBe(c.expected);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    }

    // Non-span-backed roots (raw/deferred/unmounted) also match develop for visible property values.
    for (const kind of ["raw", "unmounted"] as const) {
      resetStore();
      loadSingle(page(NAME, [blk("a", "needle\nkey:: needle")]));
      const mounted = kind === "raw"
        ? mount(() => <main data-pane-id="main"><div class="ls-block" data-block-id="a"><div class="block-content"><span class="block-render-raw">needle{"\n"}key:: needle</span></div></div></main>)
        : null;
      try {
        openInPageFind();
        setInPageFindQuery("needle");
        activateInPageFindIndex(1);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X"), `plain property (${kind})`).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw, `plain property (${kind}) raw`).toBe("needle\nkey:: X");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        mounted?.dispose();
      }
    }
  });

  it.each(["read", "title"] as const)("fenced block (%s): omits code label and writes each highlighted code-body match on single Replace (F4)", async mode => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const raw = "x\n```js\nvar js\nvar js\n```\nplain js";
    try {
      const first = await mountAndFind(raw, "js", mode);
      try {
        const content = first.root.querySelector<HTMLElement>(mode === "title" ? ".sheet-cell-body" : ".block-content")!;
        expect(inPageFindMatches()).toHaveLength(3);
        const liveCode = () => content.querySelector<HTMLElement>("code")!;

        activateInPageFindIndex(0);
        await frame();
        await refreshInPageFindHighlights();
        const r0 = registry.get("tine-find-active")?.[0];
        expect(r0).toBeDefined();
        expect(liveCode().contains(r0!.startContainer)).toBe(true);
        const off0 = domOffsetIn(r0!, liveCode());
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("x\n```js\nvar X\nvar js\n```\nplain js");
        expect(undo()).toBe(true);
        await frame();

        activateInPageFindIndex(1);
        await frame();
        await refreshInPageFindHighlights();
        const r1 = registry.get("tine-find-active")?.[0];
        expect(r1).toBeDefined();
        expect(liveCode().contains(r1!.startContainer)).toBe(true);
        expect(domOffsetIn(r1!, liveCode())).toBeGreaterThan(off0);
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("x\n```js\nvar js\nvar X\n```\nplain js");
        expect(undo()).toBe(true);
        await frame();

        activateInPageFindIndex(2);
        await frame();
        await refreshInPageFindHighlights();
        const r2 = registry.get("tine-find-active")?.[0];
        expect(r2).toBeDefined();
        expect(domOffsetIn(r2!, content)).toBe(content.textContent!.lastIndexOf("js"));
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("x\n```js\nvar js\nvar js\n```\nplain X");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        first.dispose();
      }
      const allMount = await mountAndFind(raw, "js", mode);
      try {
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 3, skipped: 0 });
        expect(doc.byId.a.raw).toBe("x\n```js\nvar X\nvar X\n```\nplain X");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        allMount.dispose();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("writes callout titles, hiccup strings, raw/inline HTML, footnote refs, Org targets, and emails when drawn text proves out, and refuses when proof fails (Round 6 F1)", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");

    const cases: { name: string; raw: string; format?: "md" | "org"; query: string; expected: string; selector?: string; markup?: true }[] = [
      { name: "callout note title", raw: "> [!NOTE] needle title\n> body", query: "needle", expected: "> [!NOTE] X title\n> body", selector: ".callout-title" },
      { name: "callout tip title", raw: "> [!TIP] Remember needle", query: "needle", expected: "> [!TIP] Remember X", selector: ".callout-title" },
      { name: "callout escaped title", raw: "> [!NOTE] a\\*b\n> body", query: "*", expected: "> [!NOTE] a\\Xb\n> body", selector: ".callout-title" },
      { name: "inline hiccup", raw: 'a [:div "needle"] b', query: "needle", expected: 'a [:div "X"] b', selector: ".raw-html", markup: true },
      { name: "block hiccup", raw: 'text\n[:div "needle"]', query: "needle", expected: 'text\n[:div "X"]', selector: ".raw-html", markup: true },
      { name: "table cell hiccup", raw: '| a |\n|---|\n| [:b "needle"] |', query: "needle", expected: '| a |\n|---|\n| [:b "X"] |', selector: ".raw-html", markup: true },
      { name: "raw html block", raw: "text\n<div>needle</div>", query: "needle", expected: "text\n<div>X</div>", selector: ".raw-html", markup: true },
      { name: "raw html block followed by text", raw: "text\n<div>needle</div>\nafter", query: "needle", expected: "text\n<div>X</div>\nafter", selector: ".raw-html", markup: true },
      { name: "raw html tag spelled like its text", raw: "text\n<div>div</div>", query: "div", expected: "text\n<div>X</div>", selector: ".raw-html", markup: true },
      { name: "inline html", raw: "a <b>needle</b> b", query: "needle", expected: "a <b>X</b> b", selector: ".raw-html", markup: true },
      { name: "org target", raw: "a <<needle>> b", format: "org", query: "needle", expected: "a <<X>> b", selector: ".org-target" },
      { name: "email autolink", raw: "mail <needle@x.com>", query: "needle", expected: "mail <X@x.com>", selector: "a.external-link" },
    ];

    const refused: { name: string; raw: string; query: string }[] = [
      { name: "hiccup tag collision refused on single Replace", raw: 'a [:div "div"] b', query: "div" },
      { name: "entity-decoded html shift refused on single Replace", raw: "a <b>n&#101;edle needle</b> b", query: "needle" },
    ];

    try {
      for (const mode of ["read", "edit", "title"] as const) {
        for (const c of cases) {
          registry.clear();
          const { dispose } = await mountAndFind(c.raw, c.query, mode, c.format ?? "md");
          try {
            activateInPageFindIndex(0);
            await frame();
            await refreshInPageFindHighlights();
            if (mode !== "edit" && c.selector) {
              const r = registry.get("tine-find-active")?.[0];
              expect(r?.toString(), `${c.name} (${mode}) highlight`).toBe(c.query);
              expect(r!.startContainer.parentElement?.closest(c.selector), `${c.name} (${mode}) selector`).not.toBeNull();
            }
            if (c.markup && mode === "edit") {
              expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode}) single`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
              expect(doc.byId.a.raw, `${c.name} (${mode}) single raw`).toBe(c.raw);
            } else {
              expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode}) single`).toEqual({ replaced: 1, skipped: 0 });
              expect(doc.byId.a.raw, `${c.name} (${mode}) single raw`).toBe(c.expected);
              expect(undo(), `${c.name} (${mode}) undo`).toBe(true);
              expect(doc.byId.a.raw, `${c.name} (${mode}) restored`).toBe(c.raw);
            }
            if (mode === "read") {
              if (c.markup) {
                expect(replaceAllInPageFindMatches("X"), `${c.name} all`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
                expect(doc.byId.a.raw, `${c.name} all raw`).toBe(c.raw);
              } else {
                expect(replaceAllInPageFindMatches("X"), `${c.name} all`).toEqual({ replaced: 1, skipped: 0 });
                expect(doc.byId.a.raw, `${c.name} all raw`).toBe(c.expected);
              }
            }
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }
      for (const c of refused) {
        registry.clear();
        const { dispose } = await mountAndFind(c.raw, c.query, "read");
        try {
          activateInPageFindIndex(0);
          await frame();
          await refreshInPageFindHighlights();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} refused`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
          expect(doc.byId.a.raw, `${c.name} unchanged`).toBe(c.raw);
        } finally {
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("shares one case-sensitive calc-block decision across renderer and producer (```Calc and #+BEGIN_SRC CALC, Round 6 F2)", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");

    const cases: { name: string; raw: string; format: "md" | "org"; query: string; mode: "read" | "title"; expected: string }[] = [
      { name: "md ```Calc Read", raw: "```Calc\n1 + 1\n```", format: "md", query: "1", mode: "read", expected: "```Calc\nX + 1\n```" },
      { name: "md ```Calc Title", raw: "x\n```Calc\na calc b\n```", format: "md", query: "calc", mode: "title", expected: "x\n```Calc\na X b\n```" },
      { name: "org BEGIN_SRC CALC Read", raw: "#+BEGIN_SRC CALC\n1 + 1\n#+END_SRC", format: "org", query: "1", mode: "read", expected: "#+BEGIN_SRC CALC\nX + 1\n#+END_SRC" },
    ];

    try {
      for (const c of cases) {
        registry.clear();
        const { root, dispose } = await mountAndFind(c.raw, c.query, c.mode, c.format);
        try {
          expect(root.querySelector(".calc-block"), `${c.name} renders CodeBlock`).toBeNull();
          const code = root.querySelector<HTMLElement>("pre.code-block code")!;
          expect(code, `${c.name} has code element`).not.toBeNull();
          activateInPageFindIndex(0);
          await frame();
          await refreshInPageFindHighlights();
          const r = registry.get("tine-find-active")?.[0];
          expect(r, `${c.name} highlight`).toBeDefined();
          expect(code.contains(r!.startContainer), `${c.name} highlights inside <code>`).toBe(true);
          expect(r!.startContainer.parentElement?.closest(".code-language"), `${c.name} skips .code-language`).toBeNull();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} single`).toEqual({ replaced: 1, skipped: 0 });
          expect(doc.byId.a.raw, `${c.name} raw`).toBe(c.expected);
        } finally {
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("changes a footnote name only by Replace All, which moves reference and definition together, across Read, Edit, and SheetTitle (Round 7 F1)", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");

    const cases: {
      name: string; raw: string; format: "md" | "org"; query: string; replacement: string;
      allExpected: string; singleSteps: { k: number; expected: string | null; inDefSup?: boolean }[];
    }[] = [
      {
        name: "md ref + def + body",
        raw: "a [^needle] b\n\n[^needle]: c needle",
        format: "md", query: "needle", replacement: "XX",
        allExpected: "a [^XX] b\n\n[^XX]: c XX",
        singleSteps: [
          { k: 0, expected: null },
          { k: 1, expected: null, inDefSup: true },
          { k: 2, expected: "a [^needle] b\n\n[^needle]: c XX" },
        ],
      },
      {
        name: "org ref + def + body",
        raw: "a [fn:needle] b\n\n[fn:needle] c needle",
        format: "org", query: "needle", replacement: "XX",
        allExpected: "a [fn:XX] b\n\n[fn:XX] c XX",
        singleSteps: [
          { k: 0, expected: null },
          { k: 1, expected: null, inDefSup: true },
          { k: 2, expected: "a [fn:needle] b\n\n[fn:needle] c XX" },
        ],
      },
      {
        name: "org fn-prefix name collision",
        raw: "a [fn:fn] b\n\n[fn:fn] c fn",
        format: "org", query: "fn", replacement: "XX",
        allExpected: "a [fn:XX] b\n\n[fn:XX] c XX",
        singleSteps: [
          { k: 0, expected: null },
          { k: 1, expected: null, inDefSup: true },
          { k: 2, expected: "a [fn:fn] b\n\n[fn:fn] c XX" },
        ],
      },
      {
        name: "md def containing inline ref with same name",
        raw: "[^needle]: see [^needle] and needle",
        format: "md", query: "needle", replacement: "XX",
        allExpected: "[^XX]: see [^XX] and XX",
        singleSteps: [
          { k: 0, expected: null, inDefSup: true },
          { k: 1, expected: null },
          { k: 2, expected: "[^needle]: see [^needle] and XX" },
        ],
      },
      {
        name: "md indented def + non-ASCII name",
        raw: "a [^čneedle] b\n\n  [^čneedle]: c čneedle",
        format: "md", query: "čneedle", replacement: "XX",
        allExpected: "a [^XX] b\n\n  [^XX]: c XX",
        singleSteps: [
          { k: 1, expected: null, inDefSup: true },
        ],
      },
      {
        name: "md repeated substring in footnote name",
        raw: "a [^foofoo] b\n\n[^foofoo]: c foo",
        format: "md", query: "foo", replacement: "X",
        allExpected: "a [^XX] b\n\n[^XX]: c X",
        singleSteps: [
          { k: 2, expected: null, inDefSup: true },
          { k: 3, expected: null, inDefSup: true },
        ],
      },
    ];

    try {
      for (const mode of ["read", "edit", "title"] as const) {
        for (const c of cases) {
          registry.clear();
          const { dispose } = await mountAndFind(c.raw, c.query, mode, c.format);
          try {
            for (const step of c.singleSteps) {
              activateInPageFindIndex(step.k);
              await frame();
              await refreshInPageFindHighlights();
              if (mode !== "edit" && step.inDefSup) {
                const r = registry.get("tine-find-active")?.[0];
                expect(r?.toString(), `${c.name} k=${step.k} (${mode}) highlight`).toBe(c.query);
                expect(r!.startContainer.parentElement?.closest(".footnote-def > .footnote-ref:first-child"), `${c.name} k=${step.k} (${mode}) def sup`).not.toBeNull();
              }
              const out = replaceActiveInPageFindMatch(c.replacement);
              if (step.expected === null) {
                expect(out, `${c.name} k=${step.k} (${mode}) single`).toEqual({ replaced: 0, skipped: 1, refused: "all-only" });
                expect(doc.byId.a.raw).toBe(c.raw);
                continue;
              }
              expect(out, `${c.name} k=${step.k} (${mode}) single`).toEqual({ replaced: 1, skipped: 0 });
              expect(doc.byId.a.raw, `${c.name} k=${step.k} (${mode}) single raw`).toBe(step.expected);
              expect(undo(), `${c.name} k=${step.k} (${mode}) undo`).toBe(true);
              expect(doc.byId.a.raw, `${c.name} k=${step.k} (${mode}) restored`).toBe(c.raw);
            }
            if (mode === "read") {
              const total = inPageFindMatches().length;
              expect(replaceAllInPageFindMatches(c.replacement), `${c.name} all`).toEqual({ replaced: total, skipped: 0 });
              expect(doc.byId.a.raw, `${c.name} all raw`).toBe(c.allExpected);
            }
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }

      // Brackets around footnote ref/def names remain non-writable syntax.
      const { dispose } = await mountAndFind("a [^needle] b\n\n[^needle]: c needle", "[needle]", "read", "md");
      try {
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("XX")).toEqual({ replaced: 0, skipped: 2, refused: "unprovable" });
        expect(doc.byId.a.raw).toBe("a [^needle] b\n\n[^needle]: c needle");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        dispose();
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("highlights and replaces flattened PDF link labels across Read, Edit, and SheetTitle without breaking fallback labels", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const cases: { name: string; raw: string; format: "md" | "org"; query: string; k: number; single: string; all: string }[] = [
      { name: "bold pdf asset", raw: "[**needle**](a.pdf)", format: "md", query: "needle", k: 0, single: "[**X**](a.pdf)", all: "[**X**](a.pdf)" },
      { name: "surrounded pdf asset", raw: "foo [label foo](../assets/doc.pdf) foo", format: "md", query: "foo", k: 1, single: "foo [label X](../assets/doc.pdf) foo", all: "X [label X](../assets/doc.pdf) X" },
      { name: "multi-hit pdf asset", raw: "[foo **foo**](a.pdf)", format: "md", query: "foo", k: 1, single: "[foo **X**](a.pdf)", all: "[X **X**](a.pdf)" },
      { name: "org external pdf", raw: "see [[file:///tmp/a.pdf][needle]] end", format: "org", query: "needle", k: 0, single: "see [[file:///tmp/a.pdf][X]] end", all: "see [[file:///tmp/a.pdf][X]] end" },
      { name: "inline code before plain in pdf label", raw: "[`needle` needle](a.pdf)", format: "md", query: "needle", k: 1, single: "[`needle` X](a.pdf)", all: "[`X` X](a.pdf)" },
    ];
    try {
      for (const mode of ["read", "edit", "title"] as const) {
        for (const c of cases) {
          registry.clear();
          const { dispose } = await mountAndFind(c.raw, c.query, mode, c.format);
          try {
            activateInPageFindIndex(c.k);
            await frame();
            await refreshInPageFindHighlights();
            if (mode !== "edit") {
              const r = registry.get("tine-find-active")?.[0];
              expect(r?.toString(), `${c.name} (${mode}) highlight`).toBe(c.query);
              expect(r!.startContainer.parentElement?.closest("a.pdf-link"), `${c.name} (${mode}) in pdf-link`).not.toBeNull();
              if (c.name === "inline code before plain in pdf label") {
                expect(r!.startOffset, `${c.name} (${mode}) hits second needle`).toBeGreaterThan(r!.startContainer.textContent!.indexOf("needle") + 1);
              }
            }
            expect(replaceActiveInPageFindMatch("X"), `${c.name} (${mode}) single`).toEqual({ replaced: 1, skipped: 0 });
            expect(doc.byId.a.raw, `${c.name} (${mode}) single raw`).toBe(c.single);
            expect(undo(), `${c.name} (${mode}) undo`).toBe(true);
            if (mode === "read") {
              replaceAllInPageFindMatches("X");
              expect(doc.byId.a.raw, `${c.name} all raw`).toBe(c.all);
            }
          } finally {
            endEdit("blur");
            setInPageFindQuery("");
            closeInPageFind({ restoreFocus: false });
            dispose();
          }
        }
      }

      // When the PDF link's chrome prefix collides with the query, drawn count disagrees with producer count so single Replace refuses rather than mis-targeting.
      registry.clear();
      const { dispose: dPrefix } = await mountAndFind("[📄](a.pdf)", "📄", "read", "md");
      try {
        activateInPageFindIndex(0);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
        expect(doc.byId.a.raw).toBe("[📄](a.pdf)");
        expect(replaceAllInPageFindMatches("X")).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw).toBe("[X](a.pdf)");
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        dPrefix();
      }

      // Unlabeled PDF links keep their fallback filename labels.
      for (const [raw, format, expected] of [
        ["![](../assets/paper.pdf)", "md", "paper.pdf"],
        ["[[file:///tmp/a.pdf]]", "org", "a.pdf"],
      ] as const) {
        const { dispose } = await mountAndFind(raw, expected, "read", format);
        try {
          expect(document.querySelector("a.pdf-link")?.textContent).toContain(expected);
        } finally {
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("does not find HTML tag names, attributes, URLs or comments, so no Replace rewrites them, while keeping HTML text writable (Round 8 F6)", async () => {
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");

    const refused = [
      { name: "leading raw html span tag", raw: "<span>needle</span> needle", query: "span" },
      { name: "inline html span tag", raw: "a <span>x</span> b", query: "span" },
      { name: "raw html div tag", raw: "text\n<div>x</div>", query: "div" },
      { name: "inline html anchor href", raw: 'a <a href="https://needle.com">x</a> b', query: "needle" },
      { name: "raw html class attribute", raw: 'text\n<div class="needle">x</div>', query: "needle" },
      { name: "raw html quoted attr with >", raw: 'text\n<span title="a>b">needle</span>', query: "b" },
      { name: "inline html comment", raw: "a <!-- span --> needle b", query: "span" },
    ];
    for (const mode of ["read", "edit", "title"] as const) {
      for (const c of refused) {
        const { dispose } = await mountAndFind(c.raw, c.query, mode);
        try {
          activateInPageFindIndex(0);
          await frame();
          await refreshInPageFindHighlights();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} single (${mode})`).toEqual({ replaced: 0, skipped: 0, refused: "no-match" });
          expect(doc.byId.a.raw, `${c.name} single raw (${mode})`).toBe(c.raw);
          expect(replaceAllInPageFindMatches("X"), `${c.name} all (${mode})`).toEqual({ replaced: 0, skipped: 0, refused: "no-match" });
          expect(doc.byId.a.raw, `${c.name} all raw (${mode})`).toBe(c.raw);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    }

    // HTML text content is written by single Replace where the read drawing proves it, and skipped by Replace All.
    for (const [raw, query, singleK, singleExpected, allExpected, allReplaced, allSkipped] of [
      ["<span>needle</span> needle", "needle", 0, "<span>X</span> needle", "<span>needle</span> X", 1, 1],
      ['text\n<span title="a>b">needle</span>', "needle", 0, 'text\n<span title="a>b">X</span>', 'text\n<span title="a>b">needle</span>', 0, 1],
      ['a <a href="https://needle.com">needle</a> b', "needle", 0, 'a <a href="https://needle.com">X</a> b', 'a <a href="https://needle.com">needle</a> b', 0, 1],
      ["text\n  <div>needle</div>", "needle", 0, "text\n  <div>X</div>", "text\n  <div>needle</div>", 0, 1],
    ] as const) {
      const { dispose } = await mountAndFind(raw, query, "read");
      try {
        activateInPageFindIndex(singleK);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceActiveInPageFindMatch("X"), `${raw} single`).toEqual({ replaced: 1, skipped: 0 });
        expect(doc.byId.a.raw, `${raw} single raw`).toBe(singleExpected);
        expect(undo(), `${raw} undo`).toBe(true);
        await frame();
        await refreshInPageFindHighlights();
        expect(replaceAllInPageFindMatches("X"), `${raw} all`).toEqual(
          allReplaced ? { replaced: allReplaced, skipped: allSkipped } : { replaced: 0, skipped: allSkipped, refused: "unprovable" },
        );
        expect(doc.byId.a.raw, `${raw} all raw`).toBe(allExpected);
      } finally {
        setInPageFindQuery("");
        closeInPageFind({ restoreFocus: false });
        dispose();
      }
    }
  });

  it("refuses rewriting property values on annotation blocks in Read and Edit (single Replace and Replace All, Round 10 F1)", async () => {
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const { facetsOf } = await import("./text/facets");

    const mountAnnotationAndFind = async (raw: string, query: string, mode: "read" | "edit", format: "md" | "org") => {
      resetStore();
      // Loaded DTO facets are authoritative: supply the parsed properties a real host sends.
      const properties = facetsOf(raw, format).properties;
      loadSingle({ ...page(NAME, [{ ...blk("a", raw), properties }]), format });
      const mounted = mount(() => <main data-pane-id="main"><Block id="a" /></main>);
      if (mode === "edit") startEditing("a", 0);
      openInPageFind();
      setInPageFindQuery(query);
      await frame();
      return mounted;
    };

    const cases: {
      name: string; raw: string; format: "md" | "org"; query: string;
      propIndex: number; bodyIndex?: number; bodyReplaced?: string; allReplaced: number; allSkipped: number;
    }[] = [
      {
        name: "md annotation with body and note property",
        raw: "needle here\nls-type:: annotation\nhl-page:: 3\nnote:: needle",
        format: "md", query: "needle", propIndex: 1, bodyIndex: 0,
        bodyReplaced: "X here\nls-type:: annotation\nhl-page:: 3\nnote:: needle",
        allReplaced: 1, allSkipped: 1,
      },
      {
        name: "md annotation with multiple user/built-in editable properties only",
        raw: "highlight text\nls-type:: annotation\nhl-page:: 3\nnote:: needle\ntags:: needle\nalias:: needle",
        format: "md", query: "needle", propIndex: 0,
        allReplaced: 0, allSkipped: 3,
      },
      {
        name: "org annotation with body and :note: property",
        raw: "needle here\n:PROPERTIES:\n:ls-type: annotation\n:hl-page: 3\n:note: needle\n:END:",
        format: "org", query: "needle", propIndex: 1, bodyIndex: 0,
        bodyReplaced: "X here\n:PROPERTIES:\n:ls-type: annotation\n:hl-page: 3\n:note: needle\n:END:",
        allReplaced: 1, allSkipped: 1,
      },
      {
        name: "md annotation with a fence its row does not draw",
        raw: "needle here\n```\nnote:: needle\n```\nls-type:: annotation\nhl-page:: 3\nnote:: needle",
        format: "md", query: "needle", propIndex: 1, bodyIndex: 0,
        bodyReplaced: "X here\n```\nnote:: needle\n```\nls-type:: annotation\nhl-page:: 3\nnote:: needle",
        allReplaced: 1, allSkipped: 1,
      },
    ];

    for (const mode of ["read", "edit"] as const) {
      for (const c of cases) {
        const { root, dispose } = await mountAnnotationAndFind(c.raw, c.query, mode, c.format);
        try {
          if (mode === "read") {
            expect(root.querySelector(".pdf-annotation-line"), `${c.name} rendered as annotation`).not.toBeNull();
            expect(root.querySelector("[data-rendered-block]"), `${c.name} not span-backed`).toBeNull();
          } else {
            const edVal = maybeEditorIn(root)?.value ?? "";
            expect(edVal, `${c.name} editor hides ls-type`).not.toContain("ls-type");
            if (!c.raw.includes("```")) expect(edVal, `${c.name} editor hides note`).not.toContain("note");
          }
          activateInPageFindIndex(c.propIndex);
          await frame();
          await refreshInPageFindHighlights();
          expect(replaceActiveInPageFindMatch("X"), `${c.name} prop single (${mode})`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
          expect(doc.byId.a.raw, `${c.name} prop single raw (${mode})`).toBe(c.raw);

          if (c.bodyIndex !== undefined && c.bodyReplaced !== undefined) {
            activateInPageFindIndex(c.bodyIndex);
            await frame();
            await refreshInPageFindHighlights();
            expect(replaceActiveInPageFindMatch("X"), `${c.name} body single (${mode})`).toEqual({ replaced: 1, skipped: 0 });
            expect(doc.byId.a.raw, `${c.name} body single raw (${mode})`).toBe(c.bodyReplaced);
            expect(undo(), `${c.name} undo (${mode})`).toBe(true);
            await frame();
            await refreshInPageFindHighlights();
          }

          const allOutcome = replaceAllInPageFindMatches("X");
          expect(allOutcome, `${c.name} all (${mode})`).toEqual(
            c.allReplaced ? { replaced: c.allReplaced, skipped: c.allSkipped }
              : { replaced: 0, skipped: c.allSkipped, refused: "unprovable" },
          );
          if (c.allReplaced === 0) expect(doc.byId.a.raw, `${c.name} all raw (${mode})`).toBe(c.raw);
          else expect(doc.byId.a.raw, `${c.name} all raw (${mode})`).toBe(c.bodyReplaced);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    }

    // Non-annotation block with fenced ls-type:: annotation still replaces its real property value.
    const fencedLiteral = "```\nls-type:: annotation\nhl-page:: 3\n```\nnote:: needle";
    const { dispose } = await mountAnnotationAndFind(fencedLiteral, "needle", "read", "md");
    try {
      activateInPageFindIndex(0);
      await frame();
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch("X")).toEqual({ replaced: 1, skipped: 0 });
      expect(doc.byId.a.raw).toBe("```\nls-type:: annotation\nhl-page:: 3\n```\nnote:: X");
    } finally {
      setInPageFindQuery("");
      closeInPageFind({ restoreFocus: false });
      dispose();
    }
  });

  it("writes only proven plain runs in property values and mounted-drawn HTML/hiccup across views", async () => {
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { endEdit } = await import("./document/editorController");
    const refId = "6501f00a-0000-4000-8000-000000000001";

    type PropCase = {
      name: string; raw: string; query?: string; format?: "md" | "org"; modes?: readonly ("read" | "edit" | "title")[];
      writable: readonly number[]; allAfter: string; allReplaced: number; allSkipped: number;
    };
    const propCases: PropCase[] = [
      { name: "prop-link", raw: "body\nkey:: [[needle]], needle", writable: [1], allAfter: "body\nkey:: [[needle]], X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-tag", raw: "body\nkey:: #needle and needle", writable: [1], allAfter: "body\nkey:: #needle and X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-label", raw: "body\nkey:: [needle](https://x.test) needle", writable: [0, 1], allAfter: "body\nkey:: [X](https://x.test) X", allReplaced: 2, allSkipped: 0 },
      { name: "prop-dup-key", raw: "body\nkey:: needle one\nkey:: needle two", writable: [0], allAfter: "body\nkey:: needle one\nkey:: X two", allReplaced: 1, allSkipped: 0 },
      { name: "prop-linkable", raw: "body\ntags:: needle, other", writable: [], allAfter: "body\ntags:: needle, other", allReplaced: 0, allSkipped: 1 },
      { name: "prop-plain", raw: "body\nkey:: plain needle here", writable: [0], allAfter: "body\nkey:: plain X here", allReplaced: 1, allSkipped: 0 },
      { name: "prop-quoted", raw: 'body\nkey:: "needle [[x]]"', writable: [0], allAfter: 'body\nkey:: "X [[x]]"', allReplaced: 1, allSkipped: 0 },
      { name: "prop-emph", raw: "body\nkey:: **needle** needle", writable: [0, 1], allAfter: "body\nkey:: **X** X", allReplaced: 2, allSkipped: 0 },
      { name: "prop-collapsed-later", raw: "body needle\ncollapsed:: true\nkey:: needle", writable: [0, 1], allAfter: "body X\ncollapsed:: true\nkey:: X", allReplaced: 2, allSkipped: 0 },
      { name: "prop-icon", raw: "body\nicon:: needle", writable: [0], allAfter: "body\nicon:: X", allReplaced: 1, allSkipped: 0 },
      { name: "prop-body-and-value", raw: "needle\nkey:: needle", writable: [0, 1], allAfter: "X\nkey:: X", allReplaced: 2, allSkipped: 0 },
      { name: "prop-math", raw: "body\nkey:: $needle$ needle", writable: [1], allAfter: "body\nkey:: $needle$ X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-block-ref", raw: `body\nkey:: ((${refId})) 6501f00a`, query: "6501f00a", writable: [1], allAfter: `body\nkey:: ((${refId})) X`, allReplaced: 1, allSkipped: 1 },
      { name: "prop-macro", raw: "body\nkey:: {{cloze needle}} needle", writable: [1], allAfter: "body\nkey:: {{cloze needle}} X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-emph-markers", raw: "body\nkey:: **needle**", query: "**", writable: [], allAfter: "body\nkey:: **needle**", allReplaced: 0, allSkipped: 0 },
      // The HTML is written one at a time, and only where its row is drawn; Replace All leaves it.
      { name: "prop-html", raw: "body\nkey:: <b>needle</b> needle", modes: ["read"], writable: [0, 1], allAfter: "body\nkey:: <b>needle</b> X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-html", raw: "body\nkey:: <b>needle</b> needle", modes: ["edit", "title"], writable: [1], allAfter: "body\nkey:: <b>needle</b> X", allReplaced: 1, allSkipped: 1 },
      { name: "prop-preblock-alias", raw: "title:: needle\nalias:: needle", writable: [0], allAfter: "title:: X\nalias:: needle", allReplaced: 1, allSkipped: 1 },
      { name: "prop-icon-asset", raw: "body\nicon:: ../assets/needle.png", writable: [], allAfter: "body\nicon:: ../assets/needle.png", allReplaced: 0, allSkipped: 1 },
      { name: "prop-org-link", raw: "body\n:PROPERTIES:\n:note: [[needle]] needle\n:END:", format: "org", writable: [1], allAfter: "body\n:PROPERTIES:\n:note: [[needle]] X\n:END:", allReplaced: 1, allSkipped: 1 },
      { name: "prop-key-hit", raw: "body\nneedle:: needle", modes: ["read"], writable: [1], allAfter: "body\nneedle:: X", allReplaced: 1, allSkipped: 1 },
    ];

    for (const c of propCases) {
      const query = c.query ?? "needle";
      for (const mode of c.modes ?? (["read", "edit", "title"] as const)) {
        const { dispose } = await mountAndFind(c.raw, query, mode, c.format ?? "md");
        try {
          const total = inPageFindMatches().length;
          expect(total, `${c.name} (${mode}) count`).toBe(c.allReplaced + c.allSkipped);
          for (let k = 0; k < total; k++) {
            activateInPageFindIndex(k);
            await frame();
            await refreshInPageFindHighlights();
            const out = replaceActiveInPageFindMatch("X");
            if (c.writable.includes(k)) {
              expect(out, `${c.name} (${mode}) single k=${k}`).toEqual({ replaced: 1, skipped: 0 });
              expect(undo(), `${c.name} (${mode}) undo k=${k}`).toBe(true);
            } else {
              expect(out, `${c.name} (${mode}) skip k=${k}`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
              expect(doc.byId.a.raw, `${c.name} (${mode}) unchanged k=${k}`).toBe(c.raw);
            }
          }
          await frame();
          await refreshInPageFindHighlights();
          const allOut = replaceAllInPageFindMatches("X");
          expect({ replaced: allOut.replaced, skipped: allOut.skipped }, `${c.name} (${mode}) all`).toEqual({ replaced: c.allReplaced, skipped: c.allSkipped });
          expect(doc.byId.a.raw, `${c.name} (${mode}) all raw`).toBe(c.allAfter);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    }

    type MarkupCase = {
      name: string; raw: string; query: string;
      readWritable: readonly number[]; editWritable: readonly number[];
      allAfter: string; allReplaced: number; allSkipped: number;
    };
    const markupCases: MarkupCase[] = [
      { name: "html-entity-amp", raw: "<b>a &amp; b</b> amp", query: "amp", readWritable: [0], editWritable: [0], allAfter: "<b>a &amp; b</b> X", allReplaced: 1, allSkipped: 0 },
      { name: "html-entity-named", raw: "<b>caf&eacute; eacute</b>", query: "eacute", readWritable: [0], editWritable: [], allAfter: "<b>caf&eacute; eacute</b>", allReplaced: 0, allSkipped: 1 },
      { name: "html-entity-num", raw: "<b>n&#101;edle 101</b>", query: "101", readWritable: [0], editWritable: [], allAfter: "<b>n&#101;edle 101</b>", allReplaced: 0, allSkipped: 1 },
      { name: "html-entity-drawn", raw: "<b>n&#101;edle</b> needle", query: "needle", readWritable: [1], editWritable: [1], allAfter: "<b>n&#101;edle</b> X", allReplaced: 1, allSkipped: 1 },
      { name: "html-style-body", raw: "<style>.needle{color:red}</style> needle", query: "needle", readWritable: [0], editWritable: [0], allAfter: "<style>.needle{color:red}</style> X", allReplaced: 1, allSkipped: 0 },
      { name: "html-script-body", raw: "<script>var needle=1</script> needle", query: "needle", readWritable: [0], editWritable: [0], allAfter: "<script>var needle=1</script> X", allReplaced: 1, allSkipped: 0 },
      { name: "html-attr", raw: '<b title="needle">needle</b> needle', query: "needle", readWritable: [0, 1], editWritable: [1], allAfter: '<b title="needle">needle</b> X', allReplaced: 1, allSkipped: 1 },
      { name: "html-comment", raw: "<!-- needle --> needle", query: "needle", readWritable: [0], editWritable: [0], allAfter: "<!-- needle --> X", allReplaced: 1, allSkipped: 0 },
      { name: "html-cross-tag", raw: "<b>nee</b>dle needle", query: "needle", readWritable: [0], editWritable: [0], allAfter: "<b>nee</b>dle X", allReplaced: 1, allSkipped: 0 },
      { name: "html-plain-text", raw: "<b>needle one</b> <i>two needle</i>", query: "needle", readWritable: [0, 1], editWritable: [], allAfter: "<b>needle one</b> <i>two needle</i>", allReplaced: 0, allSkipped: 2 },
      { name: "html-block", raw: "<div>needle &amp; needle</div>", query: "needle", readWritable: [0, 1], editWritable: [], allAfter: "<div>needle &amp; needle</div>", allReplaced: 0, allSkipped: 2 },
      { name: "html-block-entity", raw: "<div>a &amp; b amp</div>", query: "amp", readWritable: [0], editWritable: [], allAfter: "<div>a &amp; b amp</div>", allReplaced: 0, allSkipped: 1 },
      { name: "hiccup-inline", raw: '[:b.needle "needle"] needle', query: "needle", readWritable: [1], editWritable: [1], allAfter: '[:b.needle "needle"] X', allReplaced: 1, allSkipped: 1 },
      { name: "hiccup-href", raw: '[:a {:href "https://needle.test"} "needle"] needle', query: "needle", readWritable: [1], editWritable: [1], allAfter: '[:a {:href "https://needle.test"} "needle"] X', allReplaced: 1, allSkipped: 1 },
    ];

    for (const c of markupCases) {
      for (const mode of ["read", "edit"] as const) {
        const writable = mode === "read" ? c.readWritable : c.editWritable;
        const { dispose } = await mountAndFind(c.raw, c.query, mode);
        try {
          const total = inPageFindMatches().length;
          expect(total, `${c.name} (${mode}) count`).toBe(c.allReplaced + c.allSkipped);
          for (let k = 0; k < total; k++) {
            activateInPageFindIndex(k);
            await frame();
            await refreshInPageFindHighlights();
            const out = replaceActiveInPageFindMatch("X");
            if (writable.includes(k)) {
              expect(out, `${c.name} (${mode}) single k=${k}`).toEqual({ replaced: 1, skipped: 0 });
              expect(undo(), `${c.name} (${mode}) undo k=${k}`).toBe(true);
            } else {
              expect(out, `${c.name} (${mode}) skip k=${k}`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
              expect(doc.byId.a.raw, `${c.name} (${mode}) unchanged k=${k}`).toBe(c.raw);
            }
          }
          await frame();
          await refreshInPageFindHighlights();
          const allOut = replaceAllInPageFindMatches("X");
          expect({ replaced: allOut.replaced, skipped: allOut.skipped }, `${c.name} (${mode}) all`).toEqual({ replaced: c.allReplaced, skipped: c.allSkipped });
          expect(doc.byId.a.raw, `${c.name} (${mode}) all raw`).toBe(c.allAfter);
        } finally {
          endEdit("blur");
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    }
  });

  // Single Replace writes HTML and Hiccup only where the block, drawn again, differs at the highlighted word alone.
  it.each<[name: string, raw: string, query: string, k: number, replacement: string, after: string | null]>([
    ["strings joined into another string's word", '[:b "cat" [:i "c" "at"]]', "cat", 1, "X", null],
    ["strings joined into an address", '[:a {:href "https://cat.org"} "c" "at" [:i "c" "at"]]', "cat", 0, "X", null],
    ["strings joined into a title", '[:b {:title "cat"} "c" "at"]', "cat", 0, "X", null],
    ["strings joined into a class", '[:b {:class "cat"} "c" "at"]', "cat", 0, "X", null],
    ["strings joined into a colour", '[:b {:style "color:red"} "r" "ed"]', "red", 0, "blue", null],
    ["strings joined into an attribute nobody sees", '[:b {:data-x "cat"} "c" "at"]', "cat", 0, "X", null],
    ["a word hidden in dropped markup", "<div><svg><svg></svg>cat</svg>&#99;&#97;&#116;</div>", "cat", 0, "X", null],
    ["text beside an iframe", '<div><iframe src="https://a.org"></iframe>cat</div>', "cat", 0, "X", null],
    ["the same words drawn after a wrong write", '[:b "ha" [:i "h" "a"]]', "ha", 1, "haha", null],
    ["a typed bracket that ends the string", 'a [:b "cat"] b', "cat", 0, '"] x', null],
    ["a typed tag", "a <b>cat</b> d", "cat", 0, "</b>", null],
    ["a typed entity", "<b>cat</b>", "cat", 0, "&lt;", null],
    ["a quote in a Hiccup string", '[:b "cat"]', "cat", 0, 'a"b', null],
    ["two words for a bare symbol", "[:b cat]", "cat", 0, "a b", null],
    ["the second of two equal words", "<b>ha</b><i>ha</i>", "ha", 1, "haha", "<b>ha</b><i>haha</i>"],
    ["a Hiccup string", '[:b "cat" [:i "dog"]]', "dog", 0, "X", '[:b "cat" [:i "X"]]'],
    ["a bare ampersand", "<b>cat</b>", "cat", 0, "R&D", "<b>R&D</b>"],
    ["a less-than sign", "<b>cat</b>", "cat", 0, "a < b", "<b>a < b</b>"],
    ["a heart in raw HTML", "<div>cat</div>", "cat", 0, "<3", "<div><3</div>"],
    ["a heart that turns inline tags into text", "<b>cat</b>", "cat", 0, "<3", null],
    ["nothing", "a <b>my cat</b> b", "cat", 0, "", "a <b>my </b> b"],
    ["nothing, which turns the empty tags into text", "a <b>cat</b> b", "cat", 0, "", null],
    ["text after a comment and an entity", "<div><!-- cat --> a &amp; cat</div>", "cat", 0, "X", "<div><!-- cat --> a &amp; X</div>"],
    ["a table", "<table><tr><td>a</td><td>cat</td></tr></table>", "cat", 0, "X", "<table><tr><td>a</td><td>X</td></tr></table>"],
    ["preformatted text", "<pre>a\ncat</pre>", "cat", 0, "X", "<pre>a\nX</pre>"],
    ["one of two fragments", "a <b>cat</b> <i>cat</i>", "cat", 1, "dog", "a <b>cat</b> <i>dog</i>"],
    ["a property value", "body\nkey:: a <b>cat</b>", "cat", 0, "dog", "body\nkey:: a <b>dog</b>"],
    ["Hiccup drawn as written", "[:b cat {]", "cat", 0, "X", "[:b X {]"],
  ])("draws the block again before writing: %s", async (_, raw, query, k, replacement, after) => {
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
    const { dispose } = await mountAndFind(raw, query, "read");
    try {
      expect(inPageFindMatches().length).toBeGreaterThan(k);
      activateInPageFindIndex(k);
      await frame();
      await refreshInPageFindHighlights();
      expect(replaceActiveInPageFindMatch(replacement)).toEqual(after === null ? { replaced: 0, skipped: 1, refused: "unprovable" } : { replaced: 1, skipped: 0 });
      expect(doc.byId.a.raw).toBe(after ?? raw);
    } finally {
      dispose();
    }
  });

  it.each<[name: string, raw: string, format: "md" | "org", hits: number, all: string]>([
    ["a property written twice", "a\nkey:: cat\nbody\nkey:: cat", "md", 1, "a\nkey:: cat\nbody\nkey:: X"],
    ["a second group with its own key", "a\nkey:: cat\nbody cat\nother:: cat", "md", 3, "a\nkey:: X\nbody X\nother:: X"],
    ["the same name spelled two ways", "a\nmy_key:: cat\nbody\nmy-key:: a cat", "md", 1, "a\nmy_key:: cat\nbody\nmy-key:: a X"],
    ["the same line in a quote, below and above", "> key:: cat\n\nb\nkey:: a cat", "md", 2, "> key:: X\n\nb\nkey:: a X"],
    ["a second group in bold", "a\nkey:: cat\nbody\nkey:: **cat**", "md", 1, "a\nkey:: cat\nbody\nkey:: **X**"],
    ["a value between no-break spaces", "a\nkey:: \u00a0cat\u00a0", "md", 1, "a\nkey:: \u00a0X\u00a0"],
    ["an Org value with a space after it", "a\n:PROPERTIES:\n:Key:  cat \n:END:", "org", 1, "a\n:PROPERTIES:\n:Key:  X \n:END:"],
    ["an annotation's second line", "[[cat]]\ncat\nls-type:: annotation\nhl-page:: 3", "md", 1, "[[cat]]\ncat\nls-type:: annotation\nhl-page:: 3"],
    ["an annotation's first line", "cat *é cat*\ncat\nls-type:: annotation\nhl-page:: 3", "md", 2, "X *é X*\ncat\nls-type:: annotation\nhl-page:: 3"],
    ["an annotation after its properties", "ls-type:: annotation\nhl-page:: 3\né cat\ncat", "md", 1, "ls-type:: annotation\nhl-page:: 3\né X\ncat"],
    ["an annotation drawn as written", "> cat\nls-type:: annotation\nhl-page:: 3", "md", 1, "> X\nls-type:: annotation\nhl-page:: 3"],
    ["an Org annotation", "é cat\ncat\n:PROPERTIES:\n:ls-type: annotation\n:hl-page: 3\n:END:", "org", 1, "é X\ncat\n:PROPERTIES:\n:ls-type: annotation\n:hl-page: 3\n:END:"],
  ])("counts and writes only what the row draws: %s", async (_, raw, format, hits, all) => {
    const { replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { dispose } = await mountAndFind(raw, "cat", "read", format);
    try {
      expect(inPageFindMatches()).toHaveLength(hits);
      replaceAllInPageFindMatches("X");
      expect(doc.byId.a.raw).toBe(all);
    } finally {
      dispose();
    }
  });

  // The drawn line's place comes from where the parser found it, never from equal text elsewhere in the block.
  it.each<[name: string, format: "md" | "org", raw: (word: string) => string]>([
    ["a logbook", "md", w => `:LOGBOOK:\n${w}\n:END:`],
    ["another drawer", "md", w => `:NOTES:\n${w}\n:END:`],
    ["a scheduled date", "md", w => `SCHEDULED: <2026-12-22 ${w}>`],
    ["a deadline", "md", w => `DEADLINE: <2026-12-22 ${w}>`],
    ["a logbook", "org", w => `:LOGBOOK:\n${w}\n:END:`],
    ["another drawer", "org", w => `:NOTES:\n${w}\n:END:`],
    ["a scheduled date", "org", w => `SCHEDULED: <2026-12-22 ${w}>`],
    ["a deadline", "org", w => `DEADLINE: <2026-12-22 ${w}>`],
  ])("an annotation below %s (%s) changes in its drawn line alone", async (_, format, hidden) => {
    const { replaceAllInPageFindMatches } = await import("./inpageReplace");
    const props = format === "md" ? "ls-type:: annotation\nhl-page:: 3" : ":PROPERTIES:\n:ls-type: annotation\n:hl-page: 3\n:END:";
    const raw = (word: string) => format === "md" ? `${props}\n${hidden("Tue")}\n${word}` : `${hidden("Tue")}\n${props}\n${word}`;
    const { root, dispose } = await mountAndFind(raw("Tue"), "Tue", "read", format);
    try {
      expect(root.querySelector(".hl-text")?.textContent).toBe("Tue");
      expect(inPageFindMatches()).toHaveLength(1);
      replaceAllInPageFindMatches("X");
      expect(doc.byId.a.raw).toBe(raw("X"));
    } finally {
      dispose();
    }
  });

  it("an annotation's drawn word is replaced where a later line begins with the same letters", async () => {
    const { replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { dispose } = await mountAndFind("cat\ncatfish\nls-type:: annotation\nhl-page:: 3", "cat", "read");
    try {
      expect(inPageFindMatches()).toHaveLength(1);
      replaceAllInPageFindMatches("X");
      expect(doc.byId.a.raw).toBe("X\ncatfish\nls-type:: annotation\nhl-page:: 3");
    } finally {
      dispose();
    }
  });

  // The outline draws a highlight's first line; a table cell and a reference draw them all.
  it.each(["outline", "table", "reference"] as const)("reads the lines of an annotation that its place draws: %s", async place => {
    const { replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { AstBody } = await import("./render/body");
    const { facetsOf } = await import("./text/facets");
    resetStore();
    const raw = "cat one\ncat two\nls-type:: annotation\nhl-page:: 3";
    const note = { ...blk("a", raw), properties: facetsOf(raw, "md").properties };
    if (place === "reference") setDoc({ loaded: true, feed: [], pages: [
      { name: NAME, kind: "page", title: NAME, preBlock: null, roots: ["host"], format: "md", readOnly: false, guide: false, ...pageNow() },
      { name: "Source", kind: "page", title: "Source", preBlock: null, roots: ["a"], format: "md", readOnly: false, guide: false, ...pageNow() },
    ], byId: {
      host: { id: "host", raw: "{{embed [[Source]]}}", collapsed: false, parent: null, page: NAME, children: [], ...blockNow() },
      a: { id: "a", raw, collapsed: false, parent: null, page: "Source", children: [], ...blockNow() },
    } });
    else if (place === "outline") loadSingle(page(NAME, [note]));
    else loadSingle(page(NAME, [{ ...blk("t", "rows\ntine.view:: table"), properties: [["tine.view", "table"]], children: [note] }]));
    const { dispose } = mount(() => <main data-pane-id="main">{place === "outline" ? <Block id="a" />
      : place === "table" ? <div class="sheet-cell sheet-title-cell" data-block-id="a"><div class="sheet-cell-body"><AstBody raw={doc.byId.a.raw} format="md" /></div></div>
      : <div class="ls-block ref-block" data-block-id="a"><div class="block-content"><AstBody raw={doc.byId.a.raw} format="md" /></div></div>}</main>);
    try {
      openInPageFind();
      setInPageFindQuery("cat");
      await frame();
      expect(inPageFindMatches().map(match => match.blockId)).toEqual(place === "outline" ? ["a"] : ["a", "a"]);
      replaceAllInPageFindMatches("X");
      expect(doc.byId.a.raw).toBe(raw.replace(place === "outline" ? /cat/ : /cat/g, "X"));
    } finally {
      dispose();
    }
  });

  it("a query's table does not draw the block's children: Replace All leaves the hidden lines of a highlight below it alone", async () => {
    const { replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { facetsOf } = await import("./text/facets");
    const { visibleOrder } = await import("./document");
    resetStore();
    const raw = "cat one\ncat two\nls-type:: annotation\nhl-page:: 3";
    loadSingle(page(NAME, [{ ...blk("q", "{{query (task TODO)}}\ntine.view:: table"), properties: [["tine.view", "table"]],
      children: [{ ...blk("a", raw), properties: facetsOf(raw, "md").properties }] }]));
    const { root, dispose } = mount(() => <main data-pane-id="main"><Block id="q" /></main>);
    try {
      openInPageFind();
      setInPageFindQuery("cat");
      await frame();
      expect(root.querySelector(".hl-text")?.textContent).toBe("cat one");
      expect(visibleOrder()).toEqual(["q", "a"]);
      expect(inPageFindMatches().map(match => match.blockId)).toEqual(["a"]);
      replaceAllInPageFindMatches("X");
      expect(doc.byId.a.raw).toBe(raw.replace("cat", "X"));
    } finally {
      dispose();
    }
  });

  // Find draws no `id` row, so the line is asked of the projection both read.
  it.each<[format: "md" | "org", raw: string]>([
    ["md", "a\nid::\nid:: cat one\nid:: cat two\nkey:: cat 1\nkey:: cat 2"],
    ["org", "a\n:PROPERTIES:\n:id:\n:id: cat one\n:id: cat two\n:key: cat 1\n:key: cat 2\n:END:"],
    ["md", "a\nid:: cat one\nid:: 123456789012345cat one\nkey:: cat 1\nkey:: cat 2"],
    ["org", "a\n:PROPERTIES:\n:id: cat one\n:id: xcat one\n:id: cat one\n:key: cat 1\n:key: cat 2\n:END:"],
  ])("names each identity line and the last line of every other key (%s)", async (format, raw) => {
    const { blockRegions, parseBlock, parsedPropertiesOf } = await import("./text/parse");
    const { renderedProperties } = await import("./text/facets");
    const blocks = parseBlock(raw, format === "org"), starts = parsedPropertiesOf(blocks).map(field => field[2]);
    const read = renderedProperties(blocks, format).map(([key], i) => [key, raw.slice(starts[i] ?? 0).split("\n")[0]]);
    expect(read.filter(([key]) => key === "key")).toEqual([["key", "cat 2"]]);
    const id = blockRegions(raw, format)!.id!;
    expect(raw.slice(...id.value_range)).toBe("cat one");
    // Each declaration starts on its own row; the one the block shows is read last, as the value in force of any key is.
    const ids = blockRegions(raw, format)!.properties.filter(row => row.key === "id").map(row => row.value_range[0]);
    const idStarts = starts.filter((_, i) => renderedProperties(blocks, format)[i][0] === "id");
    expect([...idStarts].sort((a, b) => a! - b!)).toEqual(ids);
    expect(idStarts.at(-1)).toBe(id.value_range[0]);
  });

  it("does not take an annotation's image caption for the word drawn beside it", async () => {
    const { replaceActiveInPageFindMatch } = await import("./inpageReplace");
    const raw = "![cat](https://a.org/a.png)#cat\nls-type:: annotation\nhl-page:: 3";
    const { dispose } = await mountAndFind(raw, "cat", "read");
    try {
      replaceActiveInPageFindMatch("X");
      expect(doc.byId.a.raw).toBe(raw);
    } finally {
      dispose();
    }
  });

  it("writes the word that is drawn, never an image's hidden caption, and an emoji however it is drawn", async () => {
    const registry = new Map<string, Range[]>();
    vi.stubGlobal("CSS", { highlights: registry });
    vi.stubGlobal("Highlight", class extends Array<Range> {});
    const { activateInPageFindIndex, refreshInPageFindHighlights } = await import("./inpageFind");
    const { replaceActiveInPageFindMatch, replaceAllInPageFindMatches } = await import("./inpageReplace");
    const { toasts } = await import("./toasts");
    const { render: text } = await import("./i18n");
    const IMG = "![cat](https://a.org/a.png)", GONE = "![X](https://a.org/a.png)";
    // Per hit, what single Replace makes of the block (null: refused); then what Replace all makes of it.
    const cases: [raw: string, query: string, singles: (string | null)[], all: string][] = [
      [`key:: #cat${IMG}`, "cat", [null, null], `key:: #cat${IMG}`],
      [`key:: ${IMG}#cat`, "cat", [null, null], `key:: ${IMG}#cat`],
      [`key:: [[cat]]${IMG}`, "cat", [null, null], `key:: [[cat]]${IMG}`],
      [`key:: ${IMG}[[a cat]]`, "cat", [null, null], `key:: ${IMG}[[a cat]]`],
      [`key:: my cat, ${IMG} here`, "cat", ["key:: my X, " + IMG + " here", null], `key:: my X, ${IMG} here`],
      [`> [!TIP] #cat${IMG}`, "cat", [null, null], `> [!TIP] #cat${GONE}`],
      [`> [!TIP] cat ${IMG}`, "cat", [`> [!TIP] X ${IMG}`, null], `> [!TIP] X ${GONE}`],
      [`> [!TIP] ${IMG}\n> > [!NOTE] cat`, "cat", [null, `> [!TIP] ${IMG}\n> > [!NOTE] X`], `> [!TIP] ${GONE}\n> > [!NOTE] X`],
      ["🎉 party", "🎉", ["X party"], "X party"],
      ["party 🎉", "🎉", ["party X"], "party X"],
      ["a 🎉🎉 b", "🎉", ["a X🎉 b", "a 🎉X b"], "a XX b"],
      ["**🎉** b", "🎉", ["**X** b"], "**X** b"],
      ["a 👍🏽 b", "👍", ["a X b"], "a X b"],
      ["key:: 🎉 go", "🎉", ["key:: X go"], "key:: X go"],
      ["key:: go 🎉🎉", "🎉", ["key:: go X🎉", "key:: go 🎉X"], "key:: go XX"],
      ["> [!TIP] 🎉 go", "🎉", ["> [!TIP] X go"], "> [!TIP] X go"],
      ["> [!TIP] go **🎉** 🎉", "🎉", ["> [!TIP] go **X** 🎉", "> [!TIP] go **🎉** X"], "> [!TIP] go **X** X"],
    ];
    const drawnIn = (range: Range) => {
      const part = range.cloneContents();
      return part.textContent + [...part.querySelectorAll("img")].map(img => img.alt).join("");
    };
    try {
      for (const platform of ["svg", "windows"]) for (const [raw, query, singles, all] of cases) {
        document.documentElement.dataset.editableEmoji = platform;
        const { dispose } = await mountAndFind(raw, query, "read");
        try {
          expect(inPageFindMatches(), raw).toHaveLength(singles.length);
          for (const [k, expected] of singles.entries()) {
            activateInPageFindIndex(k);
            await frame();
            await refreshInPageFindHighlights();
            const active = registry.get("tine-find-active")?.[0], shown = active && drawnIn(active);
            setToasts([]);
            const out = replaceActiveInPageFindMatch("X");
            if (expected === null) {
              expect(out, `${raw} ${k} (${platform})`).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
              expect(doc.byId.a.raw).toBe(raw);
              expect(toasts().map(toast => text(toast.text))).toEqual(["This match can't be replaced here; edit the block to change it."]);
              continue;
            }
            expect(shown, `${raw} ${k} (${platform}) highlight`).toContain(query);
            expect(out, `${raw} ${k} (${platform})`).toEqual({ replaced: 1, skipped: 0 });
            expect(doc.byId.a.raw).toBe(expected);
            expect(undo()).toBe(true);
            expect(doc.byId.a.raw).toBe(raw);
            await frame();
          }
          replaceAllInPageFindMatches("X");
          expect(doc.byId.a.raw, `${raw} all`).toBe(all);
        } finally {
          setInPageFindQuery("");
          closeInPageFind({ restoreFocus: false });
          dispose();
        }
      }
    } finally {
      delete document.documentElement.dataset.editableEmoji;
      vi.unstubAllGlobals();
    }
  });
});
