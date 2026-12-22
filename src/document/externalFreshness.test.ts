// Family 10 (master 1229f32fb, Concord P5): a checkout-sized watcher batch is
// applied once, and "always ask" holds the one silent reload for the page's
// bar. Driven through the real entry points App wires to the native events.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { createEffect, createRoot } from "solid-js";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import type { GraphChange } from "../graphAnswers";
import { applyGraphChange, applyGraphChangesBulk, ensurePageLoaded, flushPage, installExternalChangeUiHandler, isConflicted, loadFeed, loadedPage, resetStore, setRaw } from "./index";
import { doc } from "./model";
import { flushChangeKeys, fullChangeKeyFlushCount, changed as changedKey } from "../changeKeys";
import { applyGraphAnswers } from "../graphAnswers";
import { ResultsTicket } from "./queryResultsEpoch";
import type { GraphAnswersChange } from "../graphAnswers";
import { setToasts, toasts } from "../toasts";
import { applyHeldExternalChange, dismissHeldExternalChange, heldExternalChangeFor, setConflictPolicyAlwaysAsk } from "../conflictPolicy";
import type { BlockDto, PageDto } from "../types";
import { STALE_VERSION } from "./host/protocol";
import { answerOpensFromDocument } from "./host/documentHost.test.support";
import { bindTestHost, mailPage, submittedPages, type TestHost } from "./host/wiring.test.support";

let serial = 0;
const block = (raw: string): BlockDto => ({ id: `xf-${++serial}`, raw, collapsed: false, children: [] });
const page = (name: string, raws: string[]): PageDto & { id: string; rev: string } => ({
  id: `pages/${name}.md`, name, title: name, kind: "page", pre_block: null, rev: `rev-${++serial}`, blocks: raws.map(block),
});
const raws = (name: string) => loadedPage(name)?.roots.map((id) => doc.byId[id].raw) ?? [];
const changed = (name: string, kind: "page" | "journal" = "page"): GraphChange => ({ name, kind, created: false, removed: false });

let disk: Record<string, PageDto & { id: string }>;
let reads: string[];
let feedRestarts: number;
let host: TestHost;
beforeAll(() => initParser());
beforeEach(async () => {
  serial = 0; resetStore(); setToasts([]); disk = {}; reads = []; feedRestarts = 0;
  host = await bindTestHost();
  answerOpensFromDocument(host);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => { reads.push(name); return (disk[name] ?? null) as never; });
  vi.spyOn(backend(), "setAppBool").mockResolvedValue(undefined);
  installExternalChangeUiHandler(() => ({
    pageOpen: (name) => name === "Open", journalsOpen: true, leaveRemovedPage: () => {}, restartJournalFeed: () => { feedRestarts++; },
  }));
});
afterEach(() => { setConflictPolicyAlwaysAsk(false); resetStore(); vi.restoreAllMocks(); });

/** `name` edited to `raw`: the host took the input, then saw the file change
 * under it and mailed the conflict (the host, not the window, detects it). */
async function editedThenConflicted(name: string, raw: string): Promise<void> {
  const admitted: Array<{ id: number; key: string }> = [];
  const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => { admitted.push({ id, key }); return null; });
  setRaw(loadedPage(name)!.roots[0], raw);
  void flushPage(name);
  await vi.waitFor(() => expect(admitted).toHaveLength(1));
  const { id, key } = admitted[0];
  host.deliver({ key, answer: { id, version: 50, took: true, outcome: { kind: "applied" } }, notice: { conflictReported: true },
    page: { version: 50, conflict: true, risk: false, disk: { kind: "file", rev: "theirs-rev" }, text: { kind: "unchanged" } } });
  expect(isConflicted(name)).toBe(true);
  submit.mockRestore();
}

describe("a checkout-sized batch (graph-changed-bulk)", () => {
  it("reads only loaded or shown pages, moves revisions once, restarts the feed once and says so once", async () => {
    loadFeed([page("Jan 1st, 2026", ["j"])]);
    ensurePageLoaded(page("Open", ["old open"]));
    ensurePageLoaded(page("Dirty", ["old dirty"]));
    await editedThenConflicted("Dirty", "mine");
    disk = { Open: page("Open", ["new open"]), Dirty: page("Dirty", ["theirs"]), "Jan 1st, 2026": page("Jan 1st, 2026", ["j2"]) };
    const changes = [changed("Open"), changed("Dirty"), changed("Jan 1st, 2026", "journal"), changed("Jan 2nd, 2026", "journal"),
      ...Array.from({ length: 36 }, (_, i) => changed(`Elsewhere ${i}`))];
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => (Object.values(disk).find((p) => p.id === path) ?? null) as never);
    const before = fullChangeKeyFlushCount();
    await applyGraphChangesBulk({ changes });
    expect(fullChangeKeyFlushCount()).toBe(before + 1);
    expect(reads.filter((name) => name.startsWith("Elsewhere"))).toEqual([]);
    expect(raws("Open")).toEqual(["new open"]);
    expect(raws("Dirty")).toEqual(["mine"]);
    expect(isConflicted("Dirty")).toBe(true);
    expect(feedRestarts).toBe(1);
    expect(toasts().map((t) => t.message)).toEqual(["40 pages updated externally · 1 conflict to review"]);
  });
});

// tine#644 follow-up F5. A window answers a change on a page it shows but no
// host holds with one read, and nothing here damps a repeat. So the bound is
// the store's: reading a page must not announce a change for it
// (`reading_a_contained_page_again_publishes_nothing`). With a store that does,
// each read starts the next one.
describe("a shown page no host holds", () => {
  it("a read retired by graph switch cannot restart the new graph's feed", async () => {
    let deliver!: (dto: PageDto) => void;
    vi.spyOn(backend(), "getPage").mockImplementationOnce(() => new Promise(resolve => { deliver = resolve as never; }));
    const request = applyGraphChange(changed("Open", "journal"));
    resetStore();
    deliver(page("Open", ["old graph text"]));
    await request;
    expect(loadedPage("Open")).toBeUndefined();
    expect(feedRestarts).toBe(0);
  });
  const readsFor = async (announcedByReads: number) => {
    reads = [];
    let left = announcedByReads;
    vi.spyOn(backend(), "getPage").mockImplementation(async (name) => {
      reads.push(name);
      if (left-- > 0) await applyGraphChange(changed("Open"));
      return page("Open", ["text"]) as never;
    });
    await applyGraphChange(changed("Open"));
    return reads.length;
  };

  it("takes one read per announced change", async () => {
    expect(await readsFor(0)).toBe(1);
    expect(await readsFor(5)).toBe(6);
  });
});

const queryAnswers = (rev: string, queryTo: string[] = [], name = "elsewhere"): GraphAnswersChange => ({ rev, inventoryChanged: false, blockRefCounts: {},
  summary: { rev, full: false, pages: [name], blocks: [], linksTo: [], textTo: [], tagsTo: [], tagTableTo: [],
    tagTableMembershipTo: [], refsTo: [], queryTo, props: {}, inventoryChanged: false } });

it.each(["publication-first", "reload-first"])("GH #907: %s deliveries do not turn duplicate precise evidence into full search invalidation", async (order) => {
  applyGraphAnswers(queryAnswers("1")); flushChangeKeys(true);
  const before = changedKey("query:search-tab");
  const publication = { changes: [], answers: { ...queryAnswers("2"), writerSession: host.session } };
  const reload = { ...changed("Elsewhere"), answers: queryAnswers("2") };
  if (order === "publication-first") {
    await applyGraphChangesBulk(publication); flushChangeKeys(true);
    await applyGraphChange(reload);
  } else {
    await applyGraphChange(reload);
    await applyGraphChangesBulk(publication);
  }
  expect(changedKey("query:search-tab")).toBe(before);
  // Legacy/missing evidence must still take the conservative fallback.
  await applyGraphChange(changed("Elsewhere"));
  expect(changedKey("query:search-tab")).not.toBe(before);
});

it("a watcher change releases still-staged relevant evidence only once", async () => {
  applyGraphAnswers(queryAnswers("1")); flushChangeKeys(true);
  const answers = queryAnswers("2", ["search-tab"]);
  const publication = { changes: [], answers: { ...answers, writerSession: host.session } };
  const before = changedKey("query:search-tab");
  await applyGraphChangesBulk(publication);
  expect(changedKey("query:search-tab")).toBe(before);
  await applyGraphChange({ ...changed("Elsewhere"), answers });
  expect(changedKey("query:search-tab")).not.toBe(before);
  const released = changedKey("query:search-tab");
  await applyGraphChange({ ...changed("Elsewhere"), answers });
  expect(changedKey("query:search-tab")).toBe(released);
});

it("GH #907: a continuous host publication stream releases a mounted reader on each relevant write", async () => {
  vi.useFakeTimers();
  applyGraphAnswers(queryAnswers("1")); flushChangeKeys(true);
  const reads = vi.fn();
  const dispose = createRoot(dispose => {
    createEffect(() => reads(changedKey("query:search-tab")));
    return dispose;
  });
  try {
    for (let rev = 2; rev <= 7; rev++) {
      const answers = { ...queryAnswers(String(rev), ["search-tab"]), writerSession: rev % 2 ? host.session + 1 : undefined };
      await applyGraphChangesBulk({ changes: [], answers });
      expect(reads).toHaveBeenCalledTimes(rev);
      await vi.advanceTimersByTimeAsync(150);
    }
    await applyGraphChangesBulk({ changes: [], answers: queryAnswers("8") });
    expect(reads).toHaveBeenCalledTimes(7);
  } finally { dispose(); vi.useRealTimers(); }
});

it("this window's save publication leaves its result ticket valid and its reader staged", async () => {
  vi.useFakeTimers();
  try {
    applyGraphAnswers(queryAnswers("1")); flushChangeKeys(true);
    ensurePageLoaded(page("Edited", ["before"]));
    const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
    vi.spyOn(backend(), "pageWait").mockImplementation(async (_session, needs) => needs.map(need => ({ ...need, path: need.key, rev: "saved" })));
    setRaw(loadedPage("Edited")!.roots[0], "after");
    const saving = flushPage("Edited");
    await vi.advanceTimersByTimeAsync(0);
    expect(submit).toHaveBeenCalledOnce();
    const [writerSession, id, key, , version] = submit.mock.calls[0];
    const before = changedKey("query:search-tab");
    const answers = { ...queryAnswers("2", ["search-tab"], "edited"), writerSession };
    const epoch = ResultsTicket.epoch();
    await applyGraphChangesBulk({ changes: [], answers });
    host.deliver({ key, page: null, answer: { id, version: version + 1, took: true, outcome: { kind: "applied" } } });
    expect(await saving).toBe(true);
    expect(changedKey("query:search-tab")).toBe(before);
    expect(ResultsTicket.epoch()).toBe(epoch);
    await vi.advanceTimersByTimeAsync(700);
    expect(changedKey("query:search-tab")).not.toBe(before);
    expect(ResultsTicket.epoch()).toBe(epoch);
  } finally { vi.useRealTimers(); }
});

describe("always ask", () => {
  it("holds the silent reload of a loaded clean page until Reload from disk", async () => {
    ensurePageLoaded(page("Open", ["old"]));
    disk = { Open: page("Open", ["new"]) };
    setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed("Open"));
    expect(raws("Open")).toEqual(["old"]);
    expect(heldExternalChangeFor("Open")).toBe(true);
    applyHeldExternalChange("Open");
    await vi.waitFor(() => expect(raws("Open")).toEqual(["new"]));
    expect(heldExternalChangeFor("Open")).toBe(false);
  });

  it("Keep mine writes nothing and a dirty page still takes the conflict path", async () => {
    ensurePageLoaded(page("Open", ["old"]));
    ensurePageLoaded(page("Dirty", ["old"]));
    await editedThenConflicted("Dirty", "mine");
    const save = vi.spyOn(backend(), "pageSubmit");
    disk = { Open: page("Open", ["new"]), Dirty: page("Dirty", ["theirs"]) };
    setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed("Open"));
    dismissHeldExternalChange("Open");
    expect(heldExternalChangeFor("Open")).toBe(false);
    expect(raws("Open")).toEqual(["old"]);
    await applyGraphChange(changed("Dirty"));
    expect(heldExternalChangeFor("Dirty")).toBe(false);
    expect(isConflicted("Dirty")).toBe(true);
    expect(raws("Dirty")).toEqual(["mine"]);
    expect(save).not.toHaveBeenCalled();
  });

  it("off by default: the clean page reloads silently", async () => {
    ensurePageLoaded(page("Open", ["old"]));
    disk = { Open: page("Open", ["new"]) };
    await applyGraphChange(changed("Open"));
    expect(raws("Open")).toEqual(["new"]);
    expect(heldExternalChangeFor("Open")).toBe(false);
  });
});

describe("Concord winner hydration (master ba80a151e9a2)", () => {
  /** Winner's file on disk, as the host reads it at Open: the hydrated content at the resolved revision. */
  function diskHolds(dto: PageDto & { id: string; rev: string }) {
    vi.spyOn(backend(), "pageOpen").mockImplementation(async (_session, id, request) => {
      const key = request.path ?? dto.id;
      queueMicrotask(() => host.deliver({ key, page: mailPage(7, dto), answer: { id, version: 7, took: false, outcome: { kind: "applied" } } }));
      return { key, path: key, baselineEntry: true };
    });
  }

  it("a same-content hydration adopts the newer disk revision, so the next edit is not a false conflict", async () => {
    loadFeed([page("Jan 1st, 2026", ["j"])]);
    ensurePageLoaded(page("Winner", ["winner content"]));
    const resolved = { ...page("Winner", ["winner content"]), rev: "resolved-winner-rev" };
    ensurePageLoaded(resolved);
    diskHolds(resolved);
    const save = vi.spyOn(backend(), "pageSubmit");
    setRaw(loadedPage("Winner")!.roots[0], "an ordinary edit");
    expect(await flushPage("Winner")).toBe(true);
    expect(submittedPages(save, "Winner").map((dto) => dto.blocks.map((b) => b.raw))).toEqual([["an ordinary edit"]]);
    // The Open granted the host's version from the hydrated baseline: the edit is not sent stale.
    expect(save.mock.calls[0][4]).not.toBe(STALE_VERSION);
    expect(isConflicted("Winner")).toBe(false);
  });

  it("without the hydration the same edit is sent stale (the property above is not vacuous)", async () => {
    loadFeed([page("Jan 1st, 2026", ["j"])]);
    ensurePageLoaded(page("Winner", ["winner content"]));
    diskHolds({ ...page("Winner", ["winner content"]), rev: "resolved-winner-rev" });
    const save = vi.spyOn(backend(), "pageSubmit");
    setRaw(loadedPage("Winner")!.roots[0], "an ordinary edit");
    await flushPage("Winner");
    expect(save.mock.calls[0][4]).toBe(STALE_VERSION);
  });
});
