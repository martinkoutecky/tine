import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { blk, page, mount, installBlockEditorLifecycle } from "./tests/blockEditorTestkit";
import { ensurePageLoaded, node, undo } from "./document";
import { setDoc } from "./document/model";
import { setGraphMeta } from "./graphSession";
import { resetPaneLayoutToSingle, restorePaneLayout } from "./navigation/panes";
import { setToasts, toasts } from "./toasts";
import * as find from "./inpageFind";
import { replaceActiveInPageFindMatch as single, replaceAllInPageFindMatches as all,
  setInPageReplaceOpen, setInPageReplaceText } from "./inpageReplace";
import { InPageFind } from "./references/view/InPageFind";

installBlockEditorLifecycle();
const registry = new Map<string, Range[]>();
const frames: FrameRequestCallback[] = [];
const centred: Element[] = [];
const snapshot = (name: string) => ({
  tabs: [{ history: [{ kind: "page" as const, name, pageKind: "page" as const }], pos: 0, pinned: false }], activeIndex: 0,
});
const enc = new TextEncoder();
const plain = (text: string, start = 0) => `<span data-so="${start}" data-se="${start + enc.encode(text).length}">${text}</span>`;
const row = (id: string, text = "needle") => {
  const inner = text.includes("<") ? text : plain(text);
  return `<div class="ls-block" data-block-id="${id}"><div class="block-content" data-rendered-block="${id}">${inner}</div></div>`;
};
const pane = () => document.querySelector("main")!;
const refresh = find.refreshInPageFindHighlights;
const active = () => registry.get("tine-find-active")?.[0]?.startContainer.parentElement?.closest(".ls-block");
const raws = () => ["a", "b", "c"].map(id => node(id)?.raw);
const changed = { replaced: 0, skipped: 0, refused: "changed" };
async function frame() {
  await Promise.resolve();
  for (const callback of frames.splice(0)) callback(0);
  await Promise.resolve();
  await Promise.resolve();
}
function show(a = "needle", b = "needle", html = row("a", a) + row("b", b), foreign = false, query = "needle") {
  ensurePageLoaded(page("P", foreign ? [blk("a", a)] : [blk("a", a), blk("b", b)]));
  if (foreign) ensurePageLoaded(page("Q", [blk("b", b), blk("c", b)]));
  pane().innerHTML = html;
  find.openInPageFind();
  find.setInPageFindQuery(query);
  return refresh();
}
function refuse() {
  const before = raws(), index = find.inPageFindActiveIndex();
  expect(single("X")).toEqual(changed);
  expect(raws()).toEqual(before);
  expect(find.inPageFindActiveIndex()).toBe(index);
  expect(toasts().at(-1)?.message).toBe("Matches changed; check the highlighted match and replace again");
}
function write(id: string, raw: string, action = single) {
  const before = raws();
  expect(action("X")).toEqual({ replaced: 1, skipped: 0 });
  expect(raws()).toEqual(before.map((value, i) => "abc"[i] === id ? raw : value));
  expect(undo()).toBe(true);
  expect(raws()).toEqual(before);
}
beforeEach(() => {
  resetPaneLayoutToSingle(snapshot("P"));
  document.body.innerHTML = '<main data-pane-id="main"></main>';
  vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
  vi.stubGlobal("CSS", { highlights: registry });
  vi.stubGlobal("Highlight", class extends Array<Range> {});
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value: () => [] });
  vi.spyOn(HTMLElement.prototype, "scrollIntoView").mockImplementation(function (this: HTMLElement) { centred.push(this); });
});
afterEach(() => {
  find.setInPageFindQuery("");
  find.closeInPageFind({ restoreFocus: false });
  frames.length = centred.length = 0;
  setInPageReplaceOpen(false);
  setInPageReplaceText("");
  setToasts([]);
  setGraphMeta(null);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

it("c3b2HeldFrameTest refuses a new match above the paint", () => {
  show("other");
  expect(active()?.getAttribute("data-block-id")).toBe("b");
  setDoc("byId", "a", "raw", "needle");
  pane().firstElementChild!.firstElementChild!.innerHTML = plain("needle");
  expect(find.inPageFindMatches()).toHaveLength(2);
  refuse();
  expect(active()).toBe(pane().firstElementChild);
});
it("c3b2AgainTest retries after repaint and skips a reintroduced match", () => {
  show("other");
  setDoc("byId", "a", "raw", "needle");
  pane().firstElementChild!.firstElementChild!.innerHTML = plain("needle");
  refuse();
  expect(single("needle!").replaced).toBe(1);
  pane().firstElementChild!.firstElementChild!.innerHTML = plain("needle!");
  expect(single("X").replaced).toBe(1);
  expect(raws()).toEqual(["needle!", "X", undefined]);
  expect(undo()).toBe(true);
  expect(raws()).toEqual(["needle!", "needle", undefined]);
});
it.each([single, all])("rechecks a short copy changed during the yield before candidate 41 with %s", async command => {
  ensurePageLoaded(page("P", [blk("a", "11")]));
  pane().innerHTML = row("other", "").repeat(40) + row("a", "1") + row("a", "11");
  find.openInPageFind();
  find.setInPageFindQuery("1");
  find.activateInPageFindIndex(1);
  await Promise.resolve();
  frames.length = 0;
  const paint = refresh();
  pane().children[40].firstElementChild!.innerHTML = '<i class="block-refs-count">1</i>' + plain("11");
  frames.shift()!(0);
  await paint;
  // Exact provenance catches the mid-yield active shift on single (refuses changed; second click writes X1)
  // and in All proves each prose `1` directly while ignoring the unclaimed badge `1`.
  if (command === single) {
    refuse();
    expect(single("X")).toEqual({ replaced: 1, skipped: 0 });
    expect(node("a")?.raw).toBe("X1");
  } else {
    expect(all("X")).toEqual({ replaced: 2, skipped: 0 });
    expect(node("a")?.raw).toBe("XX");
  }
});

it.each([single, all])("keeps split body hits replaceable across contiguous plain leaves with %s", async command => {
  const split = plain("nee", 0) + "<b>" + plain("dle", 3) + "</b>" + plain(" needle", 6);
  await show("needle needle", "other", row("a", split));
  expect(command("X")).toEqual({ replaced: command === single ? 1 : 2, skipped: 0 });
  expect(node("a")?.raw).toBe(command === single ? "X needle" : "X X");
  expect(undo()).toBe(true);
  expect(node("a")?.raw).toBe("needle needle");
});

it("c3b2YieldTest captures before the yield and drops superseded jobs", async () => {
  show("needle", "needle", row("a") + row("b").repeat(41));
  await frame();
  const job = refresh();
  setDoc("byId", "a", "raw", "needle twice");
  await frame();
  await job;
  refuse();
  const old = refresh();
  setDoc("byId", "a", "raw", "needle latest");
  const latest = refresh();
  const before = find.findPub();
  const pending = frames.splice(0);
  pending.pop()!(0);
  await latest;
  expect(find.findPub()).not.toBe(before);
  expect(find.findPub().active?.raw).toBe("needle latest");
  for (const cb of pending) cb(0);
  await old;
  expect(find.findPub().active?.raw).toBe("needle latest");
});
it("c1b2AccentTest catches an interval shift at ordinal zero", () => {
  setGraphMeta({ enable_search_remove_accents: false } as never);
  show("é e", "", row("a", "é e"), false, "e");
  expect(find.inPageFindMatches()[0].start).toBe(2);
  setGraphMeta({ enable_search_remove_accents: true } as never);
  expect(find.inPageFindMatches()[0].start).toBe(0);
  refuse();
});
it("c1b2PaneTest refuses both clicks once the opened Find pane closes (no fallback pane write)", () => {
  restorePaneLayout({ kind: "split", dir: "row", ratio: 0.5, children: [
    { kind: "pane", paneId: "main" }, { kind: "pane", paneId: "right" },
  ] }, new Map([["main", snapshot("P")], ["right", snapshot("R")]]), "right");
  show("needle", "other");
  expect(find.inPageFindOpenPaneId()).toBe("right");
  resetPaneLayoutToSingle(snapshot("P"));
  expect(find.inPageFindOpenPaneId()).toBeNull();
  refuse();
  refuse();
  expect(all("X")).toEqual(changed);
  expect(raws()[0]).toBe("needle");
});
it("intentTest honours Next before repaint", () => {
  show();
  find.stepInPageFind(1);
  write("b", "X");
});
it.each([0, 110])("intentTest Enter commits the draft at %i ms", async ms => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  const { root, dispose } = mount(() => <InPageFind />);
  try {
    show("needle", "other", row("a").repeat(41) + row("b", "other"));
    setInPageReplaceOpen(true);
    setInPageReplaceText("X");
    await Promise.resolve();
    const input = root.querySelector<HTMLInputElement>(".inpage-find-input")!;
    input.value = "other";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.advanceTimersByTimeAsync(ms);
    root.querySelector(".inpage-replace-input")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(raws()).toEqual(["needle", "X", undefined]);
  } finally { dispose(); }
});
it("liveTest writes the highlighted occurrence", () => {
  show();
  expect(active()).toBe(pane().firstElementChild);
  write("a", "X");
});
it("m1FoldedTest refuses single on an unmounted match (R7) while All writes via D0", () => {
  show("needle a", "", "");
  expect(single("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
  expect(raws()[0]).toBe("needle a");
  write("a", "X a", all);
});
it("c1b1FoldedRawTest refuses changed raw without a DOM record", () => {
  show("needle a", "", "");
  setDoc("byId", "a", "raw", "needle b");
  refuse();
});
it.each([false, true])("c1b3GainTest does not gain a row or ordinal, listed %s", async listed => {
  await show("needle", "needle needle", row("a") + (listed ? row("b") : ""), true);
  pane().innerHTML = row("a") + row("b", "needle needle");
  await Promise.resolve();
  expect(all("X")).toEqual({ replaced: listed ? 2 : 1, skipped: 0 });
  expect(raws()).toEqual(["X", listed ? "X needle" : "needle needle", "needle needle"]);
  expect(undo()).toBe(true);
  expect(raws()).toEqual(["needle", "needle needle", "needle needle"]);
});
it.each(["same task", "held frame", "id swap"])("c4b2RemovedTest subtracts a removed row, %s", async mode => {
  show("needle", "needle", row("a") + row("b"), true);
  if (mode !== "same task") await Promise.resolve();
  if (mode === "id swap") pane().lastElementChild!.setAttribute("data-block-id", "c");
  else pane().lastElementChild!.remove();
  if (mode === "held frame") await Promise.resolve();
  expect(find.inPageFindMatches()).toHaveLength(2);
  write("a", "X", all);
});
for (const action of [single, all]) {
  it.each([
    ["references", '<aside data-inpage-find-references="linked">' + row("b") + "</aside>"],
    ["retired day", '<section data-feed-day="retired">' + row("b") + "</section>"],
    ["surface", '<div data-inpage-find-surface="result">' + row("b") + "</div>"],
    ["macro", row("b").replace("block-content", "block-content macro-host")],
  ])(action.name + " cannot keep a removed result via %s", async (_, excluded) => {
    await show("other", "needle", row("b"), true);
    pane().innerHTML = excluded;
    expect(action("X")).toEqual(action === single ? changed : { replaced: 0, skipped: 0, refused: "no-match" });
    expect(raws()).toEqual(["other", "needle", "needle"]);
  });
  it(action.name + " accepts a later live copy after an excluded one", async () => {
    await show("other", "needle", '<aside data-inpage-find-references="linked">' + row("b") + "</aside>" + row("b"), true);
    write("b", "X", action);
  });
}
it.each(["opening", "pending", "gone"])("c1b4UnsettledTest refuses while %s", async mode => {
  show("", "needle", row("b"), true);
  if (mode !== "opening") {
    await Promise.resolve();
    if (mode === "gone") pane().firstElementChild!.remove();
    else { pane().insertAdjacentHTML("beforeend", row("b")); await Promise.resolve(); }
  }
  refuse();
});
it("c1b4SettledTest writes a mounted live embed", async () => {
  await show("", "needle", row("b"), true);
  write("b", "X");
});
it("c4b3ClearTest preserves intent across unmount clear so remount + edit refuses", async () => {
  await show("other");
  const before = find.findPub();
  pane().replaceChildren();
  await frame();
  const cleared = find.findPub();
  expect(cleared).not.toBe(before);
  expect(cleared).toMatchObject({ intent: before.intent, drawn: false, activeHit: null });
  pane().innerHTML = row("a") + row("b");
  setDoc("byId", "a", "raw", "needle");
  expect(find.findPub()).toBe(cleared);
  refuse();
});
it.each(["short", "editing", "full", "reverse", "reference", "none"])("c1b5ShortFirstTest %s", async kind => {
  const full = row("a", "needle needle");
  const first = kind === "editing" ? '<div class="ls-block" data-block-id="a"></div>'
    : kind === "reference" ? `<aside data-inpage-find-references="linked">${full}</aside>`
    : kind === "short" || kind === "none" ? row("a") : full;
  show("needle needle", "", first + (kind === "none" ? "" : full));
  if (kind === "reverse") pane().prepend(pane().lastElementChild!);
  find.stepInPageFind(1);
  await frame();
  const copies = pane().querySelectorAll(".ls-block");
  const target = copies[["short", "editing", "reference"].includes(kind) ? 1 : 0];
  expect(centred).toEqual([target]);
  expect(active()).toBe(kind === "none" ? undefined : target);
  expect([...pane().querySelectorAll(".inpage-find-active-block")]).toEqual(kind === "none" ? [] : [target]);
  if (kind === "full" || kind === "reverse") expect(registry.get("tine-find")).toHaveLength(3);
});
it.each([false, true])("macro hosts draw outline hits only, DOM-only %s", async foreign => {
  const id = foreign ? "b" : "a";
  const macro = row(id).replace("block-content", "block-content macro-host");
  await show(foreign ? "" : "needle", foreign ? "needle" : "", macro, foreign);
  expect(find.inPageFindMatches()).toHaveLength(foreign ? 0 : 1);
  expect(active()).toBe(foreign ? undefined : pane().firstElementChild);
  for (const first of [true, false]) {
    pane().innerHTML = first ? macro + row(id) : row(id) + macro;
    await frame();
    find.setInPageFindQuery("needle");
    centred.length = 0;
    await frame();
    const target = pane().children[foreign && first ? 1 : 0];
    expect(centred).toEqual([target]);
    expect(active()).toBe(target);
    expect(registry.get("tine-find")).toHaveLength(1);
  }
});
it("c1b5RaceTest drops a held reveal when the list moves", async () => {
  show("other");
  setDoc("byId", "a", "raw", "needle");
  pane().firstElementChild!.firstElementChild!.textContent = "needle";
  await frame();
  expect(centred).toEqual([]);
  expect(active()).toBe(pane().firstElementChild);
});
it.each([100, 4000])("bounds paint and mount checks for %i hits", async count => {
  const hits = count / 50;
  const raw = "needle ".repeat(hits);
  const blocks = Array.from({ length: 50 }, (_, i) => blk(String(i), raw));
  ensurePageLoaded(page("P", blocks.slice(0, -1)));
  ensurePageLoaded(page("Q", blocks.slice(-1)));
  pane().innerHTML = blocks.map(block => row(block.id, raw)).join("");
  find.openInPageFind();
  find.setInPageFindQuery("needle");
  await frame();
  await frame();
  expect(find.inPageFindMatches()).toHaveLength(count);
  const counters = find.findCountsForTests;
  const { paints, copies, mounted } = counters;
  const start = performance.now();
  const paint = refresh();
  await frame();
  await paint;
  const painted = performance.now();
  expect(counters.paints - paints).toBe(1);
  expect(counters.copies - copies).toBe(1);
  expect(find.findPub().drawn).toBe(true);
  const result = all("X");
  const end = performance.now();
  expect(result).toEqual({ replaced: count, skipped: 0 });
  expect(counters.mounted - mounted).toBe(hits);
  expect(blocks.every(block => node(block.id)?.raw === "X ".repeat(hits))).toBe(true);
  expect(undo()).toBe(true);
  expect(blocks.every(block => node(block.id)?.raw === raw)).toBe(true);
  console.log(count, "hits, paint ms", painted - start, "Replace All ms", end - painted);
});
it("submits both copies to the overlay, active last", () => {
  vi.stubGlobal("Highlight", undefined);
  const submitted: Node[] = [];
  Object.defineProperty(Range.prototype, "getClientRects", { configurable: true, value(this: Range) {
    submitted.push(this.startContainer); return [];
  } });
  show("needle", "", row("a").repeat(2));
  expect(submitted).toEqual([...pane().querySelectorAll(".block-content span")].reverse().map(el => el.firstChild));
});

it("the editing parent cannot borrow the child's drawing for Replace", async () => {
  const parent = '<div class="ls-block" data-block-id="a"><textarea></textarea>' + row("b", "needle child") + '</div>';
  await show("needle parent", "needle child", parent + row("a", "needle parent"));
  find.activateInPageFindIndex(0);
  await frame();
  const copy = pane().lastElementChild!;
  expect(active()).toBe(copy);
  expect(centred.at(-1)).toBe(copy);
  expect(registry.get("tine-find")).toHaveLength(1);
  expect(single("X").replaced).toBe(1);
  expect(raws().slice(0, 2)).toEqual(["X parent", "needle child"]);
});

it("indexes the DOM-only parent's own read copy after an editing copy", async () => {
  const parent = '<div class="ls-block" data-block-id="b"><textarea></textarea>' + row("c", "needle") + '</div>';
  await show("other", "needle needle", parent + row("b", "needle needle"), true);
  expect(find.inPageFindMatches().filter(m => m.blockId === "b").map(m => m.ordinalInBlock)).toEqual([0, 1]);
  expect(active()?.getAttribute("data-block-id")).toBe("c");
  find.activateInPageFindIndex(1);
  await frame();
  expect(active()).toBe(pane().lastElementChild);
  expect(all("X")).toEqual({ replaced: 3, skipped: 0 });
  expect(raws()).toEqual(["other", "X X", "X needle"]);
  expect(undo()).toBe(true);
  expect(raws()).toEqual(["other", "needle needle", "needle needle"]);
});

it.each(["sheet-title-cell", "sheet-body-cell"])("draws the own root of a %s without borrowing a field cell", async kind => {
  const content = kind === "sheet-title-cell" ? "sheet-cell-body" : "block-content";
  const field = '<div class="ls-block" data-block-id="a"><div class="sheet-cell sheet-field-cell" data-block-id="b"><div class="block-content">needle</div></div></div>';
  const sheet = '<div class="sheet-cell ' + kind + '" data-block-id="a"><div class="' + content + '">needle</div></div>';
  await show("needle", "other", field + sheet);
  expect(registry.get("tine-find-active")?.[0]?.startContainer.parentElement?.closest(".sheet-cell")).toBe(pane().lastElementChild);
  expect(find.inPageFindMatches()).toHaveLength(1);
});

it.each([100, 500, 1000])("Replace All scans the pane once for %i distinct displayed rows", async count => {
  ensurePageLoaded(page("P", [blk("a", "other")]));
  const blocks = Array.from({ length: count }, (_, i) => blk("row" + i, "needle"));
  ensurePageLoaded(page("Q", blocks));
  pane().innerHTML = blocks.map(block => row(block.id)).join("");
  find.openInPageFind();
  find.setInPageFindQuery("needle");
  await frame();
  await frame();
  expect(find.inPageFindMatches()).toHaveLength(count);
  const counters = find.findCountsForTests;
  const { mounted, scans } = counters;
  const start = performance.now();
  const result = all("X");
  console.log(count, "distinct hits, All ms", performance.now() - start);
  expect(result).toEqual({ replaced: count, skipped: 0 });
  expect(counters.mounted - mounted).toBe(count);
  expect(counters.scans - scans).toBe(1);
  expect(blocks.every(block => node(block.id)?.raw === "X")).toBe(true);
  expect(undo()).toBe(true);
  expect(blocks.every(block => node(block.id)?.raw === "needle")).toBe(true);
}, 20000);

it.each([100, 500, 1000])("Replace All scans once for %i repeated hits", async count => {
  const text = "needle ".repeat(count);
  await show("other", text, row("b", text), true);
  expect(find.inPageFindMatches()).toHaveLength(count);
  const counters = find.findCountsForTests;
  const { mounted, scans } = counters;
  const start = performance.now();
  const result = all("X");
  console.log(count, "repeated hits, All ms", performance.now() - start);
  expect(counters.mounted - mounted).toBe(count);
  expect(counters.scans - scans).toBe(1);
  expect(result).toEqual({ replaced: count, skipped: 0 });
  expect(node("b")?.raw).toBe("X ".repeat(count));
  expect(undo()).toBe(true);
  expect(node("b")?.raw).toBe(text);
});
it.each(["no editor", "leaf", "expanded", "editor second"].flatMap(kind =>
  ["1 alpha 1 beta", "1\nsecret:: 1", "1\nsecret:: 1 \ue001"].map(raw => ({ kind, raw }))
))("a badge cannot redirect a DOM-only edit with $kind in $raw (exact prose only)", async ({ kind, raw }) => {
  setGraphMeta({ block_hidden_properties: ["secret"] } as Parameters<typeof setGraphMeta>[0]);
  try {
    const child = kind === "expanded" ? row("c", "other") : "";
    const parent = kind === "no editor" ? "" : '<div class="ls-block" data-block-id="b"><textarea></textarea>' + child + '</div>';
    const body = raw.split("\n")[0];
    const copy = row("b", '<a class="block-refs-count">1</a>' + plain(body));
    await show("other", raw, kind === "editor second" ? copy + parent : parent + copy, true, "1");
    expect(find.inPageFindMatches().map(m => m.ordinalInBlock)).toEqual(body === "1" ? [0, 1] : [0, 1, 2]);
    find.activateInPageFindIndex(1);
    await frame();
    expect(registry.get("tine-find-active")?.[0]?.startContainer.textContent).toBe(body);
    // Single replaces ONLY the highlighted exact prose `1`, never touching hidden `secret:: 1`.
    expect(single("X")).toEqual({ replaced: 1, skipped: 0 });
    expect(raws()[1]).toBe(raw.replace("1", "X"));
    expect(undo()).toBe(true);
    expect(raws()[1]).toBe(raw);
    // All replaces exact prose `1`s and skips the badge `1`, leaving `secret:: 1` untouched.
    const proseHits = body === "1" ? 1 : 2;
    expect(all("X")).toEqual({ replaced: proseHits, skipped: 1 });
    expect(raws()[1]).toBe(body.replaceAll("1", "X") + raw.slice(body.length));
  } finally { setGraphMeta(null); }
});

const countBadge = '<a class="block-refs-count">1</a>';
it("a new query (X1) writes at once after badge removal, while unchanged intent refuses", async () => {
  const raw = "1111 other";
  await show(raw, "none", row("a", countBadge + plain(raw)), false, "11");
  const published = find.findPub();
  pane().innerHTML = row("a", raw);
  expect(find.findPub()).toBe(published);
  // Same intent after DOM changed from badge-crossing (null activeHit) to exact -> refuses changed.
  refuse();
  // New query bumps intent (X1) -> paints and writes immediately.
  find.setInPageFindQuery("other");
  find.setInPageFindQuery("11");
  write("a", "X11 other");
});
it("a painted badge shifting ordinal 1 writes the exact highlighted slice 1X1 (Check 3 B1)", async () => {
  await show("1111", "other", row("a", countBadge + plain("1111")), false, "11");
  find.stepInPageFind(1);
  await refresh();
  const range = registry.get("tine-find-active")![0];
  expect([range.startContainer.textContent, range.startOffset, range.endOffset]).toEqual(["1111", 1, 3]);
  // Exact provenance proves raw [1, 3) -> writes 1X1 (the exact highlighted characters!).
  write("a", "1X1");
  find.activateInPageFindIndex(1);
  await refresh();
  pane().querySelector(".block-refs-count")!.remove();
  // Removing badge shifts highlighted hit without new intent -> refuses changed.
  refuse();
  await refresh();
  expect(single("X").replaced).toBe(1);
  expect(raws()[0]).toBe("11X");
});
it("a conflicting embed with overlapping exact hits skips the block in All (exception X2, Check 4 M2)", async () => {
  const embed = '<div class="embed">' + row("a", countBadge + plain("1111")) + "</div>";
  await show("1111", "11", row("a", "1111") + embed + row("b", "11"), false, "11");
  expect(active()).toBe(pane().firstElementChild);
  // All sees copy 1 ([0,2), [2,4)) overlapping copy 2 ([1,3)) -> skips block `a`, writes `b`.
  expect(all("X")).toEqual({ replaced: 1, skipped: 2 });
  expect(raws()).toEqual(["1111", "X", undefined]);
  expect(undo()).toBe(true);
  expect(raws()).toEqual(["1111", "11", undefined]);
});
it("an author before a badge does not prevent an unshifted word edit", async () => {
  await show("needle", "other", row("a", '<span class="author-chip">Ada</span>' + countBadge + plain("needle")));
  write("a", "X");
});
it("a reference panel cannot veto an eligible outline hit", async () => {
  await show("11", "other", row("a", "11") + '<aside data-inpage-find-references="linked">' + row("a", countBadge + plain("11")) + '</aside>', false, "11");
  write("a", "X", all);
});
it("a hit spanning the badge and body cannot replace the first pair inside the body", async () => {
  const raw = "11 alpha";
  await show("other", raw, row("b", '<a class="block-refs-count">1</a>' + plain(raw)), true, "11");
  expect(find.inPageFindMatches()).toHaveLength(1);
  expect(single("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
  expect(all("X")).toEqual({ replaced: 0, skipped: 1, refused: "unprovable" });
  expect(raws()[1]).toBe(raw);
});
