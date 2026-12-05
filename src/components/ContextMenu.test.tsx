import { journalFeedDestination } from "../dayDestination";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { ContextMenu, deletePageMenuLabel, pageMenuAvailability } from "./ContextMenu";
import { initParser } from "../render/parse";
import { blockProperty, pageByName, readPageProperty, resetStore, setPageProperty } from "../document";
import { expandBlockSelection, extendSelectionTo, selectBlock, selectedIds } from "../actions";
import { editingId, endEdit } from "../editorController";
import { type Node as StoreNode } from "../document/model";
import type { RenameDone } from "../types";
import { doc, setDoc } from "../document/model";
import { closeContextMenu, closeExportModal, closePageProps, exportModal, openContextMenu, openPageContextMenu, pagePropsPanel } from "../ui";
import { closeShareDialog, shareTarget } from "../shareState";
import { clearTransientLayersForTest, dismissTopTransient } from "../transientLayers";
import { backend } from "../backend";
import { clearClipboardPayload, peekClipboardPayload } from "../clipboard";
import { setToasts, toasts } from "../toasts";
import { current as currentRouter, paneRouter, resetPaneLayoutToSingle, splitPane } from "../navigation";
import { Toasts } from "./Toasts";
import { bindTestHost } from "../document/host/wiring.test.support";
import { conflictedInHost, openAsLoaded } from "./hostConflict.test.support";
import { loadFeed, reloadPage } from "../document/workingSet";
import { noteSeenAnswer, resetSeenForTests } from "../seen/seenState";
import { commentMarginHidden, persistCommentMarginHidden } from "../commentMarginPref";
import { setConflictInventory } from "../conflictQueue";
import { setBaseRev } from "../document/host/wiring";
import { isFavorite, seedFavorites, setFavorites } from "../favorites";
import * as nameIndex from "../nameIndex";

describe("PageMenu page-kind availability", () => {
  it("keeps rename page-only but exposes delete for pages and journals", () => {
    expect(pageMenuAvailability("page")).toEqual({ rename: true, delete: true });
    expect(pageMenuAvailability("journal")).toEqual({ rename: false, delete: true });
  });

  it("labels the delete action by page kind", () => {
    expect(deletePageMenuLabel("page")).toBe("Delete page");
    expect(deletePageMenuLabel("journal")).toBe("Delete journal");
  });
});

describe("BlockMenu — convert an outline into a grid (Show children as →)", () => {
  beforeAll(async () => {
    await initParser();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    clearClipboardPayload();
    resetStore();
    closeContextMenu();
    closeExportModal();
    clearTransientLayersForTest();
    document.body.innerHTML = "";
    setToasts([]);
  });

  function mount(node: () => JSX.Element): () => void {
    const root = document.createElement("div");
    document.body.appendChild(root);
    return render(node, root);
  }
  const node = (id: string, raw: string, parent: string | null, children: string[]): StoreNode => ({
    id, raw, collapsed: false, parent, page: "P", children,
  });
  function load(readOnly = false) {
    setDoc({
      byId: {
        parent: node("parent", "Parent", null, ["child"]),
        child: node("child", "Child", "parent", []),
        leaf: node("leaf", "Leaf", null, []),
      },
      pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["parent", "leaf"], format: "md", readOnly, guide: false }],
      feed: ["P"],
      loaded: true,
    });
  }
  const menuLabels = () => [...document.querySelectorAll(".ctx-item")].map((e) => e.textContent?.trim() ?? "");

  it("the page actions menu offers the current Show/Hide comments action without a keyboard", () => {
    load(); persistCommentMarginHidden(false);
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P", "page", true);
      const action = () => document.querySelector<HTMLButtonElement>('[data-page-action-id="comment-visibility"]')!;
      expect(action()?.textContent).toBe("Hide comments");
      action().click(); expect(commentMarginHidden()).toBe(true);
      openPageContextMenu(10, 10, "P", "page", true);
      expect(action()?.textContent).toBe("Show comments");
      action().click(); expect(commentMarginHidden()).toBe(false);
      openPageContextMenu(10, 10, "P", "page", false);
      expect(action()).toBeNull();
    } finally { dispose(); persistCommentMarginHidden(false); }
  });

  it("offers a durable new-tab destination for writable and read-only blocks", () => {
    for (const readOnly of [false, true]) {
      load(readOnly);
      const dispose = mount(() => <ContextMenu />);
      openContextMenu(10, 10, "leaf");
      expect(menuLabels()).toContain("Open in new tab");
      dispose();
      closeContextMenu();
      resetStore();
    }
  });

  it.each(["page", "writable block", "read-only block"])("GH #705: %s menu confirms a background tab", (source) => {
    load(source === "read-only block");
    const router = currentRouter();
    router.resetTabsToJournals();
    const before = router.activeTab();
    const count = router.tabs().length;
    const dispose = mount(() => <><ContextMenu /><Toasts /></>);
    try {
      if (source === "page") openPageContextMenu(10, 10, "P");
      else openContextMenu(10, 10, "leaf");
      const action = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(el => el.textContent?.trim() === "Open in new tab")!;
      action.click();
      expect(router.tabs()).toHaveLength(count + 1);
      expect(router.activeTab()).toBe(before);
      expect(toasts().some(toast => toast.message === "Opened in a new tab" && toast.text.kind === "msg" && !toast.sticky)).toBe(true);
      expect(document.querySelector(".toast-info .toast-msg")?.textContent).toBe("Opened in a new tab");
    } finally { dispose(); router.resetTabsToJournals(); }
  });

  // The long-left swipe opens this menu on the selected block as the analogue of
  // OG's mobile action bar (frontend/mobile/action_bar.cljs): Copy, Cut, Delete,
  // Copy ref and (iPad) Right sidebar. Card (SRS) and Copy url have no Tine
  // counterpart by decision (docs/BACKLOG.md: no flashcards; Tine registers no
  // URL scheme), so they are deliberately absent here.
  it("offers every OG action-bar action Tine can honour (Copy, Cut, Delete, Copy ref, Right sidebar)", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    expect(menuLabels()).toEqual(
      expect.arrayContaining(["Copy block", "Cut block", "Delete block", "Copy block ref", "Copy link", "Open in sidebar"]),
    );
    dispose();
  });

  it("offers block Properties… only on a writable block, opening the block scope (GH #164)", () => {
    load(true);
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    expect(menuLabels()).not.toContain("Properties…");
    closeContextMenu();
    resetStore();
    load();
    openContextMenu(30, 40, "leaf");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((el) => el.textContent?.trim() === "Properties…")!.click();
    expect(pagePropsPanel()).toMatchObject({ scope: { kind: "block", id: "leaf" }, x: 30, y: 40 });
    closePageProps();
    dispose();
  });

  it("refuses Make a template when its name inventory cannot be read", async () => {
    load();
    vi.spyOn(backend(), "listTemplateNames").mockRejectedValue(new Error("io:PermissionDenied"));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.includes("Make a template"))!.click();
    const input = document.querySelector<HTMLInputElement>(".ctx-template-name")!;
    input.value = "New template";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLElement>(".ctx-template-submit")!.click();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(blockProperty("leaf", "template")).toBeNull();
    expect(toasts().some((t) => t.kind === "error")).toBe(true);
    dispose();
  });

  it("refuses a duplicate template name without requesting insertion bodies", async () => {
    load();
    vi.spyOn(backend(), "listTemplateNames").mockResolvedValue(["Existing"]);
    const bodies = vi.spyOn(backend(), "listTemplates");
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find(item => item.textContent?.includes("Make a template"))!.click();
    const input = document.querySelector<HTMLInputElement>(".ctx-template-name")!;
    input.value = "existing"; input.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLElement>(".ctx-template-submit")!.click();
    await vi.waitFor(() => expect(toasts().some(t => t.kind === "error")).toBe(true));
    expect(blockProperty("leaf", "template")).toBeNull();
    expect(bodies).not.toHaveBeenCalled();
    dispose();
  });

  it("rechecks writability after reading names before Make a template", async () => {
    load();
    let finish!: (templates: []) => void;
    vi.spyOn(backend(), "listTemplateNames").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.includes("Make a template"))!.click();
    const input = document.querySelector<HTMLInputElement>(".ctx-template-name")!;
    input.value = "Read only";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLElement>(".ctx-template-submit")!.click();
    setDoc("pages", 0, "readOnly", true);
    finish([]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(blockProperty("leaf", "template")).toBeNull();
    expect(toasts().some((t) => t.kind === "success")).toBe(false);
    expect(toasts().some((t) => t.kind === "error")).toBe(true);
    dispose();
  });

  it("I-20: finishes Make a template for the submitted block after its menu closed", async () => {
    load();
    let finish!: (templates: []) => void;
    vi.spyOn(backend(), "listTemplateNames").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.includes("Make a template"))!.click();
    const input = document.querySelector<HTMLInputElement>(".ctx-template-name")!;
    input.value = "Late template";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLElement>(".ctx-template-submit")!.click();
    // Dismissing the menu retires the Match accessor that backs `props.id`.
    closeContextMenu();
    finish([]);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(blockProperty("leaf", "template")).toBe("Late template");
    expect(toasts().some((t) => t.kind === "success")).toBe(true);
    dispose();
  });

  it("does not mark a colliding block in the new graph as a template", async () => {
    load();
    let finish!: (templates: Awaited<ReturnType<ReturnType<typeof backend>["listTemplateNames"]>>) => void;
    vi.spyOn(backend(), "listTemplateNames").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    const make = [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.includes("Make a template"));
    expect(make).toBeDefined();
    make!.click();
    const input = document.querySelector<HTMLInputElement>(".ctx-template-name")!;
    input.value = "Old graph template";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector<HTMLElement>(".ctx-template-submit")!.click();
    resetStore();
    load();
    finish([]);
    await Promise.resolve();
    await Promise.resolve();
    expect(blockProperty("leaf", "template")).toBeNull();
    dispose();
  });

  it.each(["md", "org"] as const)("sets short text in tine.icon and removes a page icon from the menu through the %s property writer", async (format) => {
    load();
    setDoc("pages", 0, "format", format);
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P", "page", true);
      const actions = [...document.querySelectorAll<HTMLElement>("[data-page-action-id]")].map(el => el.dataset.pageActionId);
      expect(actions.indexOf("set-page-icon")).toBe(actions.indexOf("page-properties") + 1);
      document.querySelector<HTMLButtonElement>('[data-page-action-id="set-page-icon"]')!.click();
      const input = document.querySelector<HTMLInputElement>('[data-page-icon-input]')!;
      input.value = "AB";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      expect(readPageProperty("P", "tine.icon")).toBe("AB");
      expect(readPageProperty("P", "icon")).toBeNull();
      expect(pageByName("P")?.preBlock).toContain(format === "org" ? "#+tine.icon: AB" : "tine.icon:: AB");
      openPageContextMenu(10, 10, "P", "page", true);
      document.querySelector<HTMLButtonElement>('[data-page-action-id="remove-page-icon"]')!.click();
      expect(readPageProperty("P", "tine.icon")).toBeNull();
      expect(readPageProperty("P", "icon")).toBeNull();
    } finally { dispose(); }
  });

  // D-20261018-IC1: `icon::` is the OG-visible fallback. A page that already has only `icon::` is edited
  // in place (one property, still shown by OG); Remove clears both so a shadowed fallback cannot return.
  it("edits a legacy icon:: in place and removes both icon properties", async () => {
    load();
    reloadPage({ name: "P", title: "P", kind: "page", id: pageByName("P")!.id, pre_block: "icon:: 🏁",
      blocks: [{ id: "legacy", raw: "Body", collapsed: false, children: [] }] });
    const dispose = mount(() => <ContextMenu />);
    try {
      const set = (value: string) => {
        openPageContextMenu(10, 10, "P", "page", true);
        document.querySelector<HTMLButtonElement>('[data-page-action-id="set-page-icon"]')!.click();
        const input = document.querySelector<HTMLInputElement>('[data-page-icon-input]')!;
        input.value = value;
        input.dispatchEvent(new Event("input", { bubbles: true }));
        input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      };
      set("AB");
      expect(readPageProperty("P", "icon")).toBe("AB");
      expect(readPageProperty("P", "tine.icon")).toBeNull();
      setPageProperty("P", "tine.icon", "CD");
      set("EF");
      expect(readPageProperty("P", "tine.icon")).toBe("EF");
      expect(readPageProperty("P", "icon")).toBe("AB");
      openPageContextMenu(10, 10, "P", "page", true);
      document.querySelector<HTMLButtonElement>('[data-page-action-id="remove-page-icon"]')!.click();
      expect(readPageProperty("P", "tine.icon")).toBeNull();
      expect(readPageProperty("P", "icon")).toBeNull();
    } finally { dispose(); }
  });

  it("refuses an icon draft after the page is replaced", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P", "page", true);
      document.querySelector<HTMLButtonElement>('[data-page-action-id="set-page-icon"]')!.click();
      const input = document.querySelector<HTMLInputElement>('[data-page-icon-input]')!;
      input.value = "AB";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      reloadPage({ name: "P", title: "P", kind: "page", id: pageByName("P")!.id, pre_block: "icon:: external",
        blocks: [{ id: "external", raw: "External body", collapsed: false, children: [] }] });
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      expect(readPageProperty("P", "icon")).toBe("external");
      expect(toasts().some(toast => toast.kind === "error" && toast.message.includes("reopen"))).toBe(true);
    } finally { dispose(); }
  });

  it("does not delete a colliding page after an old graph confirmation", async () => {
    load();
    // Bound: a delete could reach the host, so the refusal is the menu's.
    await bindTestHost();
    let finish!: (confirmed: boolean) => void;
    vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true);
    const action = [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((item) => item.textContent?.includes("Delete page"));
    expect(action).toBeDefined();
    action!.click();
    resetStore();
    load();
    finish(true);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(remove).not.toHaveBeenCalled();
    dispose();
  });

  it.each([true, false])("refuses Delete after the loaded file changes during confirmation (explicit path %s)", async (explicit) => {
    load();
    setDoc("pages", 0, "id", "pages/one.md");
    // Bound: a delete could reach the host, so the refusal is the menu's.
    await bindTestHost();
    let finish!: (confirmed: boolean) => void;
    vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, { name: "P", pageKind: "page", ...(explicit ? { path: "pages/one.md" } : {}) }, true);
    [...document.querySelectorAll<HTMLElement>(".ctx-item")].find((item) => item.textContent?.includes("Delete page"))!.click();
    // Same graph, new unique title claimant while native confirm is unanswered.
    setDoc("pages", 0, "id", "pages/two.md");
    finish(true);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(remove).not.toHaveBeenCalled();
    expect(pageByName("P")?.id).toBe("pages/two.md");
    dispose();
  });

  it("reopening a page menu replaces the previous file target", async () => {
    load(); setDoc("pages", 0, "id", "pages/one.md");
    const host = await bindTestHost();
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, { name: "P", pageKind: "page", path: "pages/one.md" }, true);
    setDoc("pages", 0, "id", "pages/two.md");
    openPageContextMenu(10, 10, { name: "P", pageKind: "page", path: "pages/two.md" }, true);
    const action = document.querySelector<HTMLElement>('[data-page-action-id="delete-page"]');
    expect(action).not.toBeNull();
    action!.click();
    await vi.waitFor(() => expect(remove).toHaveBeenCalledWith(host.session, "P", "page", "pages/two.md"));
    dispose();
  });

  it("GH #978: a file sharing its page name with another deletes exactly that file at its loaded revision", async () => {
    load();
    setDoc("pages", 0, "id", "pages/笔记集/P.md");
    const host = await bindTestHost();
    setBaseRev("P", "rev-loaded");
    seedFavorites(["P"]);
    setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [{
      id: "name:p", source: "duplicate-name", page_name: "P", page_path: "pages/P.md", kind: "page",
      sides: [
        { role: "mine", label: "pages/P.md", path: "pages/P.md", kind: "page" },
        { role: "theirs", label: "pages/笔记集/P.md", path: "pages/笔记集/P.md", kind: "page" },
      ], markers: [] }] });
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const byName = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const byFile = vi.spyOn(backend(), "pageDeleteFile").mockResolvedValue("applied");
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, { name: "P", pageKind: "page", path: "pages/笔记集/P.md" }, true);
      expect(document.querySelector('[data-page-action-id="delete-page"]')).toBeNull();
      const action = document.querySelector<HTMLElement>('[data-page-action-id="delete-file"]')!;
      expect(action.textContent).toBe("Delete file “pages/笔记集/P.md”");
      action.click();
      await vi.waitFor(() => expect(byFile).toHaveBeenCalledWith(host.session, "pages/笔记集/P.md", "rev-loaded"));
      expect(confirm.mock.calls[0][0]).toContain("pages/笔记集/P.md");
      expect(byName).not.toHaveBeenCalled();
      await vi.waitFor(() => expect(toasts().some((t) => t.message === "Deleted “pages/笔记集/P.md”")).toBe(true));
      expect(pageByName("P")).toBeUndefined();
      // The name lives on in pages/P.md, so its favorite stays.
      expect(isFavorite("P", "page")).toBe(true);
      // Without a twin, the same menu deletes by name.
      setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
      load(); setDoc("pages", 0, "id", "pages/P.md");
      openPageContextMenu(10, 10, { name: "P", pageKind: "page", path: "pages/P.md" }, true);
      expect(document.querySelector('[data-page-action-id="delete-file"]')).toBeNull();
      expect(document.querySelector('[data-page-action-id="delete-page"]')?.textContent).toBe("Delete page");
    } finally { dispose(); setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] }); }
  });

  it("deletes a selected journal and removes its favorite from the page menu", async () => {
    const name = "Nov 9th, 2026";
    const path = "journals/2026_11_09.md";
    const page = { name, title: name, id: path, day: 20261109, kind: "journal" as const, pre_block: null, blocks: [], rev: "loaded" };
    const host = await bindTestHost();
    expect(loadFeed([page])).toBe("published");
    setFavorites([{ name, kind: "journal" }]);
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const byName = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const byFile = vi.spyOn(backend(), "pageDeleteFile");
    const dispose = mount(() => <ContextMenu />);
    try {
      expect(isFavorite(name, "journal")).toBe(true);
      openPageContextMenu(10, 10, journalFeedDestination(page)!, true);
      const action = document.querySelector<HTMLElement>('[data-page-action-id="delete-journal"]');
      expect(action?.textContent).toBe("Delete journal");
      action!.click();
      await vi.waitFor(() => expect(byName).toHaveBeenCalledWith(host.session, name, "journal", path));
      await vi.waitFor(() => expect(isFavorite(name, "journal")).toBe(false));
      expect(byFile).not.toHaveBeenCalled();
    } finally { dispose(); setFavorites([]); }
  });

  it("offers named Rename and Delete from a link and reports the duplicate files", async () => {
    load();
    const winner = "pages/P.md";
    const twin = "pages/x.md";
    setDoc("pages", 0, "id", twin);
    const host = await bindTestHost();
    setBaseRev("P", "rev-loaded");
    setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [{
      id: "name:p", source: "duplicate-name", page_name: "P", page_path: winner, kind: "page",
      sides: [
        { role: "mine", label: winner, path: winner, kind: "page" },
        { role: "theirs", label: twin, path: twin, kind: "page" },
      ], markers: [] }] });
    vi.spyOn(nameIndex, "createNamedResolution").mockReturnValue(() => ({
      kind: "existing", id: winner, others: [twin], destination: null, day: null,
    }));
    const offer = vi.spyOn(backend(), "renameOffer").mockRejectedValue({ refused: {
      kind: "duplicateFiles", files: [winner, twin],
    } });
    const rename = vi.spyOn(backend(), "renamePage");
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const byName = vi.spyOn(backend(), "pageDelete").mockRejectedValue(
      `these files claim the same page: “${winner}”, “${twin}”`,
    );
    const byFile = vi.spyOn(backend(), "pageDeleteFile").mockResolvedValue("applied");
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P");
      const renameAction = document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]');
      expect(renameAction).not.toBeNull();
      expect(document.querySelector('[data-page-action-id="delete-page"]')).not.toBeNull();
      expect(document.querySelector('[data-page-action-id="delete-file"]')).toBeNull();
      renameAction!.click();
      const input = document.querySelector<HTMLInputElement>(".ctx-rename-name")!;
      input.value = "Q";
      input.dispatchEvent(new Event("input", { bubbles: true }));
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      await vi.waitFor(() => expect(toasts().map(toast => toast.message)).toContainEqual(
        expect.stringContaining(`Cannot rename: these files claim the same page: ${winner}, ${twin}`),
      ));
      expect(offer).toHaveBeenCalledExactlyOnceWith("P", "Q", winner);
      expect(rename).not.toHaveBeenCalled();

      openPageContextMenu(10, 10, "P");
      document.querySelector<HTMLButtonElement>('[data-page-action-id="delete-page"]')!.click();
      await vi.waitFor(() => expect(toasts().map(toast => toast.message)).toContainEqual(
        expect.stringMatching(/Delete failed.*these files claim the same page/),
      ));
      expect(confirm.mock.calls[0][0]).not.toContain(twin);
      expect(byName).toHaveBeenCalledExactlyOnceWith(host.session, "P", "page", twin);
      expect(byFile).not.toHaveBeenCalled();
      expect(pageByName("P")?.id).toBe(twin);
    } finally {
      dispose();
      setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
    }
  });

  it("retires the deleted file from all pane and tab histories after a name-only Delete", async () => {
    load();
    const path = "pages/P.md";
    setDoc("pages", 0, "id", path);
    const host = await bindTestHost();
    const named = { kind: "page", name: "P", pageKind: "page" } as const;
    const exact = { ...named, path };
    const staleTitle = { ...exact, name: "Previous title" };
    const otherFile = { ...named, path: "pages/other.md" };
    const home = { kind: "journals" } as const;
    resetPaneLayoutToSingle({ activeIndex: 0, tabs: [
      { history: [exact, home, named], pos: 1, pinned: false },
      { history: [otherFile, staleTitle], pos: 1, pinned: false },
    ] });
    const main = paneRouter("main");
    main.openInNewTab(exact, true);
    await main.closeTab(main.activeId());
    const right = paneRouter(splitPane("main", "row", { focusNew: false, snapshot: {
      activeIndex: 0, tabs: [{ history: [exact], pos: 0, pinned: false }],
    } })!);
    expect(right.route()).toEqual(exact);
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P");
      document.querySelector<HTMLButtonElement>('[data-page-action-id="delete-page"]')!.click();
      await vi.waitFor(() => expect(pageByName("P")).toBeUndefined());
      expect(remove).toHaveBeenCalledExactlyOnceWith(host.session, "P", "page", path);
      expect(right.route()).toEqual(home);
      expect(main.tabs().map(tab => tab.history)).toEqual([[home], [otherFile]]);
      main.reopenClosedTab();
      expect(main.tabs()).toHaveLength(2);
    } finally {
      dispose();
      resetPaneLayoutToSingle();
    }
  });

  it("GH #687: delete failure toast carries the storage refusal", async () => {
    load();
    await bindTestHost();
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    vi.spyOn(backend(), "pageDelete").mockRejectedValue(new Error("Storage permission denied"));
    const dispose = mount(() => <ContextMenu />);
    try {
      openPageContextMenu(10, 10, "P", "page", true);
      document.querySelector<HTMLElement>('[data-page-action-id="delete-page"]')!.click();
      await vi.waitFor(() => expect(toasts().some(t => t.message.includes("Delete failed") && t.message.includes("Storage permission denied"))).toBe(true));
      expect(toasts().find(t => t.message.includes("Delete failed"))?.text.kind).toBe("msg");
      expect(pageByName("P")).toBeDefined();
    } finally { dispose(); }
  });

  it("context Copy/Cut block each leave a fresh exact private payload", async () => {
    load();
    setDoc("byId", "parent", "raw", "Parent\nid:: 11111111-1111-1111-1111-111111111111");
    setDoc("byId", "child", "raw", "Child\ncollapsed:: true\nid:: 22222222-2222-2222-2222-222222222222");
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const dispose = mount(() => <ContextMenu />);
    const click = (label: string) => {
      const item = [...document.querySelectorAll<HTMLElement>(".ctx-item")]
        .find((el) => el.textContent?.trim() === label);
      expect(item).toBeDefined();
      item!.click();
    };

    openContextMenu(10, 10, "parent");
    click("Copy block");
    expect(peekClipboardPayload()).toMatchObject({
      op: "copy",
      blocks: [{
        raw: "Parent\nid:: 11111111-1111-1111-1111-111111111111",
        children: [{ raw: "Child\ncollapsed:: true\nid:: 22222222-2222-2222-2222-222222222222" }],
      }],
    });

    document.dispatchEvent(new Event("copy", { bubbles: true }));
    expect(peekClipboardPayload()).toBeNull();

    openContextMenu(10, 10, "parent");
    click("Cut block");
    await vi.waitFor(() => expect(doc.byId.parent).toBeUndefined());
    expect(peekClipboardPayload()).toMatchObject({
      op: "cut",
      sourcePages: [{ name: "P", kind: "page", generation: expect.any(Number) }],
    });
    expect(peekClipboardPayload()?.blocks[0].children[0].raw).toContain("collapsed:: true");
    expect(doc.byId.parent).toBeUndefined();
    dispose();
  });

  it("does not let a pending menu Cut remove a later blank selection of the same blocks (GH #793)", async () => {
    load();
    let finish!: () => void;
    vi.spyOn(backend(), "writeRich").mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    const dispose = mount(() => <ContextMenu />);
    const scope = { roots: ["parent", "leaf"] };
    selectBlock("parent", scope);
    extendSelectionTo("leaf", scope);
    const ids = selectedIds();
    openContextMenu(10, 10, "parent");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((el) => el.textContent?.trim() === "Cut blocks")!.click();
    expect(expandBlockSelection({ scope, surface: "main" })).toBe(true);
    expect(selectedIds()).toEqual(ids);
    finish();
    await vi.waitFor(() => expect(peekClipboardPayload()?.op).toBe("copy"));
    expect(doc.byId.parent).toBeDefined();
    expect(doc.byId.leaf).toBeDefined();
    dispose();
  });

  it("keeps a block when the clipboard rejects Cut", async () => {
    load();
    vi.spyOn(backend(), "writeRich").mockRejectedValue(new Error("clipboard denied"));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "parent");
    const cut = [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((el) => el.textContent?.trim() === "Cut block");
    cut!.click();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(doc.byId.parent).toBeDefined();
    expect(peekClipboardPayload()).toBeNull();
    dispose();
  });

  it("keeps an edited block and its children when Cut resolves after the edit", async () => {
    load();
    let finish!: () => void;
    vi.spyOn(backend(), "writeRich").mockReturnValue(new Promise<void>((resolve) => { finish = resolve; }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "parent");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((el) => el.textContent?.trim() === "Cut block")!.click();
    setDoc("byId", "child", "raw", "Edited during clipboard write");
    finish();
    await vi.waitFor(() => expect(peekClipboardPayload()?.op).toBe("copy"));
    expect(doc.byId.parent).toBeDefined();
    expect(doc.byId.child.raw).toBe("Edited during clipboard write");
    dispose();
  });

  it("reports block Copy only after a successful clipboard write", async () => {
    load();
    let reject!: (error: Error) => void;
    vi.spyOn(backend(), "writeRich").mockReturnValue(new Promise<void>((_, fail) => { reject = fail; }));
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "parent");
    [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((el) => el.textContent?.trim() === "Copy block")!.click();
    expect(toasts().some((toast) => toast.message === "Copied block")).toBe(false);
    reject(new Error("clipboard denied"));
    await vi.waitFor(() => expect(toasts().some((toast) => toast.kind === "error")).toBe(true));
    expect(toasts().some((toast) => toast.message === "Copied block")).toBe(false);
    dispose();
  });

  it("keeps page references in Copy as and removes the duplicate Markdown row", async () => {
    load();
    const write = vi.spyOn(backend(), "writeText").mockResolvedValue();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page");
    expect(document.querySelector('[data-page-action-id="copy-page-markdown"]')).toBeNull();
    const copyAs = document.querySelector('[data-page-action-id="copy-as"]')!;
    expect(copyAs.textContent).toContain("Copy as");
    copyAs.querySelector<HTMLButtonElement>('[data-page-action-id="copy-page-ref"]')!.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith("[[P]]"));
    dispose();
  });

  // GH #418 follow-up: block menus offer "Copy block embed", but a page's "···" menu had no way to get
  // `{{embed [[PAGE]]}}` onto the clipboard. Copying only reads: it never changes the page.
  it("offers Copy page embed in the page menu's Copy as and copies {{embed [[PAGE]]}}", async () => {
    load();
    const write = vi.spyOn(backend(), "writeText").mockResolvedValue();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page");
    const item = document.querySelector<HTMLButtonElement>('[data-page-action-id="copy-as"] [data-page-action-id="copy-page-embed"]')!;
    expect(item.textContent).toBe("Copy page embed");
    item.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith("{{embed [[P]]}}"));
    dispose();
  });

  it("offers 'Show children as →' on a bullet WITH children and flips tine.view to grid", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "parent");
    expect(menuLabels().some((l) => l.startsWith("Show children as"))).toBe(true);

    const grid = [...document.querySelectorAll(".ctx-submenu-menu .ctx-item")].find((e) =>
      e.textContent?.includes("Grid")
    ) as HTMLElement | undefined;
    grid!.click();
    expect(blockProperty("parent", "tine.view")).toBe("grid");
    dispose();
  });

  it("offers exact-file actions only when invoked from a real page title", () => {
    load();
    const dispose = mount(() => <ContextMenu />);

    openPageContextMenu(10, 10, "P", "page");
    expect(menuLabels()).not.toContain("Show in folder");
    closeContextMenu();

    openPageContextMenu(10, 10, "P", "page", true);
    expect(menuLabels()).toContain("Show in folder");
    expect(menuLabels()).toContain("Open with default app");
    dispose();
  });

  it("exposes stable semantic page actions and focuses the first item", async () => {
    load();
    const trigger = document.createElement("button");
    trigger.dataset.pageActionsTrigger = "";
    document.body.appendChild(trigger);
    const dispose = mount(() => <ContextMenu />);

    openPageContextMenu(10, 10, "P", "page", true, trigger);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    await Promise.resolve();

    const menu = document.querySelector<HTMLElement>('.ctx-menu[role="menu"]');
    expect(menu?.getAttribute("aria-label")).toBe("Page actions");
    const ids = [...document.querySelectorAll<HTMLElement>('[role="menuitem"][data-page-action-id]')]
      .map((item) => item.dataset.pageActionId);
    expect(ids).toEqual([
      "open",
      "open-sidebar",
      "open-new-tab",
      "favorite-toggle",
      "comment-visibility",
      "copy-as", "copy-page-ref", "copy-page-embed", "copy-link",
      "copy-export",
      "share",
      "export-pdf",
      "show-in-folder",
      "open-default-app",
      "page-properties",
      "set-page-icon",
      "rename-page",
      "delete-page",
    ]);
    expect(document.activeElement).toBe(document.querySelector('[data-page-action-id="open"]'));
    dispose();
  });

  it("wraps page-menu arrow navigation and honors Home and End", async () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    const menu = document.querySelector<HTMLElement>('.ctx-menu[role="menu"]')!;
    const activeId = () => (document.activeElement as HTMLElement | null)?.dataset.pageActionId;
    const press = (key: string) => document.activeElement?.dispatchEvent(
      new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }),
    );

    expect(activeId()).toBe("open");
    press("ArrowUp");
    expect(activeId()).toBe("delete-page");
    press("ArrowDown");
    expect(activeId()).toBe("open");
    press("End");
    expect(activeId()).toBe("delete-page");
    press("Home");
    expect(activeId()).toBe("open");
    menu.querySelector<HTMLElement>('[data-page-action-id="copy-as"]')!.focus();
    press("ArrowDown");
    expect(activeId()).toBe("copy-page-ref");
    press("ArrowDown");
    expect(activeId()).toBe("copy-page-embed");
    press("ArrowDown");
    expect(activeId()).toBe("copy-link");
    dispose();
  });

  it("offers name-only rename for an unloaded alias link without inventing file actions", async () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "Alias Source", "page", false);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    expect(document.querySelector('[data-page-action-id="rename-page"]')).not.toBeNull();
    expect(document.querySelector('[data-page-action-id="delete-page"]')).toBeNull();
    document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    expect(document.querySelector<HTMLInputElement>('.ctx-rename-name')?.value).toBe("Alias Source");
    dispose();
  });

  it("keeps unloaded Guide names and stale pinned paths out of name-only rename", async () => {
    load();
    for (const target of [
      { name: "Tine-guide/Guide", pageKind: "page" as const },
      { name: "Missing", pageKind: "page" as const, path: "pages/Missing.md" },
    ]) {
      const dispose = mount(() => <ContextMenu />);
      openPageContextMenu(10, 10, target, false);
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      expect(document.querySelector('[data-page-action-id="rename-page"]')).toBeNull();
      dispose();
    }
  });

  it("uses two Escape rungs for inline rename before restoring the ellipsis", async () => {
    load();
    const trigger = document.createElement("button");
    trigger.dataset.pageActionsTrigger = "";
    document.body.appendChild(trigger);
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true, trigger);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

    document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    await Promise.resolve();
    expect(document.activeElement).toBe(document.querySelector(".ctx-rename-name"));

    expect(dismissTopTransient("escape")).toBe(true);
    await Promise.resolve();
    expect(document.querySelector('.ctx-menu[role="menu"]')).not.toBeNull();
    expect(document.activeElement).toBe(document.querySelector('[data-page-action-id="rename-page"]'));

    expect(dismissTopTransient("escape")).toBe(true);
    await Promise.resolve();
    expect(document.querySelector('.ctx-menu[role="menu"]')).toBeNull();
    expect(document.activeElement).toBe(trigger);
    dispose();
  });

  // G3 finding 2 (og 12b follow-up): the rename's own refresh bumps the graph
  // epoch, which retired the owner the menu captured before the rename, so a
  // successful rename or merge from the menu neither opened the page nor said so.
  it.each(["renamed", "merged"] as const)("opens the page and confirms after a menu rename that %s", async (outcome) => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    vi.spyOn(backend(), "resolvePage").mockImplementation(async (name) => name === "Q"
      ? (outcome === "merged" ? { kind: "existing", id: "pages/Q.md", others: [] } : { kind: "absent", id: "pages/Q.md" })
      : { kind: "existing", id: "pages/P.md", others: [] });
    vi.spyOn(backend(), "confirm").mockResolvedValue(true);
    // The browser mock refuses the rename probe (ADR 0081): fake the plain-rename offer.
    vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
    const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ outcome, touched: [{ path: "pages/P.md", moved: true }], renamed: [{ from: "P", to: "Q", path: "pages/P.md" }] });
    document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    await Promise.resolve();
    const input = document.querySelector<HTMLInputElement>(".ctx-rename-name")!;
    input.value = "Q";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(toasts().map((toast) => toast.message)).toContain(outcome === "merged" ? "Merged into “Q”" : "Renamed to “Q”"));
    expect(rename).toHaveBeenCalledOnce();
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Q" });
    dispose();
  });

  it("keeps the route when the user moved on during a menu rename", async () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "absent", id: "pages/Q.md" });
    // The browser mock refuses the rename probe (ADR 0081): fake the plain-rename offer.
    vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
    let finish!: (value: RenameDone) => void;
    vi.spyOn(backend(), "renamePage").mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
    document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    await Promise.resolve();
    const input = document.querySelector<HTMLInputElement>(".ctx-rename-name")!;
    input.value = "Q";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(finish).toBeDefined());
    currentRouter().openPageTarget({ name: "Elsewhere", pageKind: "page" });
    finish({ outcome: "renamed", touched: [], renamed: [{ from: "P", to: "Q", path: null }] });
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Elsewhere" });
    expect(toasts().map((toast) => toast.message)).not.toContain("Renamed to “Q”");
    dispose();
  });

  it("restores the ellipsis after outside dismissal", async () => {
    load();
    const trigger = document.createElement("button");
    trigger.dataset.pageActionsTrigger = "";
    document.body.appendChild(trigger);
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true, trigger);
    await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    document.querySelector<HTMLElement>(".ctx-overlay")!.click();
    await Promise.resolve();
    expect(document.querySelector('.ctx-menu[role="menu"]')).toBeNull();
    expect(document.activeElement).toBe(trigger);
    dispose();
  });

  it("preserves mutable/read-only page and journal action availability", async () => {
    load(true);
    const dispose = mount(() => <ContextMenu />);
    const ids = () => [...document.querySelectorAll<HTMLElement>("[data-page-action-id]")]
      .map((item) => item.dataset.pageActionId);

    openPageContextMenu(10, 10, "P", "page", true);
    expect(ids()).toEqual([
      "open", "open-sidebar", "open-new-tab", "favorite-toggle", "comment-visibility",
      "copy-as", "copy-page-ref", "copy-page-embed", "copy-link", "copy-export", "share", "export-pdf",
      "show-in-folder", "open-default-app",
    ]);
    closeContextMenu();

    setDoc("pages", 0, "readOnly", false);
    setDoc("pages", 0, "name", "2000-01-01");
    setDoc("pages", 0, "title", "2000-01-01");
    setDoc("pages", 0, "kind", "journal");
    setDoc("pages", 0, "id", "journals/2000_01_01.md");
    setDoc("pages", 0, "day", 20000101);
    openPageContextMenu(10, 10, "2000-01-01", "journal", true);
    expect(ids()).toEqual([
      "open", "open-sidebar", "open-new-tab", "favorite-toggle", "comment-visibility",
      "copy-as", "copy-page-ref", "copy-page-embed", "copy-link", "copy-export", "share", "export-pdf",
      "show-in-folder", "open-default-app", "page-properties",
      "set-page-icon",
      "carry-unfinished", "delete-journal",
    ]);
    dispose();
  });

  it("offers Mark page seen only where a git read answered and the page has a file (ADR 0079)", async () => {
    load();
    setDoc("pages", 0, "id", "pages/P.md");
    const mark = vi.spyOn(backend(), "markPageSeen").mockResolvedValue(undefined);
    const dispose = mount(() => <ContextMenu />);
    const item = () => document.querySelector<HTMLElement>('[data-page-action-id="seen-mark"]');
    resetSeenForTests();
    openPageContextMenu(10, 10, "P", "page", true);
    expect(item()).toBeNull();
    closeContextMenu();
    noteSeenAnswer(true);
    openPageContextMenu(10, 10, "P", "page", true);
    expect(item()?.textContent?.trim()).toBe("Mark page seen");
    item()!.click();
    await vi.waitFor(() => expect(mark).toHaveBeenCalledWith("p", "pages/P.md"));
    resetSeenForTests();
    dispose();
  });

  it("opens the shared export modal with the page root forest and preserves PDF", () => {
    load();
    const dispose = mount(() => <ContextMenu />);

    openPageContextMenu(10, 10, "P", "page", true);
    expect(menuLabels()).not.toContain("Copy page as Markdown");
    expect(menuLabels()).toContain("Export to PDF…");
    document.querySelector<HTMLButtonElement>('[data-page-action-id="copy-export"]')!.click();

    expect(exportModal()).toEqual({ ids: ["parent", "leaf"] });
    dispose();
  });

  it("opens the share dialog for the page from the page menu", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openPageContextMenu(10, 10, "P", "page", true);
    document.querySelector<HTMLButtonElement>('[data-page-action-id="share"]')!.click();
    expect(shareTarget()).toEqual({ page: "P" });
    closeShareDialog();
    dispose();
  });

  it("does NOT offer it on a childless bullet (nothing to lay out)", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");
    expect(menuLabels().some((l) => l.startsWith("Show children as"))).toBe(false);
    dispose();
  });

  it("offers Auto beside explicit heading levels and uses the shared transition", () => {
    load();
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "leaf");

    const auto = document.querySelector<HTMLButtonElement>('[title="Automatic heading"]');
    expect(auto).not.toBeNull();
    auto!.click();
    expect(blockProperty("leaf", "heading")).toBe("true");
    dispose();
  });

  it("offers only view/copy actions on a read-only page", () => {
    load(true);
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "parent");
    const labels = menuLabels();
    expect(labels).toContain("Zoom into block");
    expect(labels).toContain("Copy block");
    expect(labels).not.toContain("Delete block");
    expect(labels).not.toContain("Collapse all");
    expect(labels).not.toContain("Numbered list");
    expect(document.querySelector(".ctx-headings")).toBeNull();
    dispose();
  });
});

// GH #480. The keyboard route to "a block above this one" is Enter at offset 0,
// which splits. A code block owns its own Enter key (it inserts a newline and
// never splits), so when a code block is the FIRST block of a page there is
// neither a keyboard route nor an earlier block to insert after — the top of the
// page was simply unreachable. `blockActions` now carries the route.
describe("BlockMenu — insert a block above (GH #480)", () => {
  beforeAll(async () => {
    await initParser();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    endEdit("page-navigation");
    resetStore();
    closeContextMenu();
    clearTransientLayersForTest();
    document.body.innerHTML = "";
  });

  function mount(node: () => JSX.Element): () => void {
    const root = document.createElement("div");
    document.body.appendChild(root);
    return render(node, root);
  }

  const CODE = "```js\nconst a = 1;\n```";

  /** A page whose FIRST root is a code block — the reporter's shape exactly. */
  function loadCodeFirst() {
    setDoc({
      byId: {
        code: { id: "code", raw: CODE, collapsed: false, parent: null, page: "P", children: [] },
        after: { id: "after", raw: "plain text", collapsed: false, parent: null, page: "P", children: [] },
      },
      pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["code", "after"], format: "md", readOnly: false, guide: false }],
      feed: ["P"],
      loaded: true,
    });
  }

  function clickItem(label: string) {
    const item = [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((el) => el.textContent?.trim() === label);
    expect(item, `no "${label}" item in the block menu`).toBeDefined();
    item!.click();
  }

  it("puts an empty block above the first block of a page and moves the caret into it", () => {
    loadCodeFirst();
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "code");
    clickItem("Insert block above");

    const roots = pageByName("P")!.roots;
    expect(roots).toHaveLength(3);
    expect(roots.slice(1)).toEqual(["code", "after"]);
    const inserted = roots[0];
    expect(doc.byId[inserted].raw).toBe("");
    // The code block itself is untouched — this inserts, it does not split.
    expect(doc.byId.code.raw).toBe(CODE);
    expect(editingId()).toBe(inserted);
    dispose();
  });

  it("inserts before a nested block without leaving its parent", () => {
    setDoc({
      byId: {
        parent: { id: "parent", raw: "Parent", collapsed: false, parent: null, page: "P", children: ["kid"] },
        kid: { id: "kid", raw: CODE, collapsed: false, parent: "parent", page: "P", children: [] },
      },
      pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: ["parent"], format: "md", readOnly: false, guide: false }],
      feed: ["P"],
      loaded: true,
    });
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "kid");
    clickItem("Insert block above");

    const children = doc.byId.parent.children;
    expect(children).toHaveLength(2);
    expect(children[1]).toBe("kid");
    expect(doc.byId[children[0]].parent).toBe("parent");
    expect(pageByName("P")!.roots).toEqual(["parent"]);
    dispose();
  });

  it("does not offer it on a read-only page", () => {
    loadCodeFirst();
    setDoc("pages", 0, "readOnly", true);
    const dispose = mount(() => <ContextMenu />);
    openContextMenu(10, 10, "code");
    const labels = [...document.querySelectorAll(".ctx-item")].map((e) => e.textContent?.trim() ?? "");
    expect(labels).not.toContain("Insert block above");
    dispose();
  });
});

// og I1d (port of master 6f8531344, GH #490 second half): opening or revealing
// a conflicted page's file changes nothing on disk and is the recovery path a
// stuck conflict needs, so it is not refused; the draft is not flushed.
describe("page file actions on a conflicted page (GH #490)", () => {
  beforeAll(async () => {
    await initParser();
  });
  afterEach(() => {
    vi.restoreAllMocks();
    resetStore();
    closeContextMenu();
    clearTransientLayersForTest();
    document.body.innerHTML = "";
  });

  function mount(node: () => JSX.Element): () => void {
    const root = document.createElement("div");
    document.body.appendChild(root);
    return render(node, root);
  }
  function loadPage() {
    resetStore();
    setDoc({
      byId: { only: { id: "only", raw: "Body", collapsed: false, parent: null, page: "P", children: [] } },
      pages: [{ id: "pages/P.md", name: "P", kind: "page", title: "P", preBlock: null, roots: ["only"], format: "md", readOnly: false, guide: false }],
      feed: ["P"],
      loaded: true,
    } as never);
  }
  const clickItem = (label: string) => {
    const item = [...document.querySelectorAll<HTMLElement>(".ctx-item")]
      .find((e) => e.textContent?.trim() === label);
    if (!item) throw new Error(`menu item not found: ${label}`);
    item.click();
  };

  for (const [label, reveal] of [["Open with default app", false], ["Show in folder", true]] as const) {
    it(`${label}: opens the file as it stands on disk and says the draft is not in it`, async () => {
      loadPage();
      const host = await bindTestHost();
      openAsLoaded(host);
      await conflictedInHost(host, "P", "pages/P.md");
      const open = vi.spyOn(backend(), "openPageFile").mockResolvedValue(undefined as never);
      const save = vi.spyOn(backend(), "pageSubmit");
      setToasts([]);
      const dispose = mount(() => <ContextMenu />);
      openPageContextMenu(10, 10, "P", "page", true);

      clickItem(label);
      await vi.waitFor(() => expect(open).toHaveBeenCalledTimes(1));
      expect(open.mock.calls[0][3]).toBe(reveal);
      expect(save).not.toHaveBeenCalled();
      await vi.waitFor(() =>
        expect(toasts().some((toast) => toast.kind === "info" && toast.message.includes("as it stands on disk"))).toBe(true),
      );
      expect(toasts().every((toast) => toast.kind !== "error")).toBe(true);
      dispose();
    });
  }
});
