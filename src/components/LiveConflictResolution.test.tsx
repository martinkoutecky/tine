// og 21a (Concord 8e): a live editor draft the page host could not save because
// its file changed on disk is reviewed and resolved at the page: the read-only
// native merge produces the text and the host takes it on the reviewed disk
// state only (STEP3 §9). Real document store and wired page host over a small
// fake of the native host (one file); the backend is stubbed. Synthetic content.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi, onTestFinished, type MockInstance } from "vitest";
import { render } from "solid-js/web";
import { backend, type Backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { conflictReason, flushAll, flushPage, isConflicted, isDirty, loadFeed, loadedPage, resetStore, setRaw } from "../document";
import { doc } from "../document/model";
import { bindTestHost, type TestHost } from "../document/host/wiring.test.support";
import { STALE_VERSION } from "../document/host/protocol";
import type { MailPage, MailText } from "../interface/ipc.gen";
import { liveConflictForPage, liveConflictObjects, type ReviewConflict } from "../liveConflicts";
import * as convert from "../document/convert";
import { ConflictBar } from "./ConflictBar";
import { ConflictOverview } from "./ConflictOverview";
import { ConflictQueueBadge } from "../shell/Sidebar";
import type { PaneRouter } from "../navigation/router";
import { setToasts, toasts } from "../toasts";
import { PageConflictPanel, PageConflictResolution } from "../render/ConflictResolution";
import { setConflictInventory } from "../conflictQueue";
import type { PageDto } from "../types";
import type { BlockDto, ConflictObject, DiffRow, PageDto as NativePage, SyncConflictDiff } from "../interface/ipc.gen";

const PATH = "pages/P.md";
const block = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [], breadcrumb: [] });
const page = (rev: string, raw: string) => ({ id: PATH, name: "P", title: "P", kind: "page" as const, pre_block: null, rev, blocks: [block("p1", raw)] });
function mergedPage(draft: PageDto, raw: string): NativePage {
  return { ...draft, rev: draft.rev ?? null, format: draft.format ?? "md",
    read_only: draft.read_only ?? false, guide: draft.guide ?? false, blocks: [block("p1", raw)] };
}
const view = (text: string) => ({ uuid: "", text, child_count: 0 });
const rows: DiffRow[] = [{ id: "0", kind: "modified", mine: view("mine"), theirs: view("theirs"), children: [] }];
const review = (conflictRev: string): SyncConflictDiff => ({ base_rev: "r1", conflict_rev: conflictRev, rows,
  mine_pre: null, theirs_pre: null, pre_differs: false, blocks_identical: false });
const raw = () => doc.byId[loadedPage("P")!.roots[0]]?.raw;

// The native host for PATH: the file on disk, the buffer's version, and whether
// the window's input conflicts with the file. A submit authored on the current
// version writes; one on an older version (or over a conflict) is taken as
// input that conflicts; a reviewed submit writes only on the reviewed file.
let host: TestHost;
let disk: { rev: string; dto: PageDto };
let version = 1;
let conflict = false;
let nextRev = 3;
let hold: ((release: () => void) => void) | null = null;
let api: Required<Backend>;
let submit: MockInstance<Backend["pageSubmit"]>;
const replaceSubmits = () => submit.mock.calls.filter((call) => call[6].includes("replace-page"));

function mail(id: number, took: boolean, text: MailText) {
  const page: MailPage = { version, conflict, risk: false, disk: { kind: "file", rev: disk.rev }, text };
  host.deliver({ key: PATH, page, answer: { id, version, took, outcome: { kind: "applied" } }, notice: { conflictReported: conflict } });
}

beforeAll(() => initParser());
beforeEach(async () => {
  vi.useFakeTimers();
  resetStore();
  setToasts([]);
  // Another editor wrote r2 after the page loaded at r1.
  disk = { rev: "r2", dto: page("r2", "theirs") };
  version = 1;
  conflict = false;
  nextRev = 3;
  hold = null;
  api = backend() as Required<Backend>;
  loadFeed([page("r1", "first")] as never);
  host = await bindTestHost();
  vi.spyOn(api, "pageOpen").mockImplementation(async (_session, id) => {
    queueMicrotask(() => mail(id, false, { kind: "page", dto: structuredClone(disk.dto) }));
    return { key: PATH, path: PATH, baselineEntry: true };
  });
  submit = vi.spyOn(api, "pageSubmit").mockImplementation(async (_session, id, _key, dto, at, resolve) => {
    const reviewed = resolve?.kind === "file" && resolve.rev === disk.rev;
    const answer = () => {
      if (reviewed || (!conflict && at === version && at !== STALE_VERSION)) {
        disk = { rev: `r${nextRev++}`, dto: structuredClone(dto) };
        version += 1;
        conflict = false;
        mail(id, true, { kind: "unchanged", rev: disk.rev });
      } else {
        version += 1;
        conflict = true;
        mail(id, true, { kind: "unchanged" });
      }
    };
    if (hold) hold(answer);
    else queueMicrotask(answer);
    return null;
  });
  vi.spyOn(api, "liveConflictDiff").mockImplementation(async () => review("r2"));
});
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); document.body.innerHTML = ""; });

const tick = async () => { for (let i = 0; i < 8; i++) await vi.advanceTimersByTimeAsync(0); };

async function conflictedDraft(text = "mine") {
  setRaw("p1", text);
  expect(await flushPage("P")).toBe(false);
  expect(conflictReason("P")).toMatchObject({ kind: "disk-changed", observedRev: "r2" });
}

function mount(conflict: ReviewConflict) {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <PageConflictResolution conflict={conflict} />, root);
  return { root, dispose };
}
const apply = (root: HTMLElement) => (root.querySelector(".settings-btn-primary") as HTMLButtonElement).click();

describe("Concord live-draft conflicts (og 8e)", () => {
  it("reviews the draft against disk and resolves on the reviewed file, then installs the result", async () => {
    await conflictedDraft();
    const conflict = liveConflictForPage("P", PATH)!;
    expect(conflict).toMatchObject({ source: "live-save", page_path: PATH, live: { base_rev: "r1" } });
    const merge = vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) =>
      mergedPage(draft, "mine + theirs"));
    const { root, dispose } = mount(conflict);
    await tick();
    expect(api.liveConflictDiff).toHaveBeenCalledWith(PATH, expect.objectContaining({ name: "P" }), "r1");
    expect(vi.mocked(api.liveConflictDiff).mock.calls[0][1].blocks[0].raw).toBe("mine");
    apply(root);
    await tick();
    expect(merge).toHaveBeenCalledTimes(1);
    const [path, draft, conflictRev] = merge.mock.calls[0];
    expect([path, draft.blocks[0].raw, conflictRev]).toEqual([PATH, "mine", "r2"]);
    // The merged text is submitted as a replacement on exactly the reviewed file.
    expect(replaceSubmits()).toHaveLength(1);
    expect(replaceSubmits()[0][5]).toEqual({ kind: "file", rev: "r2" });
    expect(replaceSubmits()[0][3].blocks[0].raw).toBe("mine + theirs");
    expect(disk.rev).toBe("r3");
    expect(raw()).toBe("mine + theirs");
    expect(isConflicted("P") || isDirty("P")).toBe(false);
    // The written revision is the new baseline: the next edit saves on it.
    const resolved = version;
    setRaw("p1", "after");
    await flushAll();
    expect(submit.mock.calls.at(-1)![4]).toBe(resolved);
    expect(disk.dto.blocks[0].raw).toBe("after");
    expect(isConflicted("P")).toBe(false);
    dispose();
  });

  it("GH #1090: the open review follows newer typing and a second change on disk, without Apply", async () => {
    await conflictedDraft();
    // The review as the backend answers it: this draft against this file.
    vi.mocked(api.liveConflictDiff).mockImplementation(async (_path, draft) => ({ ...review(disk.rev), base_rev: draft.blocks[0].raw,
      rows: [{ id: "0", kind: "modified", mine: view(draft.blocks[0].raw), theirs: view(disk.dto.blocks[0].raw), children: [] }] }));
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    const shown = () => root.querySelector(".page-conflict-rows")!.textContent;
    expect(shown()).toContain("mine");
    expect(shown()).toContain("theirs");
    setRaw("p1", "newer typing");
    await vi.advanceTimersByTimeAsync(5_000);
    expect(shown()).toContain("newer typing");
    disk = { rev: "r9", dto: page("r9", "second change") };
    mail(0, false, { kind: "unchanged" });
    await tick();
    expect(shown()).toContain("second change");
    expect(shown()).toContain("newer typing");
    expect(raw()).toBe("newer typing");
    expect(replaceSubmits().filter((call) => call[5])).toEqual([]);
    dispose();
  });

  it.each([60, 2000])("GH #1090: a page of %i blocks in conflict is copied only for a review of it", async (count) => {
    const blocks = (first: string) => [block("p1", first), ...Array.from({ length: count - 1 }, (_, i) => block(`b${i}`, `line ${i}`))];
    resetStore();
    const other = { id: "pages/O.md", name: "O", title: "O", kind: "page" as const, pre_block: null, rev: "o1", blocks: [block("o1", "other")] };
    loadFeed([{ ...page("r1", "first"), blocks: blocks("first") }, other] as never);
    host = await bindTestHost();
    vi.mocked(api.pageOpen).mockImplementation(async (_session, id, { name }) => {
      const at = name === "O" ? other.id : PATH;
      const held: MailPage = name === "O" ? { version: 1, conflict: false, risk: false, disk: { kind: "file", rev: "o1" }, text: { kind: "unchanged" } }
        : { version, conflict, risk: false, disk: { kind: "file", rev: disk.rev }, text: { kind: "page", dto: { ...structuredClone(disk.dto), blocks: blocks("theirs") } } };
      queueMicrotask(() => host.deliver({ key: at, page: held, answer: { id, version: 1, took: false, outcome: { kind: "applied" } }, notice: {} }));
      return { key: at, path: at, baselineEntry: true };
    });
    const submitP = submit.getMockImplementation()!;
    let otherVersion = 1;
    submit.mockImplementation(async (...call) => {
      if (call[2] === PATH) return submitP(...call);
      otherVersion += 1;
      const at = otherVersion;
      queueMicrotask(() => host.deliver({ key: other.id, answer: { id: call[1], version: at, took: true, outcome: { kind: "applied" } }, notice: {},
        page: { version: at, conflict: false, risk: false, disk: { kind: "file", rev: `o${at}` }, text: { kind: "unchanged", rev: `o${at}` } } }));
      return null;
    });
    await conflictedDraft();
    const copies = vi.spyOn(convert, "pageToDto");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <><ConflictBar /><ConflictQueueBadge /><PageConflictPanel name="P" path={PATH} />
      <ConflictOverview router={{} as unknown as PaneRouter} /></>, root);
    await tick();
    const reviews = () => vi.mocked(api.liveConflictDiff).mock.calls.length;
    const ofP = () => copies.mock.calls.filter(([name]) => name === "P").length;
    expect([reviews(), ofP()]).toEqual([1, 1]);
    const type = async (id: string) => {
      for (let i = 0; i < 30; i++) { setRaw(id, `typed ${i}`); await vi.advanceTimersByTimeAsync(100); }
      await vi.advanceTimersByTimeAsync(2_000);
    };
    await type("o1");
    expect(submit.mock.calls.filter((call) => call[2] === other.id).length).toBeGreaterThan(2);
    expect([reviews(), ofP()], "typing on another page").toEqual([1, 1]);
    const sent = submit.mock.calls.length;
    await type("p1");
    expect(reviews()).toBeGreaterThan(1);
    expect(reviews() - 1, "one review per input the host took").toBeLessThanOrEqual(submit.mock.calls.length - sent);
    expect(ofP(), "one copy per review").toBe(reviews());
    expect(isConflicted("P")).toBe(true);
    dispose();
  });

  describe("GH #1090: choices while the texts move on", () => {
    let texts: [string, string][];
    const labels = () => toasts().map((t) => t.message).filter((m) => /draft or the file changed/.test(m)).length;
    const pick = (root: HTMLElement, id: string, decision: string) =>
      (root.querySelector(`[data-row-id="${id}"] [data-decision="${decision}"]`) as HTMLButtonElement).click();
    const everywhere = (root: HTMLElement) => (root.querySelectorAll(".sync-merge-toolbar-actions button")[2] as HTMLButtonElement).click();
    // The file changes to the rows in `texts`; the host tells the window.
    const change = async (next: [string, string][]) => { texts = next; disk = { ...disk, rev: `d${nextRev++}` }; mail(0, false, { kind: "unchanged" }); await tick(); };
    async function reviewed(first: [string, string][]) {
      texts = first;
      await conflictedDraft();
      vi.mocked(api.liveConflictDiff).mockImplementation(async () => ({ ...review(disk.rev),
        rows: texts.map(([mine, theirs], i) => ({ id: String(i), kind: "modified", mine: view(mine), theirs: view(theirs), children: [] })) }));
      const merge = vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) => mergedPage(draft, "merged"));
      const mounted = mount(liveConflictForPage("P", PATH)!);
      await tick();
      setToasts([]);
      return { ...mounted, merge };
    }

    it("a choice stays with its row while others change, and Apply sends it", async () => {
      const { root, dispose, merge } = await reviewed([["a", "b"], ["c", "d"]]);
      pick(root, "0", "theirs");
      await change([["new", "row"], ["a", "b"], ["c", "other"]]);
      apply(root);
      await tick();
      expect(labels()).toBe(0);
      expect(merge.mock.calls.map((call) => call[4])).toEqual([{ 0: "both", 1: "theirs", 2: "both" }]);
      dispose();
    });

    it("a decided row that changed stops Apply once, with the message, and shows the new row", async () => {
      const { root, dispose, merge } = await reviewed([["a", "b"], ["c", "d"]]);
      pick(root, "0", "mine");
      await change([["a", "changed"], ["c", "d"]]);
      apply(root);
      await tick();
      expect([merge.mock.calls.length, labels()]).toEqual([0, 1]);
      expect(root.querySelector('[data-row-id="0"]')!.textContent).toContain("changed");
      apply(root);
      await tick();
      expect(merge.mock.calls.map((call) => call[4])).toEqual([{ 0: "both", 1: "both" }]);
      dispose();
    });

    it("a choice made again on the changed row is sent by the second press", async () => {
      const { root, dispose, merge } = await reviewed([["a", "b"]]);
      pick(root, "0", "mine");
      await change([["a", "changed"]]);
      pick(root, "0", "theirs");
      apply(root);
      await tick();
      expect([merge.mock.calls.length, labels()]).toEqual([0, 1]);
      apply(root);
      await tick();
      expect([labels(), merge.mock.calls[0][4]]).toEqual([1, { 0: "theirs" }]);
      dispose();
    });

    it("after a side was kept everywhere, a new row shows and sends its own default", async () => {
      const { root, dispose, merge } = await reviewed([["a", "b"]]);
      everywhere(root);
      await change([["a", "b"], ["new", "row"]]);
      expect(root.querySelector('[data-row-id="1"] .active')!.getAttribute("data-decision")).toBe("both");
      apply(root);
      await tick();
      expect([merge.mock.calls[0]?.[4], labels()]).toEqual([{ 0: "mine", 1: "both" }, 0]);
      dispose();
    });

    it("an unfolded row stays unfolded when it is drawn again, also with other text", async () => {
      const { root, dispose } = await reviewed([["a", "b"], ["c\nmore", "d"]]);
      const open = () => [...root.querySelectorAll('[aria-expanded="true"]')].map((el) => el.closest("[data-row-id]")!.getAttribute("data-row-id"));
      (root.querySelector('[data-row-id="1"] .sync-merge-expand') as HTMLButtonElement).click();
      expect(open()).toEqual(["1"]);
      await change([["new", "row"], ["a", "b"], ["c\nmore", "d"]]);
      expect(open()).toEqual(["2"]);
      await change([["new", "row"], ["a", "b"], ["c\nmore still", "d"]]);
      expect(open()).toEqual(["2"]);
      dispose();
    });

    it("Apply answers while a newer comparison is still being read", async () => {
      const { root, dispose, merge } = await reviewed([["a", "b"]]);
      vi.mocked(api.liveConflictDiff).mockImplementation(() => new Promise(() => {}));
      setRaw("p1", "typed on");
      await vi.advanceTimersByTimeAsync(5_000);
      apply(root);
      await tick();
      expect([merge.mock.calls.length, labels()]).toEqual([0, 1]);
      dispose();
    });
  });

  describe("GH #1090: only a choice the user made is carried, and a lost one is owed a look", () => {
    type Block = { mine: string | null; file: string | null; suggestion?: DiffRow["suggestion"]; merged?: string };
    const said = () => toasts().filter((t) => /draft or the file changed/.test(t.message)).length;
    const rowOf = ({ mine, file, suggestion, merged }: Block, i: number): DiffRow => ({ id: String(i), children: [],
      kind: mine === file ? "unchanged" : mine === null ? "removed" : file === null ? "added" : "modified",
      mine: mine === null ? null : view(mine), theirs: file === null ? null : view(file),
      ...(suggestion && mine !== file ? { suggestion } : {}), ...(merged ? { merged: { text: merged, source: "computed" as const } } : {}) });
    /** The box over `blocks`, which the test moves on: `type` for the user, `write` for another
     *  program. The merge always answers "conflict", so every send is recorded and the box stays. */
    async function board(blocks: Block[], pre: [string | null, string | null] = [null, null]) {
      await conflictedDraft();
      const now = { blocks, pre };
      vi.mocked(api.liveConflictDiff).mockImplementation(async () => ({ ...review(disk.rev), rows: now.blocks.map(rowOf),
        mine_pre: now.pre[0], theirs_pre: now.pre[1], pre_differs: now.pre[0] !== now.pre[1] }));
      const merge = vi.spyOn(api, "mergeLiveConflict").mockRejectedValue("conflict");
      const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
      await tick();
      setToasts([]);
      let typed = 0;
      const button = (at: string) => root.querySelector(at) as HTMLButtonElement | null;
      return {
        root, dispose, now,
        type: async (edit: () => void) => { edit(); setRaw("p1", `typed ${typed++}`); await vi.advanceTimersByTimeAsync(2_000); },
        write: async (edit: () => void) => { edit(); disk = { ...disk, rev: `d${nextRev++}` }; mail(0, false, { kind: "unchanged" }); await tick(); },
        pick: (id: number, decision: string) => button(`[data-row-id="${id}"] [data-decision="${decision}"]`)!.click(),
        everywhere: (at: number) => (root.querySelectorAll(".sync-merge-toolbar-actions button")[at] as HTMLButtonElement).click(),
        pickPre: (value: string) => {
          const select = root.querySelector(".page-conflict-preblock-choice") as HTMLSelectElement;
          select.value = value;
          select.dispatchEvent(new Event("change", { bubbles: true }));
        },
        shows: (id: number) => root.querySelector(`[data-row-id="${id}"] .sync-merge-seg.active`)?.getAttribute("data-decision") ?? null,
        /** One press of Apply: what it sent, or "told" when it said why not. */
        press: async (): Promise<{ rows: unknown; pre: unknown } | "told"> => {
          const [sent, before] = [merge.mock.calls.length, said()];
          setToasts([]);
          apply(root);
          await tick();
          if (merge.mock.calls.length > sent) return { rows: merge.mock.calls.at(-1)![4], pre: merge.mock.calls.at(-1)![5] };
          expect(said(), `Apply did nothing and said nothing (${before})`).toBe(1);
          return "told";
        },
      };
    }

    it("F1: a decided row that changes twice is still owed a look, and so are the page's properties", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d" }];
      const box = await board(blocks, ["x:: 1", "x:: 2"]);
      box.pick(0, "mine");
      await box.type(() => { blocks[0].mine = "a1"; });
      await box.type(() => { blocks[0].mine = "a2"; });
      expect(await box.press()).toBe("told");
      expect(await box.press()).toEqual({ rows: { 0: "both", 1: "both" }, pre: "union" });
      box.pickPre("mine");
      await box.write(() => { box.now.pre = ["x:: 1", "x:: 3"]; });
      await box.write(() => { box.now.pre = ["x:: 1", "x:: 4"]; });
      expect(await box.press()).toBe("told");
      expect(await box.press()).toMatchObject({ pre: "union" });
      box.dispose();
    });

    it("Apply says a choice was lost and leaves the box where it is", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d" }, { mine: "e", file: "f" }];
      const box = await board(blocks);
      box.pick(2, "mine");
      await box.type(() => { blocks[2].mine = "e1"; });
      const scrolled = vi.spyOn(HTMLElement.prototype, "scrollIntoView");
      vi.stubGlobal("CSS", { escape: (id: string) => id }); // jsdom has none; a browser does
      onTestFinished(() => void vi.unstubAllGlobals());
      expect(await box.press()).toBe("told");
      expect(scrolled).not.toHaveBeenCalled();
      expect(box.root.querySelector(".page-conflict-row-focus")).toBeNull();
      box.dispose();
    });

    it("F2: a choice never moves to another block with the same two texts", async () => {
      const blocks: Block[] = [{ mine: "x", file: null }, { mine: "x", file: null }, { mine: "c", file: "d" }];
      const box = await board(blocks);
      box.pick(0, "theirs");
      await box.write(() => { blocks[0].file = "x"; });
      expect(box.shows(1)).toBe("mine");
      expect(await box.press()).toBe("told");
      expect(await box.press()).toMatchObject({ rows: { 1: "mine", 2: "both" } });
      // One row decided, then a second one like it: neither keeps the choice.
      box.pick(2, "theirs");
      await box.write(() => { blocks.push({ mine: "c", file: "d" }); });
      expect([box.shows(2), box.shows(3)]).toEqual(["both", "both"]);
      expect(await box.press()).toBe("told");
      box.dispose();
    });

    it("F7: a suggestion the user never pressed is not carried over the new comparison's own", async () => {
      const blocks: Block[] = [{ mine: "child", file: null, suggestion: "theirs" }, { mine: "c", file: "d" }];
      const box = await board(blocks);
      expect(box.shows(0)).toBe("theirs");
      await box.type(() => { delete blocks[0].suggestion; });
      expect(box.shows(0)).toBe("mine");
      expect(await box.press()).toMatchObject({ rows: { 0: "mine", 1: "both" } });
      box.dispose();
    });

    it("F13: neither Apply all suggested nor a choice nor another reading settles a lost choice", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d", suggestion: "theirs" }];
      const box = await board(blocks);
      box.pick(0, "mine");
      await box.type(() => { blocks[0].mine = "a1"; });
      box.everywhere(0);
      box.pick(0, "theirs");
      box.pick(1, "mine");
      await box.write(() => {});
      expect(await box.press()).toBe("told");
      expect(await box.press()).toMatchObject({ rows: { 0: "theirs", 1: "mine" } });
      box.dispose();
    });

    it("Apply all suggested is a choice only for the rows that have a suggestion", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d", suggestion: "theirs" }];
      const box = await board(blocks);
      box.everywhere(0);
      await box.type(() => { blocks[0].mine = "a1"; });
      expect(await box.press()).toMatchObject({ rows: { 0: "both", 1: "theirs" } });
      await box.write(() => { delete blocks[1].suggestion; });
      expect(box.shows(1), "a pressed suggestion is the user's own choice").toBe("theirs");
      box.dispose();
    });

    it("F17: after Keep mine everywhere, typing in one row twice stops Apply", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d" }, { mine: "e", file: "f" }];
      const box = await board(blocks);
      box.everywhere(2);
      await box.type(() => { blocks[1].mine = "c1"; });
      await box.type(() => { blocks[1].mine = "c2"; });
      expect(await box.press()).toBe("told");
      expect(await box.press()).toMatchObject({ rows: { 0: "mine", 1: "both", 2: "mine" } });
      box.dispose();
    });

    it("a decided row whose sides are now equal owes nothing", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b" }, { mine: "c", file: "d" }];
      const box = await board(blocks, ["x:: 1", "x:: 2"]);
      box.pick(0, "mine");
      box.pick(1, "theirs");
      box.pickPre("theirs");
      await box.write(() => { blocks[0].file = "a"; box.now.pre = ["x:: 1", "x:: 1"]; });
      expect(await box.press()).toMatchObject({ rows: { 1: "theirs" } });
      box.dispose();
    });

    it("a chosen merge stands for the merged text the user saw", async () => {
      const blocks: Block[] = [{ mine: "a", file: "b", merged: "ab" }, { mine: "c", file: "d" }];
      const box = await board(blocks);
      box.pick(0, "merged");
      await box.write(() => {});
      expect(box.shows(0)).toBe("merged");
      await box.write(() => { delete blocks[0].merged; });
      expect(box.shows(0)).toBe("both");
      expect(await box.press()).toBe("told");
      box.dispose();
    });

    // The oracle knows which block a row is, which the box cannot: a choice stands for its
    // block's two texts. When it no longer does, or a second row shows the same two, the next
    // press must be "told", never a send.
    it.each(Array.from({ length: 24 }, (_, i) => i + 1))("generated typing, writes, choices and presses, seed %i", async (seed) => {
      let state = seed * 2654435761 >>> 0;
      const pick = (n: number) => { state = (Math.imul(state, 1103515245) + 12345) >>> 0; return (state >>> 8) % n; };
      const text = () => ["p", "q", "r", "s", "t", null][pick(6)];
      const suggestion = () => ([undefined, undefined, "mine", "theirs"] as const)[pick(4)];
      const blocks: Block[] = Array.from({ length: 4 }, () => ({ mine: text() ?? "m", file: text(), suggestion: suggestion() }));
      blocks[0] = { mine: "p", file: "q" };
      const box = await board(blocks);
      const fallback = (b: Block) => rowOf(b, 0).suggestion ?? (b.mine !== null && b.file === null ? "mine" : b.mine === null ? "theirs" : "both");
      const standing = new Map<Block, { mine: string | null; file: string | null; decision: string; lost?: boolean }>();
      const differing = () => blocks.filter((b) => b.mine !== b.file);
      const decide = (b: Block, decision: string) => standing.set(b, { mine: b.mine, file: b.file, decision });
      let owed = false;
      const texts = (b: { mine: string | null; file: string | null }) => JSON.stringify([b.mine, b.file]);
      let last = blocks.map(texts);
      const readAgain = () => {
        const now = blocks.map(texts), alone = (all: string[], key: string) => all.filter((each) => each === key).length === 1;
        for (const [b, was] of standing) {
          if (b.mine === b.file) standing.delete(b);
          else if (texts(b) !== texts(was) || !alone(last, texts(b)) || !alone(now, texts(b))) was.lost = owed = true;
        }
        last = now;
      };
      for (let step = 0; step < 24; step++) {
        const action = pick(8), b = blocks[pick(blocks.length)];
        if (action < 2) await box.type(() => { b.mine = b.file === null ? text() ?? "z" : text(); b.suggestion = suggestion(); });
        else if (action < 4) await box.write(() => { b.file = b.mine === null ? text() ?? "z" : text(); b.suggestion = suggestion(); });
        else if (action < 6 && b.mine !== b.file) { const d = pick(2) ? "mine" : "theirs"; box.pick(blocks.indexOf(b), d); decide(b, d); }
        else if (action === 6 && differing().length) {
          const at = pick(3);
          box.everywhere(at === 1 ? 2 : at === 2 ? 3 : 0);
          for (const each of differing()) if (at) decide(each, at === 1 ? "mine" : "theirs"); else if (each.suggestion) decide(each, each.suggestion);
        }
        if (action < 4) readAgain();
        if (action !== 7 || !differing().length) continue;
        const answer = await box.press();
        if (answer === "told") {
          for (const [each, { lost }] of standing) if (lost) standing.delete(each);
          owed = false;
          continue;
        }
        expect(owed, `step ${step}: sent before the lost choice was shown`).toBe(false);
        expect(answer.rows, `step ${step}`).toEqual(Object.fromEntries(differing().map((each) =>
          [blocks.indexOf(each), standing.get(each)?.decision ?? fallback(each)])));
        readAgain();
      }
      if (differing().length) {
        const first = await box.press();
        expect(first === "told" ? await box.press() : first, "a second press always sends").not.toBe("told");
      }
      box.dispose();
    });
  });

  it.each(["bar", "box"])("GH #1090: Use disk version on the %s gives up the draft of the press, not what is typed after it", async (surface) => {
    await conflictedDraft();
    const discard = vi.spyOn(api, "pageDiscard").mockImplementation(async (_session, id) => {
      version += 1;
      conflict = false;
      queueMicrotask(() => host.deliver({ key: PATH, answer: { id, version, took: false, outcome: { kind: "applied" } }, notice: {},
        page: { version, conflict, risk: false, disk: { kind: "file", rev: disk.rev }, text: { kind: "page", dto: structuredClone(disk.dto) } } }));
      return null;
    });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => surface === "bar" ? <ConflictBar /> : <PageConflictPanel name="P" path={PATH} />, root);
    await tick();
    const useDisk = async () => { (root.querySelector('[data-choice="use-disk"]') as HTMLButtonElement).click(); await tick(); };
    // A save request is still waiting for its answer when the button is pressed.
    let release!: () => void;
    hold = (answer) => { release = answer; };
    setRaw("p1", "at the press");
    await vi.advanceTimersByTimeAsync(2_000);
    await useDisk();
    setRaw("p1", "typed after the press");
    hold = null;
    release();
    await vi.advanceTimersByTimeAsync(2_000);
    expect([raw(), isConflicted("P"), discard.mock.calls.length]).toEqual(["typed after the press", true, 0]);
    expect(toasts().some((t) => /changed meanwhile/.test(t.message))).toBe(true);
    await useDisk();
    expect([raw(), isConflicted("P")]).toEqual(["theirs", false]);
    dispose();
  });

  describe("GH #1090: both ways out in the box", () => {
    const button = (root: HTMLElement, choice: string) => root.querySelector(`[data-choice="${choice}"]`) as HTMLButtonElement;

    it("Keep mine sends the draft on the file shown; Use disk version drops it only on that press", async () => {
      await conflictedDraft();
      const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
      await tick();
      button(root, "keep-mine").click();
      await tick();
      expect(replaceSubmits().map((call) => [call[3].blocks[0].raw, call[5]])).toEqual([["mine", { kind: "file", rev: "r2" }]]);
      expect(isConflicted("P")).toBe(false);
      dispose();
    });

    it("a draft Tine refuses to write: the box says why, Keep mine says why, Use disk version works", async () => {
      await conflictedDraft();
      vi.mocked(api.liveConflictDiff).mockRejectedValue("not a page Tine writes");
      const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
      await tick();
      expect(root.textContent).toContain("not a page Tine writes");
      submit.mockResolvedValue({ reason: "read-only", message: "the reason" });
      button(root, "keep-mine").click();
      await tick();
      expect(toasts().some((t) => t.message.includes("the reason"))).toBe(true);
      expect(raw()).toBe("mine");
      const discard = vi.spyOn(api, "pageDiscard").mockImplementation(async (_session, id) => {
        version += 1;
        conflict = false;
        queueMicrotask(() => host.deliver({ key: PATH, answer: { id, version, took: false, outcome: { kind: "applied" } }, notice: {},
          page: { version, conflict, risk: false, disk: { kind: "file", rev: disk.rev }, text: { kind: "page", dto: structuredClone(disk.dto) } } }));
        return null;
      });
      expect(discard).not.toHaveBeenCalled();
      button(root, "use-disk").click();
      await tick();
      expect(raw()).toBe("theirs");
      expect(isConflicted("P")).toBe(false);
      dispose();
    });

    it("a file that changed again under Keep mine keeps both sides and says so", async () => {
      await conflictedDraft();
      const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
      await tick();
      disk = { rev: "r8", dto: page("r8", "newer still") };
      button(root, "keep-mine").click();
      await tick();
      expect([raw(), disk.dto.blocks[0].raw, isConflicted("P")]).toEqual(["mine", "newer still", true]);
      expect(toasts().some((t) => /changed meanwhile/.test(t.message))).toBe(true);
      dispose();
    });

    it("rows that show no difference are never called identical", async () => {
      await conflictedDraft();
      vi.mocked(api.liveConflictDiff).mockResolvedValue({ ...review("r2"), rows: [], blocks_identical: true });
      const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
      await tick();
      expect(root.textContent).toContain("at most blank lines or spaces");
      expect(root.textContent).not.toMatch(/identical|loses nothing/);
      expect(root.querySelectorAll("[data-choice]")).toHaveLength(2);
      dispose();
    });
  });

  it("a draft typed after the review needs a fresh review and is never replaced", async () => {
    await conflictedDraft();
    const merge = vi.spyOn(api, "mergeLiveConflict");
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    setRaw("p1", "mine, typed after the review");
    apply(root);
    await tick();
    expect(merge).not.toHaveBeenCalled();
    expect(replaceSubmits()).toEqual([]);
    expect(api.liveConflictDiff).toHaveBeenCalledTimes(2);
    expect(vi.mocked(api.liveConflictDiff).mock.calls[1][1].blocks[0].raw).toBe("mine, typed after the review");
    expect(raw()).toBe("mine, typed after the review");
    expect(toasts().some((t) => /draft or the file changed/.test(t.message))).toBe(true);
    dispose();
  });

  it("F2: a taken resolution whose publication meets a save backoff says it is still saving, not that the draft changed", async () => {
    await conflictedDraft();
    vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) => mergedPage(draft, "resolved"));
    // The host took the resolution; its save then failed and waits for its
    // backoff, so the bounded publication wait answers false.
    vi.spyOn(api, "pageWait").mockResolvedValue(false);
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    apply(root);
    await tick();
    expect(replaceSubmits()).toHaveLength(1);
    expect(raw()).toBe("resolved");
    expect(toasts().some((t) => /draft or the file changed/.test(t.message))).toBe(false);
    expect(toasts().some((t) => /not saved yet/.test(t.message))).toBe(true);
    dispose();
  });

  it("a newer disk write refuses the apply, writes nothing and refreshes the review", async () => {
    await conflictedDraft();
    vi.spyOn(api, "mergeLiveConflict").mockRejectedValue("conflict");
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    apply(root);
    await tick();
    expect(api.liveConflictDiff).toHaveBeenCalledTimes(2);
    expect(replaceSubmits()).toEqual([]);
    expect(disk.rev).toBe("r2");
    expect(raw()).toBe("mine");
    expect(isConflicted("P")).toBe(true);
    dispose();
  });

  it("edits typed while the merge was computed are kept and never replaced by it", async () => {
    await conflictedDraft();
    vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) => {
      setRaw("p1", "typed during the merge");
      return mergedPage(draft, "resolved");
    });
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    apply(root);
    await tick();
    expect(replaceSubmits()).toEqual([]);
    expect(raw()).toBe("typed during the merge");
    expect(conflictReason("P")).toMatchObject({ kind: "disk-changed", observedRev: "r2" });
    expect(toasts().some((t) => /draft or the file changed/.test(t.message))).toBe(true);
    dispose();
  });

  it("a merge that finishes after a graph switch writes nothing in the next graph", async () => {
    await conflictedDraft("graph A draft");
    let finish!: () => void;
    vi.spyOn(api, "mergeLiveConflict").mockImplementation((_p, draft) =>
      new Promise((resolve) => { finish = () => resolve(mergedPage(draft, "merged A")); }));
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    apply(root);
    await tick();
    expect(finish).toBeTypeOf("function");
    // Graph B has a page with the same name.
    resetStore();
    loadFeed([page("r1", "graph B")] as never);
    finish();
    await tick();
    expect(replaceSubmits()).toEqual([]);
    expect(raw()).toBe("graph B");
    expect(isConflicted("P")).toBe(false);
    dispose();
  });

  it("L10:63: a resolution answered after a switch never marks graph B conflicted", async () => {
    await conflictedDraft("graph A draft");
    vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) => mergedPage(draft, "merged A"));
    let release: (() => void) | null = null;
    hold = (answer) => { release = answer; };
    const read = vi.spyOn(api, "getPage");
    const { root, dispose } = mount(liveConflictForPage("P", PATH)!);
    await tick();
    apply(root);
    await tick();
    expect(replaceSubmits()).toHaveLength(1);
    expect(release).toBeTypeOf("function");
    resetStore();
    loadFeed([page("r2", "B disk")] as never);
    setRaw("p1", "B edit");
    release!();
    await tick();
    expect(raw()).toBe("B edit");
    expect(isConflicted("P"), "the old graph's answer cannot adopt graph B's page").toBe(false);
    expect(read).not.toHaveBeenCalled();
    dispose();
  });

  it("the sidebar badge counts an open live draft (master: one combined queue)", async () => {
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ConflictQueueBadge />, root);
    const badge = () => root.querySelector(".conflict-queue-badge")?.textContent ?? null;
    expect(badge()).toBeNull();
    await conflictedDraft("open draft");
    await tick();
    expect(badge()).toBe("1 conflict");
    dispose();
  });

  it("22a: the overview lists an open draft under Unsaved drafts, and opens the page to review", async () => {
    await conflictedDraft("open draft");
    expect(liveConflictObjects().map((c) => [c.page_name, c.live?.base_rev])).toEqual([["P", "r1"]]);
    const opened: unknown[] = [];
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <ConflictOverview router={{ openPageTarget: (t: unknown) => opened.push(t) } as unknown as PaneRouter} />, root);
    const group = root.querySelector('[aria-label="Unsaved drafts"]')!;
    expect(group.textContent).toContain("unsaved draft");
    (group.querySelector(".conflict-overview-open") as HTMLButtonElement).click();
    expect(opened).toEqual([{ name: "P", pageKind: "page", path: PATH }]);
    dispose();
  });

  it("GH #800: a page with a save conflict AND a sync copy resolves both, in order, losing no version", async () => {
    // The reporter's state: this window's draft was refused (the file changed on
    // disk) and a sync tool's conflict copy of the same page arrived as well.
    const COPY = "pages/P.sync-conflict-20261028-222343-ABCDEFG.md";
    const copy: ConflictObject = {
      id: `copy:${COPY}`, source: "sync-copy", page_name: "P", page_path: PATH, kind: "page",
      sides: [{ role: "mine", label: "This device", path: PATH }, { role: "theirs", label: "sync-conflict-20261028-222343-ABCDEFG", path: COPY }],
      block_conflicts: 1,
    };
    await conflictedDraft();
    setConflictInventory({ sync_conflicts: [{ path: COPY, base_name: "P", base_path: PATH, kind: "page", tag: "sync-conflict-20261028-222343-ABCDEFG", preview: "" }], vcs_markers: [], queue: [copy] });
    vi.spyOn(api, "conflictInventory").mockImplementation(() => new Promise(() => {}));
    vi.spyOn(api, "mergeLiveConflict").mockImplementation(async (_p, draft) => mergedPage(draft, "mine + theirs"));
    const copyDiff = vi.spyOn(api, "syncConflictDiff").mockImplementation(async () =>
      ({ base_rev: disk.rev, conflict_rev: "copy-rev", rows: [{ id: "0", kind: "modified", mine: view("mine + theirs"), theirs: view("copy"), children: [] }],
        mine_pre: null, theirs_pre: null, pre_differs: false, blocks_identical: false }));
    const fold = vi.spyOn(api, "resolveSyncConflict").mockResolvedValue();
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <PageConflictPanel name="P" path={PATH} />, root);
    await tick();
    const panel = () => root.querySelector(".page-conflict") as HTMLElement | null;
    // 1. The save conflict's review comes first, and says the copy comes next.
    expect(panel()?.dataset.source).toBe("live-save");
    expect(root.textContent).toContain("Another version of this page also arrived");
    apply(root);
    await tick();
    expect(disk.dto.blocks[0].raw).toBe("mine + theirs");
    expect(isConflicted("P")).toBe(false);
    // 2. Then the copy's comparison, against the page as just resolved; its
    //    Apply goes through the guarded fold instead of refusing.
    await tick();
    expect(panel()?.dataset.source).toBe("sync-copy");
    expect(copyDiff).toHaveBeenCalledWith(PATH, COPY);
    apply(root);
    await tick();
    expect(toasts().map((t) => t.message)).not.toContain("Resolve this page’s save conflict first with the choice in the red bar, then apply this resolution.");
    expect(fold).toHaveBeenCalledTimes(1);
    expect(fold.mock.calls[0].slice(0, 5)).toEqual([PATH, COPY, { "0": "both" }, disk.rev, "copy-rev"]);
    dispose();
    setConflictInventory({ sync_conflicts: [], vcs_markers: [], queue: [] });
  });
});
