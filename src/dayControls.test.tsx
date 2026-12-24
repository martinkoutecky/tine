// Today is one page. A capture that creates the day gets the daily template first
// (GH #1095); a control that means a day opens that day, never a page that holds
// its date as `alias::`; and there is a command for today's page (GH #1061).
// Runs over the browser core and its page host, and reads the files as the user
// would find them.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { openMockGraph } from "./backends/mockGraph";
import { graphReads, graphStoreReads } from "./backends/graphForwards";
import { bindFileHost } from "./components/fileHost.test.support";
import { loadSingle } from "./document/workingSet";
import { fromRow } from "./names";
import type { BlockDto, GraphMeta, PageRead } from "./types";
import { doc } from "./document/model";
import { appendToTodayJournal, captureToPage, editingId, flushPage, loadedPage, resetStore, setRaw, startEditing } from "./document";
import { PageView, TagPageTable } from "./render/Page";
import "./graph";
import { setGraphMeta } from "./graphSession";
import { openTineLink } from "./shell/deepLinkNavigation";
import { goAdjacentJournal, paletteCommands, commandDefaults, runGlobalCommand } from "./actions/keybindings";
import { CalendarJump } from "./components/CalendarJump";
import { current, openJournalsFromClick } from "./navigation";
import { resetTabsToJournals } from "./navigation/router";
import { applySidebarSession, rightSidebar } from "./ui";
import { initParser } from "./text/parse";
import { setToasts } from "./toasts";
import { msg, renderEnglish } from "./i18n";

const TODAY = "journals/2026_11_09.md";
const WORK = "pages/Work.md";

beforeAll(() => initParser());
beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 9, 12));
});
afterEach(() => {
  applySidebarSession({ right: false, items: [] });
  setGraphMeta(null);
  resetStore();
  resetTabsToJournals();
  setToasts([]);
  vi.restoreAllMocks();
  vi.useRealTimers();
  document.body.innerHTML = "";
});

/** Open `files` as the graph: the core answers reads and names, a fake disk
 *  holds what the page host writes. */
async function graph(files: Record<string, string>, meta: Partial<GraphMeta> = {}) {
  const core = openMockGraph(new Map(Object.entries(files)));
  const reads = { ...graphReads(core.read), ...graphStoreReads(core.read) };
  setGraphMeta({ root: "/day-graph", pages_dir: "pages", journals_dir: "journals", assets_dir: "assets",
    preferred_format: "md", journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd",
    default_journal_template: "Daily", ...meta } as GraphMeta);
  const { files: disk } = await bindFileHost();
  for (const path of Object.keys(files)) {
    const { page } = await core.current().page(path);
    if (page) disk.set(path, { dto: structuredClone(page), rev: "r0" });
  }
  const current = (page: PageRead | null) => page && disk.has(page.id)
    ? { ...structuredClone(disk.get(page.id)!.dto), id: page.id, rev: disk.get(page.id)!.rev } as PageRead : page;
  const api = backend();
  // The core holds the opening files only: today's file, once written, is read from the disk.
  vi.spyOn(api, "getPage").mockImplementation(async (name, kind) => name === "Nov 9th, 2026" && disk.has(TODAY)
    ? { ...structuredClone(disk.get(TODAY)!.dto), id: TODAY, rev: disk.get(TODAY)!.rev, day: 20261109 } as PageRead
    : current(await reads.getPage(name, kind)));
  vi.spyOn(api, "journalDay").mockImplementation(async (day) => {
    const answer = await reads.journalDay(day);
    const written = !!answer.page && disk.has(answer.page.id);
    const page = current(answer.page);
    return { ...answer, page: page && { ...page, day, proposed: !written },
      journal: { ...answer.journal!, proposed: !written } };
  });
  vi.spyOn(api, "resolvePage").mockImplementation(reads.resolvePage);
  vi.spyOn(api, "getPageByPath").mockImplementation(async (path, source) => current(await reads.getPageByPath(path, source)));
  vi.spyOn(api, "listTemplates").mockImplementation(reads.listTemplates);
  vi.spyOn(api, "journalContentDays").mockResolvedValue([]);
  vi.spyOn(api, "graphBindingGeneration").mockReturnValue(1);
  expect(loadSingle({ name: "Elsewhere", kind: "page", title: "Elsewhere", id: "pages/Elsewhere.md", pre_block: null, blocks: [] })).toBeNull();
  const walk = (blocks: readonly BlockDto[]): string[] => blocks.flatMap((b) => [b.raw, ...walk(b.children)]);
  const texts = (path: string) => walk(disk.get(path)?.dto.blocks ?? []);
  return { reads, texts };
}

const templated = (extra: Record<string, string> = {}) => ({
  "pages/Elsewhere.md": "- mine\n",
  "pages/Templates.md": "- daily\n  template:: Daily\n  template-including-parent:: false\n\t- ## One\n\t- ## Two\n",
  ...extra,
});
const aliased = (extra: Record<string, string> = {}) => ({ [WORK]: "alias:: [[Nov 9th, 2026]]\n\n- work\n", ...extra });

it("a capture that creates today comes after the whole daily template", async () => {
  const { texts } = await graph(templated());
  expect(await appendToTodayJournal("- shared link")).toBe(true);
  expect(texts(TODAY)).toEqual(["## One", "## Two", "shared link"]);
});

it("two captures before the day exists give one template and both texts in order", async () => {
  const { texts } = await graph(templated());
  const both = await Promise.all([appendToTodayJournal("- first"), appendToTodayJournal("- second")]);
  expect(both).toEqual([true, true]);
  expect(texts(TODAY)).toEqual(["## One", "## Two", "first", "second"]);
});

it("a capture typed with today's date as its title gets the template too", async () => {
  const { texts } = await graph(templated());
  expect(await captureToPage("Nov 9th, 2026", "- titled")).toBe(true);
  expect(texts(TODAY)).toEqual(["## One", "## Two", "titled"]);
});

it("a typed title that another page holds as an alias keeps going to that page", async () => {
  const { texts } = await graph(templated(aliased()));
  expect(await captureToPage("Nov 9th, 2026", "- titled")).toBe(true);
  expect(texts(WORK)).toEqual(["work", "titled"]);
  expect(texts(TODAY)).toEqual([]);
});

it("a day that has text gets no template because of a capture", async () => {
  const { texts } = await graph(templated({ [TODAY]: "- already\n" }));
  expect(await appendToTodayJournal("- more")).toBe(true);
  expect(texts(TODAY)).toEqual(["already", "more"]);
});

it.each([
  ["no such template", { default_journal_template: "Absent" }],
  ["no template set", { default_journal_template: null }],
  ["journals off", { enable_journals: false }],
])("a capture lands at once with %s", async (_label, meta) => {
  const { texts } = await graph(templated(), meta);
  expect(await appendToTodayJournal("- captured")).toBe(true);
  expect(texts(TODAY)).toEqual(["captured"]);
});

it("a template that cannot be read does not cost the capture", async () => {
  const { texts } = await graph(templated());
  vi.spyOn(backend(), "listTemplates").mockRejectedValue(new Error("unreadable"));
  expect(await appendToTodayJournal("- captured")).toBe(true);
  expect(texts(TODAY)).toEqual(["captured"]);
});

it("a capture keeps the day it started on when midnight passes while the template is read", async () => {
  const { reads, texts } = await graph(templated());
  vi.spyOn(backend(), "listTemplates").mockImplementation(async (name) => {
    vi.setSystemTime(new Date(2026, 10, 10, 0, 0, 1));
    return reads.listTemplates(name);
  });
  expect(await appendToTodayJournal("- late")).toBe(true);
  expect(texts(TODAY)).toEqual(["late"]);
});

it("tine://capture gives the template and then the place to type, on one day", async () => {
  const { texts } = await graph(templated());
  await openTineLink({ kind: "url", url: "tine://capture" });
  expect(texts(TODAY)).toEqual(["## One", "## Two"]);
  expect(current().route()).toMatchObject({ kind: "page", path: TODAY });
  expect(loadedPage("Nov 9th, 2026")?.roots.length).toBeGreaterThanOrEqual(2);
});

const dayRoute = () => vi.waitFor(() => expect(current().route()).toMatchObject({ kind: "page", path: TODAY }));
const sidebarDay = () => vi.waitFor(() => expect(rightSidebar()).toMatchObject([{ kind: "page", path: TODAY }]));

it.each([
  ["tine://today", () => openTineLink({ kind: "url", url: "tine://today" }), dayRoute],
  ["tine://capture", () => openTineLink({ kind: "url", url: "tine://capture" }), dayRoute],
  ["today in the sidebar (command)", () => runGlobalCommand("sidebar/open-today"), sidebarDay],
  ["Shift+click on Journals", () => openJournalsFromClick(new MouseEvent("click", { shiftKey: true })), sidebarDay],
  ["the command for today's page", () => runGlobalCommand("go/today"), dayRoute],
  ["previous day", () => { current().openPageTarget(fromRow({ name: "Nov 10th, 2026", pageKind: "journal" })); goAdjacentJournal(-1); }, dayRoute],
  ["next day", () => { current().openPageTarget(fromRow({ name: "Nov 8th, 2026", pageKind: "journal" })); goAdjacentJournal(1); }, dayRoute],
])("with the date held as an alias, %s opens the day", async (_label, act, seen) => {
  const { texts } = await graph(aliased());
  await act();
  await seen();
  expect(texts(WORK)).toEqual(["work"]);
  expect(texts(TODAY), "nothing is written before typing").toEqual([]);
});

it.each([
  ["the Today button", false],
  ["Shift+click on a day", true],
])("with the date held as an alias, the calendar's %s opens the day", async (_label, shift) => {
  await graph(aliased());
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <CalendarJump />, host);
  try {
    host.querySelector<HTMLButtonElement>('button[title="Go to date"]')!.click();
    const target = shift
      ? [...host.querySelectorAll<HTMLButtonElement>(".dp-cell")].find((b) => b.textContent === "9")!
      : host.querySelector<HTMLButtonElement>(".dp-today")!;
    target.dispatchEvent(new MouseEvent("click", { bubbles: true, shiftKey: shift }));
    await (shift ? sidebarDay() : dayRoute());
  } finally { dispose(); }
});

it("today's page has a command that shows in the palette and shortcuts, with no key of its own", () => {
  expect(commandDefaults().find((c) => c.id === "go/today")?.binding).toBe("");
  expect(paletteCommands().map((c) => c.id)).toContain("go/today");
  expect(renderEnglish(msg("command-go-today"))).toBe("Go to today's journal");
});

/** Hold the template lookup until `release()`; `asked` answers once it was asked. */
function heldTemplates(reads: Awaited<ReturnType<typeof graph>>["reads"]) {
  let release!: () => void, asked = false;
  const gate = new Promise<void>((resolve) => { release = resolve; });
  vi.spyOn(backend(), "listTemplates").mockImplementation(async (name) => {
    asked = true;
    await gate;
    return reads.listTemplates(name);
  });
  return { release, asked: () => vi.waitFor(() => expect(asked).toBe(true)) };
}

/** The text under the caret, or null: a block's key can change under it. */
const shownEdit = () => { const id = editingId(); return id === null ? null : doc.byId[id]?.raw ?? null; };

const elsewhere = () => {
  current().openPageTarget(fromRow({ name: "Elsewhere", pageKind: "page" }));
  loadSingle({ name: "Elsewhere", kind: "page", title: "Elsewhere", id: "pages/Elsewhere.md", pre_block: null,
    blocks: [{ id: "else", raw: "mine", collapsed: false, children: [] }] });
};

it.each([
  ["opened another page", () => elsewhere()],
  ["started typing in another block", () => { elsewhere(); startEditing("else", 4); }],
  ["moved to a text field", () => { const field = document.body.appendChild(document.createElement("input")); field.focus(); }],
])("tine://capture does not pull back a user who has %s while the template is read", async (_label, act) => {
  const { reads, texts } = await graph(templated());
  const held = heldTemplates(reads);
  const opening = openTineLink({ kind: "url", url: "tine://capture" });
  await held.asked();
  act();
  const editing = shownEdit(), route = current().route();
  held.release();
  await opening;
  expect(current().route()).toEqual(route);
  expect(shownEdit()).toBe(editing);
  expect(texts(TODAY)).toEqual(["## One", "## Two"]);
});

it("tine://capture opens today before the template is there, and the caret follows the template", async () => {
  const { reads, texts } = await graph(templated());
  const held = heldTemplates(reads);
  const opening = openTineLink({ kind: "url", url: "tine://capture" });
  await held.asked();
  expect(current().route()).toMatchObject({ kind: "page", path: TODAY });
  held.release();
  await opening;
  expect(texts(TODAY)).toEqual(["## One", "## Two"]);
  const roots = loadedPage("Nov 9th, 2026")!.roots;
  expect(roots.map((id) => doc.byId[id].raw)).toEqual(["## One", "## Two", ""]);
  expect(editingId()).toBe(roots[2]);
});

it("a titled capture goes to the page its title meant when it was sent", async () => {
  const { reads, texts } = await graph(templated({ [WORK]: "- work\n" }));
  const held = heldTemplates(reads);
  const sending = captureToPage("Nov 9th, 2026", "- titled");
  await held.asked();
  // A sync gives the written name to another page while the template is read.
  const answer = vi.mocked(backend().getPage).getMockImplementation()!;
  vi.mocked(backend().getPage).mockImplementation((name, kind) => answer(name === "Nov 9th, 2026" ? "Work" : name, kind));
  held.release();
  expect(await sending).toBe(true);
  expect(texts(TODAY)).toEqual(["## One", "## Two", "titled"]);
  expect(texts(WORK)).toEqual(["work"]);
});

it.each([
  ["no file yet", {}],
  ["only the template", { default_journal_template: "Daily" }],
])("the first save of a day opened by its control keeps the editor open: %s", async (_label, meta) => {
  const { texts } = await graph(templated(), { default_journal_template: null, ...meta });
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <PageView />, host);
  try {
    await runGlobalCommand("go/today");
    await dayRoute();
    await vi.waitFor(() => expect(loadedPage("Nov 9th, 2026")).toBeDefined());
    await vi.waitFor(() => expect(host.textContent).not.toContain("Loading"));
    let roots = loadedPage("Nov 9th, 2026")!.roots;
    if (!roots.length) { host.querySelector<HTMLElement>(".add-block, .page-trailing, .new-block-target")?.click(); roots = loadedPage("Nov 9th, 2026")!.roots; }
    expect(roots.length).toBeGreaterThan(0);
    const id = roots[roots.length - 1];
    startEditing(id, 0);
    expect(editingId()).toBe(id);
    setRaw(id, "typed");
    expect(await flushPage("Nov 9th, 2026")).toBe(true);
    for (let i = 0; i < 20; i++) await Promise.resolve();
    expect(texts(TODAY)).toContain("typed");
    expect(editingId()).toBe(id);
  } finally { dispose(); }
});

it.each([
  ["stayed", () => {}, "#Tag"],
  ["typed elsewhere", () => { elsewhere(); startEditing("else", 4); }, "mine"],
])("the tag table's new row gets the caret only if the user has %s", async (_label, act, caret) => {
  const { reads, texts } = await graph(templated());
  vi.spyOn(backend(), "tagTableAvailable").mockResolvedValue(true);
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({
    query: { anchor: "block", filter: { kind: "true" }, source: { kind: "og", original: '(tag "Tag")', og_options: "" } },
    view: {},
  });
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: {
    anchor: "block", groups: [], diagnostics: [], report: { ran: ["tag"], ignored: [], supported: true }, total: 0, exceeded: false,
  } });
  const held = heldTemplates(reads);
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <TagPageTable pageName="Tag" />, host);
  try {
    const add = await vi.waitFor(() => {
      const found = host.querySelector<HTMLButtonElement>(".sheet-add-row-ghost");
      expect(found).not.toBeNull();
      return found!;
    });
    add.click();
    await held.asked();
    act();
    held.release();
    await vi.waitFor(() => expect(texts(TODAY)).toHaveLength(3));
    for (let i = 0; i < 20; i++) await Promise.resolve();
    expect(shownEdit()).toBe(caret);
  } finally { dispose(); }
});
