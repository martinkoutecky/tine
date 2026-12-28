// GH #254 family (master 7bd793bd0, og J1): a page load whose replacement the
// working set declines is a refusal every caller must act on. The name slot is
// held by ANOTHER file (a duplicate day or a same-named page opened by path)
// that holds uncommitted input, so the requested file was not installed. Each
// test drives one caller class through the door it calls in production and
// asserts the user-visible harm master's fix names: the refusal reported as
// success, content landing in the second file, or a refresh silently dropped.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { appendFeed, appendToTodayJournal, ensurePageLoaded, loadFeed, loadedPage, pinPageWhileDrafting, resetStore, restoreTodayJournalInFeed, setRaw } from "./index";
import { publishOwnPage } from "./ownPublication.test.support";
import { baseRevFor } from "./host/wiring";
import { registerPaneRouteProvider } from "./workingSet";
import { doc } from "./model";
import { editingId, endEdit, startEditing } from "./editorController";
import { journalTitle, journalClock, localDayKey } from "../journal";
import { setToasts, toasts } from "../toasts";
import type { BlockDto, JournalDayAnswer, PageDto, PageKind, PageRead } from "../types";
import { answerOpensFromDocument } from "./host/documentHost.test.support";
import { bindTestHost, mailPage, type TestHost } from "./host/wiring.test.support";

let serial = 0;
const block = (raw: string): BlockDto => ({ id: `rr-${++serial}`, raw, collapsed: false, children: [] });
const file = (name: string, id: string, raws: string[], kind: PageKind = "journal"): PageDto & { id: string; rev: string } => ({
  id, name, title: name, kind, pre_block: null, rev: `rev-${++serial}`, blocks: raws.map(block),
});
const raws = (name: string) => loadedPage(name)?.roots.map((id) => doc.byId[id].raw) ?? [];
const refusalToast = () => toasts().find((toast) => toast.kind === "error" && toast.message.includes("pages/stray.md"));
const dayAnswer = (page: PageRead): JournalDayAnswer => ({
  source: null, page: { ...page, day: localDayKey() },
  journal: { day: localDayKey(), proposed: false, unreadable: null },
});

let unpin: (() => void) | null = null;
let host: TestHost;
beforeAll(() => initParser());
beforeEach(async () => {
  serial = 0;
  resetStore();
  setToasts([]);
  host = await bindTestHost();
  answerOpensFromDocument(host);
});
afterEach(() => {
  unpin?.(); unpin = null;
  endEdit("graph-switch");
  registerPaneRouteProvider(() => []);
  vi.restoreAllMocks();
});

/** A second file holding `name`'s slot, with each kind of uncommitted input. */
const holds: Array<[string, (name: string) => void]> = [
  ["a draft pin", (name) => { unpin = pinPageWhileDrafting(() => name); }],
  ["an active block editor", (name) => startEditing(loadedPage(name)!.roots[0], 0)],
  ["an unsaved edit", (name) => setRaw(loadedPage(name)!.roots[0], "stray typed")],
];
/** Install `dto` into an empty or safe slot (setup, not the property under test). */
function install(dto: PageDto & { id: string }) {
  ensurePageLoaded(dto);
  expect(loadedPage(dto.name)?.id).toBe(dto.id);
}
function strayHolding(name: string, hold: (name: string) => void) {
  install(file(name, "pages/stray.md", ["stray text"]));
  hold(name);
}

describe.each(holds)("feed publication follows installation (slot held by %s)", (_label, hold) => {
  it("a refresh keeps the old feed instead of publishing the stray as the journal", () => {
    const day = "Sep 1st, 2026";
    expect(loadFeed([file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"])])).toBe("published");
    strayHolding(day, hold);
    expect(loadFeed([file(day, "journals/2026_09_01.md", ["canonical"])], { endEdit: false }))
      .toMatchObject({ page: day, holder: "pages/stray.md", requested: "journals/2026_09_01.md" });
    expect(doc.feed).toEqual(["Aug 31st, 2026"]);
    expect(loadedPage(day)!.id).toBe("pages/stray.md");
  });

  it("a rollover and infinite scroll leave the refused day out", () => {
    const day = "Sep 1st, 2026";
    expect(loadFeed([file("Sep 2nd, 2026", "journals/2026_09_02.md", ["newer"])])).toBe("published");
    strayHolding(day, hold);
    const appended = appendFeed([file(day, "journals/2026_09_01.md", ["canonical"])]);
    expect(doc.feed).toEqual(["Sep 2nd, 2026"]);
    expect(appended).toMatchObject([{ page: day, holder: "pages/stray.md" }]);
    expect(loadFeed([file(day, "journals/2026_09_01.md", ["canonical"])], { endEdit: false, preserveExisting: true }))
      .toMatchObject({ page: day, holder: "pages/stray.md" });
    expect(doc.feed).toEqual(["Sep 2nd, 2026"]);
  });

  it("restoring today after a delete does not publish a stray holding today's name", async () => {
    const today = journalTitle(journalClock.now());
    const older = file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"]);
    const actual = file(today, "journals/today.md", ["today"]);
    expect(loadFeed([older])).toBe("published");
    strayHolding(today, hold);
    vi.spyOn(backend(), "journalDay").mockResolvedValue(dayAnswer(actual));
    expect(await restoreTodayJournalInFeed(() => true)).toMatchObject({ holder: "pages/stray.md", requested: actual.id });
    expect(doc.feed.map(slot => loadedPage(slot)?.id)).toEqual([older.id]);
    expect(loadedPage(today)?.id).toBe("pages/stray.md");
  });
});

describe("capture never lands in a second file holding the destination's name", () => {
  it("stops when a stray took the slot while today's file was being read", async () => {
    const today = journalTitle(journalClock.now());
    loadFeed([file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"])]);
    expect(doc.feed).toEqual(["Aug 31st, 2026"]);
    let finish!: (answer: JournalDayAnswer) => void;
    const requested = file(today, "journals/today.md", []);
    vi.spyOn(backend(), "journalDay").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; })).mockResolvedValue(dayAnswer(requested));
    const save = vi.spyOn(backend(), "pageSubmit");
    const capturing = appendToTodayJournal("- captured thought");
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    strayHolding(today, holds[0][1]);
    finish(dayAnswer(requested));
    expect(await capturing).toBe(false);
    expect(JSON.stringify(save.mock.calls)).not.toContain("captured thought");
    expect(raws(today)).toEqual(["stray text"]);
    expect(refusalToast()?.message).toContain(requested.id);
  });

  it("captures into today's real file when a second file holding the name has no unsaved input", async () => {
    const today = journalTitle(journalClock.now());
    loadFeed([file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"])]);
    expect(doc.feed).toEqual(["Aug 31st, 2026"]);
    install(file(today, "pages/stray.md", ["stray text"]));
    vi.spyOn(backend(), "journalDay").mockResolvedValue(dayAnswer(file(today, "journals/today.md", ["morning"])));
    const save = vi.spyOn(backend(), "pageSubmit");
    expect(await appendToTodayJournal("- captured thought")).toBe(true);
    expect(loadedPage(today)!.id).toBe("journals/today.md");
    expect(raws(today)).toEqual(["morning", "captured thought"]);
    const written = save.mock.calls;
    expect(written.some((entry) => JSON.stringify(entry).includes("captured thought") && JSON.stringify(entry).includes("journals/today.md"))).toBe(true);
    expect(JSON.stringify(written)).not.toContain("pages/stray.md");
  });

  it.each(holds)("refuses capture while its namesake has %s", async (_label, hold) => {
    const today = journalTitle(journalClock.now());
    loadFeed([file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"])]);
    expect(doc.feed).toEqual(["Aug 31st, 2026"]);
    strayHolding(today, hold);
    vi.spyOn(backend(), "journalDay").mockResolvedValue(dayAnswer(file(today, "journals/today.md", [])));
    const save = vi.spyOn(backend(), "pageSubmit");
    expect(await appendToTodayJournal("- captured thought")).toBe(false);
    expect(JSON.stringify(save.mock.calls)).not.toContain("captured thought");
    expect(loadedPage(today)!.id).toBe("pages/stray.md");
    expect(JSON.stringify(doc.byId)).not.toContain("captured thought");
    const toast = refusalToast()?.message;
    expect(toast).toContain("journals/today.md");
    expect(toast).toContain("Nothing was captured into it.");
  });
});

describe("the PDF-notes refresh never drops a highlight write it declined", () => {
  /** A block of `name` in the editor, its page open in the host (Open answered). */
  async function editing(name: string): Promise<void> {
    startEditing(loadedPage(name)!.roots[0], 0);
    await vi.waitFor(() => expect(backend().pageOpen).toHaveBeenCalled());
    await new Promise((resolve) => setTimeout(resolve, 0));
  }

  it("a held notes page takes its own publication through host mail and retains its editor and baseline", async () => {
    const notes = "hls__paper";
    expect(loadFeed([file("Aug 31st, 2026", "journals/2026_08_31.md", ["older"])])).toBe("published");
    install(file(notes, "pages/hls__paper.md", ["old note"], "page"));
    await editing(notes);
    const disk = file(notes, "pages/hls__paper.md", ["old note", "new highlight"], "page");
    disk.blocks[0].id = loadedPage(notes)!.roots[0]; // the note is still there, so it has its key
    const read = vi.spyOn(backend(), "getPageByPath");
    await publishOwnPage(notes);
    expect(read).not.toHaveBeenCalled();
    host.deliver({ key: disk.id, page: mailPage(2000, disk), answer: null });
    expect(editingId()).not.toBeNull();
    expect(doc.byId[editingId()!].page).toBe(notes);
    expect(doc.byId[editingId()!].raw).toBe("old note");
    expect(raws(notes)).toEqual(["old note", "new highlight"]);
    endEdit("blur");
    await vi.waitFor(() => expect(raws(notes)).toEqual(["old note", "new highlight"]));
    expect(baseRevFor(notes)).toBe(disk.rev);
  });

  it("shows a sticky error when the deferred refresh fails, instead of dropping it unhandled", async () => {
    const notes = "hls__failing";
    vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
    install(file(notes, "pages/hls__failing.md", ["old note"], "page"));
    unpin = pinPageWhileDrafting(() => notes);
    vi.spyOn(backend(), "getPageByPath").mockRejectedValue(new Error("disk unreadable"));
    await publishOwnPage(notes);
    unpin(); unpin = null;
    await vi.waitFor(() => expect(toasts().some((t) => t.kind === "error" && t.message.includes("refresh a page"))).toBe(true));
    expect(raws(notes)).toEqual(["old note"]);
  });

  it("applies at once when the notes page is idle", async () => {
    const notes = "hls__paper";
    install(file(notes, "pages/hls__paper.md", ["old note"], "page"));
    vi.spyOn(backend(), "getPageByPath").mockResolvedValue(file(notes, "pages/hls__paper.md", ["old note", "hl"], "page") as never);
    await publishOwnPage(notes);
    expect(raws(notes)).toEqual(["old note", "hl"]);
  });
});

describe("ensurePageLoaded answers whether the requested file holds the slot", () => {
  it.each(holds)("refuses, typed, when another file holding %s occupies the name", (_label, hold) => {
    strayHolding("P", hold);
    const refusal = ensurePageLoaded(file("P", "pages/P.md", ["requested"], "page"));
    expect(refusal).toMatchObject({ page: "P", holder: "pages/stray.md", requested: "pages/P.md" });
    expect(loadedPage("P")!.id).toBe("pages/stray.md");
  });

  it("is not a refusal when the incumbent is the requested file itself", () => {
    install(file("P", "pages/P.md", ["mine"], "page"));
    setRaw(loadedPage("P")!.roots[0], "typed");
    install(file("P", "pages/P.md", ["disk"], "page"));
    expect(raws("P")).toEqual(["typed"]);
  });
});
