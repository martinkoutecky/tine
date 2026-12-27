import { blockNow } from "./tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { copyBlockOutline } from "./actions/clipboard";
import { buildClipboardPayload, clearClipboardPayload, deleteBlock, ensurePageLoaded, flushPage, insertEditorOutline, insertOutlineAfter, loadFeed, loadedPage, pasteClipboardPayload, peekClipboardPayload, lookupOutlinePasteIds, redo, resetStore, setRaw, toggleUndoRedoMode, undo, type ClipboardPayloadData } from "./document";
import { type ClipboardBlock } from "./document/clipboardSlot";
import { markDirty } from "./document/host/wiring";
import { forgetPage, reloadPage } from "./document/workingSet";
import { historyPageOnlyMode } from "./document/history";
import { loadSingle } from "./document/workingSet";
import { doc, setDoc } from "./document/model";
import { startEditing } from "./document/editorController";
import { initParser } from "./text/parse";
import type { BlockDto, Format, PageDto } from "./types";
import { graphEpoch, setGraphEpoch, setGraphMeta, setGraphTransitioning } from "./graphSession";
import { setToasts, toasts } from "./toasts";
import { parseOutline } from "./text/outline";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";

const HOST = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const ID1 = "11111111-1111-4111-8111-111111111111";
const ID2 = "22222222-2222-4222-8222-222222222222";
const bulkId = (n: number) => `00000000-0000-4000-8000-${n.toString(16).padStart(12, "0")}`;
async function pasteOutline(nodes: ReturnType<typeof parseOutline>) {
  const lookup = (await lookupOutlinePasteIds(HOST, nodes))!;
  insertEditorOutline(HOST, nodes, { raw: "host", write() {} }, "paste", {
    lookup, tooDeep: "too deep" as never, refused: "refused" as never,
  });
  return roots("Target").slice(1).map((id) => doc.byId[id].raw);
}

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
  return [...loadedPage(name)!.roots];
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
  it.each([
    ["plain", "plain-key"],
    ["plain\nid:: ", "plain-key"],
    [`plain\nid::\nid:: ${ID1}`, ID1],
  ] as const)("chooses the cut move key from the first nonblank ID, else the source key: %j", async (raw, key) => {
    await seed([page("Source", [block("plain-key", raw)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload(["plain-key"])!;
    await record("cut", "- plain", payload);
    deleteBlock("plain-key");
    await paste();
    expect(written("Source")).toHaveLength(1);
    expect(roots("Target")).toEqual([key]);
    expect(doc.byId[key].raw).toBe(raw);
  });

  it.each([false, true])("preserves a distant same-page holder of a cut ID with U+0085 (authored row: %s)", async (authored) => {
    const row = `id:: ${ID1}\u0085`;
    const holder = authored ? "other-key" : ID1;
    const holderRaw = authored ? `holder\n${row}` : "holder";
    await seed([page("Source", [block("cut-key", `cut\n${row}`)]),
      page("Target", [block(HOST, "host"), block("branch", "branch", [block(holder, "holder")])])]);
    if (authored) setRaw(holder, holderRaw);
    await record("cut", "- cut", buildClipboardPayload(["cut-key"])!);
    deleteBlock("cut-key");
    const pasted = await paste();
    expect(pasted).toBeTruthy();
    expect(pasted).not.toBe(ID1);
    expect(toasts().some((toast) => /references.*will not follow/i.test(toast.message))).toBe(true);
    expect(await flushPage("Target")).toBe(true);
    const target = files.get("Target")!.blocks;
    expect(target[1].raw).toBe("cut");
    expect(target[2].children[0].raw).toBe(holderRaw);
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
    expect(await pasteOutline(nodes)).toEqual(["duplicate", `new\nid:: ${ID2}`]);
    expect(backend().resolveBlocks).toHaveBeenCalledWith([ID1, ID2]);
  });
  it("looks up a later Org drawer before removing the held ID that hides it", async () => {
    await seed([page("Target", [block(HOST, "host")], { format: "org" })]);
    vi.mocked(backend().resolveBlocks).mockImplementation(async (ids) =>
      ids.map(() => ({ page: "Offscreen", kind: "page", blocks: [] })));
    const planning = "SCHEDULED: <2026-12-09 Wed>";
    const drawer = (id: string) => `:PROPERTIES:\n:id: ${id}\n:END:`;
    const nodes = [{ raw: `new\n${drawer(ID1)}\n${planning}\n${drawer(ID2)}`, children: [] }];
    expect(await pasteOutline(nodes)).toEqual([`new\n${planning}`]);
    expect(backend().resolveBlocks).toHaveBeenCalledWith([ID1, ID2]);
  });

  it("bounds ordinary paste ID lookup and preserves uncertain IDs only when lookup succeeds", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const nodes = Array.from({ length: 129 }, (_, n) => ({ raw: `item\nid:: ${bulkId(n)}`, children: [] }));
    expect(await pasteOutline(nodes)).toHaveLength(129);
    expect(vi.mocked(backend().resolveBlocks).mock.calls.map(([ids]) => ids.length)).toEqual([128, 1]);
  });
  it("strips all ordinary-paste IDs when a later lookup chunk fails", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const nodes = Array.from({ length: 129 }, (_, n) => ({ raw: `item\nid:: ${bulkId(n)}`, children: [] }));
    vi.mocked(backend().resolveBlocks).mockImplementationOnce(async (ids) => ids.map(() => null))
      .mockRejectedValueOnce(new Error("lookup failed"));
    expect(await pasteOutline(nodes)).toEqual(Array(129).fill("item"));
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

  it.each([
    ["duplicate in graph", [ID1], async () => {
      vi.mocked(backend().resolveBlocks).mockResolvedValue([{ page: "Elsewhere", kind: "page", blocks: [] }]);
    }],
    ["resolveBlocks error", [ID1], async () => {
      vi.mocked(backend().resolveBlocks).mockRejectedValue(new Error("offline"));
    }],
  ])("strips every id on %s", async (_label, expectedIds, arrange) => {
    await seed([page("Source", [block(ID1, `source\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    await arrange();

    await paste();

    for (const id of expectedIds) expect(doc.byId[id]).toBeUndefined();
    expect(doc.byId[roots("Target")[0]].raw).toBe("source");
  });

  it("strips all ids for duplicate-within-payload, malformed, and cross-graph grants", async () => {
    const cases: Array<{ raw: string; child?: ClipboardBlock; graph?: string }> = [
      { raw: `root\nid:: ${ID1}`, child: { raw: `child\nid:: ${ID1}`, sourceFormat: "md", children: [], marks: blockNow() } },
      { raw: `root\nid:: ${ID1}`, child: { raw: `child\nid:: ${ID1.toUpperCase()}`, sourceFormat: "md", children: [], marks: blockNow() } },
      { raw: "root\nid:: definitely-not-a-uuid" },
      { raw: `root\nid:: ${ID1}`, graph: "/another-graph" },
    ];
    for (const [index, sample] of cases.entries()) {
      resetStore();
      clearClipboardPayload();
      await seed([page("Source", [block(ID1, `old\nid:: ${ID1}`)]), page("Target", [block(HOST, "")])]);
      const payload = buildClipboardPayload([ID1])!;
      payload.blocks = [{ raw: sample.raw, sourceFormat: "md", children: sample.child ? [sample.child] : [], marks: blockNow() }];
      await record("cut", `- root ${index}`, payload);
      if (sample.graph) (peekClipboardPayload() as any).graph = sample.graph;
      deleteBlock(ID1);

      await paste();

      expect(doc.byId[ID1]).toBeUndefined();
      expect(roots("Target")).toHaveLength(1);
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
    expect(loadedPage("Source")).toBeUndefined();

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

    await paste();
    expect(peekClipboardPayload()?.op).toBe("copy");
    const first = roots("Target")[0];
    expect(first).not.toBe(ID1);

    await paste(first);
    expect(doc.byId[ID1]).toBeUndefined();
    expect(roots("Target")).toHaveLength(2);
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

  it("copy-paste strips every id while preserving exact structure, raws, and collapse", async () => {
    await seed([page("Target", [block(HOST, "")])]);
    await record("copy", "- root", {
      blocks: [{
        raw: `root line\nsecond line\ncollapsed:: true\nid:: ${ID1}`,
        sourceFormat: "md",
        children: [{ raw: `child\ncustom:: value\nid:: ${ID2}`, sourceFormat: "md", children: [], marks: blockNow() }], marks: blockNow(),
      }],
      sourcePages: [],
    });

    await paste();

    const root = doc.byId[roots("Target")[0]];
    const child = doc.byId[root.children[0]];
    expect(root.raw).toBe("root line\nsecond line\ncollapsed:: true");
    expect(root.collapsed).toBe(true);
    expect(child.raw).toBe("child\ncustom:: value");
    expect(doc.byId[ID1]).toBeUndefined();
    expect(doc.byId[ID2]).toBeUndefined();
  });

  it.each(["md", "org"] as const)("pastes a %s TRUE property verbatim with the same open state as outline import", async (format) => {
    await seed([page("Target", [block(HOST, "Host")], { format })]);
    const raw = format === "md" ? "Parent\ncollapsed:: TRUE" : "Parent\n:PROPERTIES:\n:collapsed: TRUE\n:END:";
    const children = [{ raw: "Visible child", sourceFormat: format, children: [], marks: blockNow() }];
    await record("copy", "Parent", { blocks: [{ raw, sourceFormat: format, children, marks: blockNow() }], sourcePages: [] });
    const pasted = await paste();
    const imported = insertOutlineAfter(HOST, [{ raw, children }]);

    expect(doc.byId[imported!].collapsed).toBe(false);
    expect(doc.byId[pasted!]).toMatchObject({ raw, collapsed: doc.byId[imported!].collapsed });
    expect(doc.byId[doc.byId[pasted!].children[0]].raw).toBe("Visible child");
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
      blocks: [{ raw: "payload", sourceFormat: "md", children: [], marks: blockNow() }],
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
      ? "body\n:PROPERTIES:\n:klíč: hodnota\n:@custom: first  \n:klíč: second\n:END:"
      : "body\nklíč:: hodnota\n@custom:: first  \nklíč:: second");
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
      children: [], ...blockNow(),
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
  async function preservedPaste(later?: string): Promise<string> {
    const raw = later ? `source\nid:: ${ID1}\nid:: ${later}` : `source\nid:: ${ID1}`;
    await seed([
      page("Source", [block(ID1, raw)]),
      page("Target", [block(HOST, "")]),
      page("Other", [block("other", "old")]),
    ]);
    setRaw("other", "new");
    const payload = buildClipboardPayload([ID1])!;
    await record("cut", "- source", payload);
    deleteBlock(ID1);
    await paste();
    expect(doc.byId[ID1]?.raw).toBe(raw);
    return raw;
  }

  function introduceCollision(id = ID1): void {
    setDoc("byId", id, {
      id,
      raw: `collision\nid:: ${id}`,
      collapsed: false,
      parent: null,
      page: "Target",
      children: [], ...blockNow(),
    });
    setDoc("pages", (page) => page.name === "Target", "roots", (ids) => [...ids, id]);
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

  it.each([undefined, ID1, ID2])("carries every distinct cut ID across undo and redo with later row %s", async (later) => {
    const raw = await preservedPaste(later);
    undo();
    redo();
    expect(doc.byId[ID1]?.raw).toBe(raw);
    undo();
    introduceCollision(later);

    redo();

    expect(doc.byId[later ?? ID1].raw).toContain("collision");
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
  it("keeps a bullet's literal continuation and following numbered line in the bullet", async () => {
    await seed([page("Target", [block(HOST, "host")])]);
    const literal = "```js\n- literal\n\n  kept spaces\n```";
    insertOutlineAfter(HOST, parseOutline(`- parent\n  ${literal.replace(/\n/g, "\n  ")}\n2) second`));
    const inserted = roots("Target").slice(1);
    expect(inserted.map(id => doc.byId[id].raw)).toEqual([`parent\n${literal}\n2) second`]);
    expect(inserted.map(id => doc.byId[id].children)).toEqual([[]]);
  });

  it.each([
    ["md", "id:: \u0085"] as const,
    ["org", ":PROPERTIES:\n:id: \u0085\n:END:"] as const,
  ])("preserves a referenced empty host whose id row holds only U+0085 (%s)", async (format, hostRaw) => {
    await seed([
      page("Target", [block(HOST, hostRaw), block(ID2, `see ((${HOST}))`)], { format }),
    ]);
    await record("copy", "- copied", {
      blocks: [{ raw: "copied", sourceFormat: "md", children: [], marks: blockNow() }],
      sourcePages: [],
    });
    await paste(HOST);
    expect(doc.byId[HOST]?.raw).toBe(hostRaw);
    expect(roots("Target").length).toBe(3);
  });
});
