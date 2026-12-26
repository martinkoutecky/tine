import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { bindingOwner } from "../owned";
import { doc, loadedPage } from "./model";
import { admitRead } from "./readAdmission";
import { ensurePageLoaded, loadFeed, loadSingle, resetStore, installPageContent } from "./workingSet";
import { baseRevFor } from "./host/wiring";
import type { PageDto } from "../types";
import { flushPage, hostHolds } from "./host/wiring";
import { setRaw } from "./edits/blocks";
import { aMinute, bindTestHost, movableTime } from "./host/wiring.test.support";
import { answerOpensFromDocument } from "./host/documentHost.test.support";
import { invalidatePageRead } from "./readAdmission";
import { forgetPage } from "./workingSet";
import { pageIdentityKey } from "../pageIdentity";
import { applyGraphChangesBulk } from "./external";

beforeAll(() => initParser());
afterEach(() => { resetStore(); vi.restoreAllMocks(); vi.useRealTimers(); });
const page = (text: string): PageDto & { id: string } => ({ name: "Fresh", title: "Fresh", kind: "page", id: "pages/Fresh.md",
  rev: text, pre_block: null, blocks: [{ id: "fresh-block", raw: text, collapsed: false, children: [] }] });
const shown = () => loadedPage("Fresh")?.roots.map(id => doc.byId[id].raw);
const loaders = {
  satellite: (dto: PageDto) => ensurePageLoaded(dto),
  single: (dto: PageDto) => loadSingle(dto),
  feed: (dto: PageDto) => loadFeed([dto]),
  retained: (dto: PageDto) => loadFeed([dto], { preserveExisting: true }),
};

function asynchronousInstallationIsRejected() {
  // @ts-expect-error admission and installation must share one synchronous turn
  return admitRead(bindingOwner(), async () => page("A"), dto => [dto.name], async dto => ensurePageLoaded(dto));
}
void asynchronousInstallationIsRejected;

for (const [name, load] of Object.entries(loaders)) it(`${name}: a delayed A read cannot replace saved B after release`, async () => {
  movableTime();
  ensurePageLoaded(page("A"));
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  let deliver!: (dto: PageDto) => void;
  const read = vi.fn<() => Promise<PageDto>>()
    .mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }))
    .mockResolvedValue(page("B"));
  const request = admitRead(bindingOwner(), read, dto => [dto.name], load);
  setRaw("fresh-block", "B", { timetracking: false });
  expect(await flushPage("Fresh")).toBe(true);
  await aMinute();
  await vi.waitFor(() => expect(hostHolds("Fresh")).toBe(false));
  deliver(page("A"));
  await request;
  expect(shown()).toEqual(["B"]);
  expect(baseRevFor("Fresh")).toBe("B");
  expect(read).toHaveBeenCalledTimes(2);
});

it("custody invalidates a delayed read before publication is proved", async () => {
  ensurePageLoaded(page("A"));
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
  let publish!: (published: boolean) => void;
  const wait = vi.spyOn(backend(), "pageWait").mockReturnValue(new Promise(resolve => {
    publish = published => resolve(published ? [{ key: "pages/Fresh.md", path: "pages/Fresh.md", version: 4, rev: "B" }] : false);
  }));
  setRaw("fresh-block", "B", { timetracking: false });
  const flushed = flushPage("Fresh");
  await vi.waitFor(() => expect(submit).toHaveBeenCalledOnce());
  let deliver!: (dto: PageDto) => void;
  const read = vi.fn<() => Promise<PageDto>>()
    .mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }))
    .mockResolvedValue(page("B"));
  const request = admitRead(bindingOwner(), read, dto => [dto.name], dto => dto.rev);
  host.deliver({ key: "pages/Fresh.md",
    answer: { id: submit.mock.calls[0][1], version: 4, took: true, outcome: { kind: "applied" } },
    page: { version: 4, conflict: false, risk: false, disk: { kind: "file", rev: "A" },
      text: { kind: "unchanged", rev: "B" } } });
  await vi.waitFor(() => expect(wait).toHaveBeenCalled());
  deliver(page("A"));
  expect(await request).toEqual({ kind: "current", value: "B" });
  expect(read).toHaveBeenCalledTimes(2);
  expect(baseRevFor("Fresh")).toBe("A");
  publish(true);
  expect(await flushed).toBe(true);
  expect(baseRevFor("Fresh")).toBe("B");
});

for (const invalidations of [0, 1, 2, 5, 20]) it(`${invalidations} relevant invalidations cost at most one read each and then admit newest text`, async () => {
  ensurePageLoaded(page("B"));
  const read = vi.fn(async () => {
    if (read.mock.calls.length <= invalidations) { invalidatePageRead("Fresh"); return page("A"); }
    return page("newest");
  });
  const install = vi.fn(ensurePageLoaded);
  expect(await admitRead(bindingOwner(), read, dto => [dto.name], install)).toEqual({ kind: "current", value: null });
  expect(shown()).toEqual(["newest"]);
  expect(read).toHaveBeenCalledTimes(invalidations + 1);
  expect(install).toHaveBeenCalledOnce();
});

it("coalesces multiple relevant invalidations during one read", async () => {
  const read = vi.fn(async () => {
    if (read.mock.calls.length === 1) for (let i = 0; i < 10; i++) invalidatePageRead("Fresh");
    return page("newest");
  });
  await admitRead(bindingOwner(), read, dto => [dto.name], ensurePageLoaded);
  expect(shown()).toEqual(["newest"]);
  expect(read).toHaveBeenCalledTimes(2);
});

it("stops invalidation-driven retries when the surface retires", async () => {
  ensurePageLoaded(page("B"));
  let live = true;
  const read = vi.fn(async () => {
    invalidatePageRead("Fresh");
    if (read.mock.calls.length === 2) live = false;
    return page("A");
  });
  expect(await admitRead(bindingOwner(() => live), read, dto => [dto.name], ensurePageLoaded)).toEqual({ kind: "stale" });
  expect(shown()).toEqual(["B"]);
  expect(read).toHaveBeenCalledTimes(2);
});

it("propagates an actual read error after an invalidation", async () => {
  const error = new Error("synthetic disk failure");
  const read = vi.fn(async () => {
    if (read.mock.calls.length === 1) { invalidatePageRead("Fresh"); return page("A"); }
    throw error;
  });
  await expect(admitRead(bindingOwner(), read, dto => [dto.name], ensurePageLoaded)).rejects.toBe(error);
  expect(read).toHaveBeenCalledTimes(2);
});

it("does not reread or install after the surface retires", async () => {
  ensurePageLoaded(page("A"));
  let live = true;
  const read = vi.fn(async () => { live = false; return page("B"); });
  expect(await admitRead(bindingOwner(() => live), read, dto => [dto.name], ensurePageLoaded)).toEqual({ kind: "stale" });
  expect(shown()).toEqual(["A"]);
  expect(read).toHaveBeenCalledOnce();
});

it("rechecks at a queued commit and after retirement of a loaded page", async () => {
  ensurePageLoaded(page("A"));
  let commit!: () => void;
  const read = vi.fn(async () => page("B"));
  let queued = 0;
  const result = admitRead(bindingOwner(), read, dto => [dto.name], ensurePageLoaded, run => {
    if (queued++) return Promise.resolve(run());
    return new Promise(resolve => { commit = () => resolve(run()); });
  });
  await vi.waitFor(() => expect(commit).toBeDefined());
  forgetPage("Fresh");
  commit();
  await result;
  expect(shown()).toEqual(["B"]);
  expect(read).toHaveBeenCalledTimes(2);
});

it("an unrelated page publication does not cause an extra read", async () => {
  const read = vi.fn(async () => { invalidatePageRead("Elsewhere"); return page("A"); });
  await admitRead(bindingOwner(), read, dto => [dto.name], ensurePageLoaded);
  expect(shown()).toEqual(["A"]);
  expect(read).toHaveBeenCalledOnce();
});

it("admits an external return from A to B to A without ordering content hashes", async () => {
  ensurePageLoaded(page("A"));
  installPageContent("Fresh", page("B"));
  await admitRead(bindingOwner(), async () => page("A"), dto => [dto.name], ensurePageLoaded);
  expect(shown()).toEqual(["A"]);
  expect(baseRevFor("Fresh")).toBe("A");
});

it("uses a publication's native key without normalizing its boundary slashes again", async () => {
  const name = "//Fresh//";
  let deliver!: (dto: PageDto) => void;
  const read = vi.fn<() => Promise<PageDto>>()
    .mockImplementationOnce(() => new Promise(resolve => { deliver = resolve; }))
    .mockResolvedValue({ ...page("B"), name });
  const request = admitRead(bindingOwner(), read, dto => [dto.name], ensurePageLoaded);
  await applyGraphChangesBulk({ changes: [], answers: { rev: "4001", inventoryChanged: false, blockRefCounts: {},
    summary: { rev: "4001", pages: [pageIdentityKey(name)], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full: false } } });
  deliver({ ...page("A"), name });
  await request;
  expect(doc.byId[loadedPage(name)!.roots[0]].raw).toBe("B");
  expect(read).toHaveBeenCalledTimes(2);
});
