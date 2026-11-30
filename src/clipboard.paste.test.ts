import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./backend";
import {
  clearClipboardPayload,
  copyBlockOutline,
  peekClipboardPayload,
  type ClipboardBlock,
  type ClipboardPayloadData,
} from "./clipboard";
import { buildClipboardPayload, deleteBlock, ensurePageLoaded, flushPage, insertOutlineAfter, loadFeed, markDirty, pageByName, pasteClipboardPayload, sanitizeOutlineIdsForPaste, redo, resetStore, setRaw, toggleUndoRedoMode, undo } from "./document";
import { insertOutlineWithEdit } from "./document/edits/blocks";
import { forgetPage, reloadPage } from "./document/workingSet";
import { historyPageOnlyMode } from "./document/history";
import { loadSingle } from "./document/workingSet";
import { doc, setDoc } from "./document/model";
import { startEditing } from "./editorController";
import { blockRegions, initParser } from "./render/parse";
import type { BlockDto, Format, PageDto } from "./types";
import { graphEpoch, setGraphEpoch, setGraphMeta } from "./graphSession";
import { setGraphTransitioning } from "./ui";
import { setToasts, toasts } from "./toasts";
import { parseOutline } from "./editor/outline";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { storable_property_value } from "./render/wasm/lsdoc_wasm.js";

const HOST = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const ID1 = "11111111-1111-4111-8111-111111111111";
const ID2 = "22222222-2222-4222-8222-222222222222";
const bulkId = (n: number) => `00000000-0000-4000-8000-${n.toString(16).padStart(12, "0")}`;

beforeAll(() => initParser());

function block(id: string, raw: string, children: BlockDto[] = [], collapsed = false): BlockDto {
  return { id, raw, collapsed, children };
}

function page(
  name: string,
  blocks: BlockDto[],
  options: { format?: Format; id?: string } = {},
): PageDto & { id?: string } {
  return {
    name,
    kind: "page",
    title: name,
    pre_block: null,
    blocks,
    format: options.format ?? "md",
    ...(options.id ? { id: options.id } : {}),
  };
}

/** The seeded pages' files, by page name, and every write that reached one. */
let files = new Map<string, PageDto>();
let writes: PageDto[] = [];
/** A page whose file refuses the next write(s); see `failWrites`. */
let failing: (name: string) => boolean = () => false;
let hostSpies: ReturnType<typeof installDiskHost>;

/** Load `pages`, then bind the window over a disk holding exactly them: a cut
 *  keeps its identity only once its source pages are retired through the host. */
async function seed(seeded: (PageDto & { id?: string })[]): Promise<void> {
  const pages = seeded.map(onDisk);
  loadFeed(pages);
  await bindDisk(pages);
}

/** The page as read from its file at revision r0. */
function onDisk(dto: PageDto & { id?: string }): PageDto & { id: string } {
  return { id: `pages/${dto.name}.md`, rev: "r0", ...dto };
}

async function bindDisk(pages: PageDto[]): Promise<void> {
  setGraphMeta({ root: "/graph" } as any);
  files = new Map(pages.map((dto) => [dto.name, structuredClone(dto)]));
  writes = [];
  let rev = 0;
  hostSpies = installDiskHost(await bindTestHost(), {
    read: (_key, name) => files.get(name) ?? null,
    write: (key, dto) => {
      if (failing(dto.name)) throw new Error("disk full");
      writes.push(dto);
      files.set(dto.name, { ...dto, id: key, rev: `w${++rev}` } as PageDto);
      return `w${rev}`;
    },
  });
}

/** The next `count` writes of any page fail (as a full disk would). */
function failWrites(count: number): void {
  failing = () => count-- > 0;
}

const written = (name?: string) => writes.filter((dto) => name === undefined || dto.name === name);

function roots(name: string): string[] {
  return [...pageByName(name)!.roots];
}

async function record(
  op: "copy" | "cut",
  text: string,
  payload: ClipboardPayloadData,
): Promise<void> {
  await copyBlockOutline(op, text, payload);
}

async function paste(target = HOST): Promise<string | null> {
  const slot = peekClipboardPayload();
  expect(slot).not.toBeNull();
  return pasteClipboardPayload(target, slot!);
}

beforeEach(() => {
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map(() => null));
});

afterEach(() => {
  failing = () => false;
  if (historyPageOnlyMode()) toggleUndoRedoMode();
  clearClipboardPayload();
  resetStore();
  setGraphMeta(null);
  setGraphTransitioning(false);
  setGraphEpoch(0);
  setToasts([]);
  vi.restoreAllMocks();
});

describe("clipboard payload insertion and identity validation", () => {
  it.each(["copy", "cut"] as const)("review %s transfers multiple nested histories in both format directions", async (op) => {
    for (const sourceFormat of ["md", "org"] as const) {
      const targetFormat = sourceFormat === "md" ? "org" : "md";
      const drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]  \nopaque history row\n:END:";
      const raw = (title: string) => `${title}\n${drawer}`;
      await seed([
        page("Source", [block("one", raw("DOING one"), [block("child", raw("child"))]), block("two", raw("two"))], { format: sourceFormat }),
        page("Target", [block(HOST, "host")], { format: targetFormat }),
      ]);
      await record(op, "- one\n  - child\n- two", buildClipboardPayload(["one", "two"])!);
      if (op === "cut") { deleteBlock("one"); deleteBlock("two"); }
      await paste();
      await flushPage("Target");
      const blocks = files.get("Target")!.blocks;
      expect(blocks.map(b => b.raw)).toEqual(["host", raw("DOING one"), raw("two")]);
      expect(blocks[1].children.map(b => b.raw)).toEqual([raw("child")]);
      if (op === "cut") {
        await flushPage("Source");
        expect(files.get("Source")!.blocks).toHaveLength(0);
      }
      clearClipboardPayload();
      resetStore();
    }
  });
  it.each(["md", "org"] as const)("review preserves cross-format clock history from %s", async (sourceFormat) => {
    const drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
    const targetFormat = sourceFormat === "md" ? "org" : "md";
    await seed([page("Source", [block("source", `DOING x\n${drawer}`)], {format: sourceFormat}), page("Target", [block(HOST, "host")], {format: targetFormat})]);
    await record("copy", "- source", buildClipboardPayload(["source"])!);
    await paste();
    await flushPage("Target");
    expect(files.get("Target")!.blocks.map(b => b.raw)).toEqual(["host", `DOING x\n${drawer}`]);
  });

  it.each(["md", "org"] as const)("review preserves clock-only paste target in %s", async (format) => {
    const drawer = ":LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
    await seed([page("Source", [block("source", "plain")], {format}), page("Target", [block(HOST, drawer)], {format})]);
    await record("copy", "- plain", buildClipboardPayload(["source"])!);
    await paste();
    await flushPage("Target");
    expect(files.get("Target")!.blocks.map(b => b.raw).join("\n")).toContain(drawer);
  });
  it("keeps the in-memory key of a cut block without id::", async () => {
    await seed([page("Source", [block("plain-key", "plain")]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload(["plain-key"])!;
    await record("cut", "- plain", payload);
    deleteBlock("plain-key");
    await paste();
    expect(written("Source")).toHaveLength(1);
    expect(roots("Target")).toEqual(["plain-key"]);
  });

  it("replaces an empty host that only literal code mentions by id (C5 L11 paste.ts:128)", async () => {
    await seed([page("Source", [block("plain-key", "plain")]),
      page("Target", [block(HOST, ""), block("sample", `example\n\`\`\`\n((${HOST}))\n\`\`\``)])]);
    await record("copy", "- plain", buildClipboardPayload(["plain-key"])!);
    await paste();
    expect(roots("Target")).not.toContain(HOST);
    expect(roots("Target").map((id) => doc.byId[id].raw)).toEqual(["plain", expect.stringContaining("example")]);
  });

  it("keeps an empty host that live text references by id", async () => {
    await seed([page("Source", [block("plain-key", "plain")]),
      page("Target", [block(HOST, ""), block("ref", `see ((${HOST.toUpperCase()}))`)])]);
    await record("copy", "- plain", buildClipboardPayload(["plain-key"])!);
    await paste();
    expect(roots("Target")).toContain(HOST);
    expect(roots("Target")).toContain("ref");
  });

  it("warns when a cut must be pasted as a copy", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    failWrites(1);
    await paste();
    expect(written("Source")).toEqual([]);
    expect(toasts().some((toast) => /references.*will not follow/i.test(toast.message))).toBe(true);
  });

  it("strips a live id from plain outline paste and keeps an unused id", async () => {
    await seed([page("Target", [block(HOST, `host\nid:: ${ID1}`)])]);
    insertOutlineAfter(HOST, parseOutline(`- duplicate\n  id:: ${ID1}\n- new\n  id:: ${ID2}`));
    const raws = roots("Target").slice(1).map((id) => doc.byId[id].raw);
    expect(raws).toEqual(["duplicate", `new\nid:: ${ID2}`]);
  });
  it("keeps an inserted authored id when only literal code mentions it", async () => {
    await seed([page("Target", [block(HOST, `host\n\`\`\`\nid:: ${ID1}\n\`\`\``)])]);
    insertOutlineAfter(HOST, [{ raw: `new\nid:: ${ID1}`, children: [] }]);
    const added = roots("Target").slice(1).map((id) => doc.byId[id].raw);
    expect(added).toEqual([`new\nid:: ${ID1}`]);
  });
  it("checks off-screen IDs before ordinary outline insertion", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    vi.mocked(backend().resolveBlocks).mockResolvedValueOnce([
      { page: "Offscreen", kind: "page", blocks: [] }, null,
    ]);
    const nodes = parseOutline(`- duplicate\n  id:: ${ID1}\n- new\n  id:: ${ID2}`);
    const clean = (await sanitizeOutlineIdsForPaste(HOST, nodes, { raw: "host" } as any, {}))!;
    expect(clean.lookups?.held).toEqual([ID1.toLowerCase()]);
    expect(backend().resolveBlocks).toHaveBeenCalledWith([ID1.toLowerCase(), ID2.toLowerCase()]);
    insertOutlineWithEdit(HOST, clean.nodes, null, "paste", "after", clean.lookups);
    expect(roots("Target").slice(1).map((id) => doc.byId[id].raw)).toEqual(["duplicate", `new\nid:: ${ID2}`]);
  });
  it("bounds ordinary paste ID lookup and preserves uncertain IDs only when lookup succeeds", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const nodes = Array.from({ length: 129 }, (_, n) => ({ raw: `item\nid:: ${bulkId(n)}`, children: [] }));
    const clean = await sanitizeOutlineIdsForPaste(HOST, nodes, { raw: "host" } as any, {});
    expect(clean?.nodes).toHaveLength(129);
    expect(vi.mocked(backend().resolveBlocks).mock.calls.map(([ids]) => ids.length)).toEqual([128, 1]);
  });
  // C175: a failed lookup removes no row on an uncertain answer; the paste inserts nothing and reports.
  it("pastes nothing when a later ordinary-paste lookup chunk fails", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const nodes = Array.from({ length: 129 }, (_, n) => ({ raw: `item\nid:: ${bulkId(n)}`, children: [] }));
    vi.mocked(backend().resolveBlocks).mockImplementationOnce(async (ids) => ids.map(() => null))
      .mockRejectedValueOnce(new Error("lookup failed"));
    await expect(sanitizeOutlineIdsForPaste(HOST, nodes, { raw: "host" } as any, {})).rejects.toThrow("lookup failed");
    expect(vi.mocked(backend().resolveBlocks).mock.calls.map(([ids]) => ids.length)).toEqual([128, 1]);
  });

  it("bounds cut-paste ID lookup before preserving identities", async () => {
    const blocks = Array.from({ length: 129 }, (_, n) => block(bulkId(n), `item ${n}\nid:: ${bulkId(n)}`));
    await seed([page("Source", blocks), page("Target", [block(HOST, "")])]);
    await record("cut", "bulk", buildClipboardPayload(blocks.map((item) => item.id))!);
    blocks.forEach((item) => deleteBlock(item.id));
    await paste();
    expect(vi.mocked(backend().resolveBlocks).mock.calls.map(([ids]) => ids.length)).toEqual([128, 1]);
    expect(roots("Target")).toEqual(blocks.map((item) => item.id));
  });
  it("clears a rejected cut slot without clearing a newer clipboard generation", async () => {
    let rejectFirst!: (error: Error) => void;
    vi.mocked(backend().writeRich).mockImplementationOnce(() => new Promise((_, reject) => { rejectFirst = reject; }));
    const payload: ClipboardPayloadData = { blocks: [], sourcePages: [] };
    const first = copyBlockOutline("cut", "- old", payload);
    await copyBlockOutline("copy", "- new", payload);
    rejectFirst(new Error("clipboard denied"));
    await expect(first).rejects.toThrow("clipboard denied");
    expect(peekClipboardPayload()?.text).toBe("- new");
  });
  it("retires an immediate cut before the debounce and preserves identity", async () => {
    await seed([page("Paste", [
      block(ID1, `source\nid:: ${ID1}`),
      block(HOST, ""),
    ])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);

    await paste();

    expect(writes).toHaveLength(1);
    const retired = writes[0];
    expect(retired.blocks.some((candidate) => candidate.id === ID1)).toBe(false);
    expect(doc.byId[ID1]?.raw).toBe(`source\nid:: ${ID1}`);
    expect(roots("Paste")).toEqual([ID1]);
  });

  it("retires every page in a multi-page cut before preserving all ids", async () => {
    await seed([
      page("One", [block(ID1, `one\nid:: ${ID1}`)], { id: "pages/one.md" }),
      page("Two", [block(ID2, `two\nid:: ${ID2}`)], { id: "pages/two.md" }),
      page("Target", [block(HOST, "")], { id: "pages/target.md" }),
    ]);
    const payload = buildClipboardPayload([ID1, ID2])!;
    await record("cut", "- one\n- two", payload);
    deleteBlock(ID1);
    deleteBlock(ID2);

    await paste();

    expect(writes.map((dto) => dto.name).sort()).toEqual(["One", "Two"]);
    expect(roots("Target")).toEqual([ID1, ID2]);
  });

  it("strips identity when an unsaved raw acquires the cut id during validation", async () => {
    await seed([
      page("Source", [block(ID1, `source\nid:: ${ID1}`)]),
      page("Collision", [block("collision", "other")]),
      page("Target", [block(HOST, "")]),
    ]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    let release!: (value: null[]) => void;
    vi.mocked(backend().resolveBlocks).mockReturnValue(new Promise((resolve) => { release = resolve; }));

    const pending = paste();
    await vi.waitFor(() => expect(backend().resolveBlocks).toHaveBeenCalled());
    setRaw("collision", `collision\nid:: ${ID1}`);
    release([null]);
    await pending;
    await flushPage("Collision");
    await flushPage("Target");

    const ownsIdentity = (raw: string) => new RegExp(`^id::\\s*${ID1}$`, "im").test(raw);
    expect(Object.values(doc.byId).filter((node) => ownsIdentity(node.raw))).toHaveLength(1);
    const persistedOwners = writes.flatMap((dto) => {
      const visit = (candidate: BlockDto): BlockDto[] => [candidate, ...candidate.children.flatMap(visit)];
      return dto.blocks.flatMap(visit).filter((candidate) => ownsIdentity(candidate.raw));
    });
    expect(persistedOwners).toHaveLength(1);
  });

  it("strips the id a duplicate in the graph holds", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    vi.mocked(backend().resolveBlocks).mockResolvedValue([{ page: "Elsewhere", kind: "page", blocks: [] }]);

    await paste();

    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[roots("Target")[0]].raw).toBe("source");
  });

  // C175: a cut whose lookup fails pastes nothing; the blocks stay in the clipboard and a retry pastes them.
  it("pastes nothing on a resolveBlocks error, and a retry pastes the blocks", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    vi.mocked(backend().resolveBlocks).mockRejectedValueOnce(new Error("offline"));

    await expect(paste()).rejects.toThrow("offline");
    expect(roots("Target")).toEqual([HOST]);

    await paste();
    expect(doc.byId[roots("Target")[0]].raw).toBe(`source\nid:: ${ID1}`);
  });

  // A duplicate within the payload is removed from the later block (document order) and makes the cut a copy;
  // a malformed id no block holds moves with its row (C176); a cross-graph grant is a copy.
  it("copies duplicate-within-payload and cross-graph grants, and moves a malformed id", async () => {
    const cases: Array<{ raw: string; child?: ClipboardBlock; graph?: string; raws: string[] }> = [
      { raw: `root\nid:: ${ID1}`, child: { raw: `child\nid:: ${ID1}`, sourceFormat: "md", children: [] }, raws: [`root\nid:: ${ID1}`, "child"] },
      { raw: `root\nid:: ${ID1}`, child: { raw: `child\nid:: ${ID1.toUpperCase()}`, sourceFormat: "md", children: [] }, raws: [`root\nid:: ${ID1}`, "child"] },
      { raw: "root\nid:: definitely-not-a-uuid", raws: ["root\nid:: definitely-not-a-uuid"] },
      { raw: `root\nid:: ${ID1}`, graph: "/another-graph", raws: [`root\nid:: ${ID1}`] },
    ];
    for (const [index, sample] of cases.entries()) {
      resetStore();
      clearClipboardPayload();
      await seed([page("Source", [block(ID1, `old\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
      const payload = buildClipboardPayload([ID1])!;
      payload.blocks = [{ raw: sample.raw, sourceFormat: "md", children: sample.child ? [sample.child] : [] }];
      await record("cut", `- root ${index}`, payload);
      if (sample.graph) (peekClipboardPayload() as any).graph = sample.graph;
      deleteBlock(ID1);

      await paste();

      expect(doc.byId[ID1]).toBeUndefined();
      expect(roots("Target")).toHaveLength(1);
      const root = doc.byId[roots("Target")[0]];
      expect([root.raw, ...root.children.map((child) => doc.byId[child].raw)]).toEqual(sample.raws);
    }
  });

  it("fails closed on one-source flush failure, eviction, and same-name path rebind", async () => {
    const run = async (arrange: () => void | Promise<void>) => {
      resetStore();
      clearClipboardPayload();
      await seed([
        page("Source", [block(ID1, `source\nid:: ${ID1}`)], { id: "pages/source.md" }),
        page("Target", [block(HOST, "")]),
      ]);
      const payload = buildClipboardPayload([ID1])!;
      await record("cut", "- source", payload);
      deleteBlock(ID1);
      await arrange();
      await paste();
      expect(doc.byId[ID1]).toBeUndefined();
    };

    await run(() => failWrites(1));
    await run(() => forgetPage("Source"));
    await run(() => {
      forgetPage("Source");
      reloadPage(page("Source", [block("replacement", "replacement")], { id: "pages/rebound.md" }));
    });
  });

  it("strips all ids after the actual working-set cap evicts the cut source", async () => {
    const target = onDisk(page("Target", [block(HOST, "")]));
    const source = onDisk(page("Source", [
      block(ID1, `source\nid:: ${ID1}`, [block(ID2, `child\nid:: ${ID2}`)]),
    ]));
    loadSingle(target);
    ensurePageLoaded(source);
    await bindDisk([target, source]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source\n\t- child", payload);
    deleteBlock(ID1);
    expect(await flushPage("Source")).toBe(true);

    for (let i = 0; i < 79; i++) {
      ensurePageLoaded(page(`Eviction ${i}`, [block(`eviction-${i}`, String(i))]));
    }
    expect(pageByName("Source")).toBeUndefined();

    await paste();

    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[ID2]).toBeUndefined();
    const pastedRoot = doc.byId[roots("Target")[0]];
    expect(pastedRoot.raw).toBe("source");
    expect(doc.byId[pastedRoot.children[0]].raw).toBe("child");
  });

  it("strips the whole multi-page payload when only one source flush fails", async () => {
    resetStore();
    clearClipboardPayload();
    await seed([
      page("One", [block(ID1, `one\nid:: ${ID1}`)]),
      page("Two", [block(ID2, `two\nid:: ${ID2}`)]),
      page("Target", [block(HOST, "")]),
    ]);
    const payload = buildClipboardPayload([ID1, ID2])!;
    await record("cut", "- one\n- two", payload);
    deleteBlock(ID1);
    deleteBlock(ID2);
    failing = (name) => name === "Two";

    await paste();

    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[ID2]).toBeUndefined();
    expect(roots("Target").every((id) => id !== ID1 && id !== ID2)).toBe(true);
  });

  it("fails retirement when a source is rebound while its save is in flight", async () => {
    await seed([
      page("Source", [block(ID1, `source\nid:: ${ID1}`)], { id: "pages/source.md" }),
      page("Target", [block(HOST, "")]),
    ]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    // Hold the source's submit in flight until the page is rebound.
    let finishSave!: () => void;
    const held = new Promise<void>((resolve) => { finishSave = resolve; });
    const submit = hostSpies.submit.getMockImplementation()!;
    hostSpies.submit.mockImplementationOnce(async (...args) => { await held; return submit(...args); });

    const pending = paste();
    await vi.waitFor(() => expect(hostSpies.submit).toHaveBeenCalled());
    reloadPage(page("Source", [block("replacement", "replacement")], { id: "pages/rebound.md" }));
    finishSave();

    await pending;
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[roots("Target")[0]].raw).toBe("source");
  });

  it("consumes a cut grant up front and makes a second paste structural-only", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    vi.mocked(backend().resolveBlocks).mockRejectedValueOnce(new Error("first validation fails"));

    await expect(paste()).rejects.toThrow("first validation fails");
    expect(peekClipboardPayload()?.op).toBe("copy");
    expect(roots("Target")).toEqual([HOST]);

    const first = (await paste())!;
    expect(first).not.toBe(ID1);
    await paste(first);
    expect(doc.byId[ID1]).toBeUndefined();
    expect(roots("Target")).toHaveLength(2);
    // The second copy's id is held by the first: one block claims it.
    expect(roots("Target").map((id) => doc.byId[id].raw)).toEqual([`source\nid:: ${ID1}`, "source"]);
  });

  it("strips identity when undo restores the cut originals before paste", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    undo();
    vi.mocked(backend().resolveBlocks).mockResolvedValue([{ page: "Source", kind: "page", blocks: [] }]);

    await paste();

    expect(doc.byId[ID1]?.page).toBe("Source");
    const pasted = roots("Target")[0];
    expect(pasted).not.toBe(ID1);
    expect(doc.byId[pasted].raw).toBe("source");
  });

  // C174: a copy keeps an id no block holds, with fresh live keys.
  it("copy-paste keeps ids no block holds while preserving exact structure, raws, and collapse", async () => {
    await seed([page("Target", [block(HOST, "")])]);
    await record("copy", "- root", {
      blocks: [{
        raw: `root line\nsecond line\ncollapsed:: true\nid:: ${ID1}`,
        sourceFormat: "md",
        children: [{ raw: `child\ncustom:: value\nid:: ${ID2}`, sourceFormat: "md", children: [] }],
      }],
      sourcePages: [],
    });

    await paste();

    const root = doc.byId[roots("Target")[0]];
    const child = doc.byId[root.children[0]];
    expect(root.raw).toBe(`root line\nsecond line\ncollapsed:: true\nid:: ${ID1}`);
    expect(root.collapsed).toBe(true);
    expect(child.raw).toBe(`child\ncustom:: value\nid:: ${ID2}`);
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[ID2]).toBeUndefined();
  });

  it("keeps a same-format preserved raw byte-exact, including blank lines and trailing spaces", async () => {
    const exact = `first line  \n\nsecond line\t\nid:: ${ID1}`;
    await seed([page("Source", [block(ID1, exact)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- first line", payload);
    deleteBlock(ID1);

    await paste();

    expect(doc.byId[ID1].raw).toBe(exact);
    undo();
    expect(roots("Target")).toEqual([HOST]);
  });

  it("does not replace an empty host carrying identity or an incoming reference", async () => {
    await seed([page("Target", [
      block(HOST, `id:: ${HOST}`),
      block("referrer", `((${ID2}))`),
      block(ID2, ""),
    ])]);
    await record("copy", "- payload", {
      blocks: [{ raw: "payload", sourceFormat: "md", children: [] }],
      sourcePages: [],
    });
    await paste(HOST);
    expect(roots("Target")[0]).toBe(HOST);
    expect(doc.byId[HOST].raw).toBe(`id:: ${HOST}`);

    await paste(ID2);
    expect(doc.byId[ID2]).toBeDefined();
    expect(roots("Target")).toContain(ID2);
  });

  it.each([
    ["md", "org", `body\nalpha:: one\nid:: ${ID1}\ncollapsed:: true`, `body\n:PROPERTIES:\n:alpha: one\n:id: ${ID1}\n:collapsed: true\n:END:`],
    ["org", "md", `body\n:PROPERTIES:\n:alpha: one\n:id: ${ID1}\n:collapsed: true\n:END:`, `body\nalpha:: one\nid:: ${ID1}\ncollapsed:: true`],
  ] as const)("translates ordered properties for %s → %s while preserving cut identity", async (sourceFormat, targetFormat, raw, expected) => {
    await seed([
      page("Source", [block(ID1, raw)], { format: sourceFormat }),
      page("Target", [block(HOST, "")], { format: targetFormat }),
    ]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- body", payload);
    deleteBlock(ID1);

    await paste();

    expect(doc.byId[ID1]?.raw).toBe(expected);
    expect(doc.byId[ID1]?.collapsed).toBe(true);
  });

  it.each(["md", "org"] as const)("preserves parser-accepted keys and duplicate order when copying from %s", async (sourceFormat) => {
    const raw = sourceFormat === "md"
      ? "body\nklíč:: hodnota\n@custom:: first  \nklíč:: second"
      : "body\n:PROPERTIES:\n:klíč: hodnota\n:@custom: first  \n:klíč: second\n:END:";
    const targetFormat = sourceFormat === "md" ? "org" : "md";
    await seed([page("Source", [block(ID1, raw)], { format: sourceFormat }), page("Target", [block(HOST, "")], { format: targetFormat })]);
    await record("copy", "body", buildClipboardPayload([ID1])!);
    const inserted = await paste();
    expect(doc.byId[inserted!].raw).toBe(targetFormat === "org"
      ? "body\n:PROPERTIES:\n:klíč: hodnota\n:@custom: first\n:klíč: second\n:END:"
      : "body\nklíč:: hodnota\n@custom:: first\nklíč:: second");
  });

  /** `storable` from the reader alone: `value` read as the value of a `k:: value` row, again until it holds. */
  function readBack(value: string): string {
    for (;;) {
      const read = blockRegions(`T\nk:: ${value}`, "md").properties.find((p) => p.key === "k")!.value;
      if (read === value) return value;
      value = read;
    }
  }

  // Acceptance 9 (P1): every translated row carries the value its source row reads back, padding the parser
  // skips or the trim drops left behind, before an empty or non-empty value and after it.
  it.each(["md", "org"] as const)("a row copied from %s carries the value it reads back, without its padding", async (sourceFormat) => {
    const pads = ["", " ", "\u001a", " \u001a", "\u001a\u001a", "\t\u001a\f ", "\u001a\ufeff", "\u001a ", "  ", " \ufeff",
      "  \u001a", "  \u001a \u001a", " \u00a0\u001a\u00a0\u001a"];
    const values = ["", "x", "x\u001a", "\u0085x"];
    const tails = ["", "  ", " ", "\ufeff"];
    const bodies = pads.flatMap((pad) => values.flatMap((value) => tails.map((tail) => pad + value + tail)));
    const rows = bodies.map((body, n) => sourceFormat === "md" ? `k${n}::${body}` : `:k${n}:${body}`);
    const raw = sourceFormat === "md" ? `body\n${rows.join("\n")}` : `body\n:PROPERTIES:\n${rows.join("\n")}\n:END:`;
    const targetFormat = sourceFormat === "md" ? "org" : "md";
    const source = blockRegions(raw, sourceFormat).properties.filter((p) => p.primary);
    expect(source.length).toBe(sourceFormat === "md" ? 127 : 208); // the rows the parser reads
    await seed([page("Source", [block(ID1, raw)], { format: sourceFormat }), page("Target", [block(HOST, "")], { format: targetFormat })]);
    await record("copy", "body", buildClipboardPayload([ID1])!);
    const pasted = doc.byId[(await paste())!].raw;
    const lines = pasted.split("\n");
    const target = blockRegions(pasted, targetFormat).properties;
    const wrong = source.flatMap(({ key, value }) => {
      const want = readBack(value);
      const line = targetFormat === "org" ? `:${key}: ${want}` : `${key}:: ${want}`;
      const read = target.filter((p) => p.key === key).map((p) => p.value);
      return lines.includes(line) && read.length === 1 && read[0] === want ? [] : [JSON.stringify({ key, value, want, read })];
    });
    expect(wrong).toEqual([]);
  });

  // Acceptance 11: the wasm export a translated row is written through is linear in the value: doubling the r9
  // review's witness, where each read exposes one more character to drop, at most triples the fastest of five runs.
  it("writes a translated value in time linear in it", () => {
    const typed = (n: number) => "\u00a0\u001a".repeat(n) + "z".repeat(n);
    const fastest = (value: string) => Math.min(...[0, 1, 2, 3, 4].map(() => {
      const started = performance.now();
      for (let i = 0; i < 4; i++) storable_property_value(value);
      return performance.now() - started;
    }));
    const [small, large] = [fastest(typed(4096)), fastest(typed(8192))];
    expect(large).toBeLessThan(small * 3);
    expect(storable_property_value(typed(4096))).toBe("z".repeat(4096));
  });

  // An empty id row claims no id: a cut of it moves, keeping its key and its row (C176).
  it.each([
    ["md", "item\nid::"], ["md", "item\nid::\u001a"],
    ["org", "item\n:PROPERTIES:\n:id:\n:END:"], ["org", "item\n:PROPERTIES:\n:id:\u001a\n:END:"],
  ] as const)("a %s cut of the empty id row %j moves with its row", async (format, raw) => {
    await seed([page("Source", [block(ID1, raw)], { format }), page("Target", [block(HOST, "")], { format })]);
    await record("cut", "- item", buildClipboardPayload([ID1])!);
    deleteBlock(ID1);
    const inserted = (await paste())!;
    expect(inserted).toBe(ID1);
    expect(doc.byId[inserted].raw).toBe(raw);
    expect(toasts().some((toast) => /references.*will not follow/i.test(toast.message))).toBe(false);
    expect(backend().resolveBlocks).not.toHaveBeenCalled();
  });

  it("aborts entirely when graph authority changes during validation", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    let release!: (value: (null)[]) => void;
    vi.mocked(backend().resolveBlocks).mockReturnValue(new Promise((resolve) => { release = resolve; }));

    const pending = paste();
    await vi.waitFor(() => expect(backend().resolveBlocks).toHaveBeenCalled());
    setGraphEpoch(graphEpoch() + 1);
    release([null]);

    await expect(pending).resolves.toBeNull();
    expect(roots("Target")).toEqual([HOST]);
    expect(peekClipboardPayload()?.op).toBe("copy");
  });

  it("aborts when the target page instance reloads during validation", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    let release!: (value: (null)[]) => void;
    vi.mocked(backend().resolveBlocks).mockReturnValue(new Promise((resolve) => { release = resolve; }));

    const pending = paste();
    await vi.waitFor(() => expect(backend().resolveBlocks).toHaveBeenCalled());
    reloadPage(page("Target", [block(HOST, "reloaded")]))
    release([null]);

    await expect(pending).resolves.toBeNull();
    expect(roots("Target")).toEqual([HOST]);
    expect(doc.byId[HOST].raw).toBe("reloaded");
  });

  it("repeats the source clean-state check in the final no-await section", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    let release!: (value: (null)[]) => void;
    vi.mocked(backend().resolveBlocks).mockReturnValue(new Promise((resolve) => { release = resolve; }));

    const pending = paste();
    await vi.waitFor(() => expect(backend().resolveBlocks).toHaveBeenCalled());
    markDirty("Source", "save-block");
    release([null]);

    await pending;
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[roots("Target")[0]].raw).toBe("source");
  });

  it("rechecks the live doc after backend absence validation and strips on an in-app conflict", async () => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    let release!: (value: (null)[]) => void;
    vi.mocked(backend().resolveBlocks).mockReturnValue(new Promise((resolve) => { release = resolve; }));

    const pending = paste();
    await vi.waitFor(() => expect(backend().resolveBlocks).toHaveBeenCalled());
    setDoc("byId", ID1, {
      id: ID1,
      raw: `collision\nid:: ${ID1}`,
      collapsed: false,
      parent: null,
      page: "Target",
      children: [],
    });
    setDoc("pages", (candidate) => candidate.name === "Target", "roots", (ids) => [...ids, ID1]);
    release([null]);

    await pending;
    expect(doc.byId[ID1].raw).toContain("collision");
    const structural = roots("Target").find((id) => id !== ID1)!;
    expect(structural).not.toBe(HOST);
    expect(doc.byId[structural].raw).toBe("source");
  });
});

describe("identity-tagged redo", () => {
  async function preservedPaste(): Promise<void> {
    await seed([
      page("Source", [block(ID1, `source\nid:: ${ID1}`)]),
      page("Target", [block(HOST, "")]),
      page("Other", [block("other", "old")]),
    ]);
    setRaw("other", "new");
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    await paste();
    expect(doc.byId[ID1]).toBeDefined();
  }

  function introduceCollision(): void {
    setDoc("byId", ID1, {
      id: ID1,
      raw: `collision\nid:: ${ID1}`,
      collapsed: false,
      parent: null,
      page: "Target",
      children: [],
    });
    setDoc("pages", (page) => page.name === "Target", "roots", (ids) => [...ids, ID1]);
  }

  it("refuses redo without changing content and clears the full redo stack", async () => {
    await preservedPaste();
    undo();
    expect(doc.byId[ID1]).toBeUndefined();
    introduceCollision();
    const before = JSON.stringify(doc);

    redo();

    expect(JSON.stringify(doc)).toBe(before);
    expect(toasts().at(-1)?.message).toBe("Redo skipped: a block with the same id now exists");
    setDoc("pages", (page) => page.name === "Target", "roots", (ids) => ids.filter((id) => id !== ID1));
    setDoc("byId", ID1, undefined!);
    redo();
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId.other.raw).toBe("new");
    expect(toggleUndoRedoMode()).toBe("Page only");
    startEditing("other", 0);
    undo();
    expect(doc.byId.other.raw).toBe("old");
  });

  it("retains the identity tag through a successful undo/redo round-trip", async () => {
    await preservedPaste();
    undo();
    redo();
    expect(doc.byId[ID1]).toBeDefined();
    undo();
    introduceCollision();

    redo();

    expect(doc.byId[ID1].raw).toContain("collision");
    expect(toasts().at(-1)?.message).toContain("Redo skipped");
  });

  it("clears mixed page-only redo entries when the tagged prerequisite is selected from the middle", async () => {
    await seed([
      page("Source", [block(ID1, `source\nid:: ${ID1}`)]),
      page("Target", [block(HOST, "")]),
      page("Other", [block("other", "old")]),
    ]);
    setRaw("other", "new");
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    await paste();
    undo(); // tagged paste → redo[0]
    undo(); // cut delete
    undo(); // Other raw entry → newest redo, tagged entry is now interior
    introduceCollision();
    expect(toggleUndoRedoMode()).toBe("Page only");
    startEditing(HOST, 0);

    redo();

    expect(toasts().at(-1)?.message).toContain("Redo skipped");
    setDoc("pages", (page) => page.name === "Target", "roots", (ids) => ids.filter((id) => id !== ID1));
    setDoc("byId", ID1, undefined!);
    redo();
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId.other.raw).toBe("old");
  });
});


describe("OG-P11B literal outline insertion", () => {
  it.each([
    "#+BEGIN_SRC js\n- literal\n\n  id:: literal\n#+END_SRC",
    "  #+BEGIN_EXAMPLE\n- literal\n\n  kept spaces\n  #+END_EXAMPLE",
    "```text\n- literal\n\n```",
    "~~~~text\n- literal\n\n~~~~",
  ])("inserts a parser-owned literal intact: %s", async (source) => {
    await seed([page("Target", [block(HOST, "host")])]);
    insertOutlineAfter(HOST, parseOutline(source));
    const inserted = roots("Target").slice(1);
    expect(inserted.map(id => doc.byId[id].raw)).toEqual([source]);
    expect(inserted.map(id => doc.byId[id].children)).toEqual([[]]);
  });
  it("keeps a bullet's literal continuation and following ordered item", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const literal = "  ```js\n  - literal\n\n    kept spaces\n  ```";
    insertOutlineAfter(HOST, parseOutline(`- parent\n${literal}\n2) second`));
    const inserted = roots("Target").slice(1);
    expect(inserted.map(id => doc.byId[id].raw)).toEqual([`parent\n${literal}`, "second"]);
    expect(inserted.map(id => doc.byId[id].children)).toEqual([[], []]);
  });
});
