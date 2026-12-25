import { blockNow, readNow } from "../../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../../text/parse";
import { isDirty, loadedPage, resetStore, visibleOrder } from "../../document";
import { clearSelection, copyIn, fileView, installBlockSelectionDrag, rowPositionOf, selectedIds, setFolds } from "../../actions";
import { bindTestHost } from "../../document/host/wiring.test.support";
import { backend } from "../../interface/backend";
import { loadSingle } from "../../document/workingSet";
import { doc, setDoc } from "../../document/model";
import type { BlockDto, PageDto, PageRead } from "../../types";
import { LiveRefGroup } from "./LiveRefGroup";
import { applySidebarSession, rightSidebar, setRightSidebar } from "../../ui";
import { current } from "../../navigation";
import { UnlinkedReferences } from "./UnlinkedReferences";
import { ResultsTicket } from "../../document/queryResultsEpoch";
import { expectOrderedIn } from "../../testOrder.test.support";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  vi.restoreAllMocks();
  resetStore();
  setRightSidebar([]);
  applySidebarSession({ right: false, items: [] });
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

function hierarchy(): { page: PageDto; result: BlockDto; sourceHit: BlockDto } {
  const grandchild: BlockDto = {
    id: "ref-grandchild",
    raw: "Grandchild body",
    collapsed: false,
    children: [],
  };
  const child: BlockDto = {
    id: "ref-child",
    raw: "Child body",
    collapsed: false,
    children: [grandchild],
  };
  const root: BlockDto = {
    id: "ref-root",
    raw: "Root [[Target]]",
    collapsed: false,
    children: [child],
    breadcrumb: ["One", "Two", "Three", "Four", "Five"],
  };
  const labels = ["One", "Two", "Three", "Four", "Five"];
  let sourceRoot = root;
  for (const [index, label] of [...labels].reverse().entries()) {
    sourceRoot = {
      id: `ancestor-${labels.length - index}`,
      raw: label,
      collapsed: false,
      children: [sourceRoot],
    };
  }
  return {
    page: {
      name: "Source",
      title: "Source",
      kind: "page",
      pre_block: null,
      blocks: [sourceRoot],
    },
    // Reference/query membership may be refreshed as a new object and may carry
    // only the hit root. The live hierarchy comes from the loaded source page.
    result: { ...root, children: [], breadcrumb: undefined },
    sourceHit: root,
  };
}

describe("LiveRefGroup reference context", () => {
  it("expands an Unlinked References breadcrumb while retaining excerpts before expansion (GH #526)", async () => {
    const { page, result } = hierarchy();
    loadSingle(page);
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [{ page: page.name, kind: page.kind, blocks: [result] }] });
    const { root, dispose } = mount(() => <UnlinkedReferences name="Unlinked context target" />);
    try {
      root.querySelector<HTMLElement>(".references-header")!.click();
      await expect.poll(() => root.textContent).toContain("Root");
      expect(root.querySelector(".reference-show-full")?.textContent).toBe("Show full block");
      const crumb = [...root.querySelectorAll<HTMLElement>(".ref-crumb")].find((c) => c.textContent === "Five");
      expect(crumb).toBeDefined();
      crumb!.click();
      await expect.poll(() => root.querySelector(".ls-block")?.getAttribute("data-block-id")).toBe("ancestor-5");
      expect(root.textContent).toContain("Root");
    } finally {
      dispose();
    }
  });

  it.each(["ref", "query"] as const)("expands ancestors per parent group on %s surfaces, resets on unmount, and Shift-click parks context (GH #526)", async (surface) => {
    const leaf = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
    const first = leaf("hit-a", "First hit [[Target]]");
    const second = leaf("hit-b", "Second hit [[Target]]");
    const page: PageDto = {
      name: "Context", title: "Context", kind: "page", pre_block: null,
      blocks: [{ id: "outer", raw: "Outer context", collapsed: true, children: [
        { id: "parent-a", raw: "Parent A  ", collapsed: true, children: [first, leaf("sibling", "Nonmatching sibling")] },
        { id: "parent-b", raw: "   ", collapsed: false, children: [second] },
      ] }],
    };
    loadSingle(page);
    await bindTestHost();
    ResultsTicket.capture().adopt([first, second]);
    const save = vi.spyOn(backend(), "pageSubmit");
    const move = vi.spyOn(backend(), "pageMove");
    const renderGroup = () => <LiveRefGroup readAt={readNow().readAt} page={page.name} kind="page" blocks={[first, second]} surface={surface} showBreadcrumb eager />;
    let view = mount(renderGroup);
    const clickCrumb = (text: string, shiftKey = false) => {
      const crumb = [...view.root.querySelectorAll<HTMLElement>(".ref-crumb")].find((c) => c.textContent === text);
      expect(crumb).toBeDefined();
      crumb!.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey }));
    };
    try {
      await expect.poll(() => view.root.textContent).toContain("First hit");
      expect([...view.root.querySelectorAll(".ref-crumb-label")].map((c) => c.textContent)).toEqual(["Outer context", "Parent A  ", "Outer context", "…"]);
      const currentRoute = current().route();
      clickCrumb("Parent A  ", true);
      expect(rightSidebar()[0]).toMatchObject({ kind: "block", uuid: "parent-a", page: page.name });
      expect(view.root.textContent).not.toContain("Nonmatching sibling");
      clickCrumb("Parent A  ");
      await expect.poll(() => view.root.textContent).toContain("Nonmatching sibling");
      expect([...view.root.querySelectorAll(".ls-block")].map((b) => b.getAttribute("data-block-id")))
        .toEqual(["parent-a", "hit-a", "sibling", "hit-b"]);
      expect(doc.byId["parent-a"].collapsed).toBe(true);
      clickCrumb("Outer context");
      await expect.poll(() => view.root.querySelector('[data-block-id="outer"]')).not.toBeNull();
      // The expanded root is open; its collapsed descendant stays folded.
      expect(view.root.textContent).not.toContain("Nonmatching sibling");
      expect(view.root.querySelector('[data-block-id="parent-a"]')).not.toBeNull();
      expect(doc.byId["outer"].collapsed).toBe(true);
      expect(current().route()).toEqual(currentRoute);
      // Context expansion is view state: no page write and no pending input.
      expect(save).not.toHaveBeenCalled();
      expect(move).not.toHaveBeenCalled();
      expect(isDirty(page.name)).toBe(false);
      view.dispose();
      view = mount(renderGroup);
      await expect.poll(() => view.root.textContent).toContain("First hit");
      expect(view.root.querySelector('[data-block-id="parent-a"]')).toBeNull();
      expect(view.root.querySelector('[data-block-id="outer"]')).toBeNull();
    } finally {
      view.dispose();
    }
  });

  it("plain-clicks a hydrated ancestor without navigating or opening a sidebar (GH #526)", async () => {
    const { page, result } = hierarchy();
    loadSingle(page);
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={[result]} surface="ref" showBreadcrumb eager />
    ));
    try {
      await expect.poll(() => root.textContent).toContain("Root");
      const before = current().route();
      [...root.querySelectorAll<HTMLElement>(".ref-crumb")].find((c) => c.textContent === "Five")!.click();
      await expect.poll(() => root.querySelector(".ls-block")?.getAttribute("data-block-id")).toBe("ancestor-5");
      expect(root.textContent).toContain("Root");
      expect(current().route()).toEqual(before);
      expect(rightSidebar()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it("drops a source page read after its group unmounts", async () => {
    const { page, result } = hierarchy();
    let finish!: (value: PageRead) => void;
    const read = vi.spyOn(backend(), "getPage").mockImplementation(() =>
      new Promise((resolve) => { finish = resolve; }));
    const { dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={[result]} surface="ref" />
    ));
    await expect.poll(() => read.mock.calls.length).toBe(1);
    dispose();
    finish({ ...page, id: "pages/source.md" });
    await Promise.resolve();
    await Promise.resolve();
    expect(loadedPage(page.name), "I-20: a retired LiveRefGroup cannot populate the shared page store").toBeUndefined();
  });

  it("bounds a hit breadcrumb to the final three ancestors and marks omitted context", async () => {
    const { page, result } = hierarchy();
    const topLevel: BlockDto = {
      id: "top-level-hit",
      raw: "Top-level [[Target]]",
      collapsed: false,
      children: [],
      breadcrumb: [],
    };
    page.blocks.push(topLevel);
    loadSingle(page);
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={[result, topLevel]} surface="ref" showBreadcrumb />
    ));

    try {
      await expect.poll(() => root.querySelector(".ref-breadcrumb")?.textContent?.replace(/\s+/g, "").trim())
        .toBe("…›Three›Four›Five");
      expect(root.querySelectorAll(".ref-breadcrumb")).toHaveLength(1);
      expect(root.textContent).toContain("Top-level");
    } finally {
      dispose();
    }
  });

  it("renders one breadcrumb per shared parent and gathers siblings under it (OG group-by :block/parent)", async () => {
    const leaf = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
    const s1 = leaf("sib-1", "Sibling one [[Target]]");
    const s2 = leaf("sib-2", "Sibling two [[Target]]");
    const t1 = leaf("other-1", "Other [[Target]]");
    const page: PageDto = {
      name: "Grouped",
      title: "Grouped",
      kind: "page",
      pre_block: null,
      blocks: [
        { id: "parent-a", raw: "Parent A", collapsed: false, children: [s1, s2] },
        { id: "parent-b", raw: "Parent B", collapsed: false, children: [t1] },
      ],
    };
    loadSingle(page);
    const hit = (b: BlockDto, crumb: string) => ({ ...b, breadcrumb: [crumb] });
    // Interleaved on purpose: OG groups by parent, so the siblings join up.
    const blocks = [hit(s1, "Parent A"), hit(t1, "Parent B"), hit(s2, "Parent A")];
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={blocks} surface="query" showBreadcrumb />
    ));
    try {
      await expect.poll(() => root.querySelectorAll(".ref-breadcrumb").length).toBe(2);
      const crumbs = [...root.querySelectorAll(".ref-breadcrumb")].map((c) => c.textContent?.replace(/\s+/g, "").trim());
      expect(crumbs).toEqual(["ParentA", "ParentB"]);
      const text = root.textContent ?? "";
      expectOrderedIn(text, "Sibling one", "Sibling two", "Other");
    } finally {
      dispose();
    }
  });

  it("defaults the first descendant branch closed, keeps toggles view-local, and survives result-object refresh", async () => {
    const { page, result } = hierarchy();
    loadSingle(page);
    const [membership, setMembership] = createSignal([result]);
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={membership()} surface="ref" />
    ));

    try {
      await expect.poll(() => root.textContent).toContain("Child body");
      expect(root.textContent).not.toContain("Grandchild body");

      const childToggle = root.querySelector<HTMLElement>(
        '[data-block-id="ref-child"] > .block-main .collapse-toggle.has-children',
      );
      expect(childToggle).not.toBeNull();
      childToggle!.click();
      await expect.poll(() => root.textContent).toContain("Grandchild body");

      setMembership([{ ...result, breadcrumb: ["Changed object identity"] }]);
      await expect.poll(() => root.textContent).toContain("Grandchild body");

      setDoc("byId", "new-child", {
        id: "new-child",
        raw: "New child from a reactive source edit",
        collapsed: false,
        parent: "ref-child",
        page: page.name,
        children: [], ...blockNow(),
      });
      setDoc("byId", "ref-child", "children", ["ref-grandchild", "new-child"]);
      await expect.poll(() => root.textContent).toContain("New child from a reactive source edit");
      expect(doc.byId["ref-child"].collapsed).toBe(false);
      expect(doc.byId["ref-child"].raw).not.toContain("collapsed::");
    } finally {
      dispose();
    }
  });

  it("retains source collapse for the displayed hit root", async () => {
    const { page, result, sourceHit } = hierarchy();
    sourceHit.collapsed = true;
    result.collapsed = true;
    loadSingle(page);
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={page.name} kind={page.kind} blocks={[result]} surface="ref" />
    ));

    try {
      await expect.poll(() => root.textContent).toContain("Root");
      expect(root.textContent).not.toContain("Child body");
      expect(doc.byId["ref-root"].collapsed).toBe(true);
    } finally {
      dispose();
    }
  });

  it("aligns preview OutlineScope.collapsed with context roots and read-only session folds", async () => {
    const leaf = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
    // Case B: surface="preview" with showBreadcrumb and a collapsed ancestor expanded as context root.
    const hit: BlockDto = { ...leaf("hit-1", "Hit [[Target]]"), breadcrumb: ["Parent"] };
    const ctxPage: PageDto = {
      name: "PreviewContext", title: "PreviewContext", kind: "page", pre_block: null,
      blocks: [{ id: "par-1", raw: "Parent", collapsed: true, children: [hit, leaf("sib-1", "Sibling")] }],
    };
    loadSingle(ctxPage);
    let view = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page={ctxPage.name} kind="page" blocks={[hit]} surface="preview" showBreadcrumb eager />
    ));
    try {
      await expect.poll(() => view.root.textContent).toContain("Hit");
      const crumb = [...view.root.querySelectorAll<HTMLElement>(".ref-crumb")].find((c) => c.textContent === "Parent");
      expect(crumb).toBeDefined();
      crumb!.click();
      await expect.poll(() =>
        [...view.root.querySelectorAll(".ls-block")].map((b) => b.getAttribute("data-block-id")),
      ).toEqual(["par-1", "hit-1", "sib-1"]);
      const ctxScope = rowPositionOf(view.root.querySelector('[data-block-id="par-1"]'))?.scope;
      expect(ctxScope).toBeTruthy();
      expect(ctxScope!.collapsed?.("par-1", true)).toBe(false);
      expect(visibleOrder(ctxScope!)).toEqual(["par-1", "hit-1", "sib-1"]);
    } finally {
      view.dispose();
    }

    // Case C: surface="preview" on a read-only page where a stored-collapsed block is expanded via session fold.
    resetStore();
    const roRoot: BlockDto = { id: "ro-r1", raw: "RO root", collapsed: true, children: [leaf("ro-c1", "RO child")] };
    const roPage: PageDto = {
      name: "PreviewReadOnly", title: "PreviewReadOnly", kind: "page", pre_block: null, read_only: true,
      blocks: [roRoot],
    };
    loadSingle(roPage);
    view = mount(() => <LiveRefGroup readAt={readNow().readAt} page={roPage.name} kind="page" blocks={[roRoot]} surface="preview" eager />);
    try {
      await expect.poll(() =>
        [...view.root.querySelectorAll(".ls-block")].map((b) => b.getAttribute("data-block-id")),
      ).toEqual(["ro-r1"]);
      setFolds([copyIn(fileView, "ro-r1")], false, "collapse");
      await expect.poll(() =>
        [...view.root.querySelectorAll(".ls-block")].map((b) => b.getAttribute("data-block-id")),
      ).toEqual(["ro-r1", "ro-c1"]);
      const roScope = rowPositionOf(view.root.querySelector('[data-block-id="ro-r1"]'))?.scope;
      expect(roScope).toBeTruthy();
      expect(roScope!.collapsed?.("ro-r1", true)).toBe(false);
      expect(visibleOrder(roScope!)).toEqual(["ro-r1", "ro-c1"]);
    } finally {
      view.dispose();
    }
  });

  it("drag selection in a result group selects only drawn rows between start and end", async () => {
    const leaf = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
    const hitA = leaf("hit-a", "Hit A [[Target]]");
    const unseenX = leaf("unseen-x", "Unseen between A and Y");
    const hitY = leaf("hit-y", "Hit Y [[Target]]");
    const page: PageDto = {
      name: "DragResults", title: "DragResults", kind: "page", pre_block: null,
      blocks: [hitA, unseenX, hitY],
    };
    loadSingle(page);
    const { root, dispose } = mount(() => (
      <div data-pane-id="main">
        <LiveRefGroup readAt={readNow().readAt} page={page.name} kind="page" blocks={[hitY, hitA]} surface="ref" eager />
      </div>
    ));
    const uninstall = installBlockSelectionDrag();
    try {
      await expect.poll(() =>
        [...root.querySelectorAll(".ls-block")].map((b) => b.getAttribute("data-block-id")),
      ).toEqual(["hit-y", "hit-a"]);
      const rowY = root.querySelector<HTMLElement>('[data-block-id="hit-y"] .block-content-wrapper')!;
      const rowA = root.querySelector<HTMLElement>('[data-block-id="hit-a"] .block-content-wrapper')!;
      Object.defineProperty(document, "elementFromPoint", {
        configurable: true,
        value: (_x: number, y: number) => (y < 50 ? rowY : rowA),
      });
      for (const [fromEl, fromY, toY] of [[rowA, 80, 20], [rowY, 20, 80]] as const) {
        clearSelection();
        fromEl.dispatchEvent(new MouseEvent("mousedown", { button: 0, buttons: 1, bubbles: true, clientX: 50, clientY: fromY }));
        document.dispatchEvent(new MouseEvent("mousemove", { bubbles: true, cancelable: true, clientX: 50, clientY: toY, buttons: 1 }));
        document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true, clientX: 50, clientY: toY }));
        expect(selectedIds()).toEqual(["hit-y", "hit-a"]);
      }
    } finally {
      Reflect.deleteProperty(document, "elementFromPoint");
      clearSelection();
      uninstall();
      dispose();
    }
  });
});
