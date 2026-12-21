import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { initParser } from "../text/parse";
import {
  editingId,
  endEdit,
  noteSurfaceFocused,
  registerEditEntryGuard,
  registerEditExitGuard,
  resetStore,
  setBlockProperty,
  startEditing,
} from "../document";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { BUILTIN_HIDE } from "../text";
import { outlineKeyIntent, structuralWriters } from "./keyIntent";

beforeAll(() => initParser());

afterEach(() => {
  endEdit("page-navigation");
  resetStore();
});

function loadSiblings(middleRaw: string) {
  resetStore();
  loadSingle({
    name: "fixture",
    title: "fixture",
    kind: "page",
    pre_block: null,
    format: "md",
    blocks: [
      { id: "prev", raw: "Before", has_id: false, collapsed: false, children: [] },
      { id: "mid", raw: middleRaw, has_id: false, collapsed: false, children: [] },
      { id: "next", raw: "After", has_id: false, collapsed: false, children: [] },
    ],
  });
  noteSurfaceFocused("main");
  startEditing("mid", 0, "pane", "main");
}

function backspaceAtStart(id: string, visibleRaw: string) {
  const e = { key: "Backspace", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false } as KeyboardEvent;
  return outlineKeyIntent(e, () => ({ raw: visibleRaw, start: 0, end: 0 }), {
    id,
    scope: null,
    surface: "main",
    navigationSurface: "main",
    format: () => "md",
    code: () => false,
    calc: () => false,
    hide: () => BUILTIN_HIDE,
    collapse: null,
    annotation: () => false,
    commit: () => {},
    stage: (raw) => ({ raw, write: () => {} }),
    deleteSelection: () => ({ raw: visibleRaw, write: () => {} }),
    softNewline: () => false,
    splice: () => {},
    caret: () => {},
    writers: structuralWriters({ records: false }),
  });
}

describe("outlineKeyIntent Backspace admission refusal (F4)", () => {
  it.each([
    { label: "empty leaf", raw: "", visible: "" },
    { label: "empty leaf with referenced id", raw: "\nid:: 11111111-1111-1111-1111-111111111111", visible: "" },
    { label: "whitespace-only leaf", raw: "   ", visible: "   " },
  ])("does not fall back to deleteEmptyLeaf when an entry guard refuses merge ($label)", ({ raw, visible }) => {
    loadSiblings(raw);
    const denyEntry = registerEditEntryGuard(() => false);
    try {
      expect(backspaceAtStart("mid", visible)).toBe(false);
      expect(doc.byId.mid).toBeDefined();
      expect(doc.byId.mid.raw).toBe(raw);
      expect(doc.pages[0].roots).toEqual(["prev", "mid", "next"]);
      expect(editingId()).toBe("mid");
    } finally {
      denyEntry();
    }
  });

  it("does not fall back to deleteEmptyLeaf when an entry guard commits a property and invalidates merge", () => {
    loadSiblings("\nid:: 11111111-1111-1111-1111-111111111111");
    let committed = false;
    const commitProp = registerEditEntryGuard(() => {
      if (!committed) {
        committed = true;
        setBlockProperty("prev", "status", "done");
      }
      return true;
    });
    try {
      expect(backspaceAtStart("mid", "")).toBe(false);
      expect(doc.byId.prev.raw).toBe("Before\nstatus:: done");
      expect(doc.byId.mid).toBeDefined();
      expect(doc.byId.mid.raw).toBe("\nid:: 11111111-1111-1111-1111-111111111111");
      expect(doc.pages[0].roots).toEqual(["prev", "mid", "next"]);
      expect(editingId()).toBe("mid");
    } finally {
      commitProp();
    }
  });

  it("still deletes an empty first leaf with no previous sibling, unless admission refuses", () => {
    resetStore();
    loadSingle({
      name: "fixture",
      title: "fixture",
      kind: "page",
      pre_block: null,
      format: "md",
      blocks: [
        { id: "first", raw: "", has_id: false, collapsed: false, children: [] },
        { id: "second", raw: "After", has_id: false, collapsed: false, children: [] },
      ],
    });
    noteSurfaceFocused("main");
    startEditing("first", 0, "pane", "main");

    const denyExit = registerEditExitGuard(() => false);
    try {
      expect(backspaceAtStart("first", "")).toBe(false);
      expect(doc.byId.first).toBeDefined();
      expect(editingId()).toBe("first");
    } finally {
      denyExit();
    }

    const denyEntry = registerEditEntryGuard(() => false);
    try {
      expect(backspaceAtStart("first", "")).toBe(false);
      expect(doc.byId.first).toBeDefined();
      expect(editingId()).toBe("first");
    } finally {
      denyEntry();
    }

    expect(backspaceAtStart("first", "")).toBe(true);
    expect(doc.byId.first).toBeUndefined();
    expect(doc.pages[0].roots).toEqual(["second"]);
    expect(editingId()).toBe("second");
  });
});
