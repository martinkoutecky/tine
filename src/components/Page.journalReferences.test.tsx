import { fromRow } from "../names";
import { journalFeedDestination } from "../navigation/routeTypes";
import { flushChangeKeys } from "../changeKeys";
import { editorIn, maybeEditorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PageView } from "../render/Page";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { resetStore, flushAll, appendFeed, pageByName, extendFeedForScroll, feedNames } from "../document";
import { resetTabsToJournals } from "../navigation/router";
import { journalClock, journalTitle, localDayKey } from "../journal";
import { resetReferenceSectionState } from "../references/referenceSectionState";
import { setGraphMeta } from "../graphSession";
import { startEditing, endEdit } from "../editorController";
import { resetNearObserverForTests } from "../lazyObserve";
import type { GraphMeta, PageRead, JournalFeedPage } from "../types";
import { current as currentRouter, holdReadingPlace } from "../navigation";

beforeAll(initParser);

it("GF4: immediate completion merges before first paint", async () => {
  const frames: FrameRequestCallback[] = [];
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.push(callback); return frames.length; });
  const day = (name: string): PageRead => ({ id: `journals/${name}.md`, name, title: name, kind: "journal", pre_block: null, blocks: [] });
  const current = day(journalTitle(new Date()));
  const old = day("Jan 1st, 2000");
  const late = day("Jan 2nd, 2000");
  const response = (pages: PageRead[], pending = false): JournalFeedPage => ({ upcoming: [], pages, view_rev: pending ? null : "1", as_of_day: journalClock.shown(), done: true, next_before_day: null });
  const feed = vi.spyOn(backend(), "journalFeedPage").mockResolvedValueOnce(response([current, old], true)).mockResolvedValue(response([current, late, old]));
  const host = document.createElement("div"); host.className = "main-content"; document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelectorAll("h1.journal-title")).toHaveLength(3));
    expect(feed).toHaveBeenCalledTimes(2);
    expect(frames.length).toBeGreaterThan(0);
    for (const callback of frames.splice(0)) callback(performance.now());
    expect([...host.querySelectorAll("h1.journal-title")].map(el => el.textContent?.trim())).toEqual([current.name, late.name, old.name]);
    expect(host.scrollTop).toBe(0);
  } finally { dispose(); }
});

it("GF4: bodies render while references load, then late days preserve the focused editor and scroll anchor", async () => {
  const resizeCallbacks = new Map<Element, ResizeObserverCallback>();
  vi.stubGlobal("ResizeObserver", class {
    targets = new Set<Element>();
    constructor(private callback: ResizeObserverCallback) {}
    observe(target: Element) { this.targets.add(target); resizeCallbacks.set(target, this.callback); }
    unobserve(target: Element) { this.targets.delete(target); resizeCallbacks.delete(target); }
    disconnect() { for (const target of this.targets) resizeCallbacks.delete(target); this.targets.clear(); }
  });
  const today = journalTitle(new Date());
  const day = (name: string, id: string): PageRead => ({ id: `journals/${id}.md`, name, title: name, kind: "journal", pre_block: null,
    blocks: [{ id, raw: `Body ${id}`, children: [], collapsed: false }] });
  const old = day("Jan 1st, 2000", "gf4-old");
  const current = day(today, "gf4-today");
  const late = { ...day("Jan 3rd, 2000", "gf4-late"), blocks: [], rev: null };
  let finish!: (value: JournalFeedPage) => void;
  const feed = vi.spyOn(backend(), "journalFeedPage").mockResolvedValueOnce({ pages: [current, old], as_of_day: journalClock.shown(), done: true, next_before_day: null, view_rev: null } as JournalFeedPage)
    .mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const host = document.createElement("div"); host.className = "main-content"; document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Body gf4-today"));
    await vi.waitFor(() => expect(feed).toHaveBeenCalledTimes(2));
    startEditing("gf4-old");
    await vi.waitFor(() => expect(maybeEditorIn(host)).not.toBeNull());
    const editor = editorIn(host);
    // The pane scroller holds the reader's place (navigation/readingPlace); the focused editor is the place.
    vi.spyOn(host, "getBoundingClientRect").mockReturnValue({ top: 0, bottom: 500 } as DOMRect);
    const releaseHold = holdReadingPlace(host);
    editor.focus();
    host.scrollTop = 100;
    host.dispatchEvent(new Event("scroll"));
    // jsdom has no layout: model the displacement caused by a day inserted
    // above the viewport and require the scroller to compensate for it.
    let lateHeight = 0;
    vi.spyOn(editor.element, "getBoundingClientRect").mockImplementation(() => { const top = 30 + (host.querySelectorAll(".page-section").length === 2 ? 0 : 140 + lateHeight) - (host.scrollTop - 100); return { top, bottom: top + 20 } as DOMRect; });
    await new Promise(resolve => requestAnimationFrame(resolve));
    const value = editor.value();
    finish({ upcoming: [], pages: [current, late, old], view_rev: "1", as_of_day: journalClock.shown(), done: true, next_before_day: null });
    await vi.waitFor(() => expect(host.querySelectorAll(".page-section")).toHaveLength(3));
    expect([...host.querySelectorAll("h1.journal-title")].map(el => el.textContent?.trim())).toEqual([today, late.name, old.name]);
    expect(maybeEditorIn(host)?.element).toBe(editor.element);
    expect(document.activeElement).toBe(editor.element);
    expect(editor.value()).toBe(value);
    expect(host.scrollTop).toBe(240);
    const resize = resizeCallbacks.get(host.querySelector(".page")!)!;
    lateHeight = 40; // The inserted day's linked references finish later.
    resize([], {} as ResizeObserver);
    expect(host.scrollTop).toBe(280);
    // A wheel that scrolls moves the place to where the reader is now (C2916 D1); the hold keeps that.
    host.dispatchEvent(new Event("wheel"));
    host.scrollTop = 270;
    host.dispatchEvent(new Event("scroll"));
    await new Promise(resolve => requestAnimationFrame(resolve));
    lateHeight = 80;
    resize([], {} as ResizeObserver);
    expect(host.scrollTop).toBe(310);
    releaseHold();
  } finally { dispose(); }
});

it("GF4: completion covers days appended during loading, then retires with its route", async () => {
  const makeDay = (name: string, day?: number): PageRead => ({ id: `journals/${name}.md`, name, title: name, day, kind: "journal", pre_block: null, blocks: [] });
  const current = makeDay(journalTitle(new Date()), journalClock.shown());
  const old = makeDay("Jan 3rd, 2000", 20000103);
  const older = makeDay("Jan 1st, 2000", 20000101);
  const late = makeDay("Jan 2nd, 2000", 20000102);
  const response = (pages: PageRead[], pending = false): JournalFeedPage => ({ upcoming: [], pages, view_rev: pending ? null : "1", as_of_day: journalClock.shown(), done: true, next_before_day: null });
  const completions: ((value: JournalFeedPage) => void)[] = [];
  const read = vi.spyOn(backend(), "journalFeedPage").mockResolvedValueOnce(response([current, old], true))
    .mockImplementation(() => new Promise(resolve => completions.push(resolve)));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(completions).toHaveLength(1));
    appendFeed([older]);
    completions[0](response([current, old]));
    await vi.waitFor(() => expect(completions).toHaveLength(2));
    expect(read.mock.calls.at(-1)).toEqual([3, null, true, 20000101]);
    vi.spyOn(backend(), "getPage").mockResolvedValue({ ...makeDay("Elsewhere"), kind: "page", id: "pages/Elsewhere.md" });
    currentRouter().openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
    await vi.waitFor(() => expect(host.querySelector("h1.page-title")?.textContent).toContain("Elsewhere"));
    completions[1](response([current, old, late, older]));
    await new Promise(resolve => setTimeout(resolve, 0));
    expect(pageByName(late.name)).toBeUndefined();
    expect(host.querySelector("h1.page-title")?.textContent).toContain("Elsewhere");
  } finally { dispose(); }
});

it("GF4: a remaining Journals surface owns the merge when the surface that started it closes", async () => {
  const day = (name: string): PageRead => ({ id: `journals/${name}.md`, name, title: name, kind: "journal", pre_block: null, blocks: [] });
  const current = day(journalTitle(new Date()));
  const late = day("Jan 2nd, 2000");
  let finish!: (value: JournalFeedPage) => void;
  vi.spyOn(backend(), "journalFeedPage").mockImplementation((_limit, _before, wait) => wait
    ? new Promise(resolve => { finish = resolve; })
    : Promise.resolve({ upcoming: [], pages: [current], view_rev: null, as_of_day: journalClock.shown(), done: true, next_before_day: null }));
  const first = document.createElement("div"); const second = document.createElement("div"); document.body.append(first, second);
  const disposeFirst = render(() => <PageView />, first);
  const disposeSecond = render(() => <PageView />, second);
  try {
    await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
    disposeSecond();
    finish({ upcoming: [], pages: [current, late], view_rev: "1", as_of_day: journalClock.shown(), done: true, next_before_day: null });
    await vi.waitFor(() => expect(first.textContent).toContain(late.name));
  } finally { disposeFirst(); disposeSecond(); }
});

it.each(["before pagination", "after pagination", "between pagination pages"])("GF4: completion %s leaves every referenced day reachable", async order => {
  vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
  const ordinals = new Map<string, number>();
  const date = (day: number) => {
    const instant = new Date(2000, 0, day), name = journalTitle(instant);
    ordinals.set(name, localDayKey(instant));
    return name;
  };
  const today = journalTitle(new Date());
  ordinals.set(today, journalClock.shown());
  const response = (names: string[], cursor: number | null, pending = false): JournalFeedPage => ({
    upcoming: [], pages: names.map(name => ({ id: `journals/${name}.md`, name, title: name, day: ordinals.get(name), kind: "journal", pre_block: null, blocks: [] })),
    view_rev: pending ? null : "1", as_of_day: journalClock.shown(), next_before_day: cursor, done: cursor === null,
  });
  const completions: ((value: JournalFeedPage) => void)[] = [];
  const appends: ((value: JournalFeedPage) => void)[] = [];
  const read = vi.spyOn(backend(), "journalFeedPage")
    .mockResolvedValueOnce(response([today, date(29), date(20)], 20000120, true))
    .mockImplementation((_limit, before, references) => {
      if (before === null) return new Promise(resolve => completions.push(resolve));
      if (!references) return new Promise(resolve => appends.push(resolve));
      if (before === 20000120) return Promise.resolve(response([date(18), date(15), date(12)], 20000112));
      if (before === 20000112) return Promise.resolve(response([date(10), date(8), date(5)], null));
      if (before === 20000105) return Promise.resolve(response([date(3), date(1)], null));
      throw new Error(`Unexpected cursor ${before}`);
    });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(completions).toHaveLength(1));
    const first = extendFeedForScroll();
    await vi.waitFor(() => expect(appends).toHaveLength(1));
    expect(read.mock.calls[2]).toEqual([3, 20000120, false]);
    if (order === "before pagination") {
      completions[0](response([today, date(29), date(25), date(20)], 20000120));
      await vi.waitFor(() => expect(feedNames()).toContain(date(25)));
      appends[0](response([date(15), date(10), date(5)], null, true));
      await first;
      await extendFeedForScroll();
      expect(feedNames()).toContain(date(18));
      expect(read.mock.calls).toContainEqual([3, 20000120, true]);
    } else {
      appends[0](response([date(15), date(10), date(5)], 20000105, true));
      await first;
      completions[0](response([today, date(29), date(25), date(20)], 20000120));
      await vi.waitFor(() => expect(completions).toHaveLength(2));
      expect(read.mock.calls.at(-1)).toEqual([3, null, true, 20000105]);
      let second: Promise<boolean> | undefined;
      if (order === "between pagination pages") {
        second = extendFeedForScroll();
        await vi.waitFor(() => expect(appends).toHaveLength(2));
      }
      completions[1](response([today, ...[29, 25, 20, 18, 15, 12, 10, 8, 5].map(date)], 20000105));
      await vi.waitFor(() => expect(feedNames()).toContain(date(18)));
      if (second) {
        appends[1](response([], null, true));
        await second;
      } else await extendFeedForScroll();
      expect(feedNames().slice(-2)).toEqual([date(3), date(1)]);
      expect(read.mock.calls).toContainEqual([3, 20000105, true]);
    }
    expect(feedNames().slice(0, 10)).toEqual([today, ...[29, 25, 20, 18, 15, 12, 10, 8, 5].map(date)]);
    expect([...host.querySelectorAll("h1.journal-title")].map(el => el.textContent?.trim())).toEqual(feedNames());
  } finally { dispose(); }
});

it.each([true, false])("GF4: navigation retires pending completion and pagination (completion first: %s)", async completionFirst => {
  vi.stubGlobal("IntersectionObserver", class { observe() {} unobserve() {} disconnect() {} });
  const day = (name: string): PageRead => ({ id: `journals/${name}.md`, name, title: name, kind: "journal", pre_block: null, blocks: [] });
  const today = day(journalTitle(new Date()));
  const old = day("Jan 20th, 2000");
  const late = day("Jan 18th, 2000");
  const pending: ((value: JournalFeedPage) => void)[] = [];
  const read = vi.spyOn(backend(), "journalFeedPage")
    .mockResolvedValueOnce({ upcoming: [], pages: [today, old], view_rev: null, as_of_day: journalClock.shown(), next_before_day: 20000120, done: false })
    .mockImplementation(() => new Promise(resolve => pending.push(resolve)));
  vi.spyOn(backend(), "getPage").mockResolvedValue({ ...day("Elsewhere"), kind: "page", id: "pages/Elsewhere.md" });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    const more = extendFeedForScroll();
    await vi.waitFor(() => expect(pending).toHaveLength(2));
    currentRouter().openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
    await vi.waitFor(() => expect(host.querySelector("h1.page-title")?.textContent).toContain("Elsewhere"));
    for (const index of completionFirst ? [0, 1] : [1, 0]) {
      pending[index]({ upcoming: [], pages: [late], view_rev: "1", as_of_day: journalClock.shown(), done: true, next_before_day: null });
      await new Promise(resolve => setTimeout(resolve, 0));
    }
    await more;
    expect(pageByName(late.name)).toBeUndefined();
    expect(read).toHaveBeenCalledTimes(3);
    expect(host.querySelector("h1.page-title")?.textContent).toContain("Elsewhere");
  } finally { dispose(); }
});
afterEach(() => {
  endEdit("blur");
  resetStore(); resetTabsToJournals(); setGraphMeta(null); resetReferenceSectionState();
  resetNearObserverForTests(); vi.unstubAllGlobals(); vi.restoreAllMocks();
  document.body.replaceChildren();
});

it("GH #481: feed-source editing refreshes journal backlinks without leaving Journals", async () => {
  vi.stubGlobal("IntersectionObserver", class {
    constructor(private callback: IntersectionObserverCallback) {}
    observe(target: Element) { if (target.classList.contains("journal-linked-references")) this.callback([{ target, isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver); }
    unobserve() {} disconnect() {}
  });
  const today = journalTitle(new Date());
  const older = "Sep 20th, 2026";
  const block = { id: "feed-source", raw: `Reminder [[${older}]]`, children: [], collapsed: false };
  const pages: PageRead[] = [today, older].map((name, index) => ({ name, title: name, kind: "journal", id: `journals/live-${index}.md`, pre_block: null, blocks: index ? [] : [block] }));
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages, view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  const backlinks = vi.spyOn(backend(), "getBacklinks").mockImplementation(async name => name === older ? { rev: "0", answer: [{ page: today, kind: "journal", blocks: [block] }] } : { rev: "0", answer: [] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".references-count")?.textContent).toBe("1"));
    startEditing("feed-source");
    backlinks.mockResolvedValue({ rev: "0", answer: [] });
    flushChangeKeys();
    await vi.waitFor(() => expect(host.querySelector(".linked-references")).toBeNull());
    expect(host.querySelector(".page-section")).not.toBeNull();
  } finally { dispose(); }
});

it("Journals feed loads each day's shared references only on approach, omits zero and honors collapse", async () => {
  const observed = new Set<Element>();
  const callbacks = new Map<Element, IntersectionObserverCallback>();
  vi.stubGlobal("IntersectionObserver", class {
    constructor(private callback: IntersectionObserverCallback) {}
    observe(el: Element) { observed.add(el); callbacks.set(el, this.callback); }
    unobserve(el: Element) { observed.delete(el); }
    disconnect() { observed.clear(); }
  });
  setGraphMeta({ linked_references_collapsed_threshold: 0 } as GraphMeta);
  const today = journalTitle(new Date());
  const pages: PageRead[] = [today, "Sep 20th, 2026", "Sep 19th, 2026"].map((name, i) => ({
    id: `journals/qc2-${i}.md`, name, title: name, kind: "journal", pre_block: null,
    blocks: [{ id: `qc2-${i}`, raw: `Journal body ${i}`, collapsed: false, children: [] }],
  }));
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages, view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  const backlinks = vi.spyOn(backend(), "getBacklinks").mockImplementation(async name => name === pages[2].name ? { rev: "0", answer: [] } : { rev: "0", answer: [{
    page: "Planning", kind: "page", blocks: [{ id: `ref-${name}`, raw: `Reminder [[${name}]]`, collapsed: false, children: [] }],
  }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelectorAll(".journal-linked-references")).toHaveLength(3));
    expect(backlinks).not.toHaveBeenCalled();
    const sections = [...host.querySelectorAll(".journal-linked-references")];
    expect(sections.every(section => observed.has(section))).toBe(true);
    const approach = (target: Element) => callbacks.get(target)!([{ target, isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver);
    approach(sections[1]);
    await vi.waitFor(() => expect(sections[1].querySelector(".references-count")?.textContent).toBe("1"));
    expect(backlinks.mock.calls.map(([name]) => name)).toEqual([pages[1].name]);
    expect(sections[1].querySelector(".ref-collapse.collapsed")).not.toBeNull();
    expect(sections[1].querySelector(".live-ref-group")).toBeNull();
    (sections[1].querySelector(".references-header") as HTMLElement).click();
    expect(sections[1].querySelector(".live-ref-group")).not.toBeNull();
    approach(sections[0]); approach(sections[2]);
    await vi.waitFor(() => expect(backlinks).toHaveBeenCalledTimes(3));
    await vi.waitFor(() => expect(sections[0].textContent).toContain("Linked References"));
    expect(sections[2].querySelector(".linked-references")).toBeNull();
    approach(sections[1]);
    expect(backlinks).toHaveBeenCalledTimes(3);
  } finally { dispose(); }
  expect([...observed].some(el => el.classList.contains("journal-linked-references"))).toBe(false);
});

it("the feed displays a counted reference header on the mentioned day, even with empty journal content", async () => {
  vi.stubGlobal("IntersectionObserver", class {
    constructor(private callback: IntersectionObserverCallback) {}
    observe(target: Element) { if (target.classList.contains("journal-linked-references")) this.callback([{ target, isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver); }
    unobserve() {} disconnect() {}
  });
  const today = journalTitle(new Date());
  const pages: PageRead[] = [today, "Sep 20th, 2026"].map((name, i) => ({
    id: `journals/qc2-outcome-${i}.md`, name, title: name, kind: "journal", pre_block: null, blocks: [],
  }));
  vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ upcoming: [], pages, view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true });
  vi.spyOn(backend(), "getBacklinks").mockImplementation(async name => name === today ? { rev: "0", answer: [] } : { rev: "0", answer: [{
    page: "Planning", kind: "page", blocks: [{ id: "reminder", raw: `Reminder [[${pages[1].name}]]`, collapsed: false, children: [] }],
  }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelector(".references-count")?.textContent).toBe("1"));
    const days = host.querySelectorAll(".page-section");
    expect(days).toHaveLength(2);
    expect(days[0].querySelector(".linked-references")).toBeNull();
    expect(days[1].textContent).toContain("Sep 20th, 2026");
    expect(days[1].textContent).toContain("Linked References");
  } finally { dispose(); }
});

it("GH #710: fileless mentions render without writes and Upcoming is opt-in, keeping today first", async () => {
  setGraphMeta({ linked_references_collapsed_threshold: 0 } as GraphMeta);
  vi.stubGlobal("IntersectionObserver", class {
    constructor(private callback: IntersectionObserverCallback) {}
    observe(target: Element) { if (target.classList.contains("journal-linked-references")) this.callback([{ target, isIntersecting: true } as IntersectionObserverEntry], this as unknown as IntersectionObserver); }
    unobserve() {} disconnect() {}
  });
  const day = (name: string, day: number): PageRead => ({ id: `journals/${name}.md`, name, title: name, day, proposed: true, kind: "journal", pre_block: null, blocks: [], rev: null });
  const today = journalTitle(new Date());
  const todayPage = day(today, journalClock.shown());
  const past = day("Jan 3rd, 2000", 20000103);
  const future = day("Jan 3rd, 2099", 20990103);
  const feed = vi.spyOn(backend(), "journalFeedPage").mockResolvedValue({ pages: [past], today: todayPage, upcoming: [future], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true } as JournalFeedPage);
  const bodyByDay = vi.spyOn(backend(), "journalDay").mockImplementation(async ordinal => ({
    source: null, page: ordinal === future.day ? future : todayPage, journal: { day: ordinal, proposed: true, unreadable: null },
  }));
  vi.spyOn(backend(), "getBacklinks").mockImplementation(async name => name === today ? { rev: "0", answer: [] } : { rev: "0", answer: [{ page: "Planning", kind: "page", blocks: [{ id: `mention-${name}`, raw: `Remember [[${name}]]`, children: [], collapsed: false }] }] });
  const save = vi.spyOn(backend(), "pageSubmit");
  const locate = vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: { anchor: "page", pages: [] } } as never);
  const sectionsPage: PageRead = { id: "pages/Sections.md", name: "Sections", title: "Sections", kind: "page", pre_block: "tine/journal-sections:: true", blocks: [{ id: "upcoming", raw: "{{upcoming}}", children: [], collapsed: false }] };
  vi.spyOn(backend(), "getPage").mockImplementation(async name => name === "Sections" ? sectionsPage : null);
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await vi.waitFor(() => expect(host.querySelectorAll(".page-section")).toHaveLength(2));
    expect(host.querySelector(".page-section")?.textContent).toContain(today);
    expect(host.querySelector(".journal-upcoming")).toBeNull();
    locate.mockResolvedValue({ rev: "0", answer: { anchor: "page", pages: [{ name: "Sections" }] } } as never);
    flushChangeKeys();
    await vi.waitFor(() => expect(host.querySelector(".journal-upcoming")).not.toBeNull());
    const upcoming = host.querySelector<HTMLDetailsElement>(".journal-upcoming")!;
    expect(upcoming.open).toBe(false);
    expect(upcoming.textContent).toContain("Upcoming");
    upcoming.open = true; upcoming.dispatchEvent(new Event("toggle"));
    await vi.waitFor(() => expect(upcoming.textContent).toContain(future.name));
    const entry = upcoming.querySelector<HTMLDetailsElement>("details")!;
    entry.open = true; entry.dispatchEvent(new Event("toggle"));
    await vi.waitFor(() => expect(entry.querySelector(".references-count")?.textContent).toBe("1"));
    expect(entry.querySelector(".ref-collapse.collapsed")).not.toBeNull();
    expect(bodyByDay).not.toHaveBeenCalled();
    const router = currentRouter();
    const before = router.activeId();
    const count = router.tabs().length;
    bodyByDay.mockClear();
    entry.querySelector("a")!.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 }));
    await vi.waitFor(() => expect(router.tabs().length).toBe(count + 1));
    expect(bodyByDay).toHaveBeenCalledWith(future.day);
    expect(router.activeId()).toBe(before);
    const pending = router.tabs().at(-1)!;
    expect(pending.history[pending.pos]).toMatchObject({ kind: "page", day: future.day, path: future.id, proposed: true });
    await router.closeTab(pending.id);
    entry.querySelector("a")!.click();
    await vi.waitFor(() => expect(currentRouter().route()).toMatchObject({ day: future.day, path: future.id, proposed: true }));
    // A direct today route also has the opted-in section, independently of
    // the Journals route's cached feed metadata.
    currentRouter().openPageTarget(journalFeedDestination(todayPage)!);
    await vi.waitFor(() => expect(host.querySelectorAll(".page-section")).toHaveLength(1));
    await vi.waitFor(() => expect(host.querySelector(".journal-upcoming")).not.toBeNull());
    resetTabsToJournals();
    await flushAll();
    expect(save).not.toHaveBeenCalled();
    feed.mockResolvedValue({ pages: [], today: todayPage, upcoming: [], view_rev: "1", as_of_day: journalClock.shown(), next_before_day: null, done: true } as JournalFeedPage);
    flushChangeKeys();
    await vi.waitFor(() => expect(host.querySelectorAll(".page-section")).toHaveLength(1));
    expect(host.querySelector(".journal-upcoming")).toBeNull();
  } finally { dispose(); }
});
