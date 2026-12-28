// A result row acts on the block its key names, on the page it was read from, or on nothing.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createRoot } from "solid-js";
import { initParser } from "../text/parse";
import { authored } from "../names";
import { answerRead, ensurePageLoaded, liveWriteTarget, loadedPage, resetStore, resolveResultRow, setRaw, undo } from ".";
import { doc } from "./model";
import { installWindowText, reloadPage } from "./workingSet";
import { bindTestHost } from "./host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { toggleTaskAtSource } from "../render/SourceTaskCheckbox";
import { backend } from "../interface";
import { dslBlockHits } from "../query/blockHits";
import { createSearchResultRows } from "../query/searchResultRows";
import { resultRow } from "../query/queryResultIdentity";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import type { PageDto } from "../types";

beforeAll(initParser);
afterEach(() => { resetStore(); vi.useRealTimers(); vi.restoreAllMocks(); });
const path = "pages/Source.md", tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const block = (id: string, raw: string) => ({ id, raw, collapsed: false, children: [] });
const source = (rev: string, blocks = [block("a", "TODO alpha"), block("b", "TODO beta")], name = "Source"): PageDto & { id: string } =>
  ({ id: `pages/${name}.md`, name, title: name, kind: "page", format: "md", pre_block: null, blocks, rev, read_only: false, guide: false });
/** The rows the query workspace shows when the host answers with `blocks` now. */
async function rows(...blocks: ReturnType<typeof block>[]) {
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "1", answer: blockRunResult([{ page: "Source", kind: "page", path, blocks }]) });
  const { answer } = await answerRead(() => backend().queryRun({} as never, {}));
  const hits = createRoot(() => createSearchResultRows(() => answer.anchor === "block" ? dslBlockHits(answer.groups, "workspace") : [], () => "q"));
  return hits().map(hit => { if (hit.entity !== "block") throw new Error("a page"); return resultRow(hit, hit.block); });
}
const row = async (id = "b", raw = "TODO beta") => (await rows(block(id, raw)))[0];
const evict = () => { for (let i = 0; i < 81; i++) ensurePageLoaded(source("other", [], `Other${i}`)); expect(loadedPage("Source")).toBeUndefined(); };

/** The window bound to a host that keeps the keys of each save. */
async function bound(delay = 0) {
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  let disk = source("s0"), saves = 0;
  ensurePageLoaded(disk);
  const host = await bindTestHost();
  installDiskHost({ ...host, deliver(mail) { setTimeout(() => host.deliver(mail), delay); } },
    { read: () => disk, write(_key, dto) { const rev = `s${++saves}`; disk = { ...disk, ...dto, rev }; return rev; } });
  return { saves: () => saves, disk: () => disk };
}

it("a row acts across own saves and undo", async () => {
  const { saves } = await bound(), beta = await row();
  setRaw("a", "TODO alpha changed"); await tick(800);
  expect(saves()).toBe(1);
  expect(resolveResultRow(beta, "block")?.id).toBe("b");
  undo(); await tick(800);
  expect(saves()).toBe(2);
  expect(resolveResultRow(beta, "block")?.id).toBe("b");
  expect(resolveResultRow(await row("never"), "block")).toBeNull();
});

it("a row acts while an own save is under way", async () => {
  const { saves } = await bound(50), beta = await row();
  setRaw("a", "TODO alpha changed");
  while (!saves()) await tick(10);
  const click = toggleTaskAtSource({ uuid: authored(beta.dto).external, page: "Source", pageKind: "page", path }, false, beta);
  await tick(60);
  expect(await click).toBe("toggled");
  expect(doc.byId.b.raw).toContain("DONE beta");
});

it("a page that left memory answers for its blocks when it is back, and for no other", async () => {
  const { disk } = await bound(), alpha = await row("a", "TODO alpha"), beta = await row();
  setRaw("a", "TODO alpha changed"); await tick(800);
  evict(); ensurePageLoaded(disk());
  expect(resolveResultRow(beta, "block")?.id).toBe("b");
  evict();
  expect(resolveResultRow(beta, "block")).toBeNull();
  ensurePageLoaded(source("outside", [block("c", "TODO new"), block("a", "TODO alpha")]));
  expect(resolveResultRow(beta, "block")).toBeNull();
  expect(resolveResultRow(alpha, "block")?.raw).toBe("TODO alpha");
});

it("equal bytes under other keys replace the page: its new rows act, its old ones do not", async () => {
  ensurePageLoaded(source("s0"));
  const old = await row();
  reloadPage(source("s0", [block("c", "TODO alpha"), block("d", "TODO beta")]));
  expect(resolveResultRow(await row("d"), "block")?.raw).toBe("TODO beta");
  expect(resolveResultRow(old, "block")).toBeNull();
});

it("a block that went, with an equal one back under its old key, is not the one a command waited on", () => {
  ensurePageLoaded(source("s0"));
  const late = liveWriteTarget("b", "block");
  reloadPage(source("s1", [block("a", "TODO alpha")]));
  reloadPage(source("s2"));
  expect(doc.byId.b.raw).toBe("TODO beta");
  expect(late()).toBeNull();
});

it("a text this window made keeps its rows", async () => {
  ensurePageLoaded(source("s0"));
  const beta = await row();
  installWindowText("Source", source("s0", [block("a", "TODO other"), block("b", "TODO beta")]));
  expect(resolveResultRow(beta, "block")?.raw).toBe("TODO beta");
});

it("a page with unsaved text keeps its rows while its file changes outside", async () => {
  await bound();
  const beta = await row();
  setRaw("a", "TODO typed");
  ensurePageLoaded(source("outside", [block("c", "TODO new"), block("a", "TODO alpha")]));
  expect(resolveResultRow(beta, "block")?.raw).toBe("TODO beta");
  expect(resolveResultRow(await row("c", "TODO new"), "block")).toBeNull();
});

it.each([{ page: "Other" }, { path: "pages/other/Source.md" }, { kind: "journal" as const }, { detached: true as const }])("a row of another page answers nothing: %j", async (other) => {
  ensurePageLoaded(source("s0"));
  expect(resolveResultRow({ ...await row(), ...other }, "block")).toBeNull();
});
