// A file takes an empty day between the feed showing it and the first click (sync, the template, another window).
// The host double is the ordinary disk host plus the native host's answer for a proposed day
// (`open_journal_proposal`; `no_revalidate` in binding_path_tests.rs): the one file that is the day now, or a
// refusal that names two.
import { afterEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { applyGraphChange, installExternalChangeUiHandler } from "./document/external";
import { flushAll, isConflicted, loadedPage, node, resetStore, resolveConflict, setBlockProperty, setRaw } from "./document";
import { readUnsavedReport } from "./document/host/wiring";
import { endEdit, startEditing } from "./document/editorController";
import { journalWorkingPage, loadFeed } from "./document/workingSet";
import { selectedJournalDay } from "./document/dayDestination";
import { setToasts, toasts } from "./toasts";
import type { JournalDayAnswer, PageRead } from "./types";

afterEach(() => { setToasts([]); resetStore(); vi.restoreAllMocks(); });
const day = 20261222, name = "Dec 22nd, 2026", path = "journals/2026_12_22.md", alternate = "pages/2026-12-22.md";

async function setup(path = "journals/2026_12_22.md", alternate = "pages/2026-12-22.md") {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const files = new Map<string, PageRead>();
  let rev = 0;
  const put = (at: string, raws: string[]) => void files.set(at, { id: at, name, title: name, kind: "journal", day, pre_block: null, rev: `r${++rev}`,
    blocks: raws.map((raw, i) => ({ id: `d${rev}-${i}`, raw, collapsed: false, children: [] })) } as PageRead);
  const owner = () => files.get(path) ?? files.get(alternate) ?? null;
  const answer = (): JournalDayAnswer => ({ source: null, journal: { day, proposed: !owner(), unreadable: null },
    page: owner() ? structuredClone(owner()) : { id: path, name, title: name, kind: "journal", day, rev: null, proposed: true, format: path.endsWith(".org") ? "org" : "md", pre_block: null, blocks: [] } } as never);
  vi.spyOn(backend(), "journalDay").mockImplementation(async () => answer());
  vi.spyOn(backend(), "getPageByPath").mockImplementation(async at => structuredClone(files.get(at) ?? null));
  vi.spyOn(backend(), "getPage").mockImplementation(async () => structuredClone(owner()));
  const feed = async () => { const s = selectedJournalDay(await backend().journalDay(day))!; const page = journalWorkingPage(s.page, s.target);
    return loadFeed([page.blocks.length ? page : { ...page, blocks: [{ id: "empty", raw: "", collapsed: false, children: [] }] }], { endEdit: false }); };
  const host = await bindTestHost();
  const spies = installDiskHost(host, { read: at => structuredClone(files.get(at) ?? null),
    write: (at, dto) => { put(at, dto.blocks.map(b => b.raw)); return `r${rev}`; } });
  const open = spies.open.getMockImplementation()!;
  spies.open.mockImplementation(async (session, id, page) => {
    if (page.proposalDay === undefined || !files.size) return open(session, id, page);
    return files.size > 1 ? { reason: "day-files" as const, files: [...files.keys()] }
      : open(session, id, { ...page, path: owner()!.id, proposalDay: undefined });
  });
  installExternalChangeUiHandler(() => ({ pageOpen: () => true, journalsOpen: true, leaveRemovedPage: () => {}, restartJournalFeed: () => { void feed(); } }));
  await feed();
  const watcher = (at: string) => applyGraphChange({ name, kind: "journal", path: at, created: true, removed: false } as never);
  const settle = async () => { for (let i = 0; i < 5; i++) await new Promise(r => setTimeout(r, 0)); };
  return { put, feed, watcher, settle, spies, files, disk: (at: string) => files.get(at)?.blocks.map(b => b.raw) ?? null };
}
/** Click the day's empty bullet; the answer leaves the block. */
const click = () => { startEditing(loadedPage(name)!.roots[0], 0); return () => endEdit("page-navigation"); };
const errors = () => toasts().filter(t => t.kind === "error").map(t => t.message);
const shown = () => loadedPage(name)!.roots.map(id => node(id).raw);
const type = (raw: string) => setRaw(loadedPage(name)!.roots[0], raw);

it.each([path, alternate])("text typed on an empty day that %s took is a conflict with both sides, and keeping mine writes that file", async at => {
  const s = await setup();
  s.put(at, ["from the phone"]);
  const release = click();
  type("typed here");
  expect(await flushAll()).toBe(false);
  await s.settle();
  await s.watcher(at);
  await s.settle();
  release();
  expect(await flushAll()).toBe(false);
  expect({ conflict: isConflicted(name), shown: shown(), disk: s.disk(at), unsaved: (await readUnsavedReport()).entries.map(e => [e.name, e.state]) })
    .toEqual({ conflict: true, shown: ["typed here"], disk: ["from the phone"], unsaved: [[name, "Conflict"]] });
  expect(await resolveConflict(name, "mine")).toBe(true);
  expect(await flushAll()).toBe(true);
  expect([...s.files.keys()]).toEqual([at]);
  expect(s.disk(at)).toEqual(["typed here"]);
});

it.each([path, alternate])("nothing typed: the day shows %s, and an edit goes into it", async at => {
  const s = await setup();
  s.put(at, ["from the phone"]);
  const release = click();
  await s.settle();
  release();
  await s.watcher(at);
  await s.settle();
  expect(shown()).toEqual(["from the phone"]);
  type("from the phone, edited");
  expect(await flushAll()).toBe(true);
  expect([...s.files.keys()]).toEqual([at]);
  expect(s.disk(at)).toEqual(["from the phone, edited"]);
});

it("two files for the day are refused by name, and the text goes on once one is left", async () => {
  const s = await setup();
  s.put(path, ["one"]);
  s.put(alternate, ["two"]);
  click();
  type("typed here");
  expect(await flushAll()).toBe(false);
  await s.settle();
  expect(errors().join()).toContain(`${path}, ${alternate}`);
  expect((await readUnsavedReport()).entries.map(e => e.state)).toEqual(["Not saved"]);
  expect([s.disk(path), s.disk(alternate), shown()]).toEqual([["one"], ["two"], ["typed here"]]);
  s.files.delete(alternate);
  type("typed here, and on");
  await flushAll();
  await s.settle();
  expect(isConflicted(name)).toBe(true);
});

it("control: the click came before the file", async () => {
  const s = await setup();
  const release = click();
  await s.settle();
  s.put(path, ["from the phone"]);
  type("typed here");
  await flushAll();
  await s.settle();
  release();
  expect(isConflicted(name)).toBe(true);
  expect(s.disk(path)).toEqual(["from the phone"]);
});

it.each([
  ["Markdown", "Org", "journals/2026_12_22.md", "journals/2026_12_22.org", "typed here\n:PROPERTIES:\n:owner: ann\n:END:"],
  ["Markdown", "Org", "journals/2026_12_22.md", "pages/2026-12-22.org", "typed here\n:PROPERTIES:\n:owner: ann\n:END:"],
  ["Org", "Markdown", "journals/2026_12_22.org", "journals/2026_12_22.md", "typed here\nowner:: ann"],
])("a proposed %s day that an %s file took is written in that file's format after keeping mine (%s, %s)", async (_, __, proposal, at, written) => {
  const s = await setup(proposal, at);
  s.put(at, ["from the phone"]);
  const release = click();
  type("typed here");
  await flushAll();
  await s.settle();
  release();
  expect(isConflicted(name)).toBe(true);
  expect(await resolveConflict(name, "mine")).toBe(true);
  setBlockProperty(loadedPage(name)!.roots[0], "owner", "ann");
  expect(await flushAll()).toBe(true);
  expect([[...s.files.keys()], s.disk(at)]).toEqual([[at], [written]]);
});
