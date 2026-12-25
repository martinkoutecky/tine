// Headless tests for the editing tree ops + caret tracking — the M0 logic that
// the prior Qt attempt got wrong (caret lost on indent/split/merge). No DOM
// needed; these are pure operations on the store.

import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { describe, it, expect, beforeAll, beforeEach, afterEach, vi } from "vitest";
import { initParser } from "./text/parse";
import { clearSeededFacets } from "./text/facets";
import { resetStore, loadFeed, restoreTodayJournalInFeed, flushPage, flushAll, captureToPage, appendQueryBlock, isDirty, deletePage, splitBlock, insertOutlineAfter, indentBlock, outdentBlock, mergeWithPrev, mergeWithNext, deleteBlock, ensureEmptyBlock, setCollapsed, storedFold, collapsibleDescendantIds, visibleOrder, setRaw, undo, redo, moveBlockFeed, moveBlocksRelative, loadedPage, carryUnfinished, ensurePageLoaded, loadGuidePages, exportNodesFor, prevVisible, nextVisible, orderedListMarker, blockProperty, setBlockProperty, setSchedule, blockSubtreeMarkdown, toggleListItemAtIndex, withUndoUnit, readPageProperty, setPageProperty, beginPageHeaderEdit, finishPageHeaderEdit, ensureBlockId, blockRef, blockPositionRef, settleBlockRef, persistBlockRefTarget, resolveBlockRef } from "./document";
import { readSchedule } from "./document/edits/properties";
import { markDirty } from "./document/host/wiring";
import { copyIn, selectBlock, selectedIds, setFolds, moveSelection, deleteSelection, cycleSelectionTasks, moveSelectionItems, indentSelection, selectionMarkdown } from "./actions";
import { publishOwnPage } from "./document/ownPublication.test.support";
import { pasteOutlineInto } from "./tests/pasteOutline";
import { reloadPage, forgetPage } from "./document/workingSet";
import { setBlockMoving, isBlockMoving } from "./document/edits/moves";
import { loadSingle, reloadDisposition, installPageContent } from "./document/workingSet";
import { trailingVisibleEmptyLeaf } from "./document/tree";
import { pageToDto } from "./document/convert";
import { doc, setDoc } from "./document/model";
import { editingId, startEditing, takeCaretFor } from "./document/editorController";
import { exportOutline, DEFAULT_EXPORT_OPTIONS } from "./render/export/exportText";
import { splitProps, joinProps, BUILTIN_HIDE, HIDE_ALL } from "./text/properties";
import { setCopyStripCollapsed } from "./prefs/copySettings";
import { backend } from "./interface/backend";
import { isConflicted, installAliasDraftRouteHandler, readUnsavedReport } from "./document";
import { baseRevFor, resolveConflict, unpublishedPages } from "./document/host/wiring";
import { STALE_VERSION } from "./document/host/protocol";
import { bindTestHost, submittedPages } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { favorites, recentPages, setFavorites, setRecentPages, rightSidebar, setRightSidebar, seedFavorites, renamePageInNavigation, setWorkflow } from "./ui";
import { pageInventoryRev, setGraphMeta } from "./graphSession";
import { fullChangeKeyFlushCount } from "./changeKeys";
import { toasts, setToasts } from "./toasts";
import { journalTitle, localDayKey } from "./journal";
import { loadedDayDestination } from "./document";
import { formatOfFile } from "./document/convert";
import type { BlockDto, PageDto, PageRead } from "./types";
import { resetPaneLayoutToSingle } from "./navigation/panes";

/** Bind the window over an in-memory disk holding `initial` (by path): an
 *  Open reads it, a current submit or move writes it (recorded in `writes`), a
 *  stale one conflicts (see diskHost.test.support.ts). `fail(path)` returning
 *  a message makes that write throw (a failed save). */
/** Whether `promise` has settled yet (read it inside `vi.waitFor`). */
function settles(promise: Promise<unknown>): () => boolean {
  let done = false;
  void promise.then(() => { done = true; }, () => { done = true; });
  return () => done;
}

async function bindMemoryDisk(initial: PageRead[] = []) {
  const files = new Map<string, PageRead>(initial.map((dto) => [dto.id, structuredClone(dto)]));
  const writes: [path: string, page: PageDto][] = [];
  let rev = 0;
  const disk = {
    files,
    writes,
    fail: null as ((path: string) => string | null) | null,
    spies: null as unknown as ReturnType<typeof installDiskHost>,
    session: 0,
    /** The next submit finds `theirs` on disk at its path (an outside edit). */
    changeBeforeNextSubmit(theirs: PageDto) {
      const submit = disk.spies.submit.getMockImplementation()!;
      disk.spies.submit.mockImplementationOnce(async (...args) => {
        files.set(args[2], { ...structuredClone(theirs), id: args[2], rev: `theirs${++rev}` });
        return submit(...args);
      });
    },
  };
  const host = await bindTestHost();
  disk.session = host.session;
  disk.spies = installDiskHost(host, {
    read: (path) => files.get(path) ?? null,
    write: (path, dto) => {
      const failure = disk.fail?.(path);
      if (failure) throw new Error(failure);
      writes.push([path, structuredClone(dto)]);
      files.set(path, { ...structuredClone(dto), id: path, format: formatOfFile(path), rev: `rev${++rev}` }); // the store reads a file in its path's format
      return `rev${rev}`;
    },
  });
  return disk;
}

let counter = 0;
function blk(raw: string, children: BlockDto[] = []): BlockDto {
  return { id: `t${counter++}`, raw, collapsed: false, children };
}
function load(blocks: BlockDto[], format?: "md" | "org"): PageDto {
  const dto: PageDto = { name: "Test", kind: "page", title: "Test", pre_block: null, blocks, ...(format ? { format } : {}) };
  loadSingle(dto);
  // Test DTOs carry no `properties`, so the DTO-seeded facet cache would hold
  // empty facets and mask the derive-from-raw path (the real backend always
  // ships properties). Clear seeds so facetsOf derives from raw here.
  clearSeededFacets();
  return dto;
}

/** Snapshot the tree as nested [raw, [children]] for easy assertions. */
function shape(ids: string[] = doc.pages[0].roots): any[] {
  return ids.map((id) => {
    const n = doc.byId[id];
    return n.children.length ? [n.raw, shape(n.children)] : [n.raw];
  });
}

describe("properties-only first block", () => {
  it("is the editable page-property source when no pre-block exists (GH #86)", () => {
    const properties = blk("alias:: book\ntags:: blah");
    load([properties, blk("Reading list")]);
    expect(readPageProperty("Test", "alias")).toBe("book");

    setPageProperty("Test", "tags", "blah, reference");
    expect(doc.pages[0].preBlock).toBeNull();
    expect(doc.byId[properties.id].raw).toContain("tags:: blah, reference");
  });

  it("folds a flagless properties-only first bullet into pre_block for persistence (GH #198)", () => {
    // The reporter's stuck save: page-header properties represented as the
    // flagless properties-only first bullet (empty preBlock, no
    // originatedFromPageHeader). pageToDto used to emit pre_block=null +
    // first-root-properties, relying on the Rust promote branch — but once disk
    // already carries the promoted preamble, the GH #163 firewall refuses that
    // DTO and jams the save queue ("Couldn't save … will retry" forever). The
    // DTO must instead carry the properties in pre_block.
    const properties = blk("title:: The Nazi Mind\ntags:: books");
    const body = blk("Reading list");
    load([properties, body]);
    expect(doc.pages[0].preBlock).toBeNull();
    const dto = pageToDto("Test")!;
    expect(dto.pre_block).toBe("title:: The Nazi Mind\ntags:: books");
    expect(dto.blocks.map((b) => b.raw)).toEqual(["Reading list"]);
  });

  it("folds a properties-only page with no other content into pre_block, emitting no bullet (GH #198)", () => {
    const properties = blk("tags:: books");
    load([properties]);
    const dto = pageToDto("Test")!;
    expect(dto.pre_block).toBe("tags:: books");
    expect(dto.blocks).toEqual([]);
  });

  it.each([
    ["tags", "blah"],
    ["icon", "📚"],
    ["myrandomkey", "anything"],
  ])("saves a marked %s page-header draft while Enter's trailing newline remains in the editor (GH #210)", (key, value) => {
    loadSingle({
      name: "Test", kind: "page", title: "Test", pre_block: `${key}:: ${value}`,
      blocks: [blk("Body")], format: "md",
    });
    const id = beginPageHeaderEdit("Test")!;
    setRaw(id, `${key}:: ${value}\n`);

    expect(pageToDto("Test")).toMatchObject({
      pre_block: `${key}:: ${value}`,
      blocks: [{ raw: "Body" }],
    });
    expect(doc.byId[id].raw).toBe(`${key}:: ${value}\n`);
  });

  it("promotes a fresh properties-only first root while Enter's trailing newline remains in the editor (GH #210)", () => {
    const properties = blk("foo:: bar\n");
    load([properties, blk("Body")]);

    expect(pageToDto("Test")).toMatchObject({
      pre_block: "foo:: bar",
      blocks: [{ raw: "Body" }],
    });
    expect(doc.byId[properties.id].raw).toBe("foo:: bar\n");
  });

  it("does NOT fold a properties-only first bullet that carries an id:: (real referenced block) (GH #198)", () => {
    // An id-bearing properties block is a real outline block, not a header:
    // Rust's promotability rule and firewall both leave it as a bullet, so the
    // frontend must not reclassify it into the preamble either.
    const withId = blk("id:: 66aa\nfoo:: bar");
    load([withId, blk("Body")]);
    const dto = pageToDto("Test")!;
    expect(dto.pre_block).toBeNull();
    expect(dto.blocks.map((b) => b.raw)).toEqual(["id:: 66aa\nfoo:: bar", "Body"]);
  });

  it("does NOT fold when a real pre_block already exists (GH #198)", () => {
    loadSingle({
      name: "Test", kind: "page", title: "Test", pre_block: "icon:: 📚",
      blocks: [blk("foo:: bar"), blk("Body")], format: "md",
    });
    const dto = pageToDto("Test")!;
    expect(dto.pre_block).toBe("icon:: 📚");
    expect(dto.blocks.map((b) => b.raw)).toEqual(["foo:: bar", "Body"]);
  });

  it("opens an existing header as a representation-only ordinary root and canonicalizes it for persistence", () => {
    const body = blk("Reading list");
    loadSingle({
      name: "Test", kind: "page", title: "Test",
      pre_block: "alias:: book\n\nklíč:: hodnota\n\nIntro",
      blocks: [body], format: "md",
    });
    const id = beginPageHeaderEdit("Test");
    expect(id).not.toBeNull();
    // OG reads only the first property node: the property after the blank line is opening text,
    // so it stays in the pre-block, and the fold restores the file's bytes.
    expect(doc.byId[id!]).toMatchObject({
      raw: "alias:: book",
      originatedFromPageHeader: true,
      children: [],
    });
    expect(doc.pages[0].roots).toEqual([id, body.id]);
    expect(doc.pages[0].preBlock).toBe("\n\nklíč:: hodnota\n\nIntro");
    expect(isDirty("Test")).toBe(false);
    expect(pageToDto("Test")).toMatchObject({
      pre_block: "alias:: book\n\nklíč:: hodnota\n\nIntro",
      blocks: [{ raw: "Reading list" }],
    });
  });

  it("fails closed on an invalid marked header draft and keeps the draft editable", () => {
    loadSingle({
      name: "Test", kind: "page", title: "Test", pre_block: "alias:: book",
      blocks: [blk("Body")], format: "md",
    });
    const id = beginPageHeaderEdit("Test")!;
    setRaw(id, "alias:: book\nprose");
    expect(pageToDto("Test")).toBeNull();
    expect(doc.byId[id].raw).toBe("alias:: book\nprose");
    expect(doc.byId[id].originatedFromPageHeader).toBe(true);
    undo();
    expect(doc.byId[id].raw).toBe("alias:: book");
    finishPageHeaderEdit(id);
    expect(doc.byId[id].originatedFromPageHeader).toBe(true);
    expect(pageToDto("Test")?.pre_block).toBe("alias:: book");
  });

  it("deleting the header leaves no root or disk bullet and undo restores it in one step", () => {
    const body = blk("Body");
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: "alias:: book", blocks: [body], format: "md" });
    const id = beginPageHeaderEdit("Test")!;
    setRaw(id, "");
    finishPageHeaderEdit(id);
    expect(doc.byId[id]).toBeUndefined();
    expect(doc.pages[0].roots).toEqual([body.id]);
    expect(pageToDto("Test")?.pre_block).toBeNull();
    expect(pageToDto("Test")?.blocks.map((block) => block.raw)).toEqual(["Body"]);

    undo();
    expect(doc.pages[0].roots).toEqual([id, body.id]);
    expect(doc.byId[id].raw).toBe("alias:: book");
    expect(pageToDto("Test")?.pre_block).toBe("alias:: book");
    redo();
    expect(doc.pages[0].roots).toEqual([body.id]);
    expect(doc.byId[id]).toBeUndefined();
  });

  it("keeps the page-header editor when the host installs the text it already shows (J5)", () => {
    // Opening the header editor sends the host an Open; its answer installs
    // the host's text. That text equals the window's once the unfolded header
    // folds back into the pre-block, so it is an echo, not a reload that
    // would move the editor onto the first body block.
    const dto: PageDto = {
      name: "Test", kind: "page", title: "Test",
      pre_block: "alias:: book\n\nklíč:: hodnota\n\nIntro", blocks: [blk("Body")], format: "md",
    };
    loadSingle(structuredClone(dto));
    const id = beginPageHeaderEdit("Test")!;
    startEditing(id, 0);
    installPageContent("Test", structuredClone(dto));
    expect(editingId()).toBe(id);
    expect(doc.pages[0].roots[0]).toBe(id);
    expect(doc.byId[id].raw).toBe("alias:: book"); // OG: the first property node only
  });

  it("does not synthesize page-header editors for Org, Guide, read-only, prose or fenced preambles", () => {
    for (const [name, format, pre_block, read_only, guide] of [
      ["Org", "org", "alias:: visible org text", false, false],
      ["Guide", "md", "alias:: book", false, true],
      ["Read only", "md", "alias:: book", true, false],
      ["Prose", "md", "Intro\nalias:: not-header", false, false],
      ["Fence", "md", "```\nalias:: not-header\n```", false, false],
    ] as const) {
      resetStore();
      loadSingle({
        name, kind: "page", title: name, pre_block, blocks: [blk("Body")], format,
        read_only, guide,
      });
      expect(beginPageHeaderEdit(name), name).toBeNull();
      expect(doc.pages[0].roots).toHaveLength(1);
      expect(doc.pages[0].preBlock).toBe(pre_block);
    }
  });

  it("edits the real preamble when the first body block also looks property-only", () => {
    const body = blk("body-key:: body value");
    loadSingle({
      name: "Test", kind: "page", title: "Test", pre_block: "alias:: book",
      blocks: [body], format: "md",
    });
    const id = beginPageHeaderEdit("Test");
    expect(id).not.toBe(body.id);
    expect(doc.byId[id!].raw).toBe("alias:: book");
    expect(doc.byId[body.id].raw).toBe("body-key:: body value");
  });
});

// Open the browser core before any test: its first answer waits for the core to
// load (ADR 0081), and an answer a test leaves pending must not land in a later one.
beforeAll(async () => { await initParser(); await backend().resolvePage("Tine", "page"); });

beforeEach(() => {
  counter = 0;
  resetStore();
  setWorkflow("now");
  setGraphMeta(null);
  resetPaneLayoutToSingle({
    tabs: [{ history: [{ kind: "journals" }], pos: 0, pinned: false }],
    activeIndex: 0,
  });
  setFavorites([]);
  setRecentPages([]);
  setRightSidebar([]);
  setCopyStripCollapsed(false);
});

describe("ordered list (logseq.order-list-type)", () => {
  const ORD = "logseq.order-list-type:: number";
  it("numbers the block itself across consecutive ordered siblings", () => {
    load([blk(`one\n${ORD}`), blk(`two\n${ORD}`), blk("plain"), blk(`three\n${ORD}`)]);
    const [a, b, c, d] = doc.pages[0].roots;
    expect(orderedListMarker(a)).toBe("1");
    expect(orderedListMarker(b)).toBe("2");
    expect(orderedListMarker(c)).toBe(null);
    expect(orderedListMarker(d)).toBe("1"); // the run restarts after the plain block
  });

  it("uses letters for a nested ordered list (ordered-ancestor depth 1)", () => {
    load([blk(`parent\n${ORD}`, [blk(`child\n${ORD}`)])]);
    const parent = doc.pages[0].roots[0];
    const child = doc.byId[parent].children[0];
    expect(orderedListMarker(parent)).toBe("1");
    expect(orderedListMarker(child)).toBe("a");
  });

  it("Enter on an ordered item makes the new sibling ordered too", () => {
    const dto = load([blk(`item\n${ORD}`)]);
    splitBlock(dto.blocks[0].id, 4); // caret after "item"
    const newId = doc.pages[0].roots[1];
    expect(blockProperty(newId, "logseq.order-list-type")).toBe("number");
    expect(orderedListMarker(newId)).toBe("2");
  });

  it("drag-inherits the drop target's ordered property in memory and the serialized DTO", async () => {
    const dto = load([blk("source"), blk("untouched bytes"), blk(`target\n${ORD}`)]);
    const [source, untouched, target] = dto.blocks.map((block) => block.id);
    const untouchedBefore = pageToDto("Test")!.blocks.find((block) => block.id === untouched)!.raw;

    await moveBlocksRelative([source], target, "after");

    expect(blockProperty(source, "logseq.order-list-type")).toBe("number");
    expect(doc.byId[source].raw).toBe(`source\n${ORD}`);
    expect(pageToDto("Test")!.blocks.find((block) => block.id === source)!.raw).toBe(`source\n${ORD}`);
    expect(pageToDto("Test")!.blocks.find((block) => block.id === untouched)!.raw).toBe(untouchedBefore);
  });

  it("dragging a numbered source onto a plain target preserves its own property", async () => {
    const dto = load([blk(`source\n${ORD}`), blk("plain target"), blk("untouched bytes")]);
    const [source, target, untouched] = dto.blocks.map((block) => block.id);
    const untouchedBefore = doc.byId[untouched].raw;

    await moveBlocksRelative([source], target, "after");

    expect(blockProperty(source, "logseq.order-list-type")).toBe("number");
    expect(doc.byId[source].raw).toBe(`source\n${ORD}`);
    expect(doc.byId[untouched].raw).toBe(untouchedBefore);
  });

  it("structural paste after a numbered target uses the same inheritance rule", () => {
    const dto = load([blk(`target\n${ORD}`), blk("untouched bytes")]);
    const [target, untouched] = dto.blocks.map((block) => block.id);
    const untouchedBefore = pageToDto("Test")!.blocks[1].raw;

    const pasted = insertOutlineAfter(target, [{ raw: "pasted", children: [] }])!;

    expect(blockProperty(pasted, "logseq.order-list-type")).toBe("number");
    expect(pageToDto("Test")!.blocks.find((block) => block.id === pasted)!.raw).toBe(`pasted\n${ORD}`);
    expect(pageToDto("Test")!.blocks.find((block) => block.id === untouched)!.raw).toBe(untouchedBefore);
  });

  it("empty-target structural paste inherits numbering for every untyped root", () => {
    const dto = load([blk(ORD), blk("untouched bytes")]);
    const [target, untouched] = dto.blocks.map((block) => block.id);
    const untouchedBefore = doc.byId[untouched].raw;

    const last = pasteOutlineInto(target, [
      { raw: "first", children: [] },
      { raw: "second", children: [] },
    ])!;

    expect(blockProperty(target, "logseq.order-list-type")).toBe("number");
    expect(blockProperty(last, "logseq.order-list-type")).toBe("number");
    expect(doc.byId[untouched].raw).toBe(untouchedBefore);
  });

  it("uses Org drawers for drag and paste inheritance without touching siblings", async () => {
    const ORG_ORD = ":PROPERTIES:\n:logseq.order-list-type: number\n:END:";
    const dto = load([blk("move me"), blk(`target\n${ORG_ORD}`), blk("untouched bytes")], "org");
    const [source, target, untouched] = dto.blocks.map((block) => block.id);
    const untouchedBefore = pageToDto("Test")!.blocks.find((block) => block.id === untouched)!.raw;

    await moveBlocksRelative([source], target, "after");
    const pasted = insertOutlineAfter(target, [{ raw: "pasted", children: [] }])!;

    expect(doc.byId[source].raw).toBe(`move me\n${ORG_ORD}`);
    expect(doc.byId[pasted].raw).toBe(`pasted\n${ORG_ORD}`);
    expect(doc.byId[source].raw).not.toContain("logseq.order-list-type::");
    expect(doc.byId[pasted].raw).not.toContain("logseq.order-list-type::");
    expect(pageToDto("Test")!.blocks.find((block) => block.id === untouched)!.raw).toBe(untouchedBefore);
  });
});

describe("split (Enter)", () => {
  it("splits a flat block into two siblings, caret at start of new", () => {
    const dto = load([blk("hello world")]);
    const id = dto.blocks[0].id;
    splitBlock(id, 5); // after "hello"
    expect(shape()).toEqual([["hello"], [" world"]]);
    const newId = doc.pages[0].roots[1];
    expect(editingId()).toBe(newId);
    expect(takeCaretFor(newId)).toBe(0);
  });

  it("keeps the hidden id:: on the original block when splitting (offset is in visible space)", () => {
    const dto = load([blk("hello world\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77")]);
    const id = dto.blocks[0].id;
    splitBlock(id, 5); // caret after "hello" in the *visible* text
    // Original keeps "hello" + its id::; the new block gets just " world".
    expect(doc.byId[id].raw).toBe("hello\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77");
    expect(doc.byId[doc.pages[0].roots[1]].raw).toBe(" world");
  });

  it("at start (offset 0), inserts an empty block before and the original keeps its uuid + content", () => {
    const dto = load([blk("a"), blk("query block")]);
    const id = dto.blocks[1].id;
    splitBlock(id, 0); // caret at head of "query block"
    expect(shape()).toEqual([["a"], [""], ["query block"]]);
    // the new empty block is being edited
    const emptyId = doc.pages[0].roots[1];
    expect(editingId()).toBe(emptyId);
    expect(emptyId).not.toBe(id);
    // crucially, the original uuid still holds the content (sidebar/refs stay valid)
    expect(doc.byId[id].raw).toBe("query block");
    expect(doc.pages[0].roots[2]).toBe(id);
  });

  it("at start, the original block keeps its children", () => {
    const dto = load([blk("q", [blk("child")])]);
    const id = dto.blocks[0].id;
    splitBlock(id, 0);
    expect(shape()).toEqual([[""], ["q", [["child"]]]]);
    expect(doc.byId[id].raw).toBe("q");
  });

  it("at end of an expanded parent, new block becomes first child", () => {
    const dto = load([blk("parent", [blk("child")])]);
    const id = dto.blocks[0].id;
    splitBlock(id, "parent".length);
    // new empty block is first child
    expect(shape()).toEqual([["parent", [[""], ["child"]]]]);
  });

  it("forceChild makes a leaf split create the first child", () => {
    const dto = load([blk("parent", [blk("leaf")])]);
    const id = dto.blocks[0].children[0].id;
    splitBlock(id, "leaf".length, true);
    const newId = doc.byId[id].children[0];
    expect(doc.byId[newId].parent).toBe(id);
    expect(shape()).toEqual([["parent", [["leaf", [[""]]]]]]);
  });

  it("without forceChild, splitting the same leaf still creates a sibling", () => {
    const dto = load([blk("parent", [blk("leaf")])]);
    const parentId = dto.blocks[0].id;
    const id = dto.blocks[0].children[0].id;
    splitBlock(id, "leaf".length, false);
    const newId = doc.byId[parentId].children[1];
    expect(doc.byId[newId].parent).toBe(parentId);
    expect(doc.byId[id].children).toEqual([]);
    expect(shape()).toEqual([["parent", [["leaf"], [""]]]]);
  });

  it("forceChild does not override the caret-at-start branch", () => {
    const dto = load([blk("parent", [blk("leaf")])]);
    const parentId = dto.blocks[0].id;
    const id = dto.blocks[0].children[0].id;
    splitBlock(id, 0, true);
    const newId = doc.byId[parentId].children[0];
    expect(newId).not.toBe(id);
    expect(doc.byId[newId].parent).toBe(parentId);
    expect(doc.byId[id].children).toEqual([]);
    expect(shape()).toEqual([["parent", [[""], ["leaf"]]]]);
  });
});

describe("indent (Tab) — the Enter-then-Tab case", () => {
  it("makes a block the last child of its previous sibling, caret preserved", () => {
    const dto = load([blk("first"), blk("second")]);
    const second = dto.blocks[1].id;
    startEditing(second, 3);
    takeCaretFor(second); // consume initial
    indentBlock(second, 3);
    expect(shape()).toEqual([["first", [["second"]]]]);
    expect(editingId()).toBe(second);
    expect(takeCaretFor(second)).toBe(3); // caret kept at column 3
  });

  it("Enter then immediately Tab keeps editing the new block with caret", () => {
    const dto = load([blk("alpha")]);
    const id = dto.blocks[0].id;
    splitBlock(id, "alpha".length); // new sibling, empty, editing it
    const newId = editingId()!;
    takeCaretFor(newId);
    // user types nothing, presses Tab
    indentBlock(newId, 0);
    expect(shape()).toEqual([["alpha", [[""]]]]);
    expect(editingId()).toBe(newId);
    expect(takeCaretFor(newId)).toBe(0);
  });

  it("first child cannot indent (no previous sibling)", () => {
    const dto = load([blk("only")]);
    indentBlock(dto.blocks[0].id, 0);
    expect(shape()).toEqual([["only"]]);
  });
});

describe("outdent (Shift+Tab)", () => {
  it("moves block to be next sibling of its parent", () => {
    const dto = load([blk("parent", [blk("child")])]);
    const child = dto.blocks[0].children[0].id;
    outdentBlock(child, 2);
    expect(shape()).toEqual([["parent"], ["child"]]);
    expect(takeCaretFor(child)).toBe(2);
  });

  it("following siblings become children of the outdented block", () => {
    const dto = load([blk("p", [blk("a"), blk("b"), blk("c")])]);
    const a = dto.blocks[0].children[0].id;
    outdentBlock(a, 0);
    // a moves out after p, and b,c become a's children
    expect(shape()).toEqual([["p"], ["a", [["b"], ["c"]]]]);
  });

  it("keeps following siblings in place when logical outdenting is enabled", () => {
    setGraphMeta({ logical_outdenting: true } as never);
    const dto = load([blk("p", [blk("a"), blk("b"), blk("c")])]);
    const a = dto.blocks[0].children[0].id;
    // b and c are not moved by logical outdenting, so their serialized DTO bytes
    // are preserved exactly while a becomes p's following sibling.
    const untouchedChildren = JSON.stringify(pageToDto("Test")!.blocks[0].children.slice(1));

    outdentBlock(a, 0);

    expect(shape()).toEqual([["p", [["b"], ["c"]]], ["a"]]);
    expect(JSON.stringify(pageToDto("Test")!.blocks[0].children)).toBe(untouchedChildren);
  });
});

describe("reparenting editor move ownership", () => {
  it("retains an already active move on another page across indent and outdent", () => {
    const first = blk("first");
    const second = blk("second");
    load([first, second]);
    setBlockMoving(true, "Other page");
    try {
      indentBlock(second.id, 0);
      expect(doc.byId[second.id].parent).toBe(first.id);
      expect(isBlockMoving("Other page")).toBe(true);
      expect(isBlockMoving("Test")).toBe(false);
      outdentBlock(second.id, 0);
      expect(doc.byId[second.id].parent).toBeNull();
      expect(isBlockMoving("Other page")).toBe(true);
    } finally {
      setBlockMoving(false);
    }
  });
});

describe("move selection (mod+up/down in block-select)", () => {
  it("is a no-op at the top boundary (doesn't wrap the trailing blocks)", () => {
    const dto = load([blk("A"), blk("B"), blk("C")]);
    selectBlock(dto.blocks[0].id); // A
    moveSelection(1, true); // extend to B → selection [A, B]
    moveSelectionItems(-1); // up, but A is already at the top
    expect(shape()).toEqual([["A"], ["B"], ["C"]]);
  });

  it("moves a mid-list selection up by one", () => {
    const dto = load([blk("A"), blk("B"), blk("C")]);
    selectBlock(dto.blocks[1].id); // B
    moveSelection(1, true); // extend to C → selection [B, C]
    moveSelectionItems(-1);
    expect(shape()).toEqual([["B"], ["C"], ["A"]]);
  });
});

describe("delete selection survivor", () => {
  it("selects the next visible block after deleting a selection", () => {
    const dto = load([blk("A"), blk("B"), blk("C")]);
    selectBlock(dto.blocks[1].id);

    deleteSelection();

    expect(selectedIds()).toEqual([dto.blocks[2].id]);
  });

  it("selects the previous visible block after deleting the last block", () => {
    const dto = load([blk("A"), blk("B"), blk("C")]);
    selectBlock(dto.blocks[2].id);

    deleteSelection();

    expect(selectedIds()).toEqual([dto.blocks[1].id]);
  });

  it("clears selection after deleting the only block", () => {
    const dto = load([blk("A")]);
    selectBlock(dto.blocks[0].id);

    deleteSelection();

    expect(selectedIds()).toEqual([]);
  });
});

describe("cycle tasks across a block selection (GH #136)", () => {
  it("cycles every non-empty block independently and undoes as one unit", () => {
    setWorkflow("todo");
    const dto = load([blk("write docs"), blk("TODO test it"), blk("DOING ship it"), blk("   ")]);
    selectBlock(dto.blocks[0].id);
    moveSelection(1, true);
    moveSelection(1, true);
    moveSelection(1, true);

    cycleSelectionTasks();
    expect(shape()).toEqual([
      ["TODO write docs"],
      [expect.stringContaining("DOING test it\n:LOGBOOK:\nCLOCK: [")],
      ["DONE ship it"],
      ["   "],
    ]);
    expect(selectedIds()).toEqual(dto.blocks.map((block) => block.id));
    const cycled = shape();

    undo();
    expect(shape()).toEqual([["write docs"], ["TODO test it"], ["DOING ship it"], ["   "]]);
    expect(selectedIds()).toEqual(dto.blocks.map((block) => block.id));
    redo();
    expect(shape()).toEqual(cycled);
  });

  it("is atomic when any selected non-empty block is read-only", () => {
    setWorkflow("todo");
    const writable = load([blk("first")]);
    const readOnly = blk("second");
    loadGuidePages([{
      name: "Tine-guide/read-only",
      kind: "page",
      title: "read-only",
      pre_block: null,
      blocks: [readOnly],
      read_only: true,
      guide: true,
    }]);
    selectBlock(writable.blocks[0].id);
    // Build a cross-page selection directly through the visible feed scope.
    setDoc("feed", ["Test", "Tine-guide/read-only"]);
    moveSelection(1, true);

    cycleSelectionTasks();
    expect(doc.byId[writable.blocks[0].id].raw).toBe("first");
    expect(doc.byId[readOnly.id].raw).toBe("second");
  });
});

describe("cross-day move (journal feed as one list)", () => {
  const journal = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "journal", title: name, pre_block: null, blocks,
  });
  const raws = (name: string) => loadedPage(name)!.roots.map((id) => doc.byId[id].raw);

  it("moves a root block up into the day above (feed order), keeping content", async () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1"), blk("o2")]);
    loadFeed([today, older]); // today on top, older below
    await bindTestHost();
    const o1 = older.blocks[0].id;
    const res = await moveBlockFeed(o1, -1); // up → end of the day above
    expect(res).toBe("crossed");
    expect(raws("Today")).toEqual(["t1", "o1"]);
    expect(raws("Older")).toEqual(["o2"]);
    expect(doc.byId[o1].page).toBe("Today");
  });

  it("moves a root block down into the day below (prepended)", async () => {
    const today = journal("Today", [blk("t1"), blk("t2")]);
    const older = journal("Older", [blk("o1")]);
    loadFeed([today, older]);
    await bindTestHost();
    const t2 = today.blocks[1].id;
    const res = await moveBlockFeed(t2, 1); // down → start of the day below
    expect(res).toBe("crossed");
    expect(raws("Today")).toEqual(["t1"]);
    expect(raws("Older")).toEqual(["t2", "o1"]);
  });

  it("carries a block's subtree across with it", async () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1", [blk("o1a")])]);
    loadFeed([today, older]);
    await bindTestHost();
    const o1 = older.blocks[0].id;
    const o1a = older.blocks[0].children[0].id;
    await moveBlockFeed(o1, -1);
    expect(doc.byId[o1].children.map((id) => doc.byId[id].raw)).toEqual(["o1a"]);
    expect(doc.byId[o1a].page).toBe("Today"); // subtree reassigned to the new day
  });

  it("can't move up past the top of the feed (today)", async () => {
    const today = journal("Today", [blk("t1")]);
    loadFeed([today]);
    const res = await moveBlockFeed(today.blocks[0].id, -1);
    expect(res).toBe("none");
    expect(raws("Today")).toEqual(["t1"]);
  });
});

describe("OG structural block move parity", () => {
  it("moves a last child down into the next parent sibling and reverses upward", async () => {
    const moving = blk("moving", [blk("moving child")]);
    const first = blk("first", [blk("first child"), moving]);
    const second = blk("second", [blk("second child")]);
    load([first, second]);

    await expect(moveBlockFeed(moving.id, 1)).resolves.toBe("within");
    expect(doc.byId[first.id].children.map((id) => doc.byId[id].raw)).toEqual(["first child"]);
    expect(doc.byId[second.id].children.map((id) => doc.byId[id].raw)).toEqual([
      "moving",
      "second child",
    ]);
    expect(doc.byId[moving.id].parent).toBe(second.id);
    expect(doc.byId[moving.children[0].id].parent).toBe(moving.id);

    await expect(moveBlockFeed(moving.id, -1)).resolves.toBe("within");
    expect(doc.byId[first.id].children.map((id) => doc.byId[id].raw)).toEqual([
      "first child",
      "moving",
    ]);
    expect(doc.byId[second.id].children.map((id) => doc.byId[id].raw)).toEqual(["second child"]);
    expect(doc.byId[moving.id].parent).toBe(first.id);
  });

  it("keeps ordinary sibling swaps and undo/redo atomic", async () => {
    const parent = blk("parent", [blk("a"), blk("b"), blk("c")]);
    load([parent]);
    const b = parent.children[1].id;

    await expect(moveBlockFeed(b, -1)).resolves.toBe("within");
    expect(doc.byId[parent.id].children.map((id) => doc.byId[id].raw)).toEqual(["b", "a", "c"]);
    undo();
    expect(doc.byId[parent.id].children.map((id) => doc.byId[id].raw)).toEqual(["a", "b", "c"]);
    redo();
    expect(doc.byId[parent.id].children.map((id) => doc.byId[id].raw)).toEqual(["b", "a", "c"]);
  });

  it("does not cross above the first child when its parent has no previous sibling", async () => {
    const child = blk("child");
    const first = blk("first", [child]);
    load([first, blk("second")]);

    await expect(moveBlockFeed(child.id, -1)).resolves.toBe("none");
    expect(doc.byId[child.id].parent).toBe(first.id);
    expect(doc.byId[first.id].children).toEqual([child.id]);
  });
});

describe("exportNodesFor (Copy / export selection)", () => {
  it("a parent + its selected descendants export ONCE (no child duplication)", () => {
    // selectedIds() is a flat slice of visible order, so a parent selection
    // includes its children; exporting must not emit them twice.
    const parent = blk("parent", [blk("c1"), blk("c2"), blk("c3")]);
    load([parent]);
    const ids = [parent.id, parent.children[0].id, parent.children[1].id, parent.children[2].id];
    const nodes = exportNodesFor(ids);
    expect(nodes.length).toBe(1); // only the parent root
    expect(exportOutline(nodes, { ...DEFAULT_EXPORT_OPTIONS, content: "source" })).toBe("- parent\n\t- c1\n\t- c2\n\t- c3");
  });

  it("sibling roots both export (no false dedup)", () => {
    const a = blk("a");
    const b = blk("b");
    load([a, b]);
    expect(exportOutline(exportNodesFor([a.id, b.id]), { ...DEFAULT_EXPORT_OPTIONS, content: "source" })).toBe("- a\n- b");
  });
});

describe("clipboard copy strips id:: (OG parity)", () => {
  it("blockSubtreeMarkdown(stripId) drops id:: but keeps content + collapsed::", () => {
    // OG's copy-to-clipboard-without-id-property! strips only id::, not collapsed::.
    const b = blk("referenced block\ncollapsed:: true\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77");
    load([b]);
    const copied = blockSubtreeMarkdown(b.id, 0, true);
    expect(copied).not.toContain("id::");
    expect(copied).toContain("referenced block");
    expect(copied).toContain("collapsed:: true");
  });

  it("default (no strip) keeps id:: — e.g. quick-capture writing to a journal file", () => {
    const b = blk("note\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77");
    load([b]);
    expect(blockSubtreeMarkdown(b.id)).toContain("id:: 5462a76e-8aa4-4362-896e-9af769e5df77");
  });

  it("id:: inside a code fence is NOT stripped (fence-aware)", () => {
    const b = blk("```\nid:: literal-in-code\n```\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77");
    load([b]);
    const copied = blockSubtreeMarkdown(b.id, 0, true);
    expect(copied).toContain("id:: literal-in-code"); // fenced content survives
    expect(copied).not.toContain("id:: 5462a76e"); // the real property is gone
  });

  it("selectionMarkdown: copying a parent includes its children and strips every id (GH #941)", () => {
    const parent = blk("parent\nid:: 11111111-1111-1111-1111-111111111111", [
      blk("child\nid:: 22222222-2222-2222-2222-222222222222"),
    ]);
    load([parent]);
    selectBlock(parent.id); // only the parent
    const md = selectionMarkdown();
    expect(md).not.toContain("id::");
    expect(md).toContain("- parent");
    expect(md).toContain("\t- child");
  });

  it("selectionMarkdown: a selected parent copies the whole subtree", () => {
    const parent = blk("parent", [blk("child")]);
    load([parent]);
    selectBlock(parent.id);
    const md = selectionMarkdown();
    expect(md).toContain("- parent");
    expect(md).toContain("\t- child");
  });

  it("collapsed:: kept by default (OG), stripped when the option is on", () => {
    const b = blk("note\ncollapsed:: true\nid:: 33333333-3333-3333-3333-333333333333");
    load([b]);
    expect(blockSubtreeMarkdown(b.id, 0, true)).toContain("collapsed:: true");
    expect(blockSubtreeMarkdown(b.id, 0, true, true)).not.toContain("collapsed::");
  });
});

describe("property splitting is fence-aware", () => {
  it("keeps built-in id::/collapsed:: inside a code fence as visible content", () => {
    const raw = "```text\nid:: literal-in-code\ncollapsed:: true\n```\nid:: real-block-id";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE);
    expect(hidden).toBe("id:: real-block-id"); // only the real trailing property is hidden
    expect(visible).toContain("id:: literal-in-code"); // fenced lines stay put
    expect(visible).toContain("collapsed:: true");
    // Round-trip (focus→blur) must reconstruct the identical raw, not corrupt it.
    expect(joinProps(visible, hidden)).toBe(raw);
  });

  it("joinProps on a metadata-only block adds no leading blank line", () => {
    // splitProps of "id:: x" → visible "", hidden "id:: x"; reassembly must not
    // prepend a newline (that would corrupt the block with a blank first line).
    const { visible, hidden } = splitProps("id:: x", BUILTIN_HIDE);
    expect(visible).toBe("");
    expect(hidden).toBe("id:: x");
    expect(joinProps(visible, hidden)).toBe("id:: x");
  });

  it("HIDE_ALL (annotation blocks) is ALSO fence-aware — a key:: inside a fence stays", () => {
    // The old annotation splitter wasn't fence-aware and would yank this out.
    const raw = "highlight text\n```\nkey:: not-a-prop\n```\nls-type:: annotation\nhl-page:: 3";
    const { visible, hidden } = splitProps(raw, HIDE_ALL);
    expect(visible).toBe("highlight text\n```\nkey:: not-a-prop\n```");
    expect(hidden).toBe("ls-type:: annotation\nhl-page:: 3");
    expect(joinProps(visible, hidden)).toBe(raw);
  });
});

describe("trailing space: kept in the editor buffer, trimmed only on save", () => {
  it("editing a comment body leaves the final hidden metadata line byte-exact on save", () => {
    const hidden = "tine.quote:: selected words\ntine.author:: Ada Test  \t";
    const dto = load([blk(`My view\n${hidden}`)]);
    setRaw(dto.blocks[0].id, `My revised view\n${hidden}`);
    expect(pageToDto("Test")!.blocks[0].raw).toBe(`My revised view\n${hidden}`);
  });
  // Regression for the "backspace eats the preceding space" bug: the live buffer
  // (doc.byId[].raw — what the reactive textarea mirrors) must KEEP a trailing
  // space the user left, so deleting a word back to "this is a " doesn't pull the
  // space out from under the caret. OG trims on save, not on every keystroke — so
  // the disk DTO (pageToDto) is the only place the space is dropped.
  it("setRaw keeps a trailing space in the buffer; pageToDto trims it", () => {
    const dto = load([blk("this is a test")]);
    const id = dto.blocks[0].id;
    setRaw(id, "this is a "); // backspaced "test" away, trailing space remains
    expect(doc.byId[id].raw).toBe("this is a "); // buffer keeps the space
    const out = pageToDto("Test")!;
    expect(out.blocks[0].raw).toBe("this is a"); // disk DTO trims it
  });

  it("a block with nothing to trim serializes byte-identically (no churn)", () => {
    load([blk("plain"), blk("with id\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77")]);
    const out = pageToDto("Test")!;
    expect(out.blocks[0].raw).toBe("plain");
    expect(out.blocks[1].raw).toBe("with id\nid:: 5462a76e-8aa4-4362-896e-9af769e5df77");
  });
});

describe("undo history is graph-local", () => {
  it("resetStore clears undo so an undo can't restore the previous graph", () => {
    load([blk("hello world")]);
    splitBlock(doc.pages[0].roots[0], 5); // structural op → undo entry exists
    expect(doc.pages[0].roots.length).toBe(2);

    resetStore(); // simulate a graph switch
    load([blk("fresh graph")]); // a different graph's page
    const before = JSON.stringify(doc.pages[0].roots);
    undo(); // must be a no-op — the old graph's snapshot is gone
    expect(JSON.stringify(doc.pages[0].roots)).toBe(before);
    expect(doc.byId[doc.pages[0].roots[0]].raw).toBe("fresh graph");
  });
});

describe("cross-page duplicate id::", () => {
  const page = (name: string, blocks: BlockDto[], id?: string): PageDto & { id?: string } => ({
    name, kind: "page", title: name, pre_block: null, blocks, id,
  });

  it("re-keys a duplicate id:: on a second page so the two blocks stay distinct", () => {
    // Two files carrying the SAME persisted id (e.g. copy-pasted raw, or a sync
    // hiccup) — the global byId must not collapse them into one node.
    ensurePageLoaded(page("A", [{ id: "dup", raw: "alpha\nid:: dup", collapsed: false, children: [] }]));
    ensurePageLoaded(page("B", [{ id: "dup", raw: "beta\nid:: dup", collapsed: false, children: [] }]));

    const aRoot = loadedPage("A")!.roots[0];
    const bRoot = loadedPage("B")!.roots[0];
    expect(aRoot).toBe("dup"); // first page keeps the id
    expect(bRoot).not.toBe("dup"); // second page re-keyed
    expect(doc.byId[aRoot].raw).toContain("alpha");
    expect(doc.byId[bRoot].raw).toContain("beta");

    // Editing B's block must not touch A's (the corruption the guard prevents).
    setRaw(bRoot, "beta edited\nid:: dup");
    expect(doc.byId[aRoot].raw).toContain("alpha");
    expect(doc.byId[aRoot].page).toBe("A");
    expect(doc.byId[bRoot].page).toBe("B");
  });

  it("resolves a durable UUID only within its declared page, kind, and path", () => {
    const uuid = "12345678-1234-4234-8234-123456789abc";
    ensurePageLoaded(page("A", [{ id: uuid, raw: `alpha\nid:: ${uuid}`, collapsed: false, children: [] }]));
    ensurePageLoaded(page(
      "B",
      [{ id: uuid, raw: `beta\nid:: ${uuid}`, collapsed: false, children: [] }],
      "pages/client-b/B.md",
    ));
    const bRoot = loadedPage("B")!.roots[0];
    expect(bRoot).not.toBe(uuid);

    expect(resolveBlockRef({
      uuid,
      page: "B",
      pageKind: "page",
      path: "pages/client-b/B.md",
    })).toBe(bRoot);
    expect(resolveBlockRef({
      uuid,
      page: "B",
      pageKind: "journal",
      path: "pages/client-b/B.md",
    })).toBeNull();
    expect(resolveBlockRef({
      uuid,
      page: "B",
      pageKind: "page",
      path: "pages/client-a/B.md",
    })).toBeNull();
  });

  it("prefers the unique authored Org id over a sibling runtime locator with the same UUID (GH #373)", () => {
    const claimed = "12345678-1234-8234-8234-123456789abc";
    const targetRuntime = "87654321-4321-8321-8321-cba987654321";
    loadSingle({
      name: "Org Identity", kind: "page", title: "Org Identity", pre_block: null, format: "org",
      id: "pages/Org Identity.org",
      blocks: [
        { id: claimed, raw: "Wrong earlier heading", collapsed: false, children: [] },
        { id: targetRuntime, raw: `Intended heading\n:PROPERTIES:\n:id: ${claimed}\n:END:`, collapsed: false, children: [] },
      ],
    });
    expect(resolveBlockRef({ uuid: claimed, page: "Org Identity", pageKind: "page" })).toBe(targetRuntime);
  });

  it.each([
    ["Markdown", "md" as const, (uuid: string) => `one\nid:: ${uuid}`],
    ["Org", "org" as const, (uuid: string) => `one\n:PROPERTIES:\n:id: ${uuid}\n:END:`],
  ])("fails closed for duplicate authored IDs within one %s page (GH #373)", (_label, format, raw) => {
    const duplicate = "12345678-1234-4234-8234-123456789abc";
    loadSingle({
      name: "Duplicate", kind: "page", title: "Duplicate", pre_block: null, format,
      blocks: [
        { id: "runtime-one", raw: raw(duplicate), collapsed: false, children: [] },
        { id: "runtime-two", raw: raw(duplicate).replace("one", "two"), collapsed: false, children: [] },
      ],
    });
    expect(resolveBlockRef({ uuid: duplicate, page: "Duplicate", pageKind: "page" })).toBeNull();
  });

  it("keeps an ID-less runtime locator resolvable when no authored ID claims it (GH #373)", () => {
    const runtime = "12345678-1234-8234-8234-123456789abc";
    loadSingle({
      name: "Runtime only", kind: "page", title: "Runtime only", pre_block: null,
      blocks: [{ id: runtime, raw: "No authored id", collapsed: false, children: [] }],
    });
    expect(resolveBlockRef({ uuid: runtime, page: "Runtime only", pageKind: "page" })).toBe(runtime);
  });

  it("does not treat a runtime locator as a second identity after that block gains another authored ID (GH #373)", () => {
    const runtime = "12345678-1234-8234-8234-123456789abc";
    const authored = "87654321-4321-4321-8321-cba987654321";
    loadSingle({
      name: "Authored identity wins", kind: "page", title: "Authored identity wins", pre_block: null,
      blocks: [{ id: runtime, raw: `Only one external identity\nid:: ${authored}`, collapsed: false, children: [] }],
    });
    expect(resolveBlockRef({ uuid: runtime, page: "Authored identity wins", pageKind: "page" })).toBeNull();
    expect(resolveBlockRef({ uuid: authored, page: "Authored identity wins", pageKind: "page" })).toBe(runtime);
  });
});

describe("reloadDisposition (watcher reload guard)", () => {
  const j = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "journal", title: name, pre_block: null, blocks,
  });
  it("reload when clean; skip while editing a block on it or mid block-move", () => {
    loadFeed([j("Today", [blk("t1")])]);
    expect(reloadDisposition("Today")).toBe("reload");
    setBlockMoving(true);
    expect(reloadDisposition("Today")).toBe("skip"); // a move is mid-flight
    setBlockMoving(false);
    expect(reloadDisposition("Today")).toBe("reload");
    startEditing(loadedPage("Today")!.roots[0], 0, null);
    expect(reloadDisposition("Today")).toBe("skip"); // a block on it is focused
  });
  it("conflict when the page has unsaved edits (never clobber)", () => {
    loadFeed([j("D", [blk("d1")])]);
    markDirty("D", "save-block");
    expect(reloadDisposition("D")).toBe("conflict");
  });
});

describe("page-scoped structural undo", () => {
  // The fake page host resolves a path-less Open through `resolvePage`. These
  // undo/redo checks are sensitive to how many microtasks that answer takes
  // (2 or 4 extra hops make flushAll report true over a failed write; see the
  // 5b receipt), so it answers at once, as the pre-core mock did.
  beforeEach(() => {
    vi.spyOn(backend(), "resolvePage").mockImplementation(async (name, kind) =>
      ({ kind: "absent", id: `${kind === "journal" ? "journals" : "pages"}/${name}.md` }));
  });
  const journal = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "journal", title: name, pre_block: null, blocks,
  });
  const raws = (name: string) => loadedPage(name)!.roots.map((id) => doc.byId[id].raw);

  it("undo of a single-page edit restores that page and leaves other loaded pages untouched", () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1"), blk("o2")]);
    loadFeed([today, older]);
    const olderIds = loadedPage("Older")!.roots.slice();

    splitBlock(today.blocks[0].id, 1); // edit ONLY Today: "t1" -> "t","1"
    expect(raws("Today")).toEqual(["t", "1"]);

    undo();
    expect(raws("Today")).toEqual(["t1"]); // restored
    // Other page's nodes are completely unaffected (same ids, same content).
    expect(loadedPage("Older")!.roots).toEqual(olderIds);
    expect(raws("Older")).toEqual(["o1", "o2"]);

    redo();
    expect(raws("Today")).toEqual(["t", "1"]);
    expect(raws("Older")).toEqual(["o1", "o2"]);
  });

  it("undo preserves a path-pinned page's `path` (a #21 stray must not misroute its save)", () => {
    // The page `id` pins the save to the exact file the page came from (a
    // duplicate-day stray). The undo clone used to drop it (then `path`), so
    // undoing an edit re-routed the next save to the CANONICAL file.
    // Snapshot → edit → undo must keep the id.
    const stray: PageRead = {
      name: "Today", kind: "journal", title: "Today", pre_block: null,
      blocks: [blk("t1")], id: "journals/Friday, 26-06-2026.md",
    };
    loadFeed([stray]);
    expect(loadedPage("Today")!.id).toBe("journals/Friday, 26-06-2026.md");
    splitBlock(stray.blocks[0].id, 1); // structural op → snapshots this page
    undo();
    expect(loadedPage("Today")!.id).toBe("journals/Friday, 26-06-2026.md");
    redo();
    expect(loadedPage("Today")!.id).toBe("journals/Friday, 26-06-2026.md");
  });

  it("an exact path load replaces a same-name canonical page instead of editing the wrong file", async () => {
    const canonical: PageRead = {
      name: "Today", kind: "journal", title: "Today", pre_block: null,
      blocks: [blk("canonical")], id: "journals/2026_06_26.md",
    };
    const stray: PageRead = {
      name: "Today", kind: "journal", title: "Today", pre_block: null,
      blocks: [blk("stray")], id: "journals/Friday, 26-06-2026.md", rev: "stray-rev",
    };
    loadSingle(canonical);
    ensurePageLoaded(stray);
    expect(loadedPage("Today")!.id).toBe("journals/Friday, 26-06-2026.md");
    expect(doc.byId[loadedPage("Today")!.roots[0]].raw).toBe("stray");
    // The next save targets the stray's own file (was: pageToDto echoed `path`).
    const disk = await bindMemoryDisk([canonical, stray]);
    markDirty("Today", "save-block");
    expect(await flushPage("Today")).toBe(true);
    expect(disk.writes.map(([path]) => path)).toEqual(["journals/Friday, 26-06-2026.md"]);
  });

  it("undo removes an op-added node from byId entirely (root-walk purge, no leak)", () => {
    const today = journal("Today", [blk("t1")]);
    loadFeed([today]);
    splitBlock(today.blocks[0].id, 1); // adds a new node on Today
    const addedId = loadedPage("Today")!.roots[1];
    expect(doc.byId[addedId]).toBeTruthy();

    undo();
    // The scoped restore must purge the affected page's current subtree (incl. the
    // op-added node) by walking roots — not leave it dangling in byId.
    expect(doc.byId[addedId]).toBeUndefined();
    expect(raws("Today")).toEqual(["t1"]);
  });

  it("cross-day move undo leaves an unrelated loaded page intact", async () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1")]);
    loadFeed([today, older]);
    // A separate page in the working set (e.g. open in the sidebar), loaded after
    // the move's snapshot would be taken.
    ensurePageLoaded({ name: "Side", kind: "page", title: "Side", pre_block: null, blocks: [blk("s1")] });
    const sideId = loadedPage("Side")!.roots[0];

    await moveBlockFeed(older.blocks[0].id, -1); // cross-day move (scoped to Today+Older)
    undo();

    expect(raws("Today")).toEqual(["t1"]);
    expect(raws("Older")).toEqual(["o1"]);
    // The unrelated page must survive the undo (the old null-fallback wiped it).
    expect(loadedPage("Side")).toBeTruthy();
    expect(doc.byId[sideId]?.raw).toBe("s1");
  });

  it("undo of a cross-page move restores both pages (full-snapshot fallback)", async () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1"), blk("o2")]);
    loadFeed([today, older]);
    await bindMemoryDisk(); // a bound host that answers the transfer
    const o1 = older.blocks[0].id;
    await moveBlockFeed(o1, -1); // o1 crosses up into Today
    expect(raws("Today")).toEqual(["t1", "o1"]);
    expect(raws("Older")).toEqual(["o2"]);
    await flushAll(); // the host's transfer ends before undo may run

    undo();
    expect(raws("Today")).toEqual(["t1"]);
    expect(raws("Older")).toEqual(["o1", "o2"]);
    expect(doc.byId[o1].page).toBe("Older"); // page ownership restored too
  });

  // STEP3 §8: an undo/redo across two pages is one page_move whose receiver is
  // the page gaining the block; the host writes it receiver first, so a failed
  // move leaves the block on disk (at worst twice), never nowhere.
  const filesHolding = (disk: Awaited<ReturnType<typeof bindMemoryDisk>>, raw: string) =>
    [...disk.files].filter(([, dto]) => dto.blocks.some((b) => b.raw === raw)).map(([path]) => path).sort();

  it("undo sends the gaining page first and a failed request leaves the block on disk", async () => {
    setToasts([]);
    const today = journal("Today", [blk("today")]);
    const older = journal("Older", [blk("durable moved block")]);
    loadFeed([today, older]);
    const moved = older.blocks[0].id;
    const disk = await bindMemoryDisk();
    await moveBlockFeed(moved, -1);
    expect(await flushPage("Today")).toBe(true); // establish the block on disk in Today
    expect(filesHolding(disk, "durable moved block")).toEqual(["journals/Today.md"]);
    disk.spies.move.mockClear();
    disk.fail = (path) => path === "journals/Today.md" ? "io" : null;
    undo();
    expect(await flushAll()).toBe(false);
    const [[, , source, receiver]] = disk.spies.move.mock.calls;
    expect([receiver[1].name, source[1].name]).toEqual(["Older", "Today"]);
    expect(receiver[1].blocks.map((b) => b.raw)).toEqual(["durable moved block"]);
    expect(filesHolding(disk, "durable moved block")).toContain("journals/Today.md");
    // The failed half is still owed to its file, and the user is told.
    expect((await unpublishedPages())?.map((page) => page.key)).toContain("journals/Today.md");
    expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes("Today"))).toBe(true);
  });

  it("redo sends the gaining page first and a failed request leaves the block on disk", async () => {
    setToasts([]);
    const today = journal("Today", [blk("today")]);
    const older = journal("Older", [blk("durable moved block")]);
    loadFeed([today, older]);
    const disk = await bindMemoryDisk();
    await moveBlockFeed(older.blocks[0].id, -1);
    expect(await flushAll()).toBe(true);
    undo();
    expect(await flushAll()).toBe(true);
    expect(filesHolding(disk, "durable moved block")).toEqual(["journals/Older.md"]);
    disk.spies.move.mockClear();
    disk.fail = (path) => path === "journals/Older.md" ? "io" : null;
    redo();
    expect(await flushAll()).toBe(false);
    const [[, , source, receiver]] = disk.spies.move.mock.calls;
    expect([receiver[1].name, source[1].name]).toEqual(["Today", "Older"]);
    expect(receiver[1].blocks.map((b) => b.raw)).toEqual(["today", "durable moved block"]);
    expect(filesHolding(disk, "durable moved block")).toContain("journals/Older.md");
    // The failed half is still owed to its file, and the user is told.
    expect((await unpublishedPages())?.map((page) => page.key)).toContain("journals/Older.md");
    expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes("Older"))).toBe(true);
  });

  // STEP3 §8: a cross-page move first drains both endpoints, and undo waits
  // while that transfer runs (it would replay over text the host holds apart).
  it("undo before an earlier single save settles lands as one group after that save", async () => {
    const today = journal("Today", [blk("today")]);
    const older = journal("Older", [blk("moved")]);
    loadFeed([today, older]);
    const disk = await bindMemoryDisk();
    let finishPrior!: () => void;
    const prior = new Promise<void>((resolve) => { finishPrior = resolve; });
    const submit = disk.spies.submit.getMockImplementation()!;
    disk.spies.submit.mockImplementationOnce(async (...args) => { await prior; return submit(...args); });
    markDirty("Today", "save-block");
    const priorSave = flushPage("Today");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(1));
    await moveBlockFeed(older.blocks[0].id, -1);
    expect(undo(), "undo waits while the move drains the unsettled save").toBe(false);
    expect(raws("Today")).toEqual(["today", "moved"]);
    finishPrior();
    await priorSave;
    expect(await flushAll()).toBe(true);
    expect(filesHolding(disk, "moved")).toEqual(["journals/Today.md"]);
    expect(undo()).toBe(true);
    expect(await flushAll()).toBe(true);
    // The undo reached disk as one two-page move putting "moved" back in Older.
    expect(disk.spies.move.mock.calls.some(([, , , receiver]) =>
      receiver[1].name === "Older" && receiver[1].blocks.some((b) => b.raw === "moved"))).toBe(true);
    expect(filesHolding(disk, "moved")).toEqual(["journals/Older.md"]);
  });
});

describe("carry unfinished tasks → today", () => {
  let TODAY: string;
  beforeAll(() => { TODAY = journalTitle(new Date()); });
  const journal = (name: string, blocks: BlockDto[]) => ({
    name, kind: "journal" as const, title: name, pre_block: null, blocks,
    id: `journals/${name}.md`, day: name === TODAY ? localDayKey() : name === "D2" ? 20260924 : 20260925,
  });
  const target = (name: string) => loadedDayDestination(loadedPage(name)!)!;
  const raws = (name: string) => loadedPage(name)!.roots.map((id) => doc.byId[id].raw);

  it("keepContext: moves whole top-level blocks containing an open task; leaves the rest", async () => {
    const today = journal(TODAY, [blk("")]); // synthetic empty today
    const older = journal("Older", [
      blk("TODO A", [blk("DONE A1")]), // open task with done child → moves whole
      blk("DONE B"), // finished → stays
      blk("note C"), // plain note → stays
      blk("note D", [blk("TODO D1")]), // note containing an open task → moves whole (context)
    ]);
    loadFeed([today, older]);
    await bindTestHost();
    const moved = carryUnfinished(target(TODAY), [target("Older")], true, null).moved;
    expect(moved).toBe(2);
    expect(raws(TODAY)).toEqual(["TODO A", "note D"]); // empty placeholder dropped
    expect(raws("Older")).toEqual(["DONE B", "note C"]);
    // subtrees travel along
    const a = loadedPage(TODAY)!.roots[0];
    expect(doc.byId[a].children.map((id) => doc.byId[id].raw)).toEqual(["DONE A1"]);
  });

  it("keeps the journal's page properties in place when carrying with context", async () => {
    const today = journal(TODAY, [blk("")]);
    const older = journal("Older", [blk("alias:: d", [blk("TODO h1"), blk("note n")]), blk("TODO r")]);
    loadFeed([today, older]);
    const disk = await bindMemoryDisk();
    try {
      const { moved, persisted } = carryUnfinished(target(TODAY), [target("Older")], true, null);
      expect(moved).toBe(2);
      expect(raws("Older")).toEqual(["alias:: d"]);
      const header = loadedPage("Older")!.roots[0];
      expect(doc.byId[header].children.map((id) => doc.byId[id].raw)).toEqual(["note n"]);
      expect(raws(TODAY)).toEqual(["TODO h1", "TODO r"]);
      expect(await persisted).toBe(true);
      expect(disk.spies.move).toHaveBeenCalledTimes(1);
    } finally {
      for (const spy of Object.values(disk.spies)) spy.mockRestore();
    }
  });

  it("pull-out (keepContext off): extracts just the open-task subtrees, leaving scaffolding", async () => {
    const today = journal(TODAY, [blk("existing")]);
    const older = journal("Older", [blk("note D", [blk("TODO D1", [blk("DONE D1a")])])]);
    loadFeed([today, older]);
    await bindTestHost();
    const moved = carryUnfinished(target(TODAY), [target("Older")], false, null).moved;
    expect(moved).toBe(1);
    expect(raws(TODAY)).toEqual(["existing", "TODO D1"]); // pulled out; note D stays
    expect(raws("Older")).toEqual(["note D"]);
    const t = loadedPage(TODAY)!.roots[1];
    expect(doc.byId[t].children.map((id) => doc.byId[id].raw)).toEqual(["DONE D1a"]);
  });

  it("processes days in order (newest first ends up on top) and can add a header", async () => {
    const today = journal(TODAY, [blk("")]);
    const d1 = journal("D1", [blk("TODO from-d1")]);
    const d2 = journal("D2", [blk("TODO from-d2")]);
    loadFeed([today, d1, d2]);
    await bindTestHost();
    expect(carryUnfinished(target(TODAY), [target("D1"), target("D2")], true, "Carried over").moved).toBe(2);
    expect(raws(TODAY)).toEqual(["Carried over", "TODO from-d1", "TODO from-d2"]);
  });

  it("is a no-op when there are no open tasks", () => {
    const today = journal(TODAY, [blk("")]);
    const older = journal("Older", [blk("DONE x"), blk("just a note")]);
    loadFeed([today, older]);
    expect(carryUnfinished(target(TODAY), [target("Older")], true, null).moved).toBe(0);
    expect(raws("Older")).toEqual(["DONE x", "just a note"]);
  });

  it("removes the carried tasks and leaves finished tasks AND blank spacer bullets untouched", async () => {
    const today = journal(TODAY, [blk("")]);
    // The reported case: open tasks interleaved with a finished task and a blank
    // spacer bullet. Carrying must remove ONLY the open tasks; the spacer stays.
    const older = journal("Older", [
      blk("TODO bla"),
      blk("TODO ble"),
      blk("TODO something"),
      blk("DONE something else"),
      blk(""), // intentional spacer — must survive the carry
      blk("DONE another thing"),
    ]);
    loadFeed([today, older]);
    await bindTestHost();
    expect(carryUnfinished(target(TODAY), [target("Older")], false, null).moved).toBe(3);
    expect(raws("Older")).toEqual(["DONE something else", "", "DONE another thing"]);
  });

  it("leaves a blank parent that only held a carried task (no-task blocks are never touched)", async () => {
    const today = journal(TODAY, [blk("")]);
    const older = journal("Older", [blk("", [blk("TODO a")])]);
    loadFeed([today, older]);
    await bindTestHost();
    expect(carryUnfinished(target(TODAY), [target("Older")], false, null).moved).toBe(1);
    expect(raws("Older")).toEqual([""]); // the empty parent stays — it had no task marker
  });
});

describe("merge (Backspace at 0)", () => {
  it("merges into previous visible block, caret at join point", () => {
    const dto = load([blk("foo"), blk("bar")]);
    const bar = dto.blocks[1].id;
    const ok = mergeWithPrev(bar);
    expect(ok).toBe(true);
    expect(shape()).toEqual([["foobar"]]);
    const foo = doc.pages[0].roots[0];
    expect(editingId()).toBe(foo);
    expect(takeCaretFor(foo)).toBe(3); // length of "foo"
  });

  it("reparents merged block's children", () => {
    const dto = load([blk("a"), blk("b", [blk("b1")])]);
    const b = dto.blocks[1].id;
    mergeWithPrev(b);
    expect(shape()).toEqual([["ab", [["b1"]]]]);
  });

  it("keeps both blocks when both have IDs and the reference count is unknown (F2)", () => {
    const dto = load([
      blk("foo\nid:: 11111111-1111-4111-8111-111111111111"),
      blk("bar\nid:: 22222222-2222-4222-8222-222222222222"),
    ]);
    const bar = dto.blocks[1].id;
    expect(mergeWithPrev(bar)).toBe(false);
    const foo = doc.pages[0].roots[0];
    expect(doc.byId[foo].raw).toBe("foo\nid:: 11111111-1111-4111-8111-111111111111");
    expect(doc.byId[bar].raw).toBe("bar\nid:: 22222222-2222-4222-8222-222222222222");
  });

  it("first block can't merge backwards", () => {
    const dto = load([blk("only")]);
    expect(mergeWithPrev(dto.blocks[0].id)).toBe(false);
  });

  it("supports deleting a visually empty leading block and focusing the next block", () => {
    const dto = load([
      blk("id:: 11111111-1111-4111-8111-111111111111"),
      blk("next"),
    ]);
    const first = dto.blocks[0].id;
    const next = nextVisible(first);

    expect(mergeWithPrev(first)).toBe(false);
    expect(splitProps(doc.byId[first].raw, BUILTIN_HIDE).visible.trim()).toBe("");
    expect(doc.byId[first].children).toHaveLength(0);
    expect(next).toBe(dto.blocks[1].id);

    deleteBlock(first);
    startEditing(next!, 0);

    expect(shape()).toEqual([["next"]]);
    expect(editingId()).toBe(next);
    expect(takeCaretFor(next!)).toBe(0);
  });

  it("deleting the last block empties the page (the trigger for the phantom bullet)", () => {
    const dto = load([blk("only")]);
    deleteBlock(dto.blocks[0].id);
    expect(doc.pages[0].roots).toHaveLength(0); // nothing to type into → PageSection re-seeds
    const id = ensureEmptyBlock("Test");
    expect(doc.pages[0].roots).toEqual([id]);
    expect(doc.byId[id!].raw).toBe("");
  });

  it("ensureEmptyBlock seeds a phantom, non-dirty root", () => {
    setDoc({
      byId: {},
      pages: [{ name: "Empty", kind: "page", title: "Empty", preBlock: null, roots: [], format: "md", readOnly: false, guide: false, ...pageNow() }],
      feed: ["Empty"],
      loaded: true,
    });
    const id = ensureEmptyBlock("Empty");
    expect(id).not.toBeNull();
    expect(doc.pages[0].roots).toEqual([id]);
    expect(doc.byId[id!].raw).toBe("");
    expect(isDirty("Empty")).toBe(false); // won't save to disk until the user types
    expect(ensureEmptyBlock("Empty")).toBeNull(); // idempotent — no second phantom
  });

  it("ensureEmptyBlock refuses a read-only page", () => {
    setDoc({
      byId: {},
      pages: [{ name: "RO", kind: "page", title: "RO", preBlock: null, roots: [], format: "md", readOnly: true, guide: false, ...pageNow() }],
      feed: ["RO"],
      loaded: true,
    });
    expect(ensureEmptyBlock("RO")).toBeNull();
    expect(doc.pages[0].roots).toHaveLength(0);
  });

  // The quick-capture window edits a scratch page that's never part of the main
  // routed view (mainPages()), so visibleData() doesn't index its blocks.
  // prevVisible/nextVisible must fall back to the block's own page — otherwise
  // Backspace-merge and Up/Down nav are dead in the capture window.
  it("merges + navigates on a detached page absent from the main view", () => {
    ensurePageLoaded({
      name: "·capture·",
      kind: "page",
      title: "·capture·",
      pre_block: null,
      blocks: [blk("first"), blk("second")],
    });
    const cap = loadedPage("·capture·")!;
    const [first, second] = cap.roots;
    expect(prevVisible(second)).toBe(first);
    expect(nextVisible(first)).toBe(second);
    expect(prevVisible(first)).toBe(null);
    expect(mergeWithPrev(second)).toBe(true);
    const after = loadedPage("·capture·")!;
    expect(after.roots.length).toBe(1);
    expect(doc.byId[after.roots[0]].raw).toBe("firstsecond");
  });
});

describe("merge forward (Delete at end)", () => {
  it("merges the next visible block in, caret at the join point in the current block", () => {
    const dto = load([blk("foo"), blk("bar")]);
    const foo = dto.blocks[0].id;
    const ok = mergeWithNext(foo);
    expect(ok).toBe(true);
    expect(shape()).toEqual([["foobar"]]);
    expect(editingId()).toBe(foo);
    expect(takeCaretFor(foo)).toBe(3);
  });

  it("represents the absorbed next block's children under the survivor", () => {
    const dto = load([blk("a"), blk("b", [blk("b1")])]);
    const a = dto.blocks[0].id;
    mergeWithNext(a);
    expect(shape()).toEqual([["ab", [["b1"]]]]);
  });

  it("keeps both IDs when the forward merge's reference count is unknown (F2)", () => {
    const dto = load([
      blk("foo\nid:: 11111111-1111-4111-8111-111111111111"),
      blk("bar\nid:: 22222222-2222-4222-8222-222222222222"),
    ]);
    const foo = dto.blocks[0].id;
    expect(mergeWithNext(foo)).toBe(false);
    expect(doc.byId[foo].raw).toBe("foo\nid:: 11111111-1111-4111-8111-111111111111");
    expect(doc.byId[dto.blocks[1].id].raw).toBe("bar\nid:: 22222222-2222-4222-8222-222222222222");
  });

  it("adopts the absorbed next block's id:: when the survivor has none", () => {
    const dto = load([blk("foo"), blk("bar\nid:: 22222222-2222-4222-8222-222222222222")]);
    const foo = dto.blocks[0].id;
    mergeWithNext(foo);
    expect(doc.byId[foo].raw).toBe("foobar\nid:: 22222222-2222-4222-8222-222222222222");
  });

  it("last block cannot merge forward", () => {
    const dto = load([blk("only")]);
    expect(mergeWithNext(dto.blocks[0].id)).toBe(false);
  });

  it("one undo restores both blocks and the original text", () => {
    const dto = load([blk("foo"), blk("bar")]);
    const foo = dto.blocks[0].id;
    mergeWithNext(foo);
    expect(shape()).toEqual([["foobar"]]);
    undo();
    expect(shape()).toEqual([["foo"], ["bar"]]);
  });
});

describe("working-set eviction", () => {
  const page = (name: string): PageDto => ({
    name,
    kind: "page",
    title: name,
    pre_block: null,
    blocks: [blk(`${name} body`)],
  });

  it("pins every pane's active page route", () => {
    resetPaneLayoutToSingle({
      tabs: [{ history: [{ kind: "page", name: "Pinned", pageKind: "page" }], pos: 0, pinned: false }],
      activeIndex: 0,
    });
    ensurePageLoaded(page("Pinned"));

    for (let i = 0; i < 90; i++) ensurePageLoaded(page(`Page ${i}`));

    expect(loadedPage("Pinned")).toBeTruthy();
  });
});

describe("collapse / visible order", () => {
  it("collapsed blocks hide their children, and persist collapsed:: in raw", () => {
    const dto = load([blk("p", [blk("c1"), blk("c2")]), blk("q")]);
    const p = dto.blocks[0].id;
    const order0 = visibleOrder().map((id) => doc.byId[id].raw.split("\n")[0]);
    expect(order0).toEqual(["p", "c1", "c2", "q"]);
    setCollapsed(p, !storedFold(p));
    const order1 = visibleOrder().map((id) => doc.byId[id].raw.split("\n")[0]);
    expect(order1).toEqual(["p", "q"]);
    // Collapse is mirrored into the block's raw so it survives a reload (OG stores
    // it as a block property); expanding again removes the line.
    expect(doc.byId[p].raw).toContain("collapsed:: true");
    setCollapsed(p, !storedFold(p));
    expect(doc.byId[p].raw).not.toContain("collapsed::");
  });

  it("changes collapsible descendants but not the guide parent in one undo unit", () => {
    const dto = load([
      blk("root", [
        blk("child", [blk("grandchild", [blk("great")])]),
        blk("leaf"),
      ]),
    ]);
    const root = dto.blocks[0].id;
    const child = dto.blocks[0].children[0].id;
    const grandchild = dto.blocks[0].children[0].children[0].id;
    const leaf = dto.blocks[0].children[1].id;

    expect(collapsibleDescendantIds(root)).toEqual([child, grandchild]);
    setFolds(collapsibleDescendantIds(root).map((id) => copyIn(null, id)), true, "collapse-descendants");
    expect(doc.byId[root].collapsed).toBe(false);
    expect(doc.byId[child].collapsed).toBe(true);
    expect(doc.byId[grandchild].collapsed).toBe(true);
    expect(doc.byId[leaf].collapsed).toBe(false);

    undo();
    expect(doc.byId[child].collapsed).toBe(false);
    expect(doc.byId[grandchild].collapsed).toBe(false);
  });

  it("walks a large subtree once without relying on mounted DOM descendants", () => {
    const byId: Record<string, (typeof doc.byId)[string]> = {
      root: { id: "root", raw: "root", collapsed: false, parent: null, page: "Large", children: [], ...blockNow() },
    };
    for (let i = 0; i < 2_000; i++) {
      const branch = `branch-${i}`;
      const leaf = `leaf-${i}`;
      byId.root.children.push(branch);
      byId[branch] = { id: branch, raw: branch, collapsed: false, parent: "root", page: "Large", children: [leaf], ...blockNow() };
      byId[leaf] = { id: leaf, raw: leaf, collapsed: false, parent: branch, page: "Large", children: [], ...blockNow() };
    }
    setDoc({
      byId,
      pages: [{
        name: "Large", kind: "page", title: "Large", preBlock: null, roots: ["root"],
        format: "md", readOnly: false, guide: false, ...pageNow(),
      }],
      feed: [],
      loaded: true,
    });

    expect(collapsibleDescendantIds("root")).toHaveLength(2_000);
    setFolds(collapsibleDescendantIds("root").map((id) => copyIn(null, id)), true, "collapse-descendants");
    expect(doc.byId["branch-1999"].collapsed).toBe(true);
    expect(doc.byId.root.collapsed).toBe(false);
  });

  it("treats grid blocks as opaque in visible order", () => {
    const grid = blk("grid\ntine.view:: grid", [
      blk("", [blk("r1c1"), blk("r1c2")]),
      blk("", [blk("r2c1")]),
    ]);
    grid.properties = [["tine.view", "grid"]];
    const plain = blk("plain", [blk("plain child")]);
    const dto = load([grid, plain]);

    expect(visibleOrder().map((id) => doc.byId[id].raw.split("\n")[0])).toEqual([
      "grid",
      "plain",
      "plain child",
    ]);

    setCollapsed(dto.blocks[0].id, !storedFold(dto.blocks[0].id));
    expect(visibleOrder().map((id) => doc.byId[id].raw.split("\n")[0])).toEqual([
      "grid",
      "plain",
      "plain child",
    ]);

    setCollapsed(dto.blocks[1].id, !storedFold(dto.blocks[1].id));
    expect(visibleOrder().map((id) => doc.byId[id].raw.split("\n")[0])).toEqual(["grid", "plain"]);
  });

  it("finds a reusable trailing leaf only through an explicit rendered scope", () => {
    const expanded = blk("parent", [blk("")]);
    const collapsed = blk("collapsed", [blk("")]);
    collapsed.collapsed = true;
    const grid = blk("tine.view:: grid", [blk("")]);
    grid.properties = [["tine.view", "grid"]];
    const dto = load([expanded, collapsed, grid]);
    const expandedLeaf = dto.blocks[0].children[0].id;

    expect(trailingVisibleEmptyLeaf({ roots: [dto.blocks[0].id] })).toBe(expandedLeaf);
    expect(trailingVisibleEmptyLeaf({ roots: [dto.blocks[1].id] })).toBeNull();
    expect(trailingVisibleEmptyLeaf({ roots: [dto.blocks[2].id] })).toBeNull();
  });
});

describe("undo / redo", () => {
  it("undoes a structural split and redoes it", () => {
    const dto = load([blk("hello world")]);
    const id = dto.blocks[0].id;
    splitBlock(id, 5);
    expect(shape()).toEqual([["hello"], [" world"]]);
    undo();
    expect(shape()).toEqual([["hello world"]]);
    redo();
    expect(shape()).toEqual([["hello"], [" world"]]);
  });

  it("coalesces typing in one block into a single undo step", () => {
    const dto = load([blk("a")]);
    const id = dto.blocks[0].id;
    setRaw(id, "ab");
    setRaw(id, "abc");
    setRaw(id, "abcd");
    undo(); // should revert to before this block's typing session ("a")
    expect(doc.byId[id].raw).toBe("a");
  });

  it("indent then undo restores the flat structure", () => {
    const dto = load([blk("first"), blk("second")]);
    indentBlock(dto.blocks[1].id, 0);
    expect(shape()).toEqual([["first", [["second"]]]]);
    undo();
    expect(shape()).toEqual([["first"], ["second"]]);
  });

  it("withUndoUnit coalesces multiple raw edits into one undo step", () => {
    const dto = load([blk("one"), blk("two")]);
    const [a, b] = dto.blocks;

    withUndoUnit("composite", ["Test"], () => {
      setRaw(a.id, "ONE");
      setRaw(b.id, "TWO");
    });

    expect(doc.byId[a.id].raw).toBe("ONE");
    expect(doc.byId[b.id].raw).toBe("TWO");

    undo();
    expect(doc.byId[a.id].raw).toBe("one");
    expect(doc.byId[b.id].raw).toBe("two");
  });

  it("withUndoUnit rolls back a throwing composite and leaves no undo entry", () => {
    const dto = load([blk("one"), blk("two")]);
    const [a, b] = dto.blocks;

    expect(() =>
    withUndoUnit("throwing", ["Test"], () => {
        setRaw(a.id, "ONE");
        setRaw(b.id, "TWO");
        throw new Error("boom");
      })
    ).toThrow("boom");

    expect(doc.byId[a.id].raw).toBe("one");
    expect(doc.byId[b.id].raw).toBe("two");
    undo();
    expect(doc.byId[a.id].raw).toBe("one");
    expect(doc.byId[b.id].raw).toBe("two");
  });

  it("withUndoUnit rolls back a callback that returns false", () => {
    const dto = load([blk("one"), blk("two")]);
    const [a, b] = dto.blocks;
    const result = withUndoUnit("refused", ["Test"], () => {
      setRaw(a.id, "ONE");
      setRaw(b.id, "TWO");
      return false;
    });
    expect(result).toBe(false);
    expect(doc.byId[a.id].raw).toBe("one");
    expect(doc.byId[b.id].raw).toBe("two");
    undo();
    expect(doc.byId[a.id].raw).toBe("one");
  });

  it("withUndoUnit redo works after undo", () => {
    const dto = load([blk("one"), blk("two")]);
    const [a, b] = dto.blocks;

    withUndoUnit("composite", ["Test"], () => {
      setRaw(a.id, "ONE");
      setRaw(b.id, "TWO");
    });

    undo();
    redo();
    expect(doc.byId[a.id].raw).toBe("ONE");
    expect(doc.byId[b.id].raw).toBe("TWO");
  });
});

describe("journals feed (multi-page)", () => {
  function feed() {
    loadFeed([
      { name: "Today", kind: "journal", title: "Today", pre_block: null, blocks: [blk("today a"), blk("today b")] },
      { name: "Yesterday", kind: "journal", title: "Yesterday", pre_block: null, blocks: [blk("yest a")] },
    ]);
  }

  it("visible order spans all pages in feed order", () => {
    feed();
    expect(visibleOrder().map((id) => doc.byId[id].raw)).toEqual([
      "today a",
      "today b",
      "yest a",
    ]);
  });

  it("does not merge a block into the previous page's block", () => {
    feed();
    const yestFirst = doc.pages[1].roots[0];
    // prevVisible(yestFirst) is "today b" on a different page — merge must no-op.
    expect(mergeWithPrev(yestFirst)).toBe(false);
    expect(doc.pages[1].roots.length).toBe(1);
  });

  it("splitting keeps the new block on the same page", () => {
    feed();
    const todayA = doc.pages[0].roots[0];
    splitBlock(todayA, "today a".length);
    const newId = editingId()!;
    expect(doc.byId[newId].page).toBe("Today");
    expect(doc.pages[0].roots.length).toBe(3);
  });
});

describe("stale undo is dropped on external reload / forget (ds8-1)", () => {
  const page = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "page", title: name, pre_block: null, blocks,
  });

  it("undo after an external reload can't clobber the reloaded content", () => {
    loadSingle(page("P", [blk("original")]));
    splitBlock(doc.pages[0].roots[0], 4); // structural op → undo entry for P exists
    expect(doc.pages[0].roots.length).toBe(2);
    // External edit lands on disk; we reload P with new content + rev.
    reloadPage({
      name: "P", kind: "page", title: "P", pre_block: null, rev: "r2",
      blocks: [{ id: "x", raw: "external version", collapsed: false, children: [] }],
    });
    const before = doc.pages[0].roots.map((id) => doc.byId[id].raw);
    undo(); // must be a no-op — the pre-reload snapshot was invalidated
    expect(doc.pages[0].roots.map((id) => doc.byId[id].raw)).toEqual(before);
    expect(doc.byId[doc.pages[0].roots[0]].raw).toBe("external version");
  });

  it("undo after forgetPage can't resurrect the page", () => {
    loadSingle(page("P", [blk("a")]));
    splitBlock(doc.pages[0].roots[0], 1);
    forgetPage("P"); // e.g. accepting "use disk version" after an external delete
    expect(loadedPage("P")).toBeUndefined();
    undo(); // must NOT re-add P (which would recreate the deleted file)
    expect(loadedPage("P")).toBeUndefined();
  });
});

describe("root-to-root drop across pages targets the drop page (#38)", () => {
  const journal = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "journal", title: name, pre_block: null, blocks,
  });
  const raws = (name: string) => loadedPage(name)!.roots.map((id) => doc.byId[id].raw);

  it("a root block dropped onto another day's root lands on that day, not the source", async () => {
    const today = journal("Today", [blk("t1")]);
    const older = journal("Older", [blk("o1")]);
    loadFeed([today, older]);
    await bindTestHost();
    const t1 = today.blocks[0].id;
    // Drop t1 (a root) after o1 (a root on Older).
    await moveBlocksRelative([t1], older.blocks[0].id, "after");
    expect(raws("Today")).toEqual([]); // left the source page
    expect(raws("Older")).toEqual(["o1", "t1"]); // landed on the drop page
    expect(doc.byId[t1].page).toBe("Older");
  });
});

describe("selection indent is single-page (ds8-2)", () => {
  const journal = (name: string, blocks: BlockDto[]): PageDto => ({
    name, kind: "journal", title: name, pre_block: null, blocks,
  });

  it("indenting a cross-day selection leaves the other day's block in place", () => {
    const today = journal("Today", [blk("t1"), blk("t2")]);
    const older = journal("Older", [blk("o1")]);
    loadFeed([today, older]);
    const t1 = today.blocks[0].id, t2 = today.blocks[1].id, o1 = older.blocks[0].id;
    selectBlock(t2); // anchor on Today
    moveSelection(1, true); // extend down across the day boundary to o1
    indentSelection();
    // t2 indents under t1 (same page); o1 must NOT have been dragged onto Today.
    expect(doc.byId[o1].page).toBe("Older");
    expect(loadedPage("Older")!.roots).toContain(o1);
    expect(doc.byId[t2].parent).toBe(t1);
    expect(doc.byId[t2].page).toBe("Today");
  });
});

// Characterization tests for persistence through the page host (markDirty →
// debounced page_submit, flushPage/flushAll barriers, deletePage, conflicts and
// failures), over an in-memory disk (bindMemoryDisk). The host's own retry and
// backoff live in Rust (page_host/progress_tests.rs).
describe("save engine (persistence)", () => {
  let disk: Awaited<ReturnType<typeof bindMemoryDisk>>;
  const submitted = () => submittedPages(disk.spies.submit);
  /** Hold the next page_submit until the returned function is called. */
  const holdNextSubmit = () => {
    let release!: () => void;
    const held = new Promise<void>((resolve) => { release = resolve; });
    const submit = disk.spies.submit.getMockImplementation()!;
    disk.spies.submit.mockImplementationOnce(async (...args) => { await held; return submit(...args); });
    return release;
  };
  beforeEach(async () => {
    vi.useFakeTimers();
    disk = await bindMemoryDisk();
  });
  afterEach(() => {
    vi.runOnlyPendingTimers();
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("debounces dirty pages into one batched save", async () => {
    load([blk("hello")]);
    markDirty("Test", "save-block");
    markDirty("Test", "save-block"); // coalesced into the same 400ms batch
    expect(disk.spies.submit).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(400);
    expect(disk.spies.submit).toHaveBeenCalledTimes(1);
    expect(submitted()[0].name).toBe("Test");
    expect(isDirty("Test")).toBe(false);
  });

  it("flushPage writes immediately and advances the baseline rev", async () => {
    load([blk("x")]);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    expect(disk.writes).toHaveLength(1);
    // The page's baseline is now the revision that save wrote, so the next save is current (it writes).
    expect(baseRevFor("Test")).toBe(disk.files.get(disk.writes[0][0])!.rev);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    expect(disk.writes).toHaveLength(2);
    expect(isConflicted("Test")).toBe(false);
    expect(baseRevFor("Test")).toBe(disk.files.get(disk.writes[1][0])!.rev);
  });

  describe("appendQueryBlock (the share dialog's definition on the exports page)", () => {
    const exportsPage = (format: "md" | "org"): PageRead => ({
      name: "Exports", kind: "page", title: "Exports", id: `pages/Exports.${format}`, rev: "r0", format,
      pre_block: format === "org" ? "#+tine/exports: true\n#+public: false" : "tine/exports:: true\npublic:: false",
      blocks: [blk("{{tine-query (or (property tine.export) (property tine.share))}}")],
    } as PageRead);

    /** The page read that admits the named file answers from the in-memory disk. */
    const readsFrom = (disk: Awaited<ReturnType<typeof bindMemoryDisk>>) =>
      vi.spyOn(backend(), "getPage").mockImplementation(async (name: string) =>
        [...disk.files.values()].find((dto) => dto.name === name) ?? null);

    it("appends the definition as a root block with its property, once, and writes it to disk", async () => {
      const disk = await bindMemoryDisk([exportsPage("md")]);
      readsFrom(disk);
      expect(await appendQueryBlock("Exports", "{{tine-query @page and name = 'A'}}", [["tine.export", "a-site"]])).toBe(true);
      expect(await flushAll()).toBe(true);
      const roots = () => disk.files.get("pages/Exports.md")!.blocks.map((b) => b.raw);
      expect(roots()).toEqual([
        "{{tine-query (or (property tine.export) (property tine.share))}}",
        "{{tine-query @page and name = 'A'}}\ntine.export:: a-site",
      ]);
      // The identical definition is not appended twice.
      const writes = disk.writes.length;
      expect(await appendQueryBlock("Exports", "{{tine-query @page and name = 'A'}}", [["tine.export", "a-site"]])).toBe(true);
      expect(await flushAll()).toBe(true);
      expect(roots()).toHaveLength(2);
      expect(disk.writes).toHaveLength(writes);
      // A different folder is a different definition.
      expect(await appendQueryBlock("Exports", "{{tine-query @page and name = 'A'}}", [["tine.export", "a-site-2"]])).toBe(true);
      expect(await flushAll()).toBe(true);
      expect(roots()).toHaveLength(3);
    });

    it("spells the property for an Org page", async () => {
      const disk = await bindMemoryDisk([exportsPage("org")]);
      readsFrom(disk);
      expect(await appendQueryBlock("Exports", "{{tine-query @page and name = 'A'}}", [["tine.export", "a-site"]])).toBe(true);
      expect(await flushAll()).toBe(true);
      const raw = disk.files.get("pages/Exports.org")!.blocks[1].raw;
      expect(raw).toContain("{{tine-query @page and name = 'A'}}");
      expect(raw).toContain(":tine.export: a-site");
      expect(raw).not.toContain("tine.export:: a-site");
    });

    it("refuses an empty query or page name without touching anything", async () => {
      const disk = await bindMemoryDisk([exportsPage("md")]);
      readsFrom(disk);
      expect(await appendQueryBlock("Exports", "  ", [["tine.export", "x"]])).toBe(false);
      expect(await appendQueryBlock(" ", "{{tine-query @page}}", [])).toBe(false);
      expect(await flushAll()).toBe(true);
      expect(disk.writes).toEqual([]);
    });
  });

  it("a late save does not advance the baseline of a same-name replacement", async () => {
    const release = holdNextSubmit();
    load([blk("old instance")]);
    markDirty("Test", "save-block");
    const first = flushPage("Test");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(1));
    reloadPage({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("new instance")], rev: "replacement-rev" });
    release();
    await first;
    expect(baseRevFor("Test")).toBe("replacement-rev");
  });

  it("a never-saved page deleted during its first save is deleted after that save", async () => {
    const release = holdNextSubmit();
    const remove = vi.spyOn(backend(), "pageDelete").mockImplementation(async () => { disk.files.clear(); return "applied"; });
    load([blk("new content")]);
    markDirty("Test", "save-block");
    const save = flushPage("Test");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(1));
    const deletion = deletePage("Test", "page");
    await Promise.resolve();
    expect(remove).not.toHaveBeenCalled();
    release();
    await save;
    expect(await deletion, "I-11: deletePage drains a first save before removal; exemplar src/document/host/wiring.ts deletePageOnDisk").toBe(true);
    expect(disk.writes).toHaveLength(1);
    expect(remove).toHaveBeenCalledTimes(1);
    expect(disk.files.size, "I-11: a deleted never-saved page leaves no file; exemplar src/document/host/wiring.ts deletePageOnDisk").toBe(0);
  });

  it("does not delete a same-name page in a new graph after draining the old save (I-20)", async () => {
    const release = holdNextSubmit();
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    load([blk("old graph")]);
    markDirty("Test", "save-block");
    const first = flushPage("Test");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(1));
    const deletion = deletePage("Test", "page");
    resetStore();
    load([blk("new graph")]);
    await bindMemoryDisk();
    release();
    const settledDeletion = settles(deletion);
    await vi.waitFor(() => expect(settledDeletion(), "I-20: the old binding's delete settles after a graph switch").toBe(true));
    await first;
    expect(await deletion).toBe(false);
    expect(remove, "I-20: old delete must not trash a new graph page; exemplar src/document/host/wiring.ts deletePageOnDisk").not.toHaveBeenCalled();
    expect(pageToDto("Test")!.blocks[0].raw).toBe("new graph");
  });

  it("flushAll drains an in-flight save and the edit made while it was pending (I-11)", async () => {
    const release = holdNextSubmit();
    const firstBlock = blk("first");
    load([firstBlock]);
    markDirty("Test", "save-block");
    const first = flushPage("Test");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(1));
    let settled = false;
    const all = flushAll().then((ok) => { settled = true; return ok; });
    setRaw(firstBlock.id, "second");
    await Promise.resolve();
    expect(settled).toBe(false);
    release();
    await first;
    expect(await all, "I-11: flushAll counts sent input and edits made while it was pending; exemplar src/document/host/settle.ts settle").toBe(true);
    expect(submitted().at(-1)!.blocks[0].raw).toBe("second");
    expect(disk.writes.at(-1)![1].blocks[0].raw).toBe("second");
  });

  it("shows one toast for repeated identical save failures (I-10)", async () => {
    setToasts([]);
    const held = blk("unsaved");
    load([held]);
    // The failure is reported on a page the window still holds (the editor is in it).
    startEditing(held.id);
    disk.fail = () => "io:Other";
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    await vi.advanceTimersByTimeAsync(1_000);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(disk.spies.submit.mock.calls.length).toBeGreaterThanOrEqual(2);
    expect(toasts().filter((toast) => toast.kind === "error" && toast.message.includes("Test")),
      "I-10: identical save failures show one toast; exemplar src/document/host/wiring.ts reportProblems").toHaveLength(1);
  });

  it("drops a quick capture read that resolves after a graph switch (I-20)", async () => {
    let finish!: (dto: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPage").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    load([blk("old graph")]);
    const capture = captureToPage("Captured", "- captured text");
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    resetStore();
    load([blk("new graph")]);
    const fresh = await bindMemoryDisk();
    fresh.spies.submit.mockClear();
    finish({ name: "Captured", kind: "page", title: "Captured", id: "pages/Captured.md", pre_block: null, blocks: [] });
    expect(await capture).toBe(false);
    expect(loadedPage("Captured")).toBeUndefined();
    expect(await flushAll()).toBe(true);
    expect(fresh.spies.submit).not.toHaveBeenCalled();
    expect(fresh.writes).toEqual([]);
    read.mockRestore();
  });

  it("drops an hls reload that resolves after a graph switch (I-20)", async () => {
    let finish!: (dto: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    loadSingle({ name: "hls__paper", kind: "page", title: "hls__paper", id: "pages/hls__paper.md", pre_block: null, blocks: [blk("old notes")] });
    const reload = publishOwnPage("hls__paper");
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    resetStore();
    loadSingle({ name: "hls__paper", kind: "page", title: "hls__paper", id: "pages/hls__paper.md", pre_block: null, blocks: [blk("new graph notes")] });
    finish({ name: "hls__paper", kind: "page", title: "hls__paper", id: "pages/hls__paper.md", pre_block: null, blocks: [blk("stale notes")], rev: "stale-rev" });
    await reload;
    expect(pageToDto("hls__paper")!.blocks[0].raw).toBe("new graph notes");
    read.mockRestore();
  });

  it("keeps a highlight note edit typed during its disk fetch", async () => {
    let finish!: (dto: PageRead | null) => void;
    const read = vi.spyOn(backend(), "getPageByPath").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
    loadSingle({ name: "hls__paper", kind: "page", title: "hls__paper", id: "pages/hls__paper.md", pre_block: null, blocks: [blk("old notes")] });
    const reload = publishOwnPage("hls__paper");
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    const id = loadedPage("hls__paper")!.roots[0];
    setRaw(id, "typed during fetch", { timetracking: false });
    finish({ name: "hls__paper", kind: "page", title: "hls__paper", id: "pages/hls__paper.md", pre_block: null, blocks: [blk("disk note")], rev: "disk-rev" });
    await reload;
    expect(pageToDto("hls__paper")!.blocks[0].raw).toBe("typed during fetch");
    read.mockRestore();
  });

  it("does not replace a dirty loaded name with a different physical file", () => {
    loadSingle({ name: "Duplicate", kind: "page", title: "Duplicate", id: "pages/original.md", pre_block: null, blocks: [blk("original")] });
    const id = loadedPage("Duplicate")!.roots[0];
    setRaw(id, "local edit", { timetracking: false });
    ensurePageLoaded({ name: "Duplicate", kind: "page", title: "Duplicate", id: "pages/stray.md", pre_block: null, blocks: [blk("stray")] });
    expect(loadedPage("Duplicate")!.id).toBe("pages/original.md");
    expect(pageToDto("Duplicate")!.blocks[0].raw).toBe("local edit");
  });

  it("drops a direct save after its resolve lands in another graph (I-20)", async () => {
    let finish!: (resolved: { kind: "absent"; id: string }) => void;
    const resolve = vi.spyOn(backend(), "resolvePage").mockImplementationOnce(() => new Promise((done) => { finish = done; }));
    load([blk("old draft")]);
    markDirty("Test", "save-block");
    const save = flushPage("Test");
    await vi.waitFor(() => expect(resolve).toHaveBeenCalled());
    resetStore();
    load([blk("new graph")]);
    const fresh = await bindMemoryDisk();
    finish({ kind: "absent", id: "pages/Test.md" });
    const settledSave = settles(save);
    await vi.waitFor(() => expect(settledSave(), "I-20: the old binding's save settles after a graph switch").toBe(true));
    expect(await save).toBe(false);
    expect(await flushAll()).toBe(true);
    expect(disk.spies.submit).not.toHaveBeenCalled();
    expect(fresh.writes).toEqual([]);
    expect(pageToDto("Test")!.blocks[0].raw).toBe("new graph");
    resolve.mockRestore();
  });

  it("does not run a forced save queued in the old binding against a same-name new graph page (I-20)", async () => {
    load([blk("old graph")]);
    disk.changeBeforeNextSubmit({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("theirs")] });
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    expect(isConflicted("Test")).toBe(true);
    const release = holdNextSubmit();
    const queued = resolveConflict("Test", "mine");
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalledTimes(2));
    resetStore();
    load([blk("new graph")]);
    const fresh = await bindMemoryDisk();
    release();
    const settledKeep = settles(queued);
    await vi.waitFor(() => expect(settledKeep(), "I-20: the old binding's keep-mine settles after a graph switch").toBe(true));
    expect(await queued).toBe(false);
    // The keep-mine went to the old binding's session only; the new graph's file is untouched.
    expect(disk.spies.submit.mock.calls[1][0]).toBe(disk.session);
    expect(fresh.session).not.toBe(disk.session);
    expect(fresh.writes).toEqual([]);
    expect(pageToDto("Test")!.blocks[0].raw).toBe("new graph");
  });

  it("browsing to a fresh Markdown block writes nothing; Copy block ref stamps one durable identity", async () => {
    const uuid = "12345678-1234-4234-8234-123456789abc";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(uuid);
    load([blk("Fresh target")]);
    const storeKey = doc.pages[0].roots[0];

    // Zoom / sidebar / tab navigation only ever builds a locator: no write, no id.
    const nav = blockPositionRef({ ...blockRef(storeKey) });
    expect(nav).toMatchObject({ uuid: storeKey, page: "Test", pageKind: "page", blockPos: [0] });
    expect(doc.byId[storeKey].raw).toBe("Fresh target");
    expect(isDirty("Test")).toBe(false);

    // Creating a reference still writes id:: exactly once (OG copy-block-ref!).
    expect(await ensureBlockId(storeKey)).toBe(uuid);
    expect(doc.byId[storeKey].raw).toBe(`Fresh target\nid:: ${uuid}`);
    expect(await ensureBlockId(storeKey)).toBe(uuid);
    expect(doc.byId[storeKey].raw.match(/(?:^|\n)id::/g)).toHaveLength(1);

    // Once the block has an authored id the saved locator carries it instead of a position.
    expect(blockPositionRef({ ...blockRef(storeKey) })).toMatchObject({ uuid });
    expect(blockPositionRef({ ...blockRef(storeKey) })).not.toHaveProperty("blockPos");
  });

  it("a saved position ref resolves by position on an ID-less block and settles to the live key", () => {
    load([blk("first"), blk("second")]);
    const [a, b] = doc.pages[0].roots;
    const saved = { ...blockPositionRef({ ...blockRef(b) }) };
    expect(saved.blockPos).toEqual([1]);
    // A restart mints new runtime keys: the stale uuid is ignored, the position finds the block.
    const stale = { ...saved, uuid: "gone-key" };
    expect(resolveBlockRef(stale)).toBe(b);
    expect(resolveBlockRef(stale)).not.toBe(a);
    const settled = settleBlockRef(stale);
    expect(settled).toMatchObject({ uuid: b, page: "Test" });
    expect(settled).not.toHaveProperty("blockPos");
    // Out of range: not found, so the caller falls back to the page top.
    expect(resolveBlockRef({ ...stale, blockPos: [7] })).toBeNull();
    expect(settleBlockRef({ ...stale, blockPos: [1, 0] })).toBeNull();
    expect(doc.byId[b].raw).toBe("second");
  });

  it("never persists a UUID-shaped runtime locator as a fresh block's external identity (GH #373)", async () => {
    const runtime = "12345678-1234-8234-8234-123456789abc";
    const external = "87654321-4321-4321-8321-cba987654321";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(external);
    load([{ id: runtime, raw: "Fresh deterministic runtime target", collapsed: false, children: [] }]);

    expect(await ensureBlockId(runtime)).toBe(external);
    expect(doc.byId[runtime].raw).toBe(`Fresh deterministic runtime target\nid:: ${external}`);
  });

  it("mints the same fresh external identity boundary for a UUID-shaped Org runtime locator (GH #373)", async () => {
    const runtime = "12345678-1234-8234-8234-123456789abc";
    const external = "87654321-4321-4321-8321-cba987654321";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(external);
    loadSingle({
      name: "Org target", kind: "page", title: "Org target", pre_block: null, format: "org",
      blocks: [{ id: runtime, raw: "Fresh Org runtime target", collapsed: false, children: [] }],
    });

    expect(await ensureBlockId(runtime)).toBe(external);
    expect(doc.byId[runtime].raw).toBe(`Fresh Org runtime target\n:PROPERTIES:\n:id: ${external}\n:END:`);
  });

  it("preserves the exact external ID of an already-committed block reference (GH #373)", async () => {
    const committed = "12345678-1234-8234-8234-123456789abc";
    const random = vi.spyOn(crypto, "randomUUID").mockReturnValue("87654321-4321-4321-8321-cba987654321");
    load([{ id: committed, raw: "Already referenced target", collapsed: false, children: [] }]);

    expect(await persistBlockRefTarget(committed, "Test", "page")).toBe(true);

    expect(doc.byId[committed].raw).toBe(`Already referenced target\nid:: ${committed}`);
    expect(random).not.toHaveBeenCalled();
  });

  it("never stamps Tine's non-UUID runtime key as a committed reference's id (GH #798)", async () => {
    const runtime = "bmvsgco1s-11";
    load([{ id: runtime, raw: "Session-created target", collapsed: false, children: [] }]);

    expect(await persistBlockRefTarget(runtime, "Test", "page")).toBe(false);

    expect(doc.byId[runtime].raw).toBe("Session-created target");
  });

  it("keeps an authored non-UUID id that a committed reference already names (GH #798)", async () => {
    load([{ id: "bmvsgco1s-11", raw: "Authored target\nid:: my-own-id", collapsed: false, children: [] }]);

    expect(await persistBlockRefTarget("my-own-id", "Test", "page")).toBe(true);

    expect(doc.byId["bmvsgco1s-11"].raw).toBe("Authored target\nid:: my-own-id");
  });

  it("derives a fresh Org journal's persistent identity from its format-aware drawer", async () => {
    const uuid = "87654321-4321-4321-8321-cba987654321";
    vi.spyOn(crypto, "randomUUID").mockReturnValue(uuid);
    const target = blk("Fresh journal target\nSCHEDULED: <2026-07-22 Wed>");
    loadSingle({
      name: "2026-07-22",
      kind: "journal",
      title: "Wednesday, 22 July 2026",
      pre_block: null,
      format: "org",
      blocks: [target],
    });

    expect(await ensureBlockId(target.id)).toBe(uuid);
    expect(blockPositionRef({ ...blockRef(target.id), page: "2026-07-22", pageKind: "journal" })).toMatchObject({ uuid, page: "2026-07-22", pageKind: "journal" });
    expect(doc.byId[target.id].raw).toBe(
      `Fresh journal target\nSCHEDULED: <2026-07-22 Wed>\n:PROPERTIES:\n:id: ${uuid}\n:END:`,
    );
    expect(await ensureBlockId(target.id)).toBe(uuid);
    expect(doc.byId[target.id].raw.match(/(?:^|\n):id:/gi)).toHaveLength(1);
  });

  it("refreshes page inventory only when a save creates a new file", async () => {
    const before = pageInventoryRev();
    load([blk("new")]);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    await vi.advanceTimersByTimeAsync(700); // the coalesced publication refresh
    expect(pageInventoryRev()).toBeGreaterThan(before);

    const afterCreate = pageInventoryRev();
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    await vi.advanceTimersByTimeAsync(700);
    expect(pageInventoryRev()).toBe(afterCreate);
  });

  it("a conflict marks the page (no clobber) and flushAll reports failure", async () => {
    load([blk("x")]);
    markDirty("Test", "save-block");
    disk.changeBeforeNextSubmit({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("theirs")] });
    expect(await flushAll()).toBe(false);
    expect(isConflicted("Test")).toBe(true);
    expect(disk.writes).toEqual([]);
    expect([...disk.files.values()].map((dto) => dto.blocks.map((b) => b.raw))).toEqual([["theirs"]]);
  });

  // The transient-retry and bounded-backoff tests that were here moved with the
  // retries into the host: page_host/progress_tests.rs
  // failed_and_uncertain_saves_retry_on_every_backoff_and_surface_persistent_error.

  // R-CREATE-UNREADABLE-OWNER (master 69e0a885ddf9): the backend refuses a new
  // page whose name an unreadable file may already own; the toast names that
  // file, the edits stay dirty, and nothing retries or raises a disk conflict.
  it("a create refused for an unreadable owner names the file and keeps the edits", async () => {
    setToasts([]);
    load([blk("x")]);
    disk.spies.open.mockResolvedValue({ reason: "unreadable-owner", file: "pages/Other.md" });
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    expect(isDirty("Test")).toBe(true);
    expect(isConflicted("Test")).toBe(false);
    const errors = toasts().filter((t) => t.kind === "error");
    expect(errors).toHaveLength(1);
    expect(errors[0].message).toContain("pages/Other.md");
    expect(errors[0].message).toContain("Test");
    await vi.advanceTimersByTimeAsync(1_000);
    expect(disk.spies.submit).not.toHaveBeenCalled();
    expect(disk.spies.open.mock.calls.length).toBeLessThanOrEqual(2); // at most the flush and the ordinary debounce
  });

  it("a non-transient save failure is reported at once, without automatic retries", async () => {
    setToasts([]);
    load([blk("x")]);
    disk.spies.submit.mockResolvedValue({ reason: "failed", message: "publication-incomplete:pages/Test.md" });
    markDirty("Test", "save-block");
    await vi.advanceTimersByTimeAsync(400); // the ordinary debounced save
    expect(disk.spies.submit).toHaveBeenCalledTimes(1);
    expect(toasts().filter((t) => t.kind === "error")).toHaveLength(1);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(disk.spies.submit).toHaveBeenCalledTimes(1);
    expect(isDirty("Test")).toBe(true);
  });

  // B15b: a save carries the page's file identity (PageId). A loaded page sends
  // its own id; a page with no id yet asks `resolvePage` once, first.
  it("saves a brand-new page to the backend's Absent id, then reuses it without resolving again", async () => {
    const resolveSpy = vi.spyOn(backend(), "resolvePage")
      .mockResolvedValue({ kind: "absent", id: "pages/Test.org" });
    load([blk("new")]);
    expect(loadedPage("Test")!.id).toBeUndefined();
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    expect(resolveSpy).toHaveBeenCalledWith("Test", "page");
    expect(disk.spies.open.mock.calls[0][2].path).toBeNull(); // opened by name: a new file (CreateNew)
    expect(disk.writes.map(([path]) => path)).toEqual(["pages/Test.org"]);
    expect(loadedPage("Test")!.id).toBe("pages/Test.org");

    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(true);
    expect(resolveSpy).toHaveBeenCalledTimes(1); // no extra round trip once it has an id
    expect(disk.writes.map(([path]) => path)).toEqual(["pages/Test.org", "pages/Test.org"]);
  });

  it("a loaded duplicate-day stray saves to its own file id without resolving its name (#21)", async () => {
    const resolveSpy = vi.spyOn(backend(), "resolvePage");
    const stray = { name: "Today", kind: "journal" as const, title: "Today", pre_block: null,
      blocks: [blk("stray")], id: "journals/Friday, 26-06-2026.md", rev: "stray-rev" };
    loadFeed([stray]);
    disk.files.set(stray.id, structuredClone(stray));
    markDirty("Today", "save-block");
    expect(await flushPage("Today")).toBe(true);
    expect(resolveSpy).not.toHaveBeenCalled();
    // Written to its own file, on the stray's revision (not a stale conflict).
    expect(disk.writes.map(([path]) => path)).toEqual(["journals/Friday, 26-06-2026.md"]);
    expect(isConflicted("Today")).toBe(false);
  });

  it("a pathless save whose name now exists on disk is a conflict and keeps the content", async () => {
    const resolveSpy = vi.spyOn(backend(), "resolvePage")
      .mockResolvedValue({ kind: "existing", id: "pages/Test.md", others: [] });
    disk.files.set("pages/Test.md", { id: "pages/Test.md", rev: "theirs", name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("theirs")] });
    const [b] = [blk("mine")];
    load([b]);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    // Input typed with no file under it, sent onto the existing file: stale, so a conflict.
    expect(disk.spies.submit.mock.calls[0][2]).toBe("pages/Test.md");
    expect(disk.spies.submit.mock.calls[0][4]).toBe(STALE_VERSION);
    expect(disk.writes).toEqual([]);
    expect(isConflicted("Test")).toBe(true);
    // The admitted page names the file it conflicts with (its resolution target).
    expect(loadedPage("Test")!.id).toBe("pages/Test.md");
    expect(doc.byId[b.id].raw).toBe("mine");
    resolveSpy.mockRestore();
  });

  it("refuses a content save onto an alias name: no write, listed unsaved, content kept", async () => {
    const resolveSpy = vi.spyOn(backend(), "resolvePage")
      .mockResolvedValue({ kind: "alias", owners: ["pages/Owner.md"] });
    // The old HEAD test name stays as a ratchet: an alias owner that vanished
    // between resolution and read must refuse without losing the draft.
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(null);
    const [b] = [blk("typed under an alias name")];
    load([b]);
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    await vi.waitFor(() => expect(read).toHaveBeenCalled());
    expect(disk.spies.submit).not.toHaveBeenCalled();
    expect(disk.spies.move).not.toHaveBeenCalled();
    expect(disk.writes).toEqual([]);
    // The draft stays in the editor, unsaved and listed (the host page host's alias landing).
    expect(isDirty("Test")).toBe(true);
    expect((await readUnsavedReport()).entries.map((draft) => draft.name)).toContain("Test");
    expect(loadedPage("Test")!.id).toBeUndefined();
    expect(doc.byId[b.id].raw).toBe("typed under an alias name");
    read.mockRestore();
    resolveSpy.mockRestore();
  });

  it("appends a never-saved alias draft after its owner's blocks and opens the owner", async () => {
    const owner = { name: "Owner", kind: "page" as const, title: "Owner", id: "pages/Owner.md", rev: "owner-rev", pre_block: "alias:: Test", blocks: [blk("owner text")] };
    const draft = blk("draft parent", [blk("draft child")]);
    load([draft]);
    disk.files.set(owner.id, structuredClone(owner));
    const resolve = vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "alias", owners: [owner.id] });
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(owner);
    const routes: [string, string][] = [];
    installAliasDraftRouteHandler((name, kind) => routes.push([name, kind]));
    markDirty("Test", "save-block");
    await flushPage("Test");
    await vi.waitFor(() => expect(loadedPage("Test")).toBeUndefined());
    // One write, to the owner's file, on the owner's revision (not stale).
    expect(disk.writes.map(([path]) => path)).toEqual([owner.id]);
    expect(isConflicted("Owner")).toBe(false);
    expect([...disk.files.keys()]).toEqual([owner.id]);
    expect(disk.files.get(owner.id)!.blocks.map((b) => b.raw)).toEqual(["owner text", "draft parent"]);
    expect(disk.files.get(owner.id)!.blocks[1].children.map((b) => b.raw)).toEqual(["draft child"]);
    expect(loadedPage("Test")).toBeUndefined();
    expect(loadedPage("Owner")!.roots.map((id) => doc.byId[id].raw)).toEqual(["owner text", "draft parent"]);
    expect(routes, "the draft leaves for its owner's route").toEqual([["Owner", "page"]]);
    expect(toasts().some((t) => t.kind === "info" && t.message.includes("Test") && t.message.includes("Owner"))).toBe(true);
    installAliasDraftRouteHandler(() => {});
    read.mockRestore();
    resolve.mockRestore();
  });

  it("keeps an alias draft conflicted in memory when the owner's append conflicts", async () => {
    const owner = { name: "Owner", kind: "page" as const, title: "Owner", id: "pages/Owner.md", rev: "owner-rev", pre_block: "alias:: Test", blocks: [blk("owner text")] };
    const draft = blk("draft text");
    load([draft]);
    disk.files.set(owner.id, structuredClone(owner));
    const resolve = vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "alias", owners: [owner.id] });
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(owner);
    disk.changeBeforeNextSubmit({ ...owner, blocks: [blk("owner text"), blk("outside edit")] });
    markDirty("Test", "save-block");
    expect(await flushPage("Test")).toBe(false);
    await vi.waitFor(() => expect(disk.spies.submit).toHaveBeenCalled());
    expect(submitted()[0].blocks.map((b) => b.raw)).toEqual(["owner text", "draft text"]);
    expect(disk.writes).toEqual([]);
    expect(isConflicted("Test") || isConflicted("Owner")).toBe(true);
    expect(doc.byId[draft.id].raw).toBe("draft text");
    expect(doc.feed).toEqual(["Test"]);
    read.mockRestore();
    resolve.mockRestore();
  });

  it("keeps a draft page preamble as an appended owner block", async () => {
    const owner = { name: "Owner", kind: "page" as const, title: "Owner", id: "pages/Owner.md", rev: "owner-rev", pre_block: "alias:: Test", blocks: [blk("existing")] };
    loadSingle({ name: "Test", kind: "page", title: "Test", pre_block: "tags:: draft", blocks: [blk("body")] });
    disk.files.set(owner.id, structuredClone(owner));
    const resolve = vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "alias", owners: [owner.id] });
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(owner);
    markDirty("Test", "save-block");
    await flushPage("Test");
    await vi.waitFor(() => expect(disk.writes).toHaveLength(1));
    expect(disk.writes[0][0]).toBe(owner.id);
    expect(disk.writes[0][1].pre_block).toBe("alias:: Test");
    expect(disk.writes[0][1].blocks.map((b) => b.raw)).toEqual(["existing", "tags:: draft", "body"]);
    read.mockRestore();
    resolve.mockRestore();
  });

  it("no-ops guide-flagged pages at the persistence boundary", async () => {
    load([blk("real page keeps doc.loaded true")]);
    loadGuidePages([
      {
        name: "Tine-guide/Features/Sheets",
        kind: "page",
        title: "Features/Sheets",
        pre_block: null,
        blocks: [blk("guide block")],
        read_only: true,
        guide: true,
      },
    ]);
    markDirty("Tine-guide/Features/Sheets", "save-block");

    expect(await flushPage("Tine-guide/Features/Sheets")).toBe(true);
    expect(await flushAll()).toBe(true);
    expect(disk.spies.open).not.toHaveBeenCalled();
    expect(disk.spies.submit).not.toHaveBeenCalled();
    expect(isDirty("Tine-guide/Features/Sheets")).toBe(false);
  });

  it("a tombstoned (deleted) page is never written", async () => {
    load([blk("x")]);
    markDirty("Test", "save-block");
    expect(await deletePage("Test", "page")).toBe(true); // tombstones the page
    disk.spies.submit.mockClear();
    const writesBefore = disk.writes.length;
    markDirty("Test", "save-block"); // a stray queued save after delete must not recreate it
    expect(await flushPage("Test")).toBe(true);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(disk.spies.submit).not.toHaveBeenCalled();
    expect(disk.writes).toHaveLength(writesBefore);
  });

  it("deletePage removes journal feed entries plus sidebar favorites and recents", async () => {
    const older = "Aug 24th, 2026";
    loadFeed([
      { name: "Today", kind: "journal", title: "Today", pre_block: null, blocks: [blk("today")] },
      { name: older, kind: "journal", title: older, pre_block: null, blocks: [blk("older")] },
    ]);
    setFavorites([older, "Pinned"]);
    setRecentPages([{ name: older, kind: "journal" }, { name: "Pinned", kind: "page" }]);
    setRightSidebar([
      { kind: "page", name: older, pageKind: "journal", collapsed: true },
      { kind: "block", uuid: "older-block", page: older, pageKind: "journal", collapsed: true },
      { kind: "page", name: "Pinned", pageKind: "page" },
    ]);

    expect(await deletePage(older, "journal")).toBe(true);

    expect(doc.feed).toEqual(["Today"]);
    expect(loadedPage(older)).toBeUndefined();
    expect(favorites()).toEqual([{ name: "Pinned", kind: "page" }]);
    expect(recentPages()).toEqual([{ name: "Pinned", kind: "page" }]);
    expect(rightSidebar()).toEqual([{ kind: "page", name: "Pinned", pageKind: "page" }]);
  });

  // Favorites are not re-keyed here (CM step 2 batch 4, I-12): the backend's
  // config step answers them (model r6 O8; home_rename.rs
  // `a_favorite_renamed_onto_another_favorite_keeps_both_entries`, cm_settings.rs).
  it("a successful rename leaves favorites to the backend and collapses old/new recent duplicates", () => {
    setFavorites(["Old", "New", "Pinned"]);
    setRecentPages([
      { name: "New", kind: "page" },
      { name: "Other", kind: "page" },
      { name: "Old", kind: "page" },
    ]);
    setRightSidebar([
      { kind: "page", name: "Old", pageKind: "page", collapsed: true },
      { kind: "block", uuid: "kept", page: "Old", pageKind: "page", collapsed: false },
    ]);

    renamePageInNavigation("Old", "New");

    expect(favorites()).toEqual([
      { name: "Old", kind: "page" },
      { name: "New", kind: "page" },
      { name: "Pinned", kind: "page" },
    ]);
    expect(recentPages()).toEqual([
      { name: "New", kind: "page" },
      { name: "Other", kind: "page" },
    ]);
    expect(rightSidebar()).toEqual([
      { kind: "page", name: "New", pageKind: "page", collapsed: true },
      { kind: "block", uuid: "kept", page: "New", pageKind: "page", collapsed: false },
    ]);
  });

  it("deleteBlock removes a matching sidebar item and its disclosure state", () => {
    const target = blk("Target\nid:: stable-target");
    load([target, blk("Keep")]);
    setRightSidebar([
      { kind: "block", uuid: "stable-target", page: "Test", pageKind: "page", collapsed: true },
      { kind: "page", name: "Test", pageKind: "page" },
    ]);

    deleteBlock(target.id);

    expect(rightSidebar()).toEqual([{ kind: "page", name: "Test", pageKind: "page" }]);
  });

  it("seedFavorites replaces (per-graph) on graph open, clearing to empty for a graph with none", () => {
    // Graph A has favorites.
    seedFavorites(["Inbox", "2026-07-05"]);
    expect(favorites()).toEqual([
      { name: "Inbox", kind: "page" },
      // A journal-titled favorite is re-derived as a journal so it routes correctly.
      { name: "2026-07-05", kind: "journal" },
    ]);
    // Switch to graph B, which has NO favorites — must not linger from graph A.
    seedFavorites([]);
    expect(favorites()).toEqual([]);
    // Switch to graph C with a different set — full replace, not a merge.
    seedFavorites(["Reading List"]);
    expect(favorites()).toEqual([{ name: "Reading List", kind: "page" }]);
  });

  it("restores today's empty journal at the top of the feed after deleting today in place (#17)", async () => {
    const today = journalTitle(new Date());
    const day = localDayKey();
    vi.spyOn(backend(), "journalDay").mockResolvedValue({
      source: null, page: { name: today, title: today, kind: "journal", id: `journals/${today}.md`, day,
        proposed: true, rev: null, pre_block: null, blocks: [] }, journal: { day, proposed: true, unreadable: null },
    });
    loadFeed([
      { name: today, kind: "journal", title: today, pre_block: null, blocks: [blk("today content")] },
      { name: "Older", kind: "journal", title: "Older", pre_block: null, blocks: [blk("older")] },
    ]);

    expect(await deletePage(today, "journal")).toBe(true);
    expect(doc.feed).toEqual(["Older"]); // deletePage alone drops today from the feed
    await restoreTodayJournalInFeed(() => true); // ContextMenu re-runs this on the journals feed

    expect(doc.feed).toEqual([today, "Older"]); // today back on top…
    const page = loadedPage(today)!;
    expect(page.roots).toEqual([]); // …with no body, until the feed shows it…
    ensureEmptyBlock(today, { afterProperties: true }); // …as a single empty editable block
    expect(page.roots).toHaveLength(1);
    expect(doc.byId[page.roots[0]].raw).toBe("");

    // The placeholder is writable: the delete tombstone was lifted, so the first
    // edit saves a fresh file (not silently swallowed like a still-deleted page).
    disk.spies.submit.mockClear();
    markDirty(today, "save-block");
    expect(await flushPage(today)).toBe(true);
    expect(disk.spies.submit).toHaveBeenCalledTimes(1);
    expect(submitted()[0].name).toBe(today);
    expect(disk.writes.at(-1)![1].name).toBe(today);
  });

  it("keeps today untouched when an OLDER day is deleted from the feed (#17 no-op)", async () => {
    const today = journalTitle(new Date());
    loadFeed([
      { name: today, kind: "journal", title: today, day: localDayKey(), pre_block: null, blocks: [blk("today content")] },
      { name: "Older", kind: "journal", title: "Older", pre_block: null, blocks: [blk("older")] },
    ]);

    expect(await deletePage("Older", "journal")).toBe(true);
    await restoreTodayJournalInFeed(() => true); // called on every journals-feed delete; must not disturb today

    expect(doc.feed).toEqual([today]); // today's real content still there, not replaced
    expect(doc.byId[loadedPage(today)!.roots[0]].raw).toBe("today content");
  });

  it("keep-mine resolves a conflicted page through a revision-guarded write", async () => {
    load([blk("x")]);
    markDirty("Test", "save-block");
    disk.changeBeforeNextSubmit({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("theirs")] });
    await flushPage("Test");
    expect(isConflicted("Test")).toBe(true);
    const [path, theirs] = [...disk.files][0];
    expect(await resolveConflict("Test", "mine")).toBe(true);
    // Guarded: the write names the exact disk revision the conflict showed.
    expect(disk.spies.submit.mock.calls.at(-1)![5]).toEqual({ kind: "file", rev: theirs.rev });
    expect(disk.files.get(path)!.blocks.map((b) => b.raw)).toEqual(["x"]);
    expect(isConflicted("Test")).toBe(false);
  });

  it("deletes a CONFLICTED page rather than leaving it undeletable", async () => {
    load([blk("x")]);
    markDirty("Test", "save-block");
    disk.changeBeforeNextSubmit({ name: "Test", kind: "page", title: "Test", pre_block: null, blocks: [blk("theirs")] });
    await flushPage("Test"); // the save is now refused until the conflict is resolved
    expect(isConflicted("Test")).toBe(true);
    // Regression: deletePage used to flush-first and abort on the (impossible) flush,
    // so a conflicted page could be neither saved nor deleted. Delete IS a resolution;
    // the on-disk version still goes to the trash (recoverable).
    expect(await deletePage("Test", "page")).toBe(true);
    expect(loadedPage("Test")).toBeUndefined();
  });

  it("leaves live readers to the delete's precise publication summary, with no full refresh", async () => {
    load([blk("x")]);
    const [full, inventory] = [fullChangeKeyFlushCount(), pageInventoryRev()];
    // D-20261102-PERF row 3: the delete's publication names the mounted
    // queries that showed the page (the store's change summary, proven by
    // `page_lifecycle_summary.rs`); a forced full refresh would rerun every
    // other reader too. The name inventory still moves at once.
    expect(await deletePage("Test", "page")).toBe(true);
    expect(fullChangeKeyFlushCount()).toBe(full);
    expect(pageInventoryRev()).toBeGreaterThan(inventory);
  });
});

describe("undo survives a self-write reload echo (Ctrl+Z of a delete)", () => {
  const echo = (blocks: BlockDto[]): PageDto => ({
    name: "Test",
    kind: "page",
    title: "Test",
    pre_block: null,
    blocks,
  });

  it("keeps the delete-undo entry when a reload's content matches memory", () => {
    load([blk("keep"), blk("victim")]);
    deleteBlock(doc.pages[0].roots[1]);
    expect(shape()).toEqual([["keep"]]);
    // The watcher re-reports our OWN just-saved content (identical) — this must NOT
    // drop the undo entry we pushed for the delete.
    // The core read back the file this window saved, so its blocks have the window's keys.
    reloadPage(echo([{ id: doc.pages[0].roots[0], raw: "keep", collapsed: false, children: [] }]));
    undo();
    expect(shape()).toEqual([["keep"], ["victim"]]); // deletion undone
  });

  it("still invalidates undo on a GENUINE external change", () => {
    load([blk("keep"), blk("victim")]);
    deleteBlock(doc.pages[0].roots[1]);
    // Different content on disk → a real external edit → undo is (correctly) dropped.
    reloadPage(echo([{ id: "x", raw: "changed elsewhere", collapsed: false, children: [] }]));
    undo();
    expect(shape()).toEqual([["changed elsewhere"]]); // undo was a no-op; external content kept
  });
});

// Audit fix C3 (data-safety): the AST list checkbox toggle targets the source line
// by document POSITION, so two items with the same label flip independently — the
// old text-match toggled the first matching raw line regardless of which was clicked.
describe("toggleListItemAtIndex (positional checkbox toggle)", () => {
  it("flips the exact line among identical checkbox labels", () => {
    const b = blk("Title\n+ [ ] same\n+ [ ] same");
    load([b]);
    toggleListItemAtIndex(b.id, 2, 2); // line index 2 = the SECOND "+ [ ] same"; column 2 = its checkbox
    expect(doc.byId[b.id].raw).toBe("Title\n+ [ ] same\n+ [x] same");
  });

  it("ignores a non-checkbox line index (no-op, no corruption)", () => {
    const b = blk("Title\n+ [ ] a");
    load([b]);
    toggleListItemAtIndex(b.id, 0, 0); // "Title" is not a checkbox line
    expect(doc.byId[b.id].raw).toBe("Title\n+ [ ] a");
  });

  it("flips only the token at the given column (a literal `[ ]` in the label stays)", () => {
    const b = blk("Tasks\n+ [x] literal [ ]");
    load([b]);
    toggleListItemAtIndex(b.id, 1, 2);
    expect(doc.byId[b.id].raw).toBe("Tasks\n+ [ ] literal [ ]");
    toggleListItemAtIndex(b.id, 1, 14); // an explicit column names whichever token a caller computed
    expect(doc.byId[b.id].raw).toBe("Tasks\n+ [ ] literal [x]");
    toggleListItemAtIndex(b.id, 1, 3); // not at a token boundary: no-op
    expect(doc.byId[b.id].raw).toBe("Tasks\n+ [ ] literal [x]");
  });
});

describe("setBlockProperty placement & fence safety", () => {
  it("inserts after the first line, before body text", () => {
    const b = blk("Title\nbody line");
    load([b]);
    setBlockProperty(b.id, "tine.view", "grid");
    expect(doc.byId[b.id].raw).toBe("Title\ntine.view:: grid\nbody line");
  });

  it("keeps planning lines before properties (OG order)", () => {
    const b = blk("TODO task\nSCHEDULED: <2026-07-10 Fri>\nbody");
    load([b]);
    setBlockProperty(b.id, "effort", "2h");
    expect(doc.byId[b.id].raw).toBe("TODO task\nSCHEDULED: <2026-07-10 Fri>\neffort:: 2h\nbody");
  });

  it("replaces an existing head property in place", () => {
    // In place means the line KEEPS its position — the old writer moved the
    // edited key to the end, which reordered field-table columns (GH #216).
    const b = blk("Title\na:: 1\nb:: 2\nbody");
    load([b]);
    setBlockProperty(b.id, "a", "9");
    expect(doc.byId[b.id].raw).toBe("Title\na:: 9\nb:: 2\nbody");
  });

  it("NEVER touches property-looking lines inside a code fence", () => {
    const raw = "Title\n```\nfence:: not-a-prop\n```\ntail";
    const b = blk(raw);
    load([b]);
    setBlockProperty(b.id, "x", "1");
    expect(doc.byId[b.id].raw).toBe("Title\nx:: 1\n```\nfence:: not-a-prop\n```\ntail");
    setBlockProperty(b.id, "fence", "rewrite");
    // the fenced line is untouched; the new property lands in the head
    expect(doc.byId[b.id].raw).toBe(
      "Title\nx:: 1\nfence:: rewrite\n```\nfence:: not-a-prop\n```\ntail"
    );
  });

  it("refills a legacy trailing property in place and removes it without disturbing the body", () => {
    const b = blk("Title\nbody\nold:: legacy");
    load([b]);
    setBlockProperty(b.id, "old", "new");
    expect(doc.byId[b.id].raw).toBe("Title\nbody\nold:: new");
    setBlockProperty(b.id, "old", null);
    expect(doc.byId[b.id].raw).toBe("Title\nbody");
  });
});

describe("setBlockProperty org drawer (review fix)", () => {
  it("creates a drawer at the canonical position on an org block", () => {
    const b = blk("Title\nbody");
    load([b], "org");
    setBlockProperty(b.id, "tine.view", "grid");
    expect(doc.byId[b.id].raw).toBe("Title\n:PROPERTIES:\n:tine.view: grid\n:END:\nbody");
  });

  it("updates in an existing drawer and keeps planning above it", () => {
    const b = blk("TODO t\nSCHEDULED: <2026-07-10 Fri>\n:PROPERTIES:\n:tine.view: grid\n:END:\nbody");
    load([b], "org");
    setBlockProperty(b.id, "tine.view", "table");
    expect(doc.byId[b.id].raw).toBe(
      "TODO t\nSCHEDULED: <2026-07-10 Fri>\n:PROPERTIES:\n:tine.view: table\n:END:\nbody"
    );
  });

  it("removing the last property removes the drawer", () => {
    const b = blk("Title\n:PROPERTIES:\n:tine.view: grid\n:END:\nbody");
    load([b], "org");
    setBlockProperty(b.id, "tine.view", null);
    expect(doc.byId[b.id].raw).toBe("Title\nbody");
  });
});

describe("setSchedule fence safety (review fix)", () => {
  it("never deletes a SCHEDULED lookalike inside a code fence", () => {
    const raw = "Task\n```\nSCHEDULED: <2026-01-01 Thu>\n```\ntail";
    const b = blk(raw);
    load([b]);
    setSchedule(b.id, "scheduled", { y: 2026, m: 6, d: 15 });
    expect(doc.byId[b.id].raw).toBe(
      "Task\nSCHEDULED: <2026-07-15 Wed>\n```\nSCHEDULED: <2026-01-01 Thu>\n```\ntail"
    );
    setSchedule(b.id, "scheduled", null);
    expect(doc.byId[b.id].raw).toBe(raw);
  });

  it("preserves trailing body text when re-picking a glued planning line", () => {
    const b = blk("Task\nDEADLINE: <2026-07-07 Tue>tail");
    load([b]);
    setSchedule(b.id, "deadline", { y: 2026, m: 6, d: 30 });
    expect(doc.byId[b.id].raw).toBe("Task\nDEADLINE: <2026-07-30 Thu>\ntail");
  });
});

describe("blockProperty via the one recognizer (review fix)", () => {
  it("ignores property lookalikes inside code fences", () => {
    const b = blk("Grid\ntine.view:: grid\n```\ntine.col-widths:: 0=120\n```");
    load([b]);
    expect(blockProperty(b.id, "tine.col-widths")).toBe(null);
    expect(blockProperty(b.id, "tine.view")).toBe("grid");
  });
});

describe("setBlockProperty preserves property order on update (GH #216)", () => {
  it("updating an existing md property keeps its line position (not moved to end)", () => {
    // Field-table columns are ordered by property-discovery order; if editing a
    // cell re-appended the edited key, its column jumped to the last position.
    const b = blk("row\nfirst:: 23\nsecond:: 46\nthird:: 69");
    load([b]);
    setBlockProperty(b.id, "second", "90");
    expect(doc.byId[b.id].raw).toBe("row\nfirst:: 23\nsecond:: 90\nthird:: 69");
  });

  it("adding a NEW md property still appends after the existing ones", () => {
    const b = blk("row\nfirst:: 23\nsecond:: 46");
    load([b]);
    setBlockProperty(b.id, "third", "69");
    expect(doc.byId[b.id].raw).toBe("row\nfirst:: 23\nsecond:: 46\nthird:: 69");
  });

  it("updating an existing org drawer property keeps its position", () => {
    const b = blk("row\n:PROPERTIES:\n:first: 23\n:second: 46\n:third: 69\n:END:");
    load([b], "org");
    setBlockProperty(b.id, "second", "90");
    expect(doc.byId[b.id].raw).toBe(
      "row\n:PROPERTIES:\n:first: 23\n:second: 90\n:third: 69\n:END:",
    );
  });
});

describe("SCHEDULED/DEADLINE time (#30) — read/write round-trip, OG format", () => {
  it("reads date + time + repeater in OG order <date wday time repeater>", () => {
    const b = blk("Task\nSCHEDULED: <2026-07-07 Tue 14:30 .+1w>");
    load([b]);
    expect(readSchedule(b.id, "scheduled")).toEqual({
      y: 2026, m: 6, d: 7, time: "14:30", repeater: ".+1w",
    });
  });

  it("normalizes an unpadded hour (OG seeds 9:05) to 09:05 on read", () => {
    const b = blk("Task\nSCHEDULED: <2026-07-07 Tue 9:05>");
    load([b]);
    expect(readSchedule(b.id, "scheduled")?.time).toBe("09:05");
  });

  it("date-only timestamp reads time: null (regression)", () => {
    const b = blk("Task\nSCHEDULED: <2026-07-07 Tue>");
    load([b]);
    expect(readSchedule(b.id, "scheduled")).toEqual({
      y: 2026, m: 6, d: 7, time: null, repeater: null,
    });
  });

  it("a time RANGE degrades to the start time (OG/mldoc can't represent ranges)", () => {
    const b = blk("Task\nSCHEDULED: <2026-07-07 Tue 14:30-15:30>");
    load([b]);
    const r = readSchedule(b.id, "scheduled");
    expect(r?.time).toBe("14:30");
    expect(r?.repeater).toBeNull();
  });

  it("writes <yyyy-MM-dd EEE HH:mm> (time after weekday, before repeater)", () => {
    const b = blk("Task");
    load([b]);
    setSchedule(b.id, "scheduled", { y: 2026, m: 6, d: 7 }, ".+1w", "14:30");
    expect(doc.byId[b.id].raw).toBe("Task\nSCHEDULED: <2026-07-07 Tue 14:30 .+1w>");
  });

  it("writes time with no repeater", () => {
    const b = blk("Task");
    load([b]);
    setSchedule(b.id, "deadline", { y: 2026, m: 6, d: 7 }, null, "09:05");
    expect(doc.byId[b.id].raw).toBe("Task\nDEADLINE: <2026-07-07 Tue 09:05>");
  });

  it("omits the time when null (date-only stays date-only)", () => {
    const b = blk("Task");
    load([b]);
    setSchedule(b.id, "scheduled", { y: 2026, m: 6, d: 7 }, null, null);
    expect(doc.byId[b.id].raw).toBe("Task\nSCHEDULED: <2026-07-07 Tue>");
  });

  it("PRESERVES the time when the date is re-picked (OG parity; was the strip bug)", () => {
    const b = blk("Task\nSCHEDULED: <2026-07-07 Tue 14:30>");
    load([b]);
    const sel = readSchedule(b.id, "scheduled")!;
    // Simulate the picker committing a NEW day with the seeded time carried through.
    setSchedule(b.id, "scheduled", { y: 2026, m: 6, d: 10 }, sel.repeater, sel.time);
    expect(doc.byId[b.id].raw).toBe("Task\nSCHEDULED: <2026-07-10 Fri 14:30>");
  });
});
