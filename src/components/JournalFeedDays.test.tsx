import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { JournalFeedDays } from "../render/JournalFeedDays";
import { initParser } from "../text/parse";
import { loadFeed, node, loadedPage, resetStore } from "../document";
import { backend } from "../interface/backend";
import type { PageRead } from "../types";
import { localDayKey } from "../journal";
import * as documentDoor from "../document";

const day = (i: number, raw = `day ${i}`): PageRead => ({ name: `Day${i}`, title: `Day${i}`, kind: "journal", format: "md", id: `journals/Day${i}.md`, day: localDayKey(new Date(2026, 9, 1 - i)), rev: raw,
  pre_block: null, blocks: [{ id: `day-${i}-${raw}`, raw, collapsed: false, children: [] }] });
beforeAll(initParser);
afterEach(() => { resetStore(); vi.restoreAllMocks(); vi.unstubAllGlobals(); document.body.innerHTML = ""; });
const content = (page: { roots: readonly string[] }) => <div>{page.roots.map(id => node(id)?.raw).join(" ")}</div>;

it.each([8, 32])("GH #886: a journal observer frame skips unrelated retained slots, K=%i", K => {
  let observer!: { callback: IntersectionObserverCallback; elements: Set<Element> };
  class FakeObserver {
    elements = new Set<Element>();
    constructor(readonly callback: IntersectionObserverCallback) { observer = this; }
    observe(el: Element) { this.elements.add(el); }
    unobserve(el: Element) { this.elements.delete(el); }
    disconnect() { this.elements.clear(); }
  }
  vi.stubGlobal("IntersectionObserver", FakeObserver);
  const frames = new Map<number, FrameRequestCallback>(); let sequence = 0;
  vi.stubGlobal("requestAnimationFrame", (callback: FrameRequestCallback) => { frames.set(++sequence, callback); return sequence; });
  vi.stubGlobal("cancelAnimationFrame", (id: number) => { frames.delete(id); });
  const drain = () => { const next = [...frames.values()]; frames.clear(); next.forEach(fn => fn(0)); };
  loadFeed(Array.from({ length: K }, (_, i) => day(i)));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <JournalFeedDays>{content}</JournalFeedDays>, host);
  try {
    drain();
    const target = [...observer.elements][0];
    observer.callback([{ target, isIntersecting: false }] as IntersectionObserverEntry[], observer as unknown as IntersectionObserver);
    const probe = vi.spyOn(documentDoor, "loadedPage");
    drain();
    expect(probe).not.toHaveBeenCalled(); // An unmeasured slot cannot nominate any retirement.
  } finally { dispose(); }
});

it("replaces a loaded day instance when a feed refresh publishes new roots", () => {
  loadFeed([day(0, "before")]);
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <JournalFeedDays>{content}</JournalFeedDays>, host);
  try {
    expect(host.textContent).toBe("before");
    loadFeed([day(0, "after")]);
    expect(host.textContent).toBe("after");
  } finally { dispose(); }
});

it.each([false, true])("requires every surface to be away, preserves measured placeholders and reloads current content (separator: %s)", async separator => {
  const observers: FakeObserver[] = [];
  class FakeObserver {
    elements = new Set<Element>();
    constructor(readonly callback: IntersectionObserverCallback) { observers.push(this); }
    observe(el: Element) { this.elements.add(el); }
    unobserve(el: Element) { this.elements.delete(el); }
    disconnect() { this.elements.clear(); }
    emit(near: (el: Element) => boolean) {
      this.callback([...this.elements].map(target => ({ target, isIntersecting: near(target) })) as IntersectionObserverEntry[], this as unknown as IntersectionObserver);
    }
  }
  vi.stubGlobal("IntersectionObserver", FakeObserver);
  const resized = new Map<Element, ResizeObserverCallback>();
  vi.stubGlobal("ResizeObserver", class {
    private target?: Element;
    constructor(private readonly notify: ResizeObserverCallback) {}
    observe(target: Element) { this.target = target; resized.set(target, this.notify); }
    disconnect() { if (this.target) resized.delete(this.target); }
  });
  let bodyHeight = 100;
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
    return { height: this.classList.contains("journal-feed-day") ? 100 : bodyHeight } as DOMRect;
  });
  loadFeed(Array.from({ length: 20 }, (_, i) => day(i)));
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <><JournalFeedDays>{content}</JournalFeedDays><JournalFeedDays>{content}</JournalFeedDays></>, host);
  let disposeReopened: (() => void) | undefined;
  try {
    observers[0].emit(() => false);
    observers[1].emit(el => el.getAttribute("data-feed-day") === "Day0");
    await vi.waitFor(() => expect(host.querySelectorAll("[data-feed-retired]")).toHaveLength(16));
    expect(loadedPage("Day0")).toBeDefined();
    expect(loadedPage("Day1")).toBeUndefined();
    expect(loadedPage("Day8")).toBeUndefined();
    expect(loadedPage("Day9")).toBeDefined();
    expect(host.querySelector<HTMLElement>('[data-feed-day="Day1"]')?.style.minHeight).toBe("100px");
    const reopened = document.createElement("div"); document.body.append(reopened);
    disposeReopened = render(() => <JournalFeedDays>{content}</JournalFeedDays>, reopened);
    expect(reopened.querySelector<HTMLElement>('[data-feed-day="Day1"]')?.style.minHeight).toBe("100px");
    disposeReopened(); disposeReopened = undefined;
    bodyHeight = 60; // async sections have not filled their previous space yet
    const reloaded = host.querySelector<HTMLElement>('[data-feed-day="Day1"]')!;
    if (separator) {
      reloaded.style.paddingTop = "14px";
      reloaded.style.borderTop = "1px solid";
    }
    const read = vi.spyOn(backend(), "getPageByPath").mockResolvedValue(day(1, "fresh disk content"));
    observers[0].emit(el => el.getAttribute("data-feed-day") === "Day1");
    await vi.waitFor(() => expect(host.querySelector('[data-feed-day="Day1"]')?.textContent).toBe("fresh disk content"));
    expect(read).toHaveBeenCalledWith("journals/Day1.md");
    expect(loadedPage("Day0")).toBeDefined();
    expect(host.querySelector('[data-feed-day="Day1"]')?.hasAttribute("data-feed-retired")).toBe(false);
    expect(reloaded.style.minHeight).toBe("100px");
    if (separator) {
      await vi.waitFor(() => expect(resized.has(reloaded.firstElementChild!)).toBe(true));
      bodyHeight = 85;
      resized.get(reloaded.firstElementChild!)!([], {} as ResizeObserver);
    } else reloaded.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    expect(reloaded.style.minHeight).toBe("");
  } finally { disposeReopened?.(); dispose(); }
});
