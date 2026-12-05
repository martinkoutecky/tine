import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { PaneTree } from "../App";
import { backend, type GraphChange } from "../backend";
import { openTineLink } from "../deepLinkNavigation";
import { applyGraphChange, applyGraphChangesBulk, bindHost, flushAll, resetStore } from "../document";
import { applyConfigDerivedState } from "../graph";
import { graphIdentity, graphReads } from "../graphForwards";
import { graphMeta } from "../graphSession";
import { resyncCurrentDayForTest } from "../journal";
import { openJournalDay, openTodayInSidebar } from "../journalsNavigation";
import { openMockGraph } from "../mockGraph";
import { mockPageHost } from "../mockPageHost";
import { open, paneRouter, resetPaneLayoutToSingle } from "../navigation";
import { refreshPageIndex } from "../pageIndex";
import { maybeEditorIn } from "../tests/editorDriver";
import { applySidebarSession, setRightSidebarItemCollapsed } from "../ui";
import { CalendarJump } from "./CalendarJump";
import { RightSidebar } from "./RightSidebar";
import { TagPageTable } from "./TagPageTable";

const markdown = "journals/2026_11_09.md";
const org = "journals/2026_11_09.org";
const older = "journals/2026_11_03.md";
const claim = "pages/Filed under.md";
const home = { name: "Trial", pageKind: "page", path: "pages/Trial.md" } as const;
let dispose: (() => void) | undefined;
let receiveMail: Parameters<ReturnType<typeof backend>["onPageMail"]>[0] | undefined;

afterEach(() => {
  dispose?.();
  dispose = undefined;
  applySidebarSession({ right: false, items: [] });
  resetStore();
  resetPaneLayoutToSingle();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  resyncCurrentDayForTest();
  vi.restoreAllMocks();
  document.body.replaceChildren();
});

async function fixture(title = "yyyy-MM-dd") {
  const NativeEncoder = TextEncoder;
  vi.stubGlobal("TextEncoder", class extends NativeEncoder {
    encode(value?: string) { return Uint8Array.from(super.encode(value)); }
  });
  const config = (title: string, file = "yyyy_MM_dd") =>
    `{:journal/page-title-format "${title}" :journal/file-name-format "${file}"}`;
  const graph = openMockGraph(new Map([
    [home.path, "- Home body\n"], [markdown, "- Markdown keeper\n"], [org, "* Org sibling\n"],
    [older, "- Earlier journal\n"], [claim, "title:: 2026-11-04\n- Retitle this\n"],
    ["logseq/config.edn", config(title)],
  ]));
  const reads = graphReads(graph.read);
  const host = mockPageHost(graph, () => "Test host refusal");
  const stopMail = await host.onPageMail(mail => receiveMail?.(mail));
  const api = backend();
  const select = vi.spyOn(api, "journalDay").mockImplementation(reads.journalDay);
  vi.spyOn(api, "getPage").mockImplementation(reads.getPage);
  vi.spyOn(api, "getPageByPath").mockImplementation(reads.getPageByPath);
  vi.spyOn(api, "pageInventory").mockImplementation(reads.pageInventory);
  vi.spyOn(api as Required<typeof api>, "nameSnapshot").mockImplementation(reads.nameSnapshot);
  vi.spyOn(api, "tagTableAvailable").mockResolvedValue(true);
  vi.spyOn(api, "pageWindowReloaded").mockImplementation(host.pageWindowReloaded);
  vi.spyOn(api, "pageOpen").mockImplementation(host.pageOpen);
  vi.spyOn(api, "pageSubmit").mockImplementation(host.pageSubmit);
  vi.spyOn(api, "pageClose").mockImplementation(host.pageClose);
  vi.spyOn(api, "pageWait").mockImplementation(host.pageWait);
  vi.spyOn(api, "pageSaveNow").mockImplementation(host.pageSaveNow);
  vi.spyOn(api, "pageOwed").mockImplementation(host.pageOwed);
  vi.spyOn(api, "onPageMail").mockImplementation(async receive => { receiveMail = receive; return () => {}; });
  vi.spyOn(api, "graphBindingGeneration").mockReturnValue(1);
  const setDay = (date: number) => {
    vi.setSystemTime(new Date(2026, 10, date, 12));
    resyncCurrentDayForTest();
  };
  vi.useFakeTimers({ toFake: ["Date"] });
  setDay(9);
  const { meta } = await graphIdentity(graph.read);
  applyConfigDerivedState({ ...meta, root: "/journal-view-test" }, null);
  await bindHost();
  await refreshPageIndex();
  const router = paneRouter("main");
  router.openPageTarget(home, { inPlace: true });
  const root = document.body.appendChild(document.createElement("div"));
  const unmount = render(() => <>
    <CalendarJump /><PaneTree node={{ kind: "pane", paneId: "main" }} path={[]} />
    <RightSidebar /><TagPageTable pageName="Trial" />
  </>, root);
  dispose = () => { unmount(); stopMail(); graph.current().retire(); };
  const pane = () => root.querySelector(".main-content")!;
  const card = () => root.querySelector(".rs-item-body")!;
  const show = (body: () => Element, text: string) => vi.waitFor(() => expect(body()?.textContent).toContain(text));
  const read = async (path: string) => (await graph.current().page(path)).page;
  const disk = (path: string, text: string | null) => graph.current().write(path, text);
  let publication = 1;
  const publishDays = (...journalDays: number[]) => applyGraphChangesBulk({
    changes: [], answers: { rev: String(++publication), inventoryChanged: false, blockRefCounts: {}, journalDays },
  });
  const publish = (path: string, overrides: Partial<GraphChange> = {}) => applyGraphChange({
    name: title === "yyyy-MM" ? "2026-11" : "2026-11-09", path, kind: "journal", created: false, removed: false, ...overrides,
  });
  const changeFormat = async (nextTitle: string, file?: string) => {
    await disk("logseq/config.edn", config(nextTitle, file));
    const { meta } = await graphIdentity(graph.read);
    applyConfigDerivedState({ ...meta, root: "/journal-view-test" }, graphMeta());
  };
  const writeLine = async (body: () => Element, path: string, text: string) => {
    const editor = await vi.waitFor(() => {
      const current = maybeEditorIn(body());
      if (current) return current;
      const button = body()?.querySelector<HTMLButtonElement>(".page-trailing-block-target");
      expect(button).toBeTruthy();
      button!.click();
      const created = maybeEditorIn(body());
      expect(created).toBeTruthy();
      return created!;
    });
    editor.input(text);
    editor.element.blur();
    expect(await flushAll()).toBe(true);
    expect((await read(path))?.blocks.some(block => block.raw === text)).toBe(true);
  };
  const calendar = async (date: string, sidebar = false) => {
    root.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
    const cell = [...root.querySelectorAll<HTMLButtonElement>(".dp-cell")].find(button => button.textContent?.trim() === date)!;
    cell.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: sidebar }));
  };
  const addRow = () => root.querySelector<HTMLButtonElement>(".tag-page-table button.sheet-add-row-ghost")!.click();
  await show(pane, "Home body");
  return { router, pane, card, show, read, disk, publish, publishDays, changeFormat, writeLine, calendar, addRow, select, setDay };
}

describe("refresh_only_own_file", () => {
  async function lowerClaim(title = "yyyy-MM") {
    const f = await fixture(title);
    await f.disk(markdown, null);
    await f.disk(org, null);
    await f.disk(claim, "title:: 2026-11-09\n- Lower priority claimant\n");
    return f;
  }

  it.each([false, true])("refreshes a held day from a claimant-only publication (sidebar %s)", async sidebar => {
    const f = await lowerClaim();
    const body = sidebar ? f.card : f.pane;
    await f.calendar("9", sidebar);
    await f.show(body, "Lower priority claimant");
    f.select.mockClear();
    await f.publishDays(20261103);
    expect(f.select).not.toHaveBeenCalled();
    await f.disk(markdown, "- Higher priority claimant\n");
    await f.publishDays(20261109);
    await f.show(body, "Higher priority claimant");
    await f.writeLine(body, markdown, "Written after the claimant changed");
    expect((await f.read(claim))?.blocks[0].raw).toBe("Lower priority claimant");
  });

  it("releases a clean editor when the published claimant changes", async () => {
    const f = await lowerClaim();
    await f.calendar("9");
    await f.show(f.pane, "Lower priority claimant");
    const block = f.pane().querySelector<HTMLElement>(".block-content")!;
    block.dispatchEvent(new MouseEvent("mousedown", { button: 0, bubbles: true }));
    document.documentElement.dispatchEvent(new MouseEvent("mouseup", { button: 0, bubbles: true }));
    await vi.waitFor(() => expect(maybeEditorIn(f.pane())).toBeTruthy());
    expect(await flushAll()).toBe(true);
    await f.disk(markdown, "- Higher priority claimant\n");
    await f.publishDays(20261109);
    await f.show(f.pane, "Higher priority claimant");
    await f.writeLine(f.pane, markdown, "Written after the clean editor released");
    expect((await f.read(claim))?.blocks[0].raw).toBe("Lower priority claimant");
  });

  it.each(["history", "closed tab", "collapsed card"])("selects again when shown from %s", async source => {
    const f = await lowerClaim("yyyy-MM-dd");
    const sidebar = source === "collapsed card";
    const body = sidebar ? f.card : f.pane;
    if (source === "closed tab") f.router.openInNewTab({ kind: "page", ...home }, true);
    await f.calendar("9", sidebar);
    await f.show(body, "Lower priority claimant");
    if (sidebar) setRightSidebarItemCollapsed(0, true);
    else if (source === "closed tab") await f.router.closeTab(f.router.activeId());
    else f.router.goBack();
    await f.disk(markdown, "- Higher priority claimant\n");
    await f.publishDays(20261109);
    if (sidebar) setRightSidebarItemCollapsed(0, false);
    else if (source === "closed tab") f.router.reopenClosedTab();
    else f.router.goForward();
    await f.show(body, "Higher priority claimant");
    await f.writeLine(body, markdown, "Written after showing the day again");
    expect((await f.read(claim))?.blocks[0].raw).toBe("Lower priority claimant");
  });
});

describe("stale_held_view", () => {
  it("moves a day card to the remaining file when the logical name survives deletion", async () => {
    const f = await fixture();
    await f.calendar("9", true);
    await f.show(f.card, "Markdown keeper");
    await f.disk(markdown, null);
    await applyGraphChangesBulk({ changes: [], answers: { rev: "2", inventoryChanged: false, blockRefCounts: {}, removedPaths: [markdown] } });
    await f.show(f.card, "Org sibling");
    await f.writeLine(f.card, org, "Saved after the published removal");
    expect(await f.read(markdown)).toBeNull();
  });

  it.each(["deleted", "renamed"])("reopens a focused App Capture when its file was %s", async action => {
    const f = await fixture();
    await openTineLink({ kind: "url", url: "tine://capture" });
    await vi.waitFor(() => expect(maybeEditorIn(f.pane())).toBeTruthy());
    if (action === "renamed") await f.disk("journals/2026_11_11.md", "- Markdown keeper\n");
    await f.disk(markdown, null);
    await f.publish(markdown, { removed: true });
    await f.show(f.pane, "Org sibling");
    await f.writeLine(f.pane, org, "Saved to the current claimant");
    expect(await f.read(markdown)).toBeNull();
  });

  it("keeps a removed exact zoom unavailable and reselects the day through history", async () => {
    const f = await fixture();
    await f.calendar("9");
    await f.show(f.pane, "Markdown keeper");
    const block = f.pane().querySelector<HTMLElement>(".ls-block[data-block-id]")!.dataset.blockId!;
    await f.disk(markdown, null);
    open(block);
    await f.show(f.pane, "no longer available at that path");
    await f.publish(markdown, { removed: true });
    expect(maybeEditorIn(f.pane())).toBeFalsy();
    f.router.goBack();
    await f.show(f.pane, "Org sibling");
    f.router.goBack();
    await f.show(f.pane, "Home body");
    f.router.goForward();
    await f.writeLine(f.pane, org, "Saved by day after Forward");
    expect(await f.read(markdown)).toBeNull();
  });

  it.each([false, true])("materializes a mounted proposal using the new filename format (sidebar %s)", async sidebar => {
    const f = await fixture();
    const body = sidebar ? f.card : f.pane;
    await f.calendar("10", sidebar);
    await vi.waitFor(() => expect(body()?.querySelector(".page-trailing-block-target")).toBeTruthy());
    await f.changeFormat("yyyy-MM-dd", "dd.MM.yyyy");
    await f.writeLine(body, "journals/10.11.2026.md", "Saved using the current proposal");
    expect(await f.read("journals/2026_11_10.md")).toBeNull();
  });

  it("saves after a title-format change between App Capture and Calendar", async () => {
    const f = await fixture("yyyy-MM");
    await openTineLink({ kind: "url", url: "tine://capture" });
    await vi.waitFor(() => expect(maybeEditorIn(f.pane())).toBeTruthy());
    await f.changeFormat("yyyy-MM-dd");
    await f.calendar("9");
    await vi.waitFor(() => expect(f.router.route()).toMatchObject({ name: "2026-11-09", path: markdown }));
    await f.writeLine(f.pane, markdown, "Saved after the title changed");
  });

  it("keeps the file Calendar selected ahead of a late deletion publication", async () => {
    const f = await fixture();
    await f.calendar("9");
    await f.show(f.pane, "Markdown keeper");
    await f.disk(markdown, null);
    await f.calendar("9");
    await f.show(f.pane, "Org sibling");
    await f.publish(markdown, { removed: true });
    await f.show(f.pane, "Org sibling");
    await f.writeLine(f.pane, org, "Saved after late publication");
    expect(await f.read(markdown)).toBeNull();
  });

  it("shows a new proposal after the old claimant moves to another day", async () => {
    const f = await fixture();
    await f.calendar("4", true);
    await f.show(f.card, "Retitle this");
    await f.disk(claim, "title:: 2026-11-09\n- Moved to November 9\n");
    await f.publish(claim);
    await vi.waitFor(() => expect(f.card()?.textContent).not.toContain("Retitle this"));
    await f.writeLine(f.card, "journals/2026_11_04.md", "Saved to November 4");
    expect((await f.read(claim))?.blocks[0].raw).toBe("Moved to November 9");
  });

  it("keeps an exact card's file through a title change and makes it unavailable on deletion", async () => {
    const f = await fixture();
    open({ name: "2026-11-09", pageKind: "journal", path: org }, "sidebar");
    await f.show(f.card, "Org sibling");
    await f.changeFormat("yyyy-MM");
    await f.writeLine(f.card, org, "Saved in the retitled exact file");
    await f.disk(org, null);
    await f.publish(org, { name: "2026-11", removed: true });
    await f.show(f.card, "no longer available at that path");
    expect(await f.read(org)).toBeNull();
  });
});

it("gives a new exact card the same-title slot and saves its own file", async () => {
  const f = await fixture();
  await f.calendar("9");
  await f.show(f.pane, "Markdown keeper");
  f.select.mockClear();
  open({ name: "2026-11-09", pageKind: "journal", path: org }, "sidebar");
  await f.show(f.card, "Org sibling");
  expect(f.select).not.toHaveBeenCalled();
  expect(f.pane().textContent).not.toContain("Markdown keeper");
  await f.writeLine(f.card, org, "Saved in the exact card");
  expect((await f.read(markdown))?.blocks[0].raw).toBe("Markdown keeper");
});

it("gives a written journal link the new sidebar slot beside a selected day", async () => {
  const f = await fixture("yyyy-MM");
  await f.calendar("9");
  await f.show(f.pane, "Markdown keeper");
  open({ name: "2026-11", pageKind: "journal" }, "sidebar");
  await f.show(f.card, "Earlier journal");
  await f.writeLine(f.card, older, "Saved through the written title");
  expect((await f.read(markdown))?.blocks[0].raw).toBe("Markdown keeper");
});

it("keeps a selected card editable when a different day with the same title arrives", async () => {
  const f = await fixture("yyyy-MM");
  await f.calendar("9", true);
  await f.show(f.card, "Markdown keeper");
  const incoming = "journals/2026_11_10.md";
  await f.disk(incoming, "- Another day in this month\n");
  await f.publish(incoming, { created: true });
  await f.show(f.card, "Markdown keeper");
  await f.writeLine(f.card, markdown, "Saved after the other day arrived");
  expect((await f.read(incoming))?.blocks[0].raw).toBe("Another day in this month");
});

it("admits one clean title slot when a format change gives two mounted days the same title", async () => {
  const f = await fixture();
  await f.calendar("3");
  await f.show(f.pane, "Earlier journal");
  await f.calendar("9", true);
  await f.show(f.card, "Markdown keeper");
  await f.changeFormat("yyyy-MM");
  const owner = await vi.waitFor(() => {
    expect(f.router.route()).toMatchObject({ name: "2026-11" });
    expect(f.pane().textContent).not.toContain("unsaved work");
    expect(f.card().textContent).not.toContain("unsaved work");
    const paneShowsFile = f.pane().textContent?.includes("Earlier journal");
    const cardShowsFile = f.card().textContent?.includes("Markdown keeper");
    expect(Number(!!paneShowsFile) + Number(!!cardShowsFile)).toBe(1);
    return paneShowsFile ? { body: f.pane, path: older } : { body: f.card, path: markdown };
  });
  await f.writeLine(owner.body, owner.path, "Saved in the surviving view");
});

it("keeps a vacant card editable after Add Row writes another day of the same title", async () => {
  const f = await fixture("yyyy-MM");
  await f.calendar("10", true);
  await vi.waitFor(() => expect(f.card()?.querySelector(".page-trailing-block-target")).toBeTruthy());
  f.addRow();
  await vi.waitFor(async () => expect((await f.read(markdown))?.blocks.at(-1)?.raw.trim()).toBe("#Trial"));
  await f.writeLine(f.card, "journals/2026_11_10.md", "Saved in the retained day card");
});

it("opens Sidebar Today after an edit reached disk in an earlier same-title file", async () => {
  const f = await fixture("yyyy-MM");
  open({ name: "2026-11", pageKind: "journal", path: older });
  await f.show(f.pane, "Earlier journal");
  await f.writeLine(f.pane, older, "Earlier day edit");
  openTodayInSidebar();
  await f.show(f.card, "Markdown keeper");
  await f.writeLine(f.card, markdown, "Saved in Sidebar Today");
});

it("reveals the Add Row receipt in a same-title journal pane", async () => {
  const f = await fixture("yyyy-MM");
  f.setDay(3);
  await openJournalDay(20261103);
  await f.show(f.pane, "Earlier journal");
  f.setDay(9);
  f.addRow();
  await f.show(f.pane, "Markdown keeper");
  await vi.waitFor(() => expect(maybeEditorIn(f.pane())?.value().trim()).toBe("#Trial"));
  expect((await f.read(markdown))?.blocks.at(-1)?.raw.trim()).toBe("#Trial");
  expect((await f.read(older))?.blocks).toHaveLength(1);
});

it.each(["MMM dd", "yyyy-MM-dd"])("writes Add Row after App Capture with format %s", async title => {
  const f = await fixture(title);
  await openTineLink({ kind: "url", url: "tine://capture" });
  await vi.waitFor(() => expect(maybeEditorIn(f.pane())).toBeTruthy());
  f.addRow();
  await vi.waitFor(async () => expect((await f.read(markdown))?.blocks.some(block => block.raw.trim() === "#Trial")).toBe(true));
});
