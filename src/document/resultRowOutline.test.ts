import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { authored } from "../names";
import { applyGraphChange, ensurePageLoaded, loadedPage, resetStore, resolveResultRow, setRaw, undo } from ".";
import { doc } from "./model";
import { outlineKnown, recordOutline } from "./instance";
import { installWindowText, reloadPage } from "./workingSet";
import { bindTestHost } from "./host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { toggleTaskAtSource } from "../render/SourceTaskCheckbox";
import { createQuerySubscription } from "../query/querySubscription";
import { referenceRevision } from "../references/referenceKeys";
import { bumpGraphEpoch } from "../graphSession";
import { flushChangeKeys } from "../changeKeys";
import { applyChangeSummary } from "../changeSummary";
import type { PageDto } from "../types";

beforeAll(initParser);
afterEach(() => { resetStore(); vi.useRealTimers(); vi.restoreAllMocks(); });
const path = "pages/Source.md", tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const block = (id: string, raw: string) => ({ id, raw, collapsed: false, children: [] });
const source = (stamp: string, blocks = [block("a", "TODO alpha"), block("b", "TODO beta")], name = "Source"): PageDto & { id: string } =>
  ({ id: `pages/${name}.md`, name, title: name, kind: "page", format: "md", pre_block: null, blocks, rev: stamp, stamp, read_only: false, guide: false });
const row = (stamp: string, id = "b", raw = "TODO beta") => ({ id, page: "Source", kind: "page" as const, path, stamp, dto: block(id, raw) });
const evict = () => { for (let i = 0; i < 81; i++) ensurePageLoaded(source("other", [], `Other${i}`)); expect(loadedPage("Source")).toBeUndefined(); };

/** The window bound to a host that keeps keys and stamps each save s1, s2, ... */
async function bound(delay = 0) {
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  let disk = source("s0"), saves = 0;
  ensurePageLoaded(disk);
  const host = await bindTestHost();
  installDiskHost({ ...host, deliver(mail) {
    const text = mail.page?.text;
    setTimeout(() => host.deliver(mail.answer?.took && text?.kind === "unchanged"
      ? { ...mail, page: { ...mail.page!, text: { ...text, stamp: disk.stamp } } } : mail), delay);
  } }, { read: () => disk, write(_key, dto) { const at = `s${++saves}`; disk = { ...disk, ...dto, rev: at, stamp: at }; return at; } });
  return { saves: () => saves, disk: () => disk };
}

it("rows read before and after an own save act, across undo", async () => {
  const { saves } = await bound();
  setRaw("a", "TODO alpha changed"); await tick(800);
  expect(saves()).toBe(1);
  for (const stamp of ["s0", "s1"]) expect(resolveResultRow(row(stamp))?.id).toBe("b");
  undo(); await tick(800);
  expect(saves()).toBe(2);
  for (const stamp of ["s0", "s1", "s2"]) expect(resolveResultRow(row(stamp))?.id).toBe("b");
  expect(resolveResultRow(row("never"))).toBeNull();
});

it("a row that shows an own save before the host's reply waits for it", async () => {
  const { saves } = await bound(50);
  setRaw("a", "TODO alpha changed");
  while (!saves()) await tick(10);
  expect(resolveResultRow(row("s1"))).toBeNull();
  const click = toggleTaskAtSource({ uuid: authored(row("s1").dto).external, page: "Source", pageKind: "page", path }, false, row("s1"));
  await tick(60);
  expect(await click).toBe("toggled");
  expect(doc.byId.b.raw).toContain("DONE beta");
});

it("an evicted page continues its own saves, and nothing else", async () => {
  const { disk } = await bound();
  setRaw("a", "TODO alpha changed"); await tick(800);
  evict(); ensurePageLoaded(disk());
  expect(resolveResultRow(row("s0"))?.id).toBe("b");
  evict(); ensurePageLoaded(source("outside", [block("a", "TODO new"), block("b", "TODO alpha")]));
  expect(resolveResultRow(row("s0"))).toBeNull();
  expect(resolveResultRow(row("s1"))).toBeNull();
});

it("an evicted page keeps its newest 16 outlines, whatever it saved", () => {
  ensurePageLoaded(source("s0"));
  for (let i = 1; i <= 1000; i++) recordOutline("Source", `s${i}`, true);
  evict();
  const known = Array.from({ length: 1001 }, (_, i) => `s${i}`).filter(stamp => outlineKnown("Source", stamp));
  expect(known).toHaveLength(16);
  expect(known[0]).toBe("s985");
});

it("reloading the last recorded outline walks no save history", () => {
  recordOutline("Source", "s0", false);
  for (let i = 1; i <= 1000; i++) recordOutline("Source", `s${i}`, true);
  const walks = vi.spyOn(Set.prototype, Symbol.iterator);
  recordOutline("Source", "s1000", false);
  expect(walks).not.toHaveBeenCalled();
  expect(outlineKnown("Source", "s0")).toBe(true);
  recordOutline("Source", "s999", false); // known, but not the last: an outside text
  expect(outlineKnown("Source", "s0")).toBe(false);
});

it("a page keeps its newest 4,096 outlines, and one an undo came back to counts as new", () => {
  recordOutline("Source", "s0", false);
  const save = (from: number, to: number) => { for (let i = from; i <= to; i++) recordOutline("Source", `s${i}`, true); };
  save(1, 4000);
  recordOutline("Source", "s1", true);
  save(4001, 8000);
  const known = Array.from({ length: 8001 }, (_, i) => `s${i}`).filter(stamp => outlineKnown("Source", stamp));
  expect(known).toHaveLength(4096);
  expect(known.slice(0, 2)).toEqual(["s1", "s3906"]);
  expect(known.at(-1)).toBe("s8000");
});

it("a block edited through 5,000 outside texts keeps the newest 4,096 outlines, each written once; an eviction keeps 16", () => {
  ensurePageLoaded(source("s0"));
  const writes = [vi.spyOn(Set.prototype, "add"), vi.spyOn(Map.prototype, "set")];
  for (let i = 1; i <= 5000; i++) recordOutline("Source", `s${i}`, false, ["b"]);
  expect(writes.reduce((sum, { mock }) => sum + mock.calls.length, 0)).toBeLessThan(5000 * 8);
  writes.forEach(spy => spy.mockRestore());
  const known = (key: string) => Array.from({ length: 5001 }, (_, i) => `s${i}`).filter(stamp => outlineKnown("Source", stamp, key));
  expect(known("b")).toHaveLength(4097); // and the one shown
  expect(known("a")).toEqual(["s5000"]);
  evict();
  expect(known("b")).toHaveLength(17);
});

it("a block names only the outlines since its editor opened on it", () => {
  ensurePageLoaded(source("s0"));
  recordOutline("Source", "s1", false);
  recordOutline("Source", "s2", false, ["b"]);
  recordOutline("Source", "s3", false, ["b", "a"]);
  const known = (key: string) => ["s0", "s1", "s2", "s3"].filter(stamp => outlineKnown("Source", stamp, key));
  expect(known("b")).toEqual(["s1", "s2", "s3"]);
  expect(known("a")).toEqual(["s2", "s3"]);
  recordOutline("Source", "s4", false, ["a"]);
  expect(["s1", "s2", "s3", "s4"].filter(stamp => outlineKnown("Source", stamp, "b"))).toEqual(["s4"]);
});

it("equal bytes under other keys replace the page: its new rows act, its old ones do not", () => {
  ensurePageLoaded(source("s0"));
  ensurePageLoaded({ ...source("s0", [block("c", "TODO alpha"), block("d", "TODO beta")]), stamp: "rekeyed" });
  expect(resolveResultRow(row("rekeyed", "d"))?.raw).toBe("TODO beta");
  expect(resolveResultRow(row("s0"))).toBeNull();
});

it("an outside text without a stamp retires every older row; one this window made retires none", () => {
  ensurePageLoaded(source("s0"));
  installWindowText("Source", { ...source("s0", [block("a", "TODO other"), block("b", "TODO beta")]), stamp: undefined });
  expect(resolveResultRow(row("s0"))?.raw).toBe("TODO beta");
  reloadPage({ ...source("outside", [block("a", "TODO new"), block("b", "TODO alpha")]), stamp: undefined });
  expect(resolveResultRow(row("s0"))).toBeNull();
});

it("a page with unsaved text keeps its rows while its file changes outside", async () => {
  await bound();
  setRaw("a", "TODO typed");
  ensurePageLoaded(source("outside", [block("a", "TODO new"), block("b", "TODO alpha")]));
  expect(doc.byId.b.raw).toBe("TODO beta");
  expect(resolveResultRow(row("s0"))?.raw).toBe("TODO beta");
  expect(resolveResultRow(row("outside", "b", "TODO alpha"))).toBeNull();
});

it.each([true, false])("an outside edit elsewhere on a shown page rereads its answers (loaded: %s)", async loaded => {
  vi.spyOn(backend(), "getPage").mockResolvedValue(source("s1"));
  const host = backend(), register = host.registerQuerySubscription;
  host.registerQuerySubscription = async () => ({ mode: "narrow", rev: "1" });
  bumpGraphEpoch(); if (loaded) ensurePageLoaded(source("s0"));
  await createRoot(async dispose => {
    const none = { blocks: [], linksTo: [], textTo: [], tagsTo: [], tagTableTo: [], tagTableMembershipTo: [], refsTo: [], queryTo: [], props: {}, inventoryChanged: false, full: false };
    applyChangeSummary({ rev: "1", pages: [], ...none }); flushChangeKeys(true);
    const query = createQuerySubscription(() => ({ kind: "full" }), undefined, undefined, () => [{ page: "Source" }]);
    const other = createQuerySubscription(() => ({ kind: "full" }), undefined, undefined, () => [{ page: "Elsewhere" }]);
    const links = referenceRevision(() => "links:hub"); links.remember([{ page: "Source", kind: "page", blocks: [] }]);
    await Promise.resolve(); await Promise.resolve();
    const before = [query.due(), links.due(), other.due()];
    await applyGraphChange({ name: "Source", kind: "page", path, created: false, removed: false, answers: { rev: "2", summary: { rev: "2", pages: ["source"], ...none } } } as never);
    expect(query.due()).toBeGreaterThan(before[0]);
    expect(links.due()).toBeGreaterThan(before[1]);
    expect(other.due()).toBe(before[2]); // an answer without the page stays
    dispose();
  }).finally(() => { host.registerQuerySubscription = register; });
});
