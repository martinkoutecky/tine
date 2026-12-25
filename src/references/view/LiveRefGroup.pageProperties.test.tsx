import { readNow } from "../../tests/shownNow.test.support";
import { editorIn, maybeEditorIn, type EditorDriver } from "../../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { type JSX } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../../text/parse";
import { flushAll, insertEmptyChildBlock, isDirty, loadedPage, readPageProperty, resetStore } from "../../document";
import { backend } from "../../interface/backend";
import { editingId } from "../../document/editorController";
import { pagePropsPanel, closePageProps } from "../../ui";
import type { BlockDto, PageRead } from "../../types";
import { LiveRefGroup } from "./LiveRefGroup";
import { ensurePageLoaded, forgetPage, reloadPage } from "../../document/workingSet";
import { bindTestHost, submittedPages } from "../../document/host/wiring.test.support";
import { answerOpensFromDocument } from "../../document/host/documentHost.test.support";
import { advanceResultsEpoch, installResultsPendingGate, ResultsTicket } from "../../document/queryResultsEpoch";
import { createSignal } from "solid-js";
import { blockRunResult } from "../../tests/queryReadingsTestkit";
import { OPENING_CONTROL_CASES, OPENING_DRAWER_CASES, OPENING_SHAPE_SURFACE_CASES, expectOpeningShape, pointerClick, shownLines } from "../../tests/openingClickCases";

// GH #486: a page whose page-level properties link here is listed under Linked
// References as its properties row. OG lists the referencing page's
// properties block (its pre-block) as an ordinary editable block, so a typo in a
// property name or value can be fixed in place (og-1.0.0
// frontend/components/block.cljs block-content -> properties-cp, `pre-block?`
// rendered as "page-properties" and edited like any block). Tine's edit path for
// that block on the source page is the page-header editor (Page.tsx
// editPageHeader -> beginPageHeaderEdit -> startEditing).

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  vi.restoreAllMocks();
  closePageProps();
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

const HEADER = "tags:: Target\ntypo-key:: book";

function sourcePage(format: "md" | "org" = "md"): PageRead {
  return {
    id: format === "md" ? "pages/Source.md" : "pages/Source.org", name: "Source", title: "Source", kind: "page", format,
    pre_block: format === "md" ? `${HEADER}\n` : "#+tags: Target\n#+typo-key: book\n",
    blocks: [{ id: "body", raw: "Body block", collapsed: false, children: [] }],
  } as PageRead;
}

const propertyRow = (raw = HEADER): BlockDto => ({
  id: "page-property:Page:source", raw, collapsed: false, children: [], page_property: true,
});

const replaceValue = (textarea: EditorDriver, value: string) => {
  textarea.input(value, undefined, { inputType: "insertText", data: value });
};

describe("preamble query rows", () => {
  it.each([ ["md", "query"], ["org", "query"], ["md", "ref"], ["org", "ref"] ] as const)("promotes and edits the %s source prose through the ordinary save on %s", async (format, surface) => {
    const host = await bindTestHost();
    answerOpensFromDocument(host);
    const submit = vi.spyOn(backend(), "pageSubmit");
    const header = format === "md" ? "related:: [[Target]]\n" : "#+RELATED: [[Target]]\n";
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(format), pre_block: header + "\nProse [[Target]]\n" });
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: "Prose [[Target]]", collapsed: false, page_preamble: true, children: [] };
    const [blocks, setBlocks] = createSignal([hit]);
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={blocks()} surface={surface} eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      expect(root.textContent).toContain("Prose");
      const content = root.querySelector<HTMLElement>(".block-content")!;
      for (const type of ["mousedown", "mouseup", "click"]) {
        content.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }));
      }
      const editor = await vi.waitFor(() => { expect(maybeEditorIn(root)).not.toBeNull(); return editorIn(root); });
      expect(editor.value()).toBe("Prose [[Target]]");
      replaceValue(editor, "Edited [[Target]]");
      editor.keydown({ key: "Escape", bubbles: true, cancelable: true });
      await vi.waitFor(() => expect(editingId()).toBeNull());
      expect(await flushAll()).toBe(true);
      const saved = submittedPages(submit, "Source").at(-1)!;
      expect(saved.pre_block).toContain(header.trim());
      expect(saved.pre_block).not.toContain("Prose");
      expect(saved.blocks[0].raw).toBe("Edited [[Target]]");
      expect(saved.blocks[1].raw).toBe("Body block");
      // The refreshed query carries the promoted outline identity.
      const refreshed = await vi.waitFor(() => {
        const answer = ResultsTicket.capture().adopt([saved.blocks[0]]);
        expect(answer).toBeDefined();
        return answer!;
      });
      setBlocks(refreshed);
      await vi.waitFor(() => expect(root.textContent).toContain("Edited"));
      expect(root.querySelector('[data-block-id="page-preamble:Page:source"]')).toBeNull();
    } finally { dispose(); }
  });

  it("does not promote a stale preamble answer", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(), pre_block: "Replacement [[Target]]\n" });
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: "Old [[Target]]", collapsed: false, page_preamble: true, children: [] };
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[hit]} surface="query" eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      advanceResultsEpoch();
      root.querySelector<HTMLElement>(".block-content")!.click();
      await Promise.resolve();
      expect(editingId()).toBeNull();
      expect(loadedPage("Source")!.preBlock).toBe("Replacement [[Target]]\n");
      expect(isDirty("Source")).toBe(false);
    } finally { dispose(); }
  });
});

// Review fe3946dc9 F1: a Linked References or query row of opening text enters
// editing by the ordinary block predicate, so a control in it keeps its click
// and the source page is untouched; a click on the text still promotes it.
describe("opening text controls on result rows", () => {
  const cases = OPENING_CONTROL_CASES.flatMap(([text, format, target]) =>
    (["ref", "query"] as const).map((surface) => [text, format, target, surface] as const));
  it.each(cases)("keeps the click of %j (%s) on its %s on %s", async (text, format, target, surface) => {
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(format), pre_block: text + "\n" });
    vi.spyOn(window, "open").mockImplementation(() => null);
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: text, collapsed: false, page_preamble: true, children: [] };
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[hit]} surface={surface} eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const control = await vi.waitFor(() => {
        const el = root.querySelector<HTMLElement>(`[data-block-id="page-preamble:Page:source"] .block-content ${target}`);
        expect(el).not.toBeNull();
        return el!;
      });
      control.addEventListener("click", (e) => e.preventDefault());
      pointerClick(control);
      await Promise.resolve(); await Promise.resolve();
      expect(editingId()).toBeNull();
      expect(loadedPage("Source")!.preBlock).toBe(text + "\n");
      expect(isDirty("Source")).toBe(false);

      pointerClick(root.querySelector('[data-block-id="page-preamble:Page:source"] .block-content')!);
      const editor = await vi.waitFor(() => { expect(maybeEditorIn(root)).not.toBeNull(); return editorIn(root); });
      expect(editor.value()).toBe(text);
    } finally { dispose(); }
  });
});

// Review 0e6bd6530 F1 on result rows (Linked References and query List).
it.each(OPENING_SHAPE_SURFACE_CASES.flatMap((c) => (["ref", "query"] as const).map((surface) => [c, surface] as const)))(
  "shows the groups of opening text %j on %s", async (c, surface) => {
    const [text, format] = c;
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(format), pre_block: text + "\n" });
    // A query in the opening text runs against the graph; the shape is the
    // opening text's, so its results stay empty (the core's graph has tasks, ADR 0081).
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: text, collapsed: false, page_preamble: true, children: [] };
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[hit]} surface={surface} eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const row = await vi.waitFor(() => {
        const el = root.querySelector('[data-block-id="page-preamble:Page:source"] .block-content');
        expect(el?.querySelector(".opening-text, .opening-group")).not.toBeNull();
        return el!;
      });
      expectOpeningShape(row, c, expect);
    } finally { dispose(); }
  });

// Review e852e1b58 F2 on result rows (Linked References and query List): a
// task word or priority line, a drawer and the next line show as two lines.
it.each(OPENING_DRAWER_CASES.flatMap(([text, format, lines]) =>
  (["ref", "query"] as const).map((surface) => [text, format, surface, lines] as const)))(
  "shows the opening text %j (%s) line for line on %s", async (text, format, surface, lines) => {
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(format), pre_block: text + "\n" });
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: text, collapsed: false, page_preamble: true, children: [] };
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[hit]} surface={surface} eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      // The row's format is its page's: wait for the page, as a reader sees it.
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const row = await vi.waitFor(() => {
        const el = root.querySelector('[data-block-id="page-preamble:Page:source"] .block-content');
        expect(el?.querySelector(".opening-text")).not.toBeNull();
        return el!;
      });
      expect(shownLines(row)).toEqual(lines);
      expect(row.querySelector(".block-marker, .block-priority, input[type=checkbox]")).toBeNull();
    } finally { dispose(); }
  });

// Review 28d081755 F3 on result rows: an opening checklist's inert checkbox
// is a press on the text, so it promotes the row and opens its editor.
it.each([["Intro\n\n1. [ ] item", "md"], ["Intro\n\n- [X] item", "org"]] as const)(
  "opens the editor on a checkbox click in the result row of %j (%s)", async (text, format) => {
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(format), pre_block: text + "\n" });
    const hit: BlockDto = { id: "page-preamble:Page:source", raw: text, collapsed: false, page_preamble: true, children: [] };
    ResultsTicket.capture().adopt(hit);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[hit]} surface="ref" eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const box = await vi.waitFor(() => {
        const el = root.querySelector<HTMLElement>('[data-block-id="page-preamble:Page:source"] .block-checkbox');
        expect(el?.getAttribute("aria-disabled")).toBe("true");
        return el!;
      });
      pointerClick(box);
      const editor = await vi.waitFor(() => { expect(maybeEditorIn(root)).not.toBeNull(); return editorIn(root); });
      expect(editor.value()).toBe(text);
    } finally { dispose(); }
  });

// D-20261119-PG, review da945bc19 (AR-15, UI-3): a page's later property
// groups are opening text. Its Linked References and query rows show them as
// written, with no property chips, and the page's properties row holds only
// its header.
describe("opening text with later property groups", () => {
  const OPENING = "later:: x\nlast:: y\n\nTODO [#A] Prose [[Target]]";
  it.each(["ref", "query"] as const)("shows a preamble row as written on %s, and the header row without its later groups", async surface => {
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...sourcePage(), pre_block: `${HEADER}\n\n${OPENING}\n` });
    const preamble: BlockDto = { id: "page-preamble:Page:source", raw: OPENING, collapsed: false, page_preamble: true, children: [] };
    const blocks = [propertyRow(), preamble];
    ResultsTicket.capture().adopt(blocks);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={blocks} surface={surface} eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const row = await vi.waitFor(() => {
        const el = root.querySelector<HTMLElement>('[data-block-id="page-preamble:Page:source"] .block-content');
        expect(el?.textContent).toContain("Prose");
        return el!;
      });
      // Each piece of the opening text is its own line or lines: a group's
      // source lines (white-space: pre-wrap), a blank line, or block text.
      const lines = [...row.querySelectorAll(".opening-group, .opening-text, .opening-blank")].flatMap((piece) => {
        if (piece.classList.contains("opening-blank")) return [""];
        if (piece.classList.contains("opening-group")) return (piece.textContent ?? "").split("\n");
        const out = [""];
        const walk = (node: Node) => {
          if (node.nodeName === "BR") out.push("");
          else if (node.nodeType === Node.TEXT_NODE) out[out.length - 1] += node.textContent ?? "";
          else node.childNodes.forEach(walk);
        };
        walk(piece);
        return out;
      });
      expect(lines.map(line => line.trim())).toEqual(["later:: x", "last:: y", "", "TODO [#A] Prose [[Target]]"]);
      expect(row.querySelector(".prop-key, .block-marker, .block-priority")).toBeNull();
      const header = root.querySelector('[data-block-id="page-property:Page:source"]')!;
      expect([...header.querySelectorAll(".prop-key")].map(key => key.textContent)).not.toContain("later");
    } finally { dispose(); }
  });
});

describe("page properties in Linked References (GH #486)", () => {
  it("keeps the rendered properties row when its source page is re-admitted unchanged (GH #886)", async () => {
    const source = sourcePage();
    vi.spyOn(backend(), "getPage").mockResolvedValue(source);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" format={source.format} blocks={[propertyRow()]} surface="ref" eager />);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const row = await vi.waitFor(() => {
        const el = root.querySelector(".page-property-reference");
        expect(el).not.toBeNull();
        return el!;
      });
      const key = row.querySelector(".prop-key");
      expect(key).not.toBeNull();
      // A source evicted from the working set and loaded again (or a watcher
      // reload with identical text) must not rebuild every property row: on a
      // page with hundreds of groups that churn tripled renderer memory.
      forgetPage("Source");
      await Promise.resolve();
      expect(ensurePageLoaded(sourcePage())).toBeNull();
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      await Promise.resolve();
      expect(root.querySelector(".page-property-reference")).toBe(row);
      expect(row.querySelector(".prop-key")).toBe(key);
    } finally {
      dispose();
    }
  });

  it("restores identical read-only markup in both groups after header editing (GH #753)", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue(sourcePage());
    const { root, dispose } = mount(() => <>
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
    </>);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const before = [...root.querySelectorAll(".page-property-reference .block-content")].map(el => el.innerHTML);
      expect(before).toHaveLength(2);
      expect([...root.querySelectorAll(".page-property-reference .prop-key a.page-ref")].map(el => el.textContent))
        .toEqual(["tags", "typo-key", "tags", "typo-key"]);
      for (let attempt = 0; attempt < 2; attempt++) {
        root.querySelector<HTMLElement>(".page-property-reference .block-content")!.click();
        const editor = await vi.waitFor(() => {
          expect(maybeEditorIn(root)).not.toBeNull();
          return editorIn(root);
        });
        editor.keydown({ key: "Escape", bubbles: true, cancelable: true });
        await vi.waitFor(() => expect(editingId()).toBeNull());
        expect([...root.querySelectorAll(".page-property-reference .block-content")].map(el => el.innerHTML)).toEqual(before);
      }
    } finally { dispose(); }
  });

  it("clearing the properties leaves no stale property text in either group (GH #753)", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue(sourcePage());
    const { root, dispose } = mount(() => <>
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
    </>);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      root.querySelector<HTMLElement>(".page-property-reference .block-content")!.click();
      const editor = await vi.waitFor(() => {
        expect(maybeEditorIn(root)).not.toBeNull();
        return editorIn(root);
      });
      replaceValue(editor, "");
      editor.keydown({ key: "Escape", bubbles: true, cancelable: true });
      await vi.waitFor(() => expect(editingId()).toBeNull());
      expect(root.textContent).not.toContain("typo-key");
      expect(readPageProperty("Source", "tags")).toBeNull();
    } finally { dispose(); }
  });

  it("clicking the properties row edits the source page's properties in place", async () => {
    const host = await bindTestHost();
    answerOpensFromDocument(host);
    const submit = vi.spyOn(backend(), "pageSubmit");
    vi.spyOn(backend(), "getPage").mockResolvedValue(sourcePage());
    const { root, dispose } = mount(() => <>
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow()]} surface="ref" eager />
    </>);
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const row = await vi.waitFor(() => {
        const el = root.querySelector(".page-property-reference .block-content");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0 }));
      const textarea = await vi.waitFor(() => {
        const el = maybeEditorIn(root);
        expect(el).not.toBeNull();
        return el!;
      });
      expect(textarea.value()).toBe(HEADER);
      replaceValue(textarea, "tags:: Target\ntype:: book");
      textarea.keydown({ key: "Escape", bubbles: true, cancelable: true });
      await vi.waitFor(() => expect(editingId()).toBeNull());
      expect(readPageProperty("Source", "type")).toBe("book");
      expect(readPageProperty("Source", "typo-key")).toBeNull();
      expect(isDirty("Source")).toBe(true);
      const rows = root.querySelectorAll(".page-property-reference");
      expect(rows).toHaveLength(2);
      for (const row of rows) {
        expect(row.textContent).toContain("type");
        expect(row.textContent).not.toContain("typo-key");
      }
      expect(await flushAll()).toBe(true);
      expect(submittedPages(submit, "Source").at(-1)?.pre_block).toContain("type:: book");
    } finally {
      dispose();
    }
  });

  it("an org page opens its properties panel instead (no header editor there)", async () => {
    vi.spyOn(backend(), "getPage").mockResolvedValue(sourcePage("org"));
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[propertyRow("#+tags: Target\n#+typo-key: book")]} surface="ref" eager />
    ));
    try {
      await vi.waitFor(() => expect(loadedPage("Source")).toBeDefined());
      const before = root.querySelector(".page-property-reference .block-content")!.innerHTML;
      const row = await vi.waitFor(() => {
        const el = root.querySelector(".page-property-reference .block-content");
        expect(el).not.toBeNull();
        return el as HTMLElement;
      });
      row.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, clientX: 10, clientY: 20 }));
      await vi.waitFor(() => expect(pagePropsPanel()?.scope).toEqual({ kind: "page", name: "Source" }));
      closePageProps();
      expect(root.querySelector(".page-property-reference .block-content")!.innerHTML).toBe(before);
      expect(maybeEditorIn(root)).toBeNull();
    } finally {
      dispose();
    }
  });
});

// Card hCP6Js: a query result group that lists a page's synthetic row (its
// properties, or the prose before its first block) next to an ordinary block of
// the same page decides live vs static for the WHOLE group. The user's own
// editing leaves results unsettled (the page-open handshake, then every
// keystroke until the save is published) without moving the epoch, and that
// must not swap the group's rows for static copies: it would unmount the editor
// they are typing in (editable everywhere, PRINCIPLES 6).
describe("synthetic row beside an ordinary row in a query group (card hCP6Js)", () => {
  const body = (): BlockDto => ({ id: "body", raw: "Body block", collapsed: false, children: [] });
  const syntheticRows: Record<string, () => BlockDto> = {
    "page-properties": propertyRow,
    "page-preamble": () => ({ id: "page-preamble:Page:source", raw: "Prose [[Target]]", collapsed: false, page_preamble: true, children: [] }),
  };
  const liveBody = (root: HTMLElement) => root.querySelector('.ls-block:not(.ref-block)[data-block-id="body"]');
  const openBody = async (root: HTMLElement) => {
    await vi.waitFor(() => expect(liveBody(root)).not.toBeNull());
    const content = root.querySelector<HTMLElement>('[data-block-id="body"] .block-content')!;
    for (const type of ["mousedown", "mouseup", "click"]) {
      content.dispatchEvent(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0 }));
    }
    return await vi.waitFor(() => { expect(maybeEditorIn(root)).not.toBeNull(); return editorIn(root); });
  };
  const stays = async (root: HTMLElement, editor: EditorDriver) => {
    await new Promise(resolve => setTimeout(resolve, 30));
    expect(editorIn(root).element).toBe(editor.element);
    expect(editorIn(root).value()).toBe("Body block typed");
    expect(editingId()).toBe("body");
    expect(liveBody(root)).not.toBeNull();
  };

  it.each(Object.keys(syntheticRows))("keeps the editor mounted while the user's own typing leaves results unsettled (%s)", async (kind) => {
    // Only the own-work gate: the editor opens, then the save window starts.
    const [typing, setTyping] = createSignal(false);
    installResultsPendingGate(typing);
    ensurePageLoaded(sourcePage());
    const rows = [syntheticRows[kind](), body()];
    ResultsTicket.capture().adopt(rows);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={rows} surface="query" eager />);
    try {
      const editor = await openBody(root);
      replaceValue(editor, "Body block typed");
      setTyping(true);
      expect(ResultsTicket.settled()).toBe(false);
      await stays(root, editor);
      setTyping(false);
      await stays(root, editor);
    } finally { setTyping(false); dispose(); }
  });

  it("opens an editor and keeps it through the page-open handshake and the first keystroke (wired host)", async () => {
    const host = await bindTestHost();
    answerOpensFromDocument(host);
    ensurePageLoaded(sourcePage());
    const rows = [propertyRow(), body()];
    ResultsTicket.capture().adopt(rows);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={rows} surface="query" eager />);
    try {
      const editor = await openBody(root);
      await vi.waitFor(() => expect(ResultsTicket.settled()).toBe(true));
      replaceValue(editor, "Body block typed");
      // The premise: typing alone makes the answer unsettled, without moving the epoch.
      expect(ResultsTicket.settled()).toBe(false);
      await stays(root, editor);
    } finally { dispose(); }
  });

  // A structural edit moves the results epoch (every non-field setDoc), but it
  // reassigns no runtime id: like an ordinary mounted row (resolveResultRow
  // "mount", UI-QUERY-RESULT-EPOCH-FLICKER), the synthetic row stays live while
  // the source page instance is unchanged.
  it.each(["another page", "the source page"])("keeps the editor mounted through a structural edit on %s", async (where) => {
    ensurePageLoaded(sourcePage());
    ensurePageLoaded({ id: "pages/Other.md", name: "Other", title: "Other", kind: "page", format: "md", pre_block: null,
      blocks: [{ id: "other", raw: "Other block", collapsed: false, children: [] }] } as PageRead);
    const rows = [propertyRow(), body()];
    ResultsTicket.capture().adopt(rows);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={rows} surface="query" eager />);
    try {
      const editor = await openBody(root);
      replaceValue(editor, "Body block typed");
      expect(insertEmptyChildBlock(where === "another page" ? "other" : "body", 0)).not.toBeNull();
      await stays(root, editor);
    } finally { dispose(); }
  });

  it("keeps a row live through an outside change beside it, and shows it as read once its block is gone, until the rerun lands", async () => {
    ensurePageLoaded(sourcePage());
    const rows = [propertyRow(), body()];
    ResultsTicket.capture().adopt(rows);
    const { root, dispose } = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={rows} surface="query" eager />);
    try {
      await vi.waitFor(() => expect(liveBody(root)).not.toBeNull());
      // A watcher or conflict reload installs changed backend content over the loaded page.
      const changed = sourcePage();
      const extra = { id: "extra", raw: "Extra block", collapsed: false, children: [] };
      reloadPage({ ...changed, rev: "r2", blocks: [...changed.blocks, extra] } as PageRead);
      expect(liveBody(root)).not.toBeNull();
      reloadPage({ ...changed, rev: "r3", blocks: [extra] } as PageRead);
      await vi.waitFor(() => expect(liveBody(root)).toBeNull());
      expect(root.textContent).toContain("Body block");
    } finally { dispose(); }
  });
});
