import { afterEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { carryDay, carryDaysBack, carryPrevDay } from "./actions/carry";
import { loadedDayDestination } from "./document";
import { journalTitle, localDayKey } from "./journal";
import { ensurePageLoaded, loadedPage, resetStore, setRaw } from "./document";
import { initParser } from "./text/parse";
import { forgetPage, loadSingle } from "./document/workingSet";
import { doc } from "./document/model";
import { invalidatePageRead } from "./document/readAdmission";
import type { JournalDayAnswer, PageRead } from "./types";
import { setToasts, toasts } from "./toasts";
import { flushAll } from "./document/host/wiring";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { expectNoPageWrites, spyPageWrites } from "./pageWrites.test.support";
import type { PageDto } from "./types";

/** A fake disk holding `files` (path → page); every write is recorded as [path, page]. */
function diskOf(files: Record<string, PageDto>) {
  const writes: [string, PageDto][] = [];
  let rev = 0;
  return {
    writes,
    files,
    disk: {
      read: (key: string) => files[key] ?? null,
      write: (key: string, dto: PageDto) => {
        writes.push([key, dto]);
        files[key] = { ...dto, id: key, rev: `w${++rev}` } as PageDto;
        return `w${rev}`;
      },
    },
  };
}

const journal = (date: Date, id: string, raw?: string): PageRead => {
  const name = journalTitle(date);
  return { name, title: name, id, kind: "journal", day: localDayKey(date), rev: `${id}-initial`, pre_block: null,
    blocks: raw ? [{ id, raw, children: [], collapsed: false }] : [] };
};
const answer = (day: number, page: PageRead | null, proposed = false): JournalDayAnswer => ({
  source: null, page, journal: { day, proposed, unreadable: null },
});
const dateBefore = (date: Date, days: number) => {
  const result = new Date(date);
  result.setDate(result.getDate() - days);
  return result;
};

afterEach(() => { vi.restoreAllMocks(); vi.useRealTimers(); });

describe("carry binding", () => {
  it("reports a source-day read failure through the carry action", async () => {
    resetStore();
    setToasts([]);
    const now = new Date();
    const today = journal(now, "journals/today.md");
    const donor = journal(dateBefore(now, 1), "journals/cold.md");
    loadSingle(today);
    // Today's own read (the carry destination check) succeeds; only the source day fails.
    vi.spyOn(backend(), "journalDay").mockResolvedValue(answer(today.day!, today));
    vi.spyOn(backend(), "getPageByPath").mockRejectedValue(new Error("source unreadable"));
    await expect(carryDay(loadedDayDestination(donor))).resolves.toBeUndefined();
    expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes("source unreadable"))).toBe(true);
  });
  it("does not load or write an old day when today's read finishes after a graph switch (I-20)", async () => {
    resetStore();
    const now = new Date();
    const today = journal(now, "journals/old.md");
    const donor = journal(dateBefore(now, 1), "journals/cold.md");
    let finish!: (page: JournalDayAnswer) => void;
    const read = vi.spyOn(backend(), "journalDay").mockImplementationOnce(() =>
      new Promise((resolve) => { finish = resolve; })
    );
    const carrying = carryDay(loadedDayDestination(donor));
    await vi.waitFor(() => expect(read).toHaveBeenCalledWith(today.day));
    resetStore();
    loadSingle({ name: "New graph", kind: "page", title: "New graph", pre_block: null, blocks: [] });
    // The new graph's window is bound, so any write the old carry started would reach the host.
    await bindTestHost();
    const writes = spyPageWrites();
    finish(answer(today.day!, today));
    await carrying;
    expect(doc.feed).toEqual(["New graph"]);
    expect(loadedPage(journalTitle(new Date()))).toBeUndefined();
    expect(await flushAll()).toBe(true);
    expectNoPageWrites(writes);
    vi.restoreAllMocks();
  });

  // og I1e/J1 (GH #254 family, master 7bd793bd0): today's name slot can be held
  // by a second file for the same day (a duplicate day left by sync delivery or
  // a journal date-format change, opened path-pinned). Carry used to move the
  // tasks into that file with a success toast while the canonical journal the
  // feed shows for today never received them. With unsaved input in it, carry
  // refuses (replacing it would discard that input).
  it("refuses to carry while a second file holding today's name has unsaved input, and says so", async () => {
    await initParser();
    resetStore();
    setToasts([]);
    const today = journalTitle(new Date());
    const y = new Date();
    y.setDate(y.getDate() - 1);
    const source = journalTitle(y);
    const stray: PageRead = { id: `pages/${today}.md`, rev: "s1", name: today, kind: "journal", title: today, pre_block: null, day: localDayKey(),
      blocks: [{ id: "stray", raw: "stray text", collapsed: false, children: [] }] };
    const sourceDto: PageRead = { id: "journals/source.md", rev: "r1", name: source, kind: "journal", title: source, pre_block: null, day: localDayKey(y),
      blocks: [{ id: "task", raw: "TODO carry me", collapsed: false, children: [] }] };
    const canonical: PageRead = { id: "journals/canonical.md", rev: "c1", name: today, kind: "journal", title: today, pre_block: null, blocks: [], day: localDayKey() };
    const { disk, writes } = diskOf({ [stray.id]: structuredClone(stray), [sourceDto.id]: structuredClone(sourceDto), [canonical.id]: structuredClone(canonical) });
    loadSingle(stray);
    ensurePageLoaded(sourceDto);
    installDiskHost(await bindTestHost(), disk);
    setRaw(loadedPage(today)!.roots[0], "stray edited");
    vi.spyOn(backend(), "journalDay").mockResolvedValue(answer(canonical.day!, canonical));

    await carryDay(loadedDayDestination(sourceDto));
    expect(await flushAll()).toBe(true);

    // The unsaved input itself is written, to its own file; the tasks reach no file.
    expect(writes.some(([path, dto]) => path === `pages/${today}.md` && JSON.stringify(dto).includes("stray edited"))).toBe(true);
    expect(JSON.stringify(writes)).not.toContain("TODO carry me");
    expect(loadedPage(source)!.roots.map((id) => doc.byId[id].raw)).toEqual(["TODO carry me"]);
    expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes(`pages/${today}.md`))).toBe(true);
    expect(loadedPage(today)!.id).toBe(`pages/${today}.md`);
    expect(loadedPage(today)!.roots.map((id) => doc.byId[id].raw)).toEqual(["stray edited"]);
    vi.restoreAllMocks();
  });

  // og J1 (manager decision): one rule for the family — a second file holding
  // today's name with NO unsaved input is replaced by today's real file, and the
  // tasks land there, once, and not in the second file.
  it("carries into today's real file when a second file holding its name has no unsaved input", async () => {
    await initParser();
    resetStore();
    setToasts([]);
    const today = journalTitle(new Date());
    const y = new Date();
    y.setDate(y.getDate() - 1);
    const source = journalTitle(y);
    const stray: PageRead = { id: `pages/${today}.md`, rev: "s1", name: today, kind: "journal", title: today, pre_block: null, day: localDayKey(),
      blocks: [{ id: "stray", raw: "stray text", collapsed: false, children: [] }] };
    const sourceDto: PageRead = { id: "journals/source.md", rev: "r1", name: source, kind: "journal", title: source, pre_block: null, day: localDayKey(y),
      blocks: [{ id: "task", raw: "TODO carry me", collapsed: false, children: [] }] };
    const canonical: PageRead = { id: "journals/canonical.md", rev: "c1", name: today, kind: "journal", title: today, pre_block: null, day: localDayKey(),
      blocks: [{ id: "morning", raw: "morning", collapsed: false, children: [] }] };
    const { disk, writes } = diskOf({ [stray.id]: structuredClone(stray), [sourceDto.id]: structuredClone(sourceDto), [canonical.id]: structuredClone(canonical) });
    loadSingle(stray);
    ensurePageLoaded(sourceDto);
    installDiskHost(await bindTestHost(), disk);
    vi.spyOn(backend(), "journalDay").mockResolvedValue(answer(canonical.day!, canonical));
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: 0 } as never);

    await carryDay(loadedDayDestination(sourceDto));
    expect(await flushAll()).toBe(true);
    const written = (path: string) => writes.filter(([at]) => at === path).map(([, dto]) => dto);
    expect(written("journals/canonical.md").some((dto) => JSON.stringify(dto).includes("TODO carry me"))).toBe(true);
    expect(JSON.stringify(written(`pages/${today}.md`))).not.toContain("TODO carry me");
    // The source file no longer holds the carried task.
    expect(JSON.stringify(written("journals/source.md").at(-1))).not.toContain("TODO carry me");
    const todayRaws = loadedPage(today)!.roots.map((id) => doc.byId[id].raw);
    expect(todayRaws.filter((raw) => raw.includes("TODO carry me"))).toHaveLength(1);
    expect(todayRaws).toContain("morning");
    vi.restoreAllMocks();
  });
});

describe("held carry destinations", () => {
  const start = new Date(2026, 10, 2, 12);
  const tomorrow = dateBefore(start, -1);
  const fixture = async ({ proposed = false } = {}) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(start);
    await initParser();
    resetStore();
    setToasts([]);
    const today = journal(start, "journals/today.md", "today note");
    const next = journal(tomorrow, "journals/next.md", "next note");
    const cold = journal(dateBefore(start, 1), "journals/cold.md", "TODO cold");
    const warm = journal(dateBefore(start, 2), "journals/warm.md", "TODO warm");
    warm.blocks.push({ id: "warm-note", raw: "warm note", children: [], collapsed: false });
    const stored = proposed ? [next, cold, warm] : [today, next, cold, warm];
    const { disk, files, writes } = diskOf(Object.fromEntries(stored.map(p => [p.id, p])));
    loadSingle(warm);
    ensurePageLoaded(next);
    const host = installDiskHost(await bindTestHost(), disk);
    const selected = proposed ? { ...today, rev: null } : today;
    const days = new Map([selected, next, cold, warm].map(page => [page.day!, page]));
    let release!: () => void;
    let entered!: () => void;
    const paused = new Promise<void>(resolve => { entered = resolve; });
    const gate = new Promise<void>(resolve => { release = resolve; });
    vi.spyOn(backend(), "journalDay").mockImplementation(async day => {
      if (day === cold.day) { entered(); await gate; }
      return answer(day, days.get(day) ?? null, proposed && day === today.day);
    });
    vi.spyOn(backend(), "getPageByPath").mockImplementation(async path => {
      if (path === cold.id) { entered(); await gate; }
      return [today, next, cold, warm].find(page => page.id === path) ?? null;
    });
    const saved = (page: PageRead) => files[page.id]?.blocks.map(b => b.raw) ?? [];
    return { today, next, cold, warm, files, writes, host, saved, paused, release };
  };

  it("move_day_at_commit keeps the start day after midnight during a donor read", async () => {
    const { today, next, cold, paused, release, saved } = await fixture();
    const carrying = carryDay(loadedDayDestination(cold));
    await paused;
    vi.setSystemTime(tomorrow);
    release();
    await carrying;
    expect(saved(today)).toContain("TODO cold");
    expect(saved(next)).toEqual(["next note"]);
    expect(saved(cold)).toEqual([]);
  });

  it("late_previous_day keeps the day sampled before reading the inventory", async () => {
    const { today, next, cold, paused, release, saved } = await fixture();
    let publish!: (days: number[]) => void;
    const inventory = vi.spyOn(backend(), "journalContentDays").mockImplementationOnce(() =>
      new Promise(resolve => { publish = resolve; }));
    const carrying = carryPrevDay();
    expect(inventory).toHaveBeenCalledOnce();
    vi.setSystemTime(tomorrow);
    publish([cold.day!, today.day!]);
    await paused;
    release();
    await carrying;
    expect(saved(today)).toContain("TODO cold");
    expect(saved(next)).toEqual(["next note"]);
    expect(saved(cold)).toEqual([]);
  });

  it("evicted_donor_stops_batch leaves the evicted donor and still moves the other", async () => {
    const { today, cold, warm, paused, release, saved, host } = await fixture();
    const carrying = carryDaysBack(2);
    await paused;
    forgetPage(warm.name);
    release();
    await carrying;
    expect(saved(today)).toContain("TODO cold");
    expect(saved(cold)).toEqual([]);
    expect(saved(warm)).toEqual(["TODO warm", "warm note"]);
    expect(vi.mocked(backend().journalDay).mock.calls).toEqual([[today.day], [cold.day]]);
    expect(host.move).toHaveBeenCalledOnce();
  });

  it("receiver_by_title reports another same-day file without moving tasks to it", async () => {
    const { today, cold, paused, release, saved, files, host } = await fixture();
    const carrying = carryDay(loadedDayDestination(cold));
    await paused;
    const alternate = journal(start, "pages/alternate.md", "alternate note");
    files[alternate.id] = alternate;
    expect(ensurePageLoaded(alternate)).toBeNull();
    release();
    await carrying;
    expect(host.move).not.toHaveBeenCalled();
    expect(saved(today)).toEqual(["today note"]);
    expect(saved(alternate)).toEqual(["alternate note"]);
    expect(saved(cold)).toEqual(["TODO cold"]);
    expect(toasts().some(toast => toast.key.includes("carry-receiver-unavailable"))).toBe(true);
  });

  it("all_or_nothing_freshness accepts the receiver after its first save", async () => {
    const { today, cold, paused, release, saved } = await fixture({ proposed: true });
    const carrying = carryDay(loadedDayDestination(cold));
    await paused;
    setRaw(loadedPage(today.name)!.roots[0], "saved while carry was pending");
    expect(await flushAll()).toBe(true);
    expect(saved(today)).toEqual(["saved while carry was pending"]);
    release();
    await carrying;
    expect(saved(today)).toEqual(["saved while carry was pending", "TODO cold"]);
    expect(saved(cold)).toEqual([]);
  });

  it("drop_revised_donor carries that donor's current tasks after an unrelated save", async () => {
    const { today, cold, warm, paused, release, saved } = await fixture();
    const carrying = carryDaysBack(2);
    await paused;
    setRaw(loadedPage(warm.name)!.roots[1], "warm note edited");
    expect(await flushAll()).toBe(true);
    expect(saved(warm)).toEqual(["TODO warm", "warm note edited"]);
    release();
    await carrying;
    expect(saved(today)).toEqual(["today note", "TODO cold", "TODO warm"]);
    expect(saved(cold)).toEqual([]);
    expect(saved(warm)).toEqual(["warm note edited"]);
  });

  it("carries into the file another writer made at the proposed path before admission finishes", async () => {
    const { today, cold, files, release, saved } = await fixture({ proposed: true });
    release();
    const external = journal(start, today.id, "external note");
    let calls = 0;
    vi.mocked(backend().journalDay).mockImplementation(async day => {
      if (day === cold.day) return answer(day, cold, false);
      calls++;
      if (calls === 1) {
        files[today.id] = external;
        invalidatePageRead(today.name);
        return answer(day, { ...today, blocks: [], rev: null }, true);
      }
      return answer(day, external, false);
    });
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: 0 } as never);
    await carryDay(loadedDayDestination(cold));
    expect(await flushAll()).toBe(true);
    expect(calls).toBe(2);
    expect(saved(today)).toEqual(["external note", "TODO cold"]);
    expect(saved(cold)).toEqual([]);
    expect(toasts().some(toast => toast.kind === "error")).toBe(false);
  });

  it.each([
    ["same proposal", true, ["TODO cold"]],
    ["same file", false, ["today note", "TODO cold"]],
  ] as const)("still carries when admission rereads the %s", async (_label, proposed, expectedToday) => {
    const { today, cold, release, saved } = await fixture({ proposed });
    release();
    let calls = 0;
    vi.mocked(backend().journalDay).mockImplementation(async day => {
      if (day === cold.day) return answer(day, cold, false);
      calls++;
      if (calls === 1) invalidatePageRead(today.name);
      return answer(day, proposed ? { ...today, blocks: [], rev: null } : today, proposed);
    });
    vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ pages: [], next_before_day: null, done: true, view_rev: "1", as_of_day: 0 } as never);
    await carryDay(loadedDayDestination(cold));
    expect(await flushAll()).toBe(true);
    expect(calls).toBe(2);
    expect(saved(today)).toEqual(expectedToday);
    expect(saved(cold)).toEqual([]);
  });
});
