import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "../render/parse";
import { backend, type GraphAnswersChange, type GraphChange } from "../backend";
import {
  applyGraphChange, applyGraphChangesBulk, ensurePageLoaded, flushPage, installExternalChangeUiHandler,
  loadFeed, node, pageByName, resetStore, setRaw, splitBlock, undo, redo,
} from "./index";
import { pinPageWhileDrafting, reloadPage } from "./workingSet";
import { doc } from "./model";
import { hostHolds, setBaseRev } from "./host/wiring";
import { endEdit, editingId, startEditing } from "../editorController";
import { setConflictPolicyAlwaysAsk, heldExternalChangeFor, holdExternalChange } from "../conflictPolicy";
import { bindTestHost, type TestHost } from "./host/wiring.test.support";
import { answerOpensFromDocument } from "./host/documentHost.test.support";
import {
  adoptResults, advanceResultsEpoch, captureResultsTicket, resultsRerun, resultsSettled, stampRebuildEpoch,
} from "../queryResultsEpoch";
import { resolveResultRow } from "../components/queryResultIdentity";
import type { BlockDto, PageDto } from "../types";

const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({
  id, raw, collapsed: false, children,
});
const pageDto = (name: string, rev: string, blocks: BlockDto[]): PageDto & { id: string; rev: string } => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null, format: "md", rev, blocks,
});

let host: TestHost;
let disk: Record<string, PageDto & { id: string }>;

beforeAll(() => initParser());
beforeEach(async () => {
  resetStore();
  disk = {};
  host = await bindTestHost();
  answerOpensFromDocument(host);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => (disk[name] ?? null) as never);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(
    async (path) => (Object.values(disk).find((p) => p.id === path) ?? null) as never,
  );
  vi.spyOn(backend(), "setAppBool").mockResolvedValue(undefined);
  installExternalChangeUiHandler(() => ({
    pageOpen: (name) => name === "Visible",
    journalsOpen: false,
    leaveRemovedPage: () => {},
    restartJournalFeed: () => {},
  }));
});
afterEach(() => {
  setConflictPolicyAlwaysAsk(false);
  resetStore();
  vi.restoreAllMocks();
});

describe("drop-or-refresh runtime block-id sync (batch/fix-stable-ids-min)", () => {
  it("reconciles shifted block ids on equal content while preserving open editor and raw undo/redo", () => {
    loadFeed([pageDto("Visible", "rev-1", [
      block("old-a", "TODO alpha"),
      block("old-b", "TODO beta"),
    ])]);
    setRaw("old-b", "TODO beta edited");
    startEditing("old-b", 4);
    expect(editingId()).toBe("old-b");

    // Identical content with fresh positional ids (e.g. after Rescan / rebuild).
    reloadPage(pageDto("Visible", "rev-1", [
      block("pos-0", "TODO alpha"),
      block("pos-1", "TODO beta edited"),
    ]));

    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1"]);
    expect(doc.byId["old-b"]).toBeUndefined();
    expect(doc.byId["pos-1"]?.raw).toBe("TODO beta edited");
    // Open editor carried onto the new id.
    expect(editingId()).toBe("pos-1");
    // Raw undo/redo remapped via rekeyHistory still works.
    undo();
    expect(doc.byId["pos-1"]?.raw).toBe("TODO beta");
    redo();
    expect(doc.byId["pos-1"]?.raw).toBe("TODO beta edited");
  });

  it("drops clean offscreen pages and refreshes clean visible pages on empty-changes idEpoch bulk", async () => {
    loadFeed([pageDto("Visible", "rev-1", [block("old-0", "TODO alpha"), block("old-1", "TODO beta")])]);
    ensurePageLoaded(pageDto("Offscreen", "rev-2", [block("off-0", "TODO alpha"), block("off-1", "TODO beta")]));
    disk = {
      Visible: pageDto("Visible", "rev-1", [block("pos-0", "TODO alpha"), block("pos-1", "TODO beta")]),
      Offscreen: pageDto("Offscreen", "rev-2", [block("pos-o0", "TODO alpha"), block("pos-o1", "TODO beta")]),
    };

    const rerunBefore = resultsRerun();
    const answers: GraphAnswersChange = {
      rev: "1",
      inventoryChanged: false,
      blockRefCounts: {},
      summary: {
        rev: "1", full: true, idEpoch: 1,
        pages: [], blocks: [], linksTo: [], queryTo: [], props: {}, inventoryChanged: false,
      },
    };
    await applyGraphChangesBulk({ changes: [], answers });

    expect(resultsRerun()).toBeGreaterThan(rerunBefore);
    // Clean offscreen page dropped (zero read); clean visible page refreshed to positional ids.
    expect(pageByName("Offscreen")).toBeUndefined();
    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1"]);
  });

  it("drops clean offscreen pages on external removal (Xdelete)", async () => {
    loadFeed([pageDto("Visible", "rev-1", [block("v-0", "visible")])]);
    ensurePageLoaded(pageDto("Deleted", "rev-2", [block("old-0", "TODO beta")]));
    expect(pageByName("Deleted")).toBeDefined();

    const removed: GraphChange = { name: "Deleted", kind: "page", path: "pages/Deleted.md", created: false, removed: true };
    await applyGraphChange(removed);

    expect(pageByName("Deleted")).toBeUndefined();
  });

  it("lets a same-rev rebuild push refresh a held page under Always Ask without a conflict banner", async () => {
    setConflictPolicyAlwaysAsk(true);
    loadFeed([pageDto("Visible", "rev-1", [block("old-0", "TODO alpha"), block("old-1", "TODO beta")])]);
    startEditing("old-0", 0);
    await vi.waitFor(() => expect(hostHolds("Visible")).toBe(true));
    await flushPage("Visible");

    // Same-rev push with fresh positional ids (rebuild push): installs silently, no external-change hold.
    host.deliver({
      key: "pages/Visible.md",
      answer: null,
      page: {
        version: 2,
        conflict: false,
        risk: false,
        disk: { kind: "file", rev: "rev-1" },
        text: {
          kind: "page",
          dto: pageDto("Visible", "rev-1", [block("pos-0", "TODO alpha"), block("pos-1", "TODO beta")]),
        },
      },
    });
    expect(heldExternalChangeFor("Visible")).toBe(false);
    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1"]);
    expect(editingId()).toBe("pos-0");

    // Changed-rev external push STILL holds for Always Ask.
    host.deliver({
      key: "pages/Visible.md",
      answer: null,
      page: {
        version: 3,
        conflict: false,
        risk: false,
        disk: { kind: "file", rev: "rev-external" },
        text: {
          kind: "page",
          dto: pageDto("Visible", "rev-external", [block("pos-0", "TODO external")]),
        },
      },
    });
    expect(heldExternalChangeFor("Visible")).toBe(true);
    expect(node("pos-0")?.raw).toBe("TODO alpha");
    endEdit("page-navigation");
  });

  it("refuses stale pre-rebuild backlinks even for identical twins (F1twins)", () => {
    loadFeed([pageDto("Visible", "rev-1", [
      block("p0", "TODO beta"),
      block("p1", "TODO beta"),
    ])]);
    const twinDto = block("p0", "TODO beta");
    const epoch = resultsRerun();
    stampRebuildEpoch(twinDto, epoch);
    adoptResults(twinDto, captureResultsTicket());

    // Current epoch resolves cleanly.
    expect(resolveResultRow({ id: "p0", dto: twinDto, page: "Visible", backlink: true }, "action")?.id).toBe("p0");

    // After a forced rebuild epoch advance, stale pre-rebuild backlink row is refused even for identical twins!
    advanceResultsEpoch(true);
    expect(resolveResultRow({ id: "p0", dto: twinDto, page: "Visible", backlink: true }, "action")).toBeNull();
  });

  it("releases a held same-rev rebuild push under Always Ask once a draft pin ends", async () => {
    setConflictPolicyAlwaysAsk(true);
    loadFeed([pageDto("Visible", "rev-1", [block("old-0", "TODO alpha"), block("old-1", "TODO beta")])]);
    startEditing("old-0", 0);
    await vi.waitFor(() => expect(hostHolds("Visible")).toBe(true));
    await flushPage("Visible");

    const unpin = pinPageWhileDrafting(() => "Visible");
    host.deliver({
      key: "pages/Visible.md",
      answer: null,
      page: {
        version: 2,
        conflict: false,
        risk: false,
        disk: { kind: "file", rev: "rev-1" },
        text: {
          kind: "page",
          dto: pageDto("Visible", "rev-1", [block("pos-0", "TODO alpha"), block("pos-1", "TODO beta")]),
        },
      },
    });
    expect(pageByName("Visible")?.roots).toEqual(["old-0", "old-1"]);
    expect(heldExternalChangeFor("Visible")).toBe(false);

    unpin();
    expect(heldExternalChangeFor("Visible")).toBe(false);
    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1"]);
    expect(editingId()).toBe("pos-0");
    endEdit("page-navigation");
  });

  it("B1: resolves query and backlink rows when a saved block has trailing whitespace (md and org)", async () => {
    for (const format of ["md", "org"] as const) {
      resetStore();
      host = await bindTestHost();
      answerOpensFromDocument(host);
      const name = format === "md" ? "TrailMd" : "TrailOrg";
      loadFeed([{
        id: `pages/${name}.${format}`, name, title: name, kind: "page", pre_block: null, format, rev: "rev-1",
        blocks: [block("b-0", "TODO existing"), block("b-1", "TODO trail")],
      }]);
      setRaw("b-1", "TODO trail ");
      await flushPage(name);
      await vi.waitFor(() => expect(resultsSettled()).toBe(true));
      const savedDto = block("b-1", "TODO trail");
      stampRebuildEpoch(savedDto, resultsRerun());
      expect(adoptResults(savedDto, captureResultsTicket())).toBe(savedDto);

      expect(resolveResultRow({ id: "b-1", dto: savedDto, page: name }, "mount")?.id).toBe("b-1");
      expect(resolveResultRow({ id: "b-1", dto: savedDto, page: name }, "action")?.id).toBe("b-1");
      expect(resolveResultRow({ id: "b-1", dto: savedDto, page: name, backlink: true }, "mount")?.id).toBe("b-1");
      expect(resolveResultRow({ id: "b-1", dto: savedDto, page: name, backlink: true }, "action")?.id).toBe("b-1");
    }
  });

  it("B2: resolves query and backlink rows on a second edit after save and after Ctrl+Z undo", async () => {
    loadFeed([pageDto("Visible", "rev-1", [block("b-0", "TODO v0")])]);
    setRaw("b-0", "TODO v1");
    await flushPage("Visible");
    await vi.waitFor(() => expect(resultsSettled()).toBe(true));
    // Same-id save echo keeps loadedRaw at "TODO v0".
    reloadPage(pageDto("Visible", "rev-2", [block("b-0", "TODO v1")]));

    // Fresh query/backlink DTO adopted after save #1 ("TODO v1").
    const afterSave1 = block("b-0", "TODO v1");
    stampRebuildEpoch(afterSave1, resultsRerun());
    expect(adoptResults(afterSave1, captureResultsTicket())).toBe(afterSave1);

    // Second edit ("TODO v2") against the fresh DTO carrying save #1 ("TODO v1").
    setRaw("b-0", "TODO v2");
    expect(resolveResultRow({ id: "b-0", dto: afterSave1, page: "Visible" }, "mount")?.id).toBe("b-0");
    expect(resolveResultRow({ id: "b-0", dto: afterSave1, page: "Visible" }, "action")?.id).toBe("b-0");
    expect(resolveResultRow({ id: "b-0", dto: afterSave1, page: "Visible", backlink: true }, "mount")?.id).toBe("b-0");

    // Ordinary Ctrl+Z undo back to "TODO v0" against the save #1 DTO ("TODO v1").
    undo();
    await flushPage("Visible");
    await vi.waitFor(() => expect(resultsSettled()).toBe(true));
    expect(node("b-0")?.raw).toBe("TODO v0");
    const afterUndo = block("b-0", "TODO v1");
    stampRebuildEpoch(afterUndo, resultsRerun());
    expect(adoptResults(afterUndo, captureResultsTicket())).toBe(afterUndo);
    expect(resolveResultRow({ id: "b-0", dto: afterUndo, page: "Visible" }, "mount")?.id).toBe("b-0");
    expect(resolveResultRow({ id: "b-0", dto: afterUndo, page: "Visible", backlink: true }, "mount")?.id).toBe("b-0");
  });

  it("B4: preserves pre-snapshot RawEntry undo steps across a split and an idEpoch rebuild", () => {
    loadFeed([pageDto("Visible", "rev-1", [
      block("old-a", "TODO alpha"),
      block("old-b", "TODO beta"),
    ])]);
    setRaw("old-b", "TODO beta EDITED");
    splitBlock("old-a", 4);
    expect(pageByName("Visible")?.roots.length).toBe(3);

    // Rebuild assigns fresh positional ids matching post-split content.
    reloadPage(pageDto("Visible", "rev-2", [
      block("pos-0", "TODO"),
      block("pos-1", " alpha"),
      block("pos-2", "TODO beta EDITED"),
    ]));
    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1", "pos-2"]);

    // Undo #1 reverts the split (restoring pre-split old-a / old-b).
    expect(undo()).toBe(true);
    expect(pageByName("Visible")?.roots).toEqual(["old-a", "old-b"]);
    expect(node("old-b")?.raw).toBe("TODO beta EDITED");

    // Undo #2 must revert the earlier RawEntry on old-b instead of missing pos-2.
    expect(undo()).toBe(true);
    expect(node("old-b")?.raw).toBe("TODO beta");
  });

  it("8.6: rekeys a clean block with trailing whitespace in place and preserves page undo history", async () => {
    loadFeed([pageDto("Visible", "rev-1", [
      block("old-a", "TODO alpha"),
      block("old-b", "TODO beta"),
    ])]);
    setRaw("old-b", "TODO beta edited ");
    await flushPage("Visible");
    // Simulate completed save where toDto trimmed trailing whitespace on disk at rev-2.
    setBaseRev("Visible", "rev-2");
    disk = {
      Visible: pageDto("Visible", "rev-2", [
        block("pos-0", "TODO alpha"),
        block("pos-1", "TODO beta edited"),
      ]),
    };

    // Now an idEpoch rebuild delivers fresh positional ids with trimmed raw at rev-2.
    const answers: GraphAnswersChange = {
      rev: "2",
      inventoryChanged: false,
      blockRefCounts: {},
      summary: {
        rev: "2", full: true, idEpoch: 2,
        pages: [], blocks: [], linksTo: [], queryTo: [], props: {}, inventoryChanged: false,
      },
    };
    await applyGraphChangesBulk({ changes: [], answers });

    expect(pageByName("Visible")?.roots).toEqual(["pos-0", "pos-1"]);
    expect(undo()).toBe(true);
    expect(node("pos-1")?.raw).toBe("TODO beta");
  });

  it("N1: dropping a clean offscreen page on rebuild also dismisses heldExternalChangeFor", async () => {
    setConflictPolicyAlwaysAsk(true);
    loadFeed([pageDto("Visible", "rev-1", [block("v-0", "visible")])]);
    ensurePageLoaded(pageDto("Offscreen", "rev-2", [block("off-0", "TODO offscreen")]));
    holdExternalChange("Offscreen", { name: "Offscreen", path: "pages/Offscreen.md", kind: "page", created: false, removed: false });
    expect(heldExternalChangeFor("Offscreen")).toBe(true);

    disk = {
      Visible: pageDto("Visible", "rev-1", [block("pos-0", "visible")]),
      Offscreen: pageDto("Offscreen", "rev-2", [block("pos-off", "TODO offscreen")]),
    };
    const answers: GraphAnswersChange = {
      rev: "3",
      inventoryChanged: false,
      blockRefCounts: {},
      summary: {
        rev: "3", full: true, idEpoch: 3,
        pages: [], blocks: [], linksTo: [], queryTo: [], props: {}, inventoryChanged: false,
      },
    };
    await applyGraphChangesBulk({ changes: [], answers });

    expect(pageByName("Offscreen")).toBeUndefined();
    expect(heldExternalChangeFor("Offscreen")).toBe(false);
  });
});
