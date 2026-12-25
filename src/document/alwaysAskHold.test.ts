// "Always ask before applying an external change" (conflictPolicy.ts): every
// path that would replace a loaded page's shown text with the file's new text
// (a watcher event, a host push or its replay, the host's answer to an Open or
// Submit, a navigation, sidebar or feed load) asks one function, and with the
// setting off each path behaves as before. Driven through the wired page host
// (the test plays the native host) and the working set's loads, on one page of
// the demo graph. Each case reports what the window shows, whether the bar is
// shown, and what the next save sends.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { readFileSync, readdirSync } from "node:fs";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import type { GraphChange } from "../graphAnswers";
import { appendQueryBlock, applyGraphChange, ensurePageLoaded, flushPage, installExternalChangeUiHandler, isConflicted, loadFeed, loadedPage, pinPageWhileDrafting, resetStore, setRaw } from "./index";
import { installPageIdentityNavigation, loadSingle, rekeyPageIdentityByPath } from "./workingSet";
import { baseRevFor, hostHolds, resolveConflict } from "./host/wiring";
import { moveBlocksRelative } from "./edits/moves";
import { doc } from "./model";
import { pageToDto, queryBlockRaw } from "./convert";
import { endEdit, startEditing } from "./editorController";
import { applyHeldExternalChange, dismissHeldExternalChange, heldExternalChangeFor, setConflictPolicyAlwaysAsk } from "../conflictPolicy";
import type { BlockDto, PageDto } from "../types";
import { STALE_VERSION } from "./host/protocol";
import { bindTestHost, mailPage, type TestHost } from "./host/wiring.test.support";

/** The top-level blocks of the demo graph's first Markdown page with two or more. */
function demoBlocks(): string[] {
  const dir = "samples/demo-graph/pages";
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".md")).sort()) {
    const blocks: string[] = [];
    for (const line of readFileSync(`${dir}/${file}`, "utf8").split("\n")) {
      if (line.startsWith("- ")) blocks.push(line.slice(2));
      else if (blocks.length && line.trim() && !line.trimStart().startsWith("- ")) blocks[blocks.length - 1] += "\n" + line.trimStart();
    }
    if (blocks.length >= 2) return blocks.slice(0, 6).map((b) => b.replace(/\n(id|collapsed):: .*/g, ""));
  }
  throw new Error("no demo page");
}

const P = "Held Page";
const PATH = `pages/${P}.md`;
const mine = demoBlocks();
const theirs = [mine[0] + " (changed by another program)", ...mine.slice(1)];
// The core keeps the key of a block rewritten in its place.
const block = (id: string) => (raw: string, at: number): BlockDto => ({ id: `${id} ${at}`, raw, collapsed: false, children: [] });
const dtoOf = (name: string, raws: string[], rev: string, id = `pages/${name}.md`): PageDto & { id: string; rev: string } =>
  ({ id, name, title: name, kind: "page", pre_block: null, rev, blocks: raws.map(block(id)) });
const raws = (name: string) => loadedPage(name)?.roots.map((id) => doc.byId[id].raw) ?? [];
const changed = (name: string): GraphChange => ({ name, kind: "page", created: false, removed: false, path: `pages/${name}.md` });
const settle = async () => { for (let i = 0; i < 3; i++) await new Promise((resolve) => setTimeout(resolve, 0)); };

let host: TestHost;
let disk: Record<string, PageDto & { id: string; rev: string }>;
let version = 7000;
let openNoFile = false;
beforeAll(() => initParser());
beforeEach(async () => {
  resetStore(); disk = {}; openNoFile = false;
  host = await bindTestHost();
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => (disk[name] ?? null) as never);
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => (Object.values(disk).find((d) => d.id === path) ?? null) as never);
  vi.spyOn(backend(), "setAppBool").mockResolvedValue(undefined);
  // The host answers an Open with the file's bytes, clean (its buffer is the
  // disk's), as the native host does; with no file on disk, the page's text.
  vi.spyOn(backend(), "pageOpen").mockImplementation(async (_session, id, request) => {
    const key = request.path ?? `pages/${request.name}.md`;
    const dto = openNoFile ? null
      : Object.values(disk).find((d) => d.id === key) ?? disk[request.name] ?? (loadedPage(request.name) ? { ...pageToDto(request.name)!, id: key, rev: baseRevFor(request.name) ?? "r0" } : null);
    const at = ++version;
    queueMicrotask(() => host.deliver({ key, page: mailPage(at, dto), answer: { id, version: at, took: false, outcome: { kind: "applied" } } }));
    return { key, path: key, baselineEntry: true };
  });
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: false, leaveRemovedPage: () => {}, restartJournalFeed: () => {} }));
});
afterEach(() => { endEdit("graph-switch"); setConflictPolicyAlwaysAsk(false); resetStore(); vi.restoreAllMocks(); });

/** Which text the page shows: the loaded copy, the other program's, or another named one. */
function shown(name: string, named: Record<string, string[]> = {}): string {
  const now = JSON.stringify(raws(name));
  const all: Record<string, string[]> = { mine, theirs, ...named };
  return Object.keys(all).find((key) => JSON.stringify(all[key]) === now) ?? `other ${now.slice(0, 60)}`;
}
const bar = (name: string) => heldExternalChangeFor(name) ? "bar" : "-";
/** The page loaded from its file at `r-mine`; the file now holds `theirs` at `r-theirs`. */
function loadMine(onDisk = true): void {
  ensurePageLoaded(dtoOf(P, mine, "r-mine"));
  if (onDisk) disk[P] = dtoOf(P, theirs, "r-theirs");
}
async function openEditor(name: string): Promise<void> {
  const open = backend().pageOpen as unknown as { mock: { calls: unknown[] } };
  const before = open.mock.calls.length;
  startEditing(loadedPage(name)!.roots[0], 0);
  await vi.waitFor(() => expect(open.mock.calls.length).toBeGreaterThan(before));
  await settle();
}
/** The version each submit was sent at, named against the versions a case knows. */
function sentAt(save: { mock: { calls: unknown[][] } }, named: Record<string, number | null>): string {
  return save.mock.calls.map((call) => call[4] === STALE_VERSION ? "stale"
    : Object.keys(named).find((key) => named[key] === call[4]) ?? `version ${call[4]}`).join(",") || "none";
}
async function typeAndSave(name: string, raw: string, at = 1): Promise<void> {
  const roots = loadedPage(name)!.roots;
  setRaw(roots[Math.min(at, roots.length - 1)], raw);
  await flushPage(name);
}

/** One case: its cell, and what the user gets with the setting off and on. */
interface Case { cell: string; off: string | null; on: string; run(ask: boolean): Promise<string> }
const cases: Case[] = [
  { cell: "A1 watcher event", off: "theirs -", on: "mine bar", async run(ask) {
    loadMine(); setConflictPolicyAlwaysAsk(ask);
    await applyGraphChange(changed(P));
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "A2 watcher event, then an editor opens the page", off: "theirs -", on: "mine bar", async run(ask) {
    loadMine(); setConflictPolicyAlwaysAsk(ask);
    await applyGraphChange(changed(P));
    await openEditor(P);
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "A3 an editor opens the page, the change not yet seen", off: "theirs -", on: "mine bar", async run(ask) {
    loadMine(); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "A4 watcher event, then navigation", off: "theirs -", on: "mine bar", async run(ask) {
    loadMine(); setConflictPolicyAlwaysAsk(ask);
    await applyGraphChange(changed(P));
    expect(loadSingle(disk[P])).toBeNull();
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "A5 watcher event, then a sidebar load", off: "theirs -", on: "mine bar", async run(ask) {
    loadMine(); setConflictPolicyAlwaysAsk(ask);
    await applyGraphChange(changed(P));
    expect(ensurePageLoaded(disk[P])).toBeNull();
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "A6 watcher event on a journal day, then a feed load", off: "theirs -", on: "mine bar", async run(ask) {
    const J = "Jan 2nd, 2026";
    const day = (r: string[], rev: string) => ({ ...dtoOf(J, r, rev, "journals/2026_01_02.md"), kind: "journal" as const });
    loadFeed([day(mine, "r-mine")]);
    disk[J] = day(theirs, "r-theirs");
    setConflictPolicyAlwaysAsk(ask);
    await applyGraphChange({ name: J, kind: "journal", created: false, removed: false, path: "journals/2026_01_02.md" });
    loadFeed([disk[J]]);
    return `${shown(J)} ${bar(J)}`;
  } },
  { cell: "A7 Use disk version", off: null, on: "theirs -", async run() {
    loadMine(); setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed(P));
    applyHeldExternalChange(P);
    await vi.waitFor(() => expect(raws(P)).toEqual(theirs));
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "K1 Keep mine, then an editor opens the page and the user types", off: null, on: "mine bar stale", async run() {
    loadMine(); setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed(P));
    dismissHeldExternalChange(P);
    const save = vi.spyOn(backend(), "pageSubmit");
    await openEditor(P);
    const seen = `${shown(P)} ${bar(P)}`;
    await typeAndSave(P, "typed after Keep mine");
    return `${seen} ${sentAt(save, { "host-version": version })}`;
  } },
  { cell: "K2 Keep mine, then typing before the editor's Open answer", off: null, on: "mine-typed - stale", async run() {
    loadMine(); setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed(P));
    dismissHeldExternalChange(P);
    const save = vi.spyOn(backend(), "pageSubmit");
    await typeAndSave(P, "typed after Keep mine");
    return `${shown(P, { "mine-typed": [mine[0], "typed after Keep mine", ...mine.slice(2)] })} ${bar(P)} ${sentAt(save, { "host-version": version })}`;
  } },
  { cell: "K3 Keep mine, then navigation", off: null, on: "mine bar", async run() {
    loadMine(); setConflictPolicyAlwaysAsk(true);
    await applyGraphChange(changed(P));
    dismissHeldExternalChange(P);
    loadSingle(disk[P]);
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "H1 an editor's page, push of the file's text; Keep mine, then typing", off: "theirs - pushed", on: "mine bar older", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    const openedAt = version, pushedAt = ++version;
    host.deliver({ key: PATH, answer: null, page: mailPage(pushedAt, dtoOf(P, theirs, "r-theirs")) });
    const seen = `${shown(P)} ${bar(P)}`;
    dismissHeldExternalChange(P);
    const save = vi.spyOn(backend(), "pageSubmit");
    await typeAndSave(P, "typed after Keep mine");
    return `${seen} ${sentAt(save, { pushed: pushedAt, older: openedAt })}`;
  } },
  { cell: "H2 an editor's page, push of host text that is not the disk's (another window typed)", off: "host-text -", on: "host-text -", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    const other = [mine[0] + " (typed in another window)", ...mine.slice(1)];
    host.deliver({ key: PATH, answer: null, page: mailPage(++version, dtoOf(P, other, "r-input"), { disk: { kind: "file", rev: "r-mine" } }) });
    return `${shown(P, { "host-text": other })} ${bar(P)}`;
  } },
  { cell: "H3 an editor's page, push of a conflicted host buffer", off: "host-text - conflict", on: "host-text - conflict", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    const other = [mine[0] + " (typed in another window)", ...mine.slice(1)];
    host.deliver({ key: PATH, answer: null, page: mailPage(++version, dtoOf(P, other, "r-input"), { conflict: true, risk: true, disk: { kind: "file", rev: "r-mine" } }) });
    return `${shown(P, { "host-text": other })} ${bar(P)} ${isConflicted(P) ? "conflict" : "-"}`;
  } },
  { cell: "H4 an editor's page, push of text equal to the shown text", off: "mine -", on: "mine -", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    host.deliver({ key: PATH, answer: null, page: mailPage(++version, dtoOf(P, mine, "r-same")) });
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "S1 a Submit answer that took the typing carries a later disk change", off: "theirs - buffer", on: "mine-typed bar took", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    const took = ++version, buffer = ++version;
    const save = vi.spyOn(backend(), "pageSubmit").mockImplementationOnce(async (_session, id, key) => {
      queueMicrotask(() => host.deliver({ key, answer: { id, version: took, took: true, outcome: { kind: "applied" } },
        page: mailPage(buffer, dtoOf(P, theirs, "r-theirs")) }));
      return null;
    });
    await typeAndSave(P, "typed S");
    await settle();
    const seen = `${shown(P, { "mine-typed": [mine[0], "typed S", ...mine.slice(2)] })} ${bar(P)}`;
    await typeAndSave(P, "typed again", Infinity);
    return `${seen} ${sentAt({ mock: { calls: save.mock.calls.slice(1) } }, { took, buffer })}`;
  } },
  { cell: "F8 text held, then typing sent and taken, then the hold ends", off: "typing-stays", on: "typing-stays", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    // With the setting off a draft pin holds the push; on, the setting does.
    const unpin = ask ? null : pinPageWhileDrafting(() => P);
    host.deliver({ key: PATH, answer: null, page: mailPage(++version, dtoOf(P, theirs, "r-theirs")) });
    expect(raws(P)).toEqual(mine);
    await typeAndSave(P, "typed T");
    await settle();
    if (ask) applyHeldExternalChange(P); else unpin!();
    await settle();
    return raws(P).includes("typed T") ? "typing-stays" : shown(P);
  } },
  { cell: "R1 an editor's page, a clean no-file push", off: "empty -", on: "mine bar", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    host.deliver({ key: PATH, answer: null, page: mailPage(++version, null) });
    return `${shown(P, { empty: [""] })} ${bar(P)}`;
  } },
  { cell: "R1 an editor opens a page whose file is gone (clean no-file Open answer)", off: "empty -", on: "mine bar", async run(ask) {
    loadMine(false); openNoFile = true; setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    return `${shown(P, { empty: [""] })} ${bar(P)}`;
  } },
  { cell: "T1 a conflict's Use disk version (Discard) answer", off: "theirs -", on: "theirs -", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    vi.spyOn(backend(), "pageSubmit").mockImplementationOnce(async (_session, id, key) => {
      const at = ++version;
      queueMicrotask(() => host.deliver({ key, answer: { id, version: at, took: true, outcome: { kind: "applied" } },
        page: { version: at, conflict: true, risk: true, disk: { kind: "file", rev: "r-theirs" }, text: { kind: "unchanged", rev: "r-typed" } } }));
      return null;
    });
    await typeAndSave(P, "typed D");
    await settle();
    expect(isConflicted(P)).toBe(true);
    vi.spyOn(backend(), "pageDiscard").mockImplementation(async (_session, id, key) => {
      const at = ++version;
      queueMicrotask(() => host.deliver({ key, answer: { id, version: at, took: false, outcome: { kind: "applied" } }, page: mailPage(at, dtoOf(P, theirs, "r-theirs")) }));
      return null;
    });
    await resolveConflict(P, "disk");
    await settle();
    return `${shown(P)} ${bar(P)}`;
  } },
  { cell: "T1 a refused transfer rolls its source back to the host's text", off: "mine -", on: "mine -", async run(ask) {
    loadMine(false);
    ensurePageLoaded(dtoOf("Destination", ["destination"], "r-dst"));
    setConflictPolicyAlwaysAsk(ask);
    vi.spyOn(backend(), "pageMove").mockImplementation(async (_session, id, [source], [receiver]) => {
      const at = ++version;
      queueMicrotask(() => {
        host.deliver({ key: source, answer: { id, version: at, took: false, outcome: { kind: "refused", reason: "stale" } }, page: mailPage(at, dtoOf(P, mine, "r-mine")) });
        host.deliver({ key: receiver, answer: { id, version: at, took: false, outcome: { kind: "refused", reason: "stale" } }, page: mailPage(at, dtoOf("Destination", ["destination"], "r-dst")) });
      });
      return null;
    });
    await moveBlocksRelative([loadedPage(P)!.roots[0]], loadedPage("Destination")!.roots.at(-1)!, "after");
    await settle();
    expect(raws("Destination")).toEqual(["destination"]);
    return `${shown(P)} ${heldExternalChangeFor(P) || heldExternalChangeFor("Destination") ? "bar" : "-"}`;
  } },
  { cell: "B1 an external retitle with a body change, rekeyed by a route read, then an editor opens the page", off: "theirs - host-version", on: "mine bar stale", async run(ask) {
    const N = "Held Page Renamed";
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    installPageIdentityNavigation(() => {});
    disk[N] = dtoOf(N, theirs, "r-theirs", PATH);
    expect(rekeyPageIdentityByPath(PATH, N)).toBe(true);
    const save = vi.spyOn(backend(), "pageSubmit");
    await openEditor(N);
    const seen = `${shown(N)} ${bar(N)}`;
    await typeAndSave(N, "typed after the retitle");
    return `${seen} ${sentAt(save, { "host-version": version })}`;
  } },
  // B1's class (a rekey keeps the old body, so it keeps the old revision): no
  // Open grants the new file's version to that body, however the Open lands.
  { cell: "B1 a rekeyed retitle, an editor opens the page under a draft pin, unpin, then typing", off: "theirs - host-version", on: "mine bar stale", async run(ask) {
    const N = retitled(ask);
    const save = vi.spyOn(backend(), "pageSubmit");
    const unpin = pinPageWhileDrafting(() => N);
    await openEditor(N);
    unpin();
    await settle();
    const seen = `${shown(N)} ${bar(N)}`;
    await typeAndSave(N, "typed after the retitle");
    return `${seen} ${sentAt(save, { "host-version": version })}`;
  } },
  { cell: "B1 a rekeyed retitle, typing before the editor's Open answer", off: "mine-typed - stale", on: "mine-typed - stale", async run(ask) {
    const N = retitled(ask);
    const save = vi.spyOn(backend(), "pageSubmit");
    await typeAndSave(N, "typed after the retitle");
    await settle();
    return `${shown(N, { "mine-typed": [mine[0], "typed after the retitle", ...mine.slice(2)] })} ${bar(N)} ${sentAt(save, { "host-version": version })}`;
  } },
  { cell: "F8 a watcher-held retitle, then an Open holds the new body, the editor closes, Use disk version", off: null, on: "theirs - Held Page Renamed", async run() {
    const N = "Held Page Renamed";
    loadMine(false); setConflictPolicyAlwaysAsk(true);
    installPageIdentityNavigation(() => {});
    disk[N] = dtoOf(N, theirs, "r-theirs", PATH);
    await applyGraphChange({ ...changed(N), path: PATH });
    await openEditor(P);
    endEdit("page-navigation");
    await vi.waitFor(() => expect(hostHolds(P)).toBe(false));
    applyHeldExternalChange(P);
    await vi.waitFor(() => expect(loadedPage(N)).toBeDefined());
    return `${shown(N)} ${bar(N)} ${doc.pages.map((p) => p.name).join(",")}`;
  } },
  // A conflict's Use disk version is never asked (T1b), also when a draft pin
  // defers its answer until the pin ends (T1c).
  ...(["file", "no-file"] as const).map((kind): Case => ({ cell: `T1c a pinned conflict's Use disk version (${kind}), then unpin`, off: kind === "file" ? "theirs -" : "empty -", on: kind === "file" ? "theirs -" : "empty -", async run(ask) {
    loadMine(false); setConflictPolicyAlwaysAsk(ask);
    await openEditor(P);
    vi.spyOn(backend(), "pageSubmit").mockImplementationOnce(async (_session, id, key) => {
      const at = ++version;
      queueMicrotask(() => host.deliver({ key, answer: { id, version: at, took: true, outcome: { kind: "applied" } },
        page: { version: at, conflict: true, risk: true, disk: { kind: "file", rev: "r-theirs" }, text: { kind: "unchanged", rev: "r-typed" } } }));
      return null;
    });
    await typeAndSave(P, "typed D");
    await settle();
    expect(isConflicted(P)).toBe(true);
    const unpin = pinPageWhileDrafting(() => P);
    vi.spyOn(backend(), "pageDiscard").mockImplementation(async (_session, id, key) => {
      const at = ++version;
      queueMicrotask(() => host.deliver({ key, answer: { id, version: at, took: false, outcome: { kind: "applied" } },
        page: kind === "file" ? mailPage(at, dtoOf(P, theirs, "r-theirs")) : mailPage(at, null) }));
      return null;
    });
    void resolveConflict(P, "disk");
    await settle();
    unpin();
    await settle();
    return `${shown(P, { empty: [""] })} ${bar(P)}`;
  } })),
];

/** B1's setup: the file was retitled to a new name and its body changed by
 * another program; a route read rekeyed the loaded page, which keeps its text. */
function retitled(ask: boolean): string {
  const N = "Held Page Renamed";
  loadMine(false); setConflictPolicyAlwaysAsk(ask);
  installPageIdentityNavigation(() => {});
  disk[N] = dtoOf(N, theirs, "r-theirs", PATH);
  expect(rekeyPageIdentityByPath(PATH, N)).toBe(true);
  return N;
}

describe.each([false, true])("always ask %s", (ask) => {
  it.each(cases.filter((c) => ask || c.off !== null).map((c) => [c.cell, c] as const))("%s", async (_cell, c) => {
    expect(await c.run(ask)).toBe(ask ? c.on : c.off);
  });
});

// A write that builds on a read (capture, here the share dialog's definition on
// an exports page) sees the text it read, as with the setting off: "always
// ask" never keeps the older copy under a write. Every combination of the
// definition being in the loaded copy and in the file.
describe("a write's own read is never asked", () => {
  const def = queryBlockRaw("{{query (page \"x\")}}", [["tine.export", "a-site"]], "md");
  const grid = [true, false].flatMap((loaded) => [true, false].map((onDisk) => ({ loaded, onDisk })));
  it.each(grid.flatMap((g) => [false, true].map((ask) => [`loaded ${g.loaded}, on disk ${g.onDisk}, ask ${ask}`, g, ask] as const)))("%s", async (_name, g, ask) => {
    const loadedText = g.loaded ? [...mine, def] : mine;
    const diskText = g.onDisk ? [...theirs, def] : theirs;
    ensurePageLoaded(dtoOf(P, loadedText, "r-mine"));
    disk[P] = dtoOf(P, diskText, "r-theirs");
    setConflictPolicyAlwaysAsk(ask);
    const save = vi.spyOn(backend(), "pageSubmit");
    expect(await appendQueryBlock(P, "{{query (page \"x\")}}", [["tine.export", "a-site"]])).toBe(true);
    await settle();
    // Develop's answer: the file's text, with the definition appended only when the file lacks it.
    expect(raws(P)).toEqual([...theirs, def]);
    expect(save.mock.calls.length > 0).toBe(!g.onDisk);
  });
});
