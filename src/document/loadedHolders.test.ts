import { afterEach, expect, it, vi } from "vitest";
import { unwrap } from "solid-js/store";
import { backend } from "../backend";
import { loadBrowserCore } from "../browserCore";
import { clearClipboardPayload, copyBlockOutline, peekClipboardPayload } from "../clipboard";
import { installDiskHost } from "../diskHost.test.support";
import { templateToOutline } from "../editor/templateVars";
import { setGraphMeta } from "../graphSession";
import { msg } from "../i18n";
import * as parser from "../render/parse";
import { BUILTIN_HIDE } from "../text";
import type { Format, PageDto, PageRead } from "../types";
import {
  buildClipboardPayload, deleteBlock, ensurePageLoaded, flushPage, indentBlock,
  insertEditorOutline, insertEmptyChildBlock, insertOutlineAfter, installHistoryRouteContextAdapter,
  installPageIdentityNavigation, loadRoutedPage, moveBlocksRelative, moveItem, pageByName,
  pasteClipboardPayload, redo, rekeyPageIdentityByPath, resetStore, lookupOutlinePasteIds,
  type PasteIdLookup,
  setBlockProperty, setHeadings, setPageProperty, setRaw, splitBlock, toggleUndoRedoMode, undo,
} from ".";
import { bindTestHost } from "./host/wiring.test.support";
import { transferInProgress, unsettledPages } from "./host/wiring";
import * as model from "./model";
import { doc, formatForPage, loadedHolders } from "./model";
import { reloadPage } from "./workingSet";

const ID = "abcdefab-1111-4111-8111-111111111111";
const OTHER = "abcdefab-2222-4222-8222-222222222222";
const encode = (text: string) => new TextEncoder().encode(text);
const block = (raw: string) => ({ raw, children: [] });
const paste = (target: string, raw: string, lookup: PasteIdLookup | null) =>
  insertEditorOutline(target, [block(raw)], { raw: doc.byId[target].raw, write() {} }, "paste", {
    lookup: lookup!, hide: BUILTIN_HIDE, tooDeep: msg("editor-block-pasted-outline-is-too-deep"),
    refused: msg("editor-block-pasted-outline-was-refused"),
  })!;
const dto = (id: string, raw = id) => ({ ...block(raw), id, collapsed: false });
const filed = (name: string, format: Format, blocks = [dto(name)]) => ({
  id: `pages/${name}.${format}`, rev: "1", name, title: name, format, kind: "page" as const, pre_block: null, blocks,
});
const claim = (raw: string, id: string, format: Format = "md") => format === "md"
  ? `${raw}\nid:: ${id}`
  : `${raw}\n:PROPERTIES:\n:id: ${id}\n:END:`;

// Full collision walk to check the index's incremental updates.
function scanLoadedHolders(incomingIds: readonly string[]): Set<string> {
  const collisions = new Set<string>();
  if (!incomingIds.length) return collisions;
  const loaded = new Set<string>();
  for (const [key, node] of Object.entries(doc.byId)) {
    if (node) {
      loaded.add(key.toLowerCase());
      for (const identity of parser.pasteIds([block(node.raw)], formatForPage(node.page)) ?? []) {
        loaded.add(identity);
      }
    }
  }
  for (const id of incomingIds) if (loaded.has(id.toLowerCase())) collisions.add(id);
  return collisions;
}

afterEach(() => {
  resetStore();
  clearClipboardPayload();
  setGraphMeta(null);
  vi.restoreAllMocks();
});

it.each(["md", "org"] as const)("reserves unsaved %s ID rows across lone CRs", async (format) => {
  setGraphMeta({ root: "/graph" } as never);
  expect(loadRoutedPage(filed("Target", format))).toBeNull();
  expect(loadRoutedPage(filed("Holder", format))).toBeNull();
  vi.spyOn(backend(), "resolveBlocks").mockResolvedValue([null]);
  const raw = claim("Holder", ID, format).replaceAll("\n", "\r") + "\r";
  setRaw("Holder", raw, { timetracking: false });
  const incoming = claim("Pasted", `${ID}\u0085`, format);
  const lookup = await lookupOutlinePasteIds("Target", [block(incoming)]);
  expect(lookup).toEqual({ asked: [ID], held: [] });
  expect(doc.byId[paste("Target", incoming, lookup)].raw).toBe("Pasted");
  expect(doc.byId.Holder.raw).toBe(raw);
});

it("rechecks the loaded claim even after its page settled during the indexed lookup", async () => {
  const { BrowserGraph } = await loadBrowserCore();
  const files = ["pages/Target.md", "pages/Holder.md"];
  const graph = new BrowserGraph(files, [encode("- Target\n"), encode("- Holder\n")], '{"editable":true}');
  const read = (file: string): PageRead => ({
    ...JSON.parse(graph.get_page_by_path_json(file)).page, rev: String(graph.version(file)),
  });
  try {
    setGraphMeta({ root: "/graph" } as never);
    for (const file of files) expect(loadRoutedPage(read(file))).toBeNull();
    installDiskHost(await bindTestHost(), {
      read,
      write: (file, dto) => {
        expect(JSON.parse(graph.submit_page_json(file, JSON.stringify(dto), graph.version(file))).written).toBeTruthy();
        return String(graph.version(file));
      },
    });
    const targetKey = pageByName("Target")!.roots[0];
    const holderKey = pageByName("Holder")!.roots[0];
    expect(holderKey).not.toBe(ID);
    expect(loadedHolders([ID])).toEqual(new Set());
    let finish!: () => void;
    vi.spyOn(backend(), "resolveBlocks").mockImplementation((ids) => {
      const current = JSON.parse(graph.resolve_blocks_json(JSON.stringify(ids)));
      expect(current).toEqual([null]);
      return new Promise((resolve) => { finish = () => resolve(current); });
    });
    const pasted = `Pasted\nid:: ${ID}`;
    const pending = lookupOutlinePasteIds(targetKey, [block(pasted)]);
    expect(backend().resolveBlocks).toHaveBeenCalledWith([ID]);
    setRaw(holderKey, `Holder\nid:: ${ID}`);
    await flushPage("Holder");
    expect(unsettledPages()).not.toContain("Holder");
    expect(doc.byId[ID]).toBeUndefined();
    finish();
    expect(doc.byId[paste(targetKey, pasted, await pending)].raw).toBe("Pasted");
    expect(await flushPage("Target")).toBe(true);
  } finally {
    resetStore();
    graph.free();
  }
});

async function pageOnlyUndoTrace(same: (label: string) => void) {
  const { BrowserGraph } = await loadBrowserCore();
  const files = ["pages/Source.md", "pages/Target.md"];
  const graph = new BrowserGraph(files, [encode("- Source\n- Moved\n"), encode("- Target\n")], '{"editable":true}');
  const read = (file: string): PageRead => ({
    ...JSON.parse(graph.get_page_by_path_json(file)).page, rev: String(graph.version(file)),
  });
  let pageOnly = false;
  try {
    setGraphMeta({ root: "/graph" } as never);
    for (const file of files) expect(loadRoutedPage(read(file))).toBeNull();
    installDiskHost(await bindTestHost(), {
      read,
      write: (file, dto) => {
        expect(JSON.parse(graph.submit_page_json(file, JSON.stringify(dto), graph.version(file))).written).toBeTruthy();
        return String(graph.version(file));
      },
    });
    vi.spyOn(backend(), "writeRich").mockResolvedValue();
    const key = pageByName("Source")!.roots[1];
    const target = pageByName("Target")!.roots[0];
    await copyBlockOutline("cut", "clipboard", buildClipboardPayload([key])!);
    deleteBlock(key);
    expect(await flushPage("Source")).toBe(true);
    expect(await pasteClipboardPayload(target, peekClipboardPayload()!)).toBe(key);
    expect(doc.byId[key].page).toBe("Target");
    same("private cut and paste");
    const child = insertEmptyChildBlock(key, 0)!;
    expect(child).toBeTruthy();
    setRaw(child, `Child\nid:: ${ID}`);
    expect(loadedHolders([ID])).toEqual(new Set([ID]));
    installHistoryRouteContextAdapter({ capture: () => ({ paneId: "test", route: { kind: "page", name: "Source", pageKind: "page" } }), restore: () => false });
    expect(toggleUndoRedoMode()).toBe("Page only");
    pageOnly = true;
    expect(undo()).toBe(true);
    expect(pageByName("Source")!.roots).toContain(key);
    expect(pageByName("Target")!.roots).toContain(key);
    expect(doc.byId[key].children).toEqual([]);
    expect(doc.byId[child]).toMatchObject({ page: "Target", raw: `Child\nid:: ${ID}` });
    same("page-only Undo");
    expect(insertEmptyChildBlock(target, 0)).toBeTruthy();
    same("edit after page-only Undo");
    expect(loadedHolders([ID])).toEqual(new Set([ID]));
    await Promise.all([flushPage("Source"), flushPage("Target")]);
  } finally {
    if (pageOnly) toggleUndoRedoMode();
    installHistoryRouteContextAdapter({ capture: () => null, restore: () => false });
    resetStore();
    graph.free();
  }
}


it("settles claim changes after a host lookup starts, including structural writes and page admission", async () => {
  setGraphMeta({ root: "/graph" } as never);
  const target = filed("Target", "md");
  const holder = filed("Holder", "md");
  const incoming = filed("Incoming", "md", [dto("incoming", claim("Incoming", ID))]);
  const pasted = block(claim("Pasted", ID));
  expect(loadRoutedPage(target)).toBeNull();
  expect(loadRoutedPage(holder)).toBeNull();
  const disk = new Map<string, PageDto>([target, holder, incoming].map(page => [page.id, page]));
  installDiskHost(await bindTestHost(), {
    read: file => disk.get(file) ?? null,
    write: (file, page) => {
      disk.set(file, { ...page, rev: String(Number(disk.get(file)?.rev) + 1) });
      return disk.get(file)!.rev!;
    },
  });

  for (const operation of ["structural", "admitted", "released"] as const) {
    const heldBefore = operation === "released";
    expect(loadedHolders([ID]).has(ID)).toBe(heldBefore);
    if (heldBefore) {
      setRaw("incoming", "The block gives up its ID");
      expect(await flushPage("Incoming")).toBe(true);
    }
    let resolve!: (matches: null[]) => void;
    const lookup = vi.spyOn(backend(), "resolveBlocks").mockImplementation(() =>
      new Promise(done => { resolve = done; }));
    const pending = lookupOutlinePasteIds("Target", [pasted]);
    if (operation === "structural") {
      expect(insertOutlineAfter("Holder", [pasted])).toBeTruthy();
      expect(await flushPage("Holder")).toBe(true);
      expect(unsettledPages()).not.toContain("Holder");
    }
    if (operation === "admitted") expect(loadRoutedPage(incoming)).toBeNull();
    resolve([null]);
    const inserted = paste("Target", pasted.raw, await pending);
    expect(doc.byId[inserted].raw).toBe(heldBefore ? pasted.raw : "Pasted");
    deleteBlock(inserted);
    if (operation === "structural") {
      deleteBlock(pageByName("Holder")!.roots[1]);
      expect(await flushPage("Holder")).toBe(true);
    }
    lookup.mockRestore();
  }
});

it("counts actual holders of inherited names and preserves both plain-paste rows", async () => {
  const { BrowserGraph } = await loadBrowserCore();
  const file = "pages/Target.md";
  const graph = new BrowserGraph([file], [encode("- Target\n")], '{"editable":true}');
  const read = (): PageRead => ({ ...JSON.parse(graph.get_page_by_path_json(file)).page, rev: String(graph.version(file)) });
  try {
    setGraphMeta({ root: "/graph" } as never);
    expect(loadRoutedPage(read())).toBeNull();
    let written: string | undefined;
    installDiskHost(await bindTestHost(), {
      read,
      write: (_file, page) => {
        const answer = JSON.parse(graph.submit_page_json(file, JSON.stringify(page), graph.version(file)));
        expect(answer.written).toBeTruthy();
        written = answer.written.text;
        return String(graph.version(file));
      },
    });
    vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
    const target = pageByName("Target")!.roots[0];
    const inherited = ["constructor", "__proto__", "toString", "hasOwnProperty"];
    expect(loadedHolders(inherited)).toEqual(new Set());
    for (const id of inherited.slice(0, 2)) {
      const raw = claim("Imported", id);
      const imported = insertOutlineAfter(target, [block(raw)])!;
      expect(doc.byId[imported].raw).toBe(raw);
      expect(loadedHolders([id, id.toUpperCase()])).toEqual(new Set([id, id.toUpperCase()]));
      expect(await flushPage("Target")).toBe(true);
      expect(written).toBe(`- Target\n- Imported\n  id:: ${id}\n`);
      deleteBlock(imported);
      const withBothRows = claim(claim("Pasted", ID), id);
      const pasted = paste(target, withBothRows, await lookupOutlinePasteIds(target, [block(withBothRows)]));
      expect(doc.byId[pasted].raw).toBe(withBothRows);
      expect(await flushPage("Target")).toBe(true);
      expect(written).toBe(`- Target\n- Pasted\n  id:: ${ID}\n  id:: ${id}\n`);
      deleteBlock(pasted);
      expect(await flushPage("Target")).toBe(true);
    }
    setRaw(target, claim("Target", "toString"));
    expect(loadedHolders(inherited)).toEqual(new Set(["toString"]));
    expect(await flushPage("Target")).toBe(true);
  } finally {
    resetStore();
    graph.free();
  }
});

it("matches the develop walk after each operation in generated editing sequences", async () => {
  setGraphMeta({ root: "/graph" } as never);
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async ids => ids.map(() => null));
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  const disk = new Map<string, PageDto>();
  const host = await bindTestHost();
  installDiskHost(host, {
    read: file => disk.get(file) ?? null,
    write: (file, page) => {
      const rev = String(1 + Number(disk.get(file)?.rev ?? 0));
      disk.set(file, { ...page, rev });
      return rev;
    },
  });

  let seed = 0x1208;
  const next = () => (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0);
  const ids = Array.from({ length: 12 }, (_, i) => `abcdefab-1111-4111-8111-${i.toString().padStart(12, "0")}`);
  const candidates = new Set([...ids, ID, OTHER, "free"]);
  const same = (label: string) => {
    Object.keys(doc.byId).forEach(key => candidates.add(key));
    const spellings = [...candidates].flatMap(id => [id, id.toUpperCase(), id.toLowerCase()]);
    expect(loadedHolders(spellings), label).toEqual(scanLoadedHolders(spellings));
  };
  const pageA = filed("A", "md", [dto("A-head"), dto("a-body")]);
  const pageB = filed("B", "org", [dto("B-head"), dto("b-body")]);
  for (const page of [pageA, pageB]) {
    disk.set(page.id, page);
    expect(loadRoutedPage(page)).toBeNull();
    same("admission");
  }

  for (let i = 0; i < 96; i++) {
    const page = next() < 0x80000000 ? pageA : pageB;
    const [head, ...rest] = pageByName(page.name)!.roots;
    const target = rest[next() % rest.length] ?? head;
    const id = ids[next() % ids.length];
    const label = `operation ${i} in ${page.name}`;
    switch (i % 12) {
      case 0: setRaw(target, claim(`Text ${i}`, id, page.format)); break;
      case 1: setPageProperty(page.name, "status", `Status ${i}`); break;
      case 2: setRaw(target, `Text ${i}`); break;
      case 3: splitBlock(target, 1); break;
      case 4: if (rest[0]) indentBlock(rest[0], 0); break;
      case 5: if (rest[0]) moveItem(rest[0], 1); break;
      case 6: {
        const raw = claim(`Plain ${i}`, id, page.format);
        const lookup = await lookupOutlinePasteIds(head, [block(raw)]);
        expect(lookup).not.toBeNull();
        paste(head, raw, lookup);
        break;
      }
      case 7: {
        const template = templateToOutline(dto("", claim("Template <% today %>", id, page.format)), page.name);
        expect(insertOutlineAfter(head, [template])).toBeTruthy();
        break;
      }
      case 8: setHeadings([head, ...rest], 2); break;
      case 9: setBlockProperty(target, "description", `Value ${i}`); break;
      case 10: if (rest[0]) deleteBlock(rest[0]); break;
      case 11: {
        const beforeUndo = JSON.stringify(doc.byId);
        expect(undo()).toBe(true);
        same(`${label}: Undo`);
        redo();
        expect(JSON.parse(JSON.stringify(doc.byId))).toEqual(JSON.parse(beforeUndo));
        break;
      }
    }
    same(label);
  }

  expect(await flushPage("A")).toBe(true);
  expect(await flushPage("B")).toBe(true);
  const moving = insertOutlineAfter("A-head", [block(claim("Move", OTHER))])!;
  expect(moving).toBeTruthy();
  same("before cross-page move");
  expect(await moveBlocksRelative([moving], "B-head", "after")).toBe(true);
  same("cross-page move");
  await vi.waitFor(() => expect(transferInProgress()).toBe(false));
  const moved = pageByName("B")!.roots.find(key => doc.byId[key].raw.includes("Move"))!;
  const payload = buildClipboardPayload([moved]);
  expect(payload).not.toBeNull();
  await copyBlockOutline("copy", "clipboard", payload);
  expect(await pasteClipboardPayload(pageByName("A")!.roots[0], peekClipboardPayload()!)).toBeTruthy();
  same("private copy");

  expect(await flushPage("A")).toBe(true);
  const reloaded = { ...filed("A", "md", [dto("Reloaded", claim("Reloaded", OTHER))]), rev: "1000" };
  disk.set(reloaded.id, reloaded);
  reloadPage(reloaded);
  same("reload");
  installPageIdentityNavigation(() => {});
  expect(rekeyPageIdentityByPath(reloaded.id, "Renamed", true)).toBe(true);
  same("rename");

  const draft = { ...filed("New", "md"), id: undefined, rev: undefined };
  expect(loadRoutedPage(draft)).toBeNull();
  same("draft admitted");
  setRaw("New", claim("New draft", ID));
  same("draft edit");
  expect(await flushPage("New")).toBe(true);
  expect(pageByName("New")?.id).toBeTruthy();
  same("first save");

  for (let i = 0; i < 80; i++) expect(ensurePageLoaded(filed(`Extra${i}`, "md", [dto(`extra${i}`, claim("Extra", ids[i % ids.length]))]))).toBeNull();
  expect(pageByName("Renamed")).toBeUndefined();
  same("eviction at working set cap");
  resetStore();
  vi.restoreAllMocks();
  await pageOnlyUndoTrace(same);
});

it("reads claims only from written blocks or pages, and imports in one lookup", async () => {
  setGraphMeta({ root: "/graph" } as never);
  for (let i = 0; i < 78; i++) expect(ensurePageLoaded(filed(`Other${i}`, "md"))).toBeNull();
  const active = filed("Active", "md", [dto("active"), dto("sibling")]);
  expect(loadRoutedPage(active)).toBeNull();
  expect(loadedHolders([ID])).toEqual(new Set());
  const reads = vi.spyOn(parser, "pasteIds");
  const checkReads = (count: number) => {
    const entries = vi.spyOn(Object, "entries");
    try {
      loadedHolders([ID, OTHER]);
      expect(entries).not.toHaveBeenCalledWith(doc.byId);
      expect(entries).not.toHaveBeenCalledWith(unwrap(doc.byId));
    } finally { entries.mockRestore(); }
    expect(reads).toHaveBeenCalledTimes(count);
    reads.mockClear();
  };

  setRaw("active", claim("Active", ID));
  expect(reads).not.toHaveBeenCalled();
  checkReads(1);
  expect(insertEmptyChildBlock("active", 0)).toBeTruthy();
  checkReads(0);
  parser.clearParseCache();
  checkReads(0);
  expect(insertEmptyChildBlock("active", 0)).toBeTruthy();
  checkReads(1);

  expect(ensurePageLoaded(filed("Added", "md"))).toBeNull();
  checkReads(0);
  expect(doc.pages).toHaveLength(80);
  expect(ensurePageLoaded(filed("Blank", "md", []))).toBeNull();
  expect(pageByName("Other0")).toBeUndefined();
  checkReads(0);

  const lookup = vi.spyOn(model, "loadedHolders");
  expect(insertOutlineAfter("active", [block(claim("First", ID)), block(claim("Second", OTHER))])).toBeTruthy();
  expect(lookup).toHaveBeenCalledExactlyOnceWith([ID, OTHER]);
  lookup.mockRestore();

  const disk = new Map<string, PageDto>();
  installDiskHost(await bindTestHost(), {
    read: file => disk.get(file) ?? null,
    write: (file, page) => {
      disk.set(file, { ...page, rev: "2" });
      return "2";
    },
  });
  const draft = { ...filed("Draft", "md", [dto("draft")]), id: undefined, rev: undefined };
  expect(loadRoutedPage(draft)).toBeNull();
  expect(pageByName("Draft")?.id).toBeUndefined();
  setRaw("draft", claim("Draft", OTHER));
  loadedHolders([OTHER]);
  reads.mockClear();
  expect(await flushPage("Draft")).toBe(true);
  expect(pageByName("Draft")?.id).toBeTruthy();
  checkReads(0);
  checkReads(0);
});

it("rebuilds at the next read after more than 512 distinct text writes", () => {
  const blocks = Array.from({ length: 513 }, (_, i) => dto(`row-${i}`));
  expect(loadRoutedPage(filed("Bulk", "md", blocks))).toBeNull();
  expect(loadedHolders([ID])).toEqual(new Set());
  const reads = vi.spyOn(parser, "pasteIds");
  for (const { id } of blocks) model.setDoc("byId", id, "raw", claim(id, ID));
  expect(reads).not.toHaveBeenCalled();
  expect(loadedHolders([ID])).toEqual(new Set([ID]));
  expect(reads).toHaveBeenCalledTimes(blocks.length);
  reads.mockClear();
  expect(loadedHolders([ID])).toEqual(new Set([ID]));
  expect(reads).not.toHaveBeenCalled();
});

it.each(["md", "org"] as const)("reads a %s id with a 64K whitespace run in linear time", (format) => {
  const id = `x${" ".repeat(65_536)}y`;
  expect(loadRoutedPage(filed("Long", format, [dto("row", claim("T", id, format))]))).toBeNull();
  const started = performance.now();
  const claims = loadedHolders([id]);
  const elapsed = performance.now() - started;
  expect(claims).toEqual(new Set([id]));
  expect(elapsed).toBeLessThan(250);
});

it.each(["md", "org"] as const)(
  "locates unique normalized or secondary %s ID holders for reference navigation and task toggles, and refuses ambiguous competing holders",
  async (format) => {
    const { resolveBlockRef } = await import("./edits/identity");
    const { blockRefTarget } = await import("../resolveBatch");
    const { toggleTaskAtSource } = await import("../render/SourceTaskCheckbox");
    const { backend } = await import("../backend");

    const upper = ID.toUpperCase();
    const variants: [string, string][] = format === "md"
      ? [
          ["uppercase", `TODO first\nid:: ${upper}`],
          ["U+0085 padded", `TODO first\nid:: \u0085${ID}`],
          ["blank first row", `TODO first\nid::\nid:: ${ID}`],
          ["secondary row after other id", `TODO first\nid:: ${OTHER}\nid:: ${ID}`],
        ]
      : [
          ["uppercase", `TODO first\n:PROPERTIES:\n:ID: ${upper}\n:END:`],
          ["U+0085 padded", `TODO first\n:PROPERTIES:\n:id: \u0085${ID}\n:END:`],
          ["blank first row", `TODO first\n:PROPERTIES:\n:id:\n:id: ${ID}\n:END:`],
          ["secondary row after other id", `TODO first\n:PROPERTIES:\n:id: ${OTHER}\n:id: ${ID}\n:END:`],
        ];

    for (const [label, firstRaw] of variants) {
      // 1. Unique holder on page (including when another block holds OTHER): both navigation and checkbox toggle act on first.
      resetStore();
      const uniqueBlocks = label.includes("other id")
        ? [dto("first", firstRaw), dto("other-holder", claim("TODO other", OTHER, format))]
        : [dto("first", firstRaw)];
      const uniquePage = filed("Source", format, uniqueBlocks);
      vi.spyOn(backend(), "getPageByPath").mockResolvedValue(uniquePage);
      vi.spyOn(backend(), "getPage").mockResolvedValue(uniquePage);
      const group = { page: "Source", kind: "page" as const, format, blocks: [uniqueBlocks[0]] };

      // Unloaded -> toggleTaskAtSource loads and toggles `first`.
      expect(await toggleTaskAtSource(blockRefTarget(ID, group), false)).toBe("toggled");
      expect(doc.byId["first"].raw.startsWith("DONE first"), `${format} ${label} unloaded toggle`).toBe(true);

      // Already loaded -> blockRefTarget preserves resolvable claim and resolveBlockRef locates `first`.
      const loadedTarget = blockRefTarget(ID, group);
      expect(resolveBlockRef(loadedTarget), `${format} ${label} loaded target`).toBe("first");
      expect(resolveBlockRef(loadedTarget, { navigation: true }), `${format} ${label} navigation`).toBe("first");
      expect(await toggleTaskAtSource(loadedTarget, true)).toBe("toggled");
      expect(doc.byId["first"].raw.startsWith("LATER first"), `${format} ${label} loaded toggle`).toBe(true);

      // 2. Competing lowercase holder `second` on the same page: ambiguous, must refuse and never toggle `second`.
      resetStore();
      const secondRaw = claim("TODO second", ID, format);
      const dupPage = filed("Source", format, [dto("first", firstRaw), dto("second", secondRaw)]);
      vi.spyOn(backend(), "getPageByPath").mockResolvedValue(dupPage);
      vi.spyOn(backend(), "getPage").mockResolvedValue(dupPage);
      const dupGroup = { page: "Source", kind: "page" as const, format, blocks: [dupPage.blocks[0]] };

      // Unloaded page -> toggleTaskAtSource refuses ("missing") and leaves `second` untouched.
      expect(await toggleTaskAtSource(blockRefTarget(ID, dupGroup), false)).toBe("missing");
      expect(doc.byId["first"].raw.startsWith("TODO first"), `${format} ${label} dup unloaded first`).toBe(true);
      expect(doc.byId["second"].raw.startsWith("TODO second"), `${format} ${label} dup unloaded second`).toBe(true);

      // Already-loaded page -> blockRefTarget + toggleTaskAtSource also refuses and leaves `second` untouched.
      const loadedDupTarget = blockRefTarget(ID, dupGroup);
      expect(resolveBlockRef(loadedDupTarget), `${format} ${label} dup loaded resolve`).toBeNull();
      expect(await toggleTaskAtSource(loadedDupTarget, false)).toBe("missing");
      expect(doc.byId["second"].raw.startsWith("TODO second"), `${format} ${label} dup loaded second`).toBe(true);

      // Live edit removing `second`'s ID makes `first` unique and resolvable via updateAuthoredIdentity.
      setRaw("second", "TODO second");
      expect(resolveBlockRef({ uuid: ID, page: "Source", pageKind: "page", path: dupPage.id })).toBe("first");
    }

    // Org #+id: directive must NOT become an authored reference target (C2095).
    if (format === "org") {
      resetStore();
      const dirPage = filed("Directive", "org", [dto("dir", `TODO dir\n#+id: ${ID}`)]);
      expect(loadRoutedPage(dirPage)).toBeNull();
      expect(resolveBlockRef({ uuid: ID, page: "Directive", pageKind: "page", path: dirPage.id })).toBeNull();
    }
  },
);
