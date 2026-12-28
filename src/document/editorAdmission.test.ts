import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { initParser } from "../text/parse";
import { backend } from "../interface";
import { editorCommitRecovery } from "../editor/commitRecovery";
import { doc } from "./model";
import {
  editingId,
  endEdit,
  noteSurfaceFocused,
  registerEditEntryGuard,
  registerEditExitGuard,
  restoreHistoryEditorContext,
  startEditing,
  takeCaretFor,
  takeHistoryEditorSelectionFor,
} from "./editorController";
import { deleteBlock, indentBlock, mergeWithNext, outdentBlock, setRaw, splitBlock } from "./edits/blocks";
import { setCellProperty } from "./edits/properties";
import { deleteRoots } from "./edits/manyBlocks";
import { renamePageOnDisk } from "./graphRewrite";
import { historyPageOnlyMode, redo, toggleUndoRedoMode, undo, undoTopTag } from "./history";
import { draftPinned, loadFeed, loadSingle, reloadDisposition, resetStore } from "./workingSet";

beforeAll(() => initParser());

function primeTwoBlocks() {
  resetStore();
  loadSingle({
    name: "fixture",
    title: "fixture",
    kind: "page",
    pre_block: null,
    format: "md",
    blocks: [
      { id: "aa", raw: "sample", has_id: false, collapsed: false, children: [] },
      { id: "bb", raw: "sample", has_id: false, collapsed: false, children: [] },
    ],
  });
  noteSurfaceFocused("main");
  startEditing("aa", 4, "pane", "main");
}

afterEach(() => {
  endEdit("page-navigation");
  resetStore();
  vi.restoreAllMocks();
});

describe("document admission before mutation", () => {
  it("refuses split, indent, outdent, merge, and single delete with zero pending writes or undo pushes", () => {
    primeTwoBlocks();
    const denyEntry = registerEditEntryGuard(() => false);
    let pendingWrites = 0;
    try {
      expect(splitBlock("aa", 2, false, false, "main", undefined, {
        raw: "sample",
        write: () => { pendingWrites++; },
      })).toBe(false);
      expect(pendingWrites).toBe(0);
      expect(doc.pages[0].roots).toEqual(["aa", "bb"]);
      expect(doc.byId.aa.raw).toBe("sample");
      expect(undoTopTag()).toBeNull();

      indentBlock("bb", 1);
      expect(doc.byId.bb.parent).toBeNull();
      expect(undoTopTag()).toBeNull();
    } finally {
      denyEntry();
    }

    indentBlock("bb", 1);
    expect(doc.byId.bb.parent).toBe("aa");
    const denyOutdent = registerEditEntryGuard(() => false);
    try {
      outdentBlock("bb", 1);
      expect(doc.byId.bb.parent).toBe("aa");
      expect(undoTopTag()).toBe("indent");
    } finally {
      denyOutdent();
    }

    primeTwoBlocks();
    const denyExit = registerEditExitGuard(() => false);
    try {
      expect(mergeWithNext("aa")).toBe(false);
      expect(doc.pages[0].roots).toEqual(["aa", "bb"]);
      expect(doc.byId.aa.raw).toBe("sample");
      expect(doc.byId.bb.raw).toBe("sample");

      deleteBlock("aa");
      expect(doc.pages[0].roots).toEqual(["aa", "bb"]);
      expect(editingId()).toBe("aa");
    } finally {
      denyExit();
    }
  });

  it("declines stale structural plans when an entry guard mutates the document, without false refusal on unchanged guards", () => {
    primeTwoBlocks();
    const commitProp = registerEditEntryGuard(() => {
      setRaw("aa", "prop-updated");
      return true;
    });
    try {
      indentBlock("bb", 1);
      expect(doc.byId.aa.raw).toBe("prop-updated");
      expect(doc.byId.bb.parent).toBeNull();
      expect(editingId()).toBe("aa");
    } finally {
      commitProp();
    }

    primeTwoBlocks();
    const noopEntry = registerEditEntryGuard(() => true);
    try {
      indentBlock("bb", 1);
      expect(doc.byId.bb.parent).toBe("aa");
      outdentBlock("bb", 1);
      expect(doc.byId.bb.parent).toBeNull();
      expect(mergeWithNext("aa")).not.toBe(false);
      expect(doc.pages[0].roots).toEqual(["aa"]);
    } finally {
      noopEntry();
    }
  });

  it("refuses root or ancestor deletion holding the active editor, while allowing disjoint removal", () => {
    resetStore();
    loadSingle({
      name: "fixture",
      title: "fixture",
      kind: "page",
      pre_block: null,
      format: "md",
      blocks: [
        {
          id: "parent",
          raw: "p",
          has_id: false,
          collapsed: false,
          children: [{ id: "child", raw: "c", has_id: false, collapsed: false, children: [] }],
        },
        { id: "sib", raw: "s", has_id: false, collapsed: false, children: [] },
      ],
    });
    startEditing("child", 1, "pane", "main");
    const denyExit = registerEditExitGuard(() => false);
    try {
      expect(deleteRoots(["parent"])).toBeNull();
      expect(doc.byId.parent).toBeDefined();
      expect(doc.byId.child).toBeDefined();

      deleteBlock("parent");
      expect(doc.byId.parent).toBeDefined();
      expect(doc.byId.child).toBeDefined();

      expect(deleteRoots(["sib"])).not.toBeNull();
      expect(doc.byId.sib).toBeUndefined();
      expect(editingId()).toBe("child");
      expect(takeCaretFor("child")).toBe(1);
    } finally {
      denyExit();
    }
  });

  it("returns busy with zero rename IPC calls when exit is refused during page rename", async () => {
    primeTwoBlocks();
    const denyExit = registerEditExitGuard(() => false);
    const renameSpy = vi.spyOn(backend(), "renamePage").mockRejectedValue(new Error("unexpected rename IPC"));
    try {
      const outcome = await renamePageOnDisk("fixture", "other");
      expect(outcome).toBe("busy");
      expect(renameSpy).not.toHaveBeenCalled();
      expect(editingId()).toBe("aa");
      expect(takeCaretFor("aa")).toBe(4);
    } finally {
      denyExit();
    }
  });

  it("refuses undo, redo, and history editor reopen before popping or planting pending selection", () => {
    primeTwoBlocks();
    setRaw("aa", "changed");
    const denyExit = registerEditExitGuard(() => false);
    try {
      expect(undo()).toBe(false);
      expect(doc.byId.aa.raw).toBe("changed");
    } finally {
      denyExit();
    }

    expect(undo()).toBe(true);
    expect(doc.byId.aa.raw).toBe("sample");
    noteSurfaceFocused("main");
  startEditing("aa", 4, "pane", "main");
    const denyRedo = registerEditExitGuard(() => false);
    try {
      redo();
      expect(doc.byId.aa.raw).toBe("sample");
    } finally {
      denyRedo();
    }
    redo();
    expect(doc.byId.aa.raw).toBe("changed");

    // Mutating property entry guard during undo commits the property without popping the older entry.
    noteSurfaceFocused("main");
  startEditing("aa", 4, "pane", "main");
    let fired = false;
    const commitPropOnUndo = registerEditEntryGuard(() => {
      if (!fired) {
        fired = true;
        setRaw("bb", "new-prop");
      }
      return true;
    });
    try {
      expect(undo()).toBe(false);
      expect(doc.byId.bb.raw).toBe("new-prop");
      expect(doc.byId.aa.raw).toBe("changed");
      expect(undo()).toBe(true);
      expect(doc.byId.bb.raw).toBe("sample");
      expect(doc.byId.aa.raw).toBe("changed");
    } finally {
      commitPropOnUndo();
    }

    primeTwoBlocks();
    const ctx = { blockId: "bb", owner: "two", surface: "alt", selectionStart: 2, selectionEnd: 8, codeBodyStart: 3 };
    const denyRestore = registerEditEntryGuard(() => false);
    try {
      expect(restoreHistoryEditorContext(ctx, 3)).toBe(false);
      expect(editingId()).toBe("aa");
      expect(takeHistoryEditorSelectionFor("bb", "alt")).toBeNull();
    } finally {
      denyRestore();
    }

    expect(restoreHistoryEditorContext(ctx, 3)).toBe(true);
    expect(takeHistoryEditorSelectionFor("bb", "main")).toBeNull();
    expect(takeHistoryEditorSelectionFor("bb", "alt")).toEqual({ start: 2, end: 3, codeBodyStart: 3 });
    expect(restoreHistoryEditorContext(ctx, null)).toBe(false);
  });

  it("offsets in a replaced text go, with that text, to the editor of any surface that opens", () => {
    primeTwoBlocks();
    const ctx = { blockId: "bb", owner: "two", surface: "alt", selectionStart: 2, selectionEnd: 3, before: "was this" };
    expect(restoreHistoryEditorContext(ctx, 8)).toBe(true);
    expect(takeHistoryEditorSelectionFor("bb", "main")).toEqual({ start: 2, end: 3, before: "was this" });
    expect(takeHistoryEditorSelectionFor("bb", "alt")).toBeNull();
  });

  it("pins the page during failed join recovery, skips reload until released, and ignores stale feeds", async () => {
    primeTwoBlocks();
    const fakeEl = { isConnected: true, focus: vi.fn() } as unknown as HTMLElement;
    const dispose = createRoot((release) => {
      const recovery = editorCommitRecovery("aa", () => fakeEl, () => true, () => "draft");
      try { recovery.refused(new Error("join failed"), "draft"); } catch {}
      expect(draftPinned("fixture")).toBe(true);
      expect(reloadDisposition("fixture", null)).toBe("skip");
      recovery.applied();
      // Synchronous outline edits can proceed immediately after recovery.applied().
      indentBlock("bb", 1);
      expect(doc.byId.bb.parent).toBe("aa");
      return release;
    });
    dispose();
    await Promise.resolve();
    expect(draftPinned("fixture")).toBe(false);

    primeTwoBlocks();
    expect(loadFeed([], { isRequestLive: () => false })).toBe("stale");
    expect(editingId()).toBe("aa");
    expect(takeCaretFor("aa")).toBe(4);
    expect(doc.byId.aa).toBeDefined();
  });

  it.each([
    { kind: "raw" as const, pageOnly: false },
    { kind: "raw" as const, pageOnly: true },
    { kind: "snap" as const, pageOnly: false },
    { kind: "snap" as const, pageOnly: true },
  ])("refuses stale $kind redo after an entry guard commits a property (pageOnly=$pageOnly)", ({ kind, pageOnly }) => {
    primeTwoBlocks();
    if (historyPageOnlyMode() !== pageOnly) toggleUndoRedoMode();
    try {
      if (kind === "raw") {
        setRaw("aa", "edited");
      } else {
        indentBlock("bb", 1);
      }
      noteSurfaceFocused("main");
      startEditing("aa", 2, "pane", "main");
      expect(undo()).toBe(true);
      expect(doc.byId.aa.raw).toBe("sample");
      expect(doc.byId.bb.parent).toBeNull();

      noteSurfaceFocused("main");
      startEditing("aa", 2, "pane", "main");
      let committed = false;
      const commitProp = registerEditEntryGuard(() => {
        if (!committed) {
          committed = true;
          return setCellProperty("aa", "status", "done");
        }
        return true;
      });
      try {
        redo();
        expect(doc.byId.aa.raw).toBe("sample\nstatus:: done");
        expect(doc.byId.bb.parent).toBeNull();
      } finally {
        commitProp();
      }
    } finally {
      if (historyPageOnlyMode()) toggleUndoRedoMode();
    }
  });
});
