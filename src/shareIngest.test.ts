// @vitest-environment jsdom
import { fromRow } from "./names";
import { msg, renderEnglish } from "./i18n";
import { readFileSync } from "node:fs";
import { mainPaneRouter } from "./navigation/router";
import { setNavReuseTabs } from "./prefs/navSettings";
import { refreshPageIndex, resetPageIndex } from "./pageIndex";
import { pageIdentityKey } from "./pageIdentity";
// S1 (ADR 0073): shared items reach a journal only through the quick-capture
// writer, leave the inbox only after the write reached disk, are never lost,
// and are not appended twice across a crash between the write and the
// removal. The "review:" cases are the regressions of the independent review
// (tine-agents/specs/campaigns/2026-10-native-integrations/REVIEW-codex.md,
// findings 1-3), ported from its scratch repros.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { bindTestHost, mailPage, type TestHost } from "./document/host/wiring.test.support";
import { installDiskHost, type FakeDisk } from "./diskHost.test.support";
import { resetStore, loadedPage, node, appendToTodayJournal, deleteBlock, ensurePageLoaded, flushPage, resolveConflict, setRaw, moveBlocksRelative, applyLiveResolution, liveConflictDraft, isConflicted } from "./document";
import { transferInProgress } from "./document/host/wiring";
import { loadFeed, loadSingle } from "./document/workingSet";
import { graphMeta, setGraphMeta, setGraphTransitioning } from "./graphSession";
import { setToasts, toasts } from "./toasts";
import { journalTitle, journalClock, localDateFromDayKey, localDayKey } from "./journal";
import { initParser } from "./text/parse";
import { ingestShares, requestShareIngest } from "./shareIngest";
import { listShareIntake, resetShareAppendsForTests } from "./document/edits/share";
import { nativeTineLinks } from "./nativeTineLinks";
import type { BlockDto as NativeBlock, ShareRecovery } from "./interface/ipc.gen";
import type { PageDto, PageRead } from "./types";
import { current as currentRouter } from "./navigation";
import "./graph";

beforeAll(initParser);

const day = () => journalTitle(journalClock.now());
/** Files on "disk": root block bodies per graph root and journal day. */
let files: Map<string, string[]>;
let preBlocks: Map<string, string | null>;
let revs: Map<string, number>;
type ShareContent = Awaited<ReturnType<NonNullable<ReturnType<typeof nativeTineLinks>["inbox"]>["list"]>>["items"][number]["content"];
type ShareInboxItem = ShareContent & { id: string; prepared?: ShareRecovery };
let inbox: Map<string, ShareInboxItem>;
let recovery: ReturnType<typeof fakeRecovery>;
let commitFails = false;
let saveFails = false;
let saves = 0;
let imports: string[] = [];
let host: TestHost;

const key = (name: string, root = graphMeta()!.root) => `${root}|${name}`;
/** Today's journal (or `name`) in the bound graph, as stored. */
const journal = (name = day(), root?: string) => files.get(key(name, root)) ?? [];

function dto(name: string): PageDto | null {
  const raws = files.get(key(name));
  if (!raws) return null;
  const rev = revs.get(key(name)) ?? 0;
  return { name, kind: "journal", title: name, id: `journals/${name}.md`, rev: `r${rev}`,
    pre_block: preBlocks.get(key(name)) ?? null,
    blocks: raws.map((raw, i) => ({ id: `${name}-${rev}-${i}`, raw, collapsed: false, children: [] })) } as PageDto;
}

/** Write `raws` to journal `name` as an external editor would. */
function writeFile(name: string, raws: string[]) {
  files.set(key(name), raws);
  revs.set(key(name), (revs.get(key(name)) ?? 0) + 1);
}

function fakeRecovery() {
  return {
    prepare: async (id: string, prepared: ShareRecovery) => { inbox.get(id)!.prepared = structuredClone(prepared); },
    commit: async (id: string) => { if (commitFails) throw new Error("killed before removal"); inbox.delete(id); },
  };
}

async function shareCommand<T>(command: string, args?: Record<string, unknown>, _bindingGeneration?: number): Promise<T> {
  const id = args?.id as string;
  switch (command) {
    case "share_inbox_list":
      return { rejected: 0, items: [...inbox.values()].map(({ id, prepared, ...content }) => ({
        intake: { id, ordinal: prepared?.ordinal ?? null,
          state: prepared ? prepared.written ? "written" : "pending" : "fresh", content },
        recovery: prepared ?? null,
      })).map(item => structuredClone(item)) } as T;
    case "share_inbox_prepare": return await recovery.prepare(id, args?.prepared as ShareRecovery) as T;
    case "share_inbox_commit": return await recovery.commit(id) as T;
    default: throw new Error(`Unexpected share command ${command}`);
  }
}

/** A bound graph's store (the app ingests only after the graph loaded). */
const bindStore = () => loadSingle({ name: "Other", kind: "page", title: "Other", id: "pages/Other.md", pre_block: null, blocks: [] });
const bindGraph = (root: string) =>
  setGraphMeta({ root, key: root, pages_dir: "pages", journals_dir: "journals", assets_dir: "assets", preferred_format: "md",
    journal_page_title_format: "MMM do, yyyy" } as any);
/** The "disk" as the page host sees it: journal `name` lives at `journals/<name>.md`. */
const disk: FakeDisk = {
  read: (path, name) => dto(path.startsWith("journals/") ? path.slice("journals/".length, -".md".length) : name),
  write: (_key, page) => {
    if (saveFails) throw new Error("disk full");
    saves++;
    writeFile(page.name, page.blocks.map((block) => block.raw));
    preBlocks.set(key(page.name), page.pre_block);
    return `r${revs.get(key(page.name))}`;
  },
};
/** Bind the window to a page host over `disk` (a fresh host: nothing held). */
async function bindHost() {
  host = await bindTestHost();
  installDiskHost(host, disk, { retryFailed: true });
}
/** The process restarts: a fresh store reads the journal from disk. */
async function restart(root = graphMeta()!.root) {
  resetShareAppendsForTests();
  resetStore();
  bindStore();
  bindGraph(root);
  await bindHost();
}

beforeEach(async () => {
  resetShareAppendsForTests();
  bindStore();
  files = new Map(); preBlocks = new Map(); revs = new Map(); saves = 0; imports = [];
  commitFails = false; saveFails = false;
  inbox = new Map();
  recovery = fakeRecovery();
  bindGraph("/g");
  const api = backend();
  api.tineLinks = nativeTineLinks(shareCommand, vi.fn(), listShareIntake);
  vi.spyOn(api, "getPage").mockImplementation(async (name) => dto(name) as any);
  vi.spyOn(api, "getPageByPath").mockImplementation(async path => dto(path.slice("journals/".length, -".md".length)) as PageRead | null);
  vi.spyOn(api, "journalDay").mockImplementation(async ordinal => {
    const name = journalTitle(localDateFromDayKey(ordinal));
    const page = dto(name) as PageRead | null;
    return {
      source: null, page: page ? { ...page, day: ordinal } : { name, title: name, id: `journals/${name}.md`, day: ordinal, rev: null, proposed: true,
        kind: "journal", pre_block: null, blocks: [] },
      journal: { day: ordinal, proposed: !page, unreadable: null },
    };
  });
  vi.spyOn(api, "resolvePage").mockImplementation(async (name) =>
    files.has(key(name)) ? { kind: "existing", id: `journals/${name}.md`, others: [] } : { kind: "absent", id: `journals/${name}.md` });
  vi.spyOn(api, "importAsset").mockImplementation(async (_path, name) => {
    imports.push(`${graphMeta()!.root}:${name}`);
    return `${name}`;
  });
  await bindHost();
  mainPaneRouter.resetTabsToJournals();
  vi.spyOn(api, "pageInventory").mockResolvedValue({ rev: "1", answer: { unreadable: [], entries: [{
    key: pageIdentityKey(day()), name: day(), is_journal: true, day: 20261016,
    target: { kind: "existing", id: `journals/${day()}.md`, others: [] },
  }] } });
  await refreshPageIndex();
  mainPaneRouter.openPageTarget(fromRow({ name: "Other", pageKind: "page" }));
});

afterEach(() => { resetStore(); resetPageIndex(); setGraphMeta(null); setToasts([]); delete backend().tineLinks; vi.restoreAllMocks(); });

function share(id: string, text: string, extra: Partial<ShareInboxItem> = {}) {
  inbox.set(id, { id, source: "android", created: Date.UTC(2026, 9, 10, 8, 30), text, title: null, url: null, resources: [], ...extra });
}

const shared = (text: string, raws = journal()) => raws.filter((raw) => raw.endsWith(`[[quick capture]]: ${text}`));
const errorToasts = () => toasts().filter((toast) => toast.kind === "error");

/** A graph with a daily template, whose day has no file yet. */
function withDailyTemplate() {
  setGraphMeta({ ...graphMeta()!, default_journal_template: "Daily" });
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(1);
  vi.spyOn(backend(), "listTemplates").mockResolvedValue([{ name: "Daily", page: "Templates", kind: "page",
    blocks: [{ id: "", raw: "## Today", collapsed: false, children: [] }] }]);
}

it("two shares before the day exists give one template and both texts in order", async () => {
  withDailyTemplate();
  share("a", "first");
  share("b", "second");
  await ingestShares();
  expect(journal()).toHaveLength(3);
  expect(journal()[0]).toBe("## Today");
  expect(shared("first", [journal()[1]])).toHaveLength(1);
  expect(shared("second", [journal()[2]])).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("a kill between the template and the shared text loses and doubles neither", async () => {
  withDailyTemplate();
  saveFails = false;
  const prepare = recovery.prepare;
  recovery.prepare = async (id, prepared) => {
    if (prepared.armed) throw new Error("killed after the template");
    await prepare(id, prepared);
  };
  share("a", "kept");
  await ingestShares();
  expect(journal()).toEqual(["## Today"]);
  expect(inbox.size).toBe(1);
  recovery.prepare = prepare;
  await restart();
  withDailyTemplate();
  await ingestShares();
  expect(journal()).toHaveLength(2);
  expect(shared("kept")).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("a share that belongs to an earlier day gets no template", async () => {
  withDailyTemplate();
  const ordinal = 20200102;
  const earlier = journalTitle(localDateFromDayKey(ordinal));
  share("old", "late", { prepared: { day: earlier, graph: "/g", ordinal, markdown: "- late", assets: [], armed: null, written: false } });
  await ingestShares();
  expect(journal(earlier)).toEqual(["late"]);
  expect(journal()).toEqual([]);
});

it.each(["unavailable", "unreadable", "rejected"] as const)("day_at_retry after a %s first read", async failure => {
  vi.useFakeTimers({ toFake: ["Date"] });
  try {
    vi.setSystemTime(new Date(2026, 10, 9, 23, 59));
    const original = day();
    const ordinal = localDayKey();
    const template = { quick_capture_template_text: "{date}: {text}" };
    setGraphMeta({ ...graphMeta()!, ...template });
    const read = vi.mocked(backend().journalDay);
    if (failure === "rejected") read.mockRejectedValueOnce(new Error("first read failed"));
    else read.mockResolvedValueOnce({
      source: null, page: null,
      journal: { day: ordinal, proposed: false,
        unreadable: failure === "unreadable" ? ["journals/2026_11_09.md", "unreadable"] : null },
    });
    share("overnight", "keep this on the first day");
    await ingestShares();
    expect(saves).toBe(0);
    expect(backend().journalDay).toHaveBeenCalledExactlyOnceWith(ordinal);
    vi.setSystemTime(new Date(2026, 10, 10, 0, 1));
    writeFile(day(), ["next day"]);
    await restart();
    setGraphMeta({ ...graphMeta()!, ...template });
    await ingestShares();
    expect(journal()).toEqual(["next day"]);
    expect(journal(original)).toEqual([`${original}: keep this on the first day`]);
    expect(vi.mocked(backend().journalDay).mock.calls).toEqual([[ordinal], [ordinal]]);
    expect(inbox.size).toBe(0);
  } finally { vi.useRealTimers(); }
});

it.each(["retitled", "replaced", "proposal occupied", "displaced", "same claimant", "still vacant"] as const)(
  "replay_no_reask: a prepared share lands in the file that is its day now, or waits when none or two are (%s)", async state => {
    const ordinal = 20261109;
    const path = "journals/2026-11-09.md";
    const alternate = "journals/2026-11-09.org";
    const displaced = state === "displaced";
    const changedDay = state === "retitled" || state === "replaced";
    const vacant = state === "still vacant", occupied = state === "proposal occupied";
    if (!vacant) writeFile("2026-11-09", [`${state} file bytes`]);
    const page: PageRead = { ...(dto("2026-11-09") ?? {
      name: "2026-11-09", title: "2026-11-09", kind: "journal", pre_block: null, rev: null, blocks: [],
    }), id: path, day: changedDay ? 20261110 : ordinal, proposed: vacant,
      ...(changedDay ? { name: "2026-11-10", title: "2026-11-10", pre_block: "title:: 2026-11-10" } : {}) };
    const current = changedDay ? null : displaced ? { ...page, id: alternate, format: "org" as const } : page;
    vi.mocked(backend().getPageByPath).mockResolvedValue(page);
    vi.mocked(backend().journalDay).mockResolvedValue({
      source: null, page: current, journal: { day: ordinal, proposed: vacant, unreadable: null },
    });
    share("pending", "shared block", { prepared: {
      day: "2026-11", graph: "/g", ordinal, destination: { path, proposed: vacant || state === "proposal occupied" },
      markdown: "- shared block", assets: [], armed: null, written: false,
    } });
    const before = [...files];
    await ingestShares();
    if (state === "same claimant" || vacant || occupied) {
      expect(journal("2026-11-09")).toEqual(vacant ? ["shared block"] : [`${state} file bytes`, "shared block"]);
      expect(inbox.has("pending")).toBe(false);
    } else {
      expect([...files]).toEqual(before);
      expect(inbox.get("pending")?.prepared?.markdown).toBe("- shared block");
      expect(saves).toBe(0);
      expect(toasts().map(toast => toast.message)).toContain(renderEnglish(displaced
        ? msg("share-ingest-two-day-files", { first: path, second: alternate }) : msg("share-ingest-shared-item-retry")));
    }
    expect(backend().journalDay).toHaveBeenCalledExactlyOnceWith(ordinal);
  },
);

it.each([
  { state: "fresh", recoveryOrdinal: undefined, supplied: 20261110 },
  { state: "first read failed", recoveryOrdinal: 20261109, supplied: 20261110 },
  { state: "held claimant", recoveryOrdinal: 20261109, supplied: null },
  { state: "label-only", recoveryOrdinal: undefined, supplied: 20261110 },
])("refuses a conflicting ordinal for a $state share before selecting or writing", async ({
  state, recoveryOrdinal, supplied,
}) => {
  const prepared = state === "fresh" ? undefined : {
    day: "Nov 9th, 2026", graph: "/g", ordinal: recoveryOrdinal,
    destination: state === "held claimant" ? { path: "journals/2026-11-09.md", proposed: false } : undefined,
    markdown: null, assets: [], armed: null, written: false,
  };
  share("intent", "keep its day", { prepared });
  const before = structuredClone(inbox.get("intent"));
  const { items: [item], appendToDay } = await backend().tineLinks!.inbox!.list(() => true);
  expect(item).toEqual({
    id: "intent", ordinal: recoveryOrdinal ?? null, state: prepared ? "pending" : "fresh",
    content: { source: "android", created: Date.UTC(2026, 9, 10, 8, 30), text: "keep its day",
      title: null, url: null, resources: [] },
  });
  expect(await appendToDay(supplied, item.id, item.content)).toEqual({ kind: "refused", message: null });
  expect(backend().journalDay).not.toHaveBeenCalled();
  expect(saves).toBe(0);
  expect(inbox.get("intent")).toEqual(before);
});

it("after an Android share, opens its journal and reveals the last captured block in the batch", async () => {
  share("a", "first capture");
  share("b", "last capture");
  await ingestShares();
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: day(), pageKind: "journal" });
  const id = loadedPage(day())!.roots.at(-1)!;
  expect(node(id).raw).toContain("last capture");
  const scroller = document.createElement("div");
  const block = document.createElement("div");
  block.className = "ls-block";
  block.dataset.blockId = id;
  block.scrollIntoView = vi.fn();
  scroller.append(block);
  document.body.append(scroller);
  mainPaneRouter.setScrollerElement(scroller);
  try {
    await vi.waitFor(() => expect(block.scrollIntoView).toHaveBeenCalled());
    expect(block.classList.contains("block-flash")).toBe(true);
  } finally { mainPaneRouter.setScrollerElement(null); scroller.remove(); }
});

it("reveals the saved Android share when another file takes its title slot before reveal", async () => {
  const name = day();
  const path = `journals/${name}.md`;
  share("a", "saved in Markdown");
  recovery.commit = async (id) => {
    inbox.delete(id);
    expect(ensurePageLoaded({
      ...dto(name)!, id: `journals/${name}.org`, rev: "org",
      blocks: [{ id: "org-0", raw: "Org twin", collapsed: false, children: [] }],
    })).toBeNull();
  };
  await ingestShares();
  expect(currentRouter().route()).toMatchObject({ kind: "page", name, path });
  expect(shared("saved in Markdown")).toHaveLength(1);
});

it.each([true, false])("share navigation respects tab reuse = %s", async (reuse) => {
  setNavReuseTabs(reuse);
  mainPaneRouter.openPageTarget(fromRow({ name: day(), pageKind: "journal" }));
  const journalTab = mainPaneRouter.activeId();
  mainPaneRouter.openInNewTab({ kind: "page", name: "Other", pageKind: "page" }, true);
  const sourceTab = mainPaneRouter.activeId();
  share("a", "navigate normally");
  await ingestShares();
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: day(), pageKind: "journal" });
  expect(mainPaneRouter.activeId()).toBe(reuse ? journalTab : sourceTab);
  setNavReuseTabs(true);
});

it("kept items and their later retry do not interrupt the current page", async () => {
  share("a", "retry later");
  saveFails = true;
  await ingestShares();
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
  saveFails = false;
  await ingestShares();
  expect(shared("retry later")).toHaveLength(1);
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
});

it("iOS shares saved without bringing Tine forward preserve the current page", async () => {
  share("a", "background capture", { source: "ios" });
  await ingestShares();
  expect(journal().join()).toContain("background capture");
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
});

it("does not navigate if the graph changes during the final acknowledgement", async () => {
  share("a", "old graph");
  recovery.commit = async (id) => { inbox.delete(id); resetStore(); bindGraph("/B"); };
  await ingestShares();
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
});

it("a share that waited while the graph moved lands in the graph's new folder", async () => {
  setGraphMeta({ ...graphMeta()!, key: "/g" as never });
  writeFile(day(), ["earlier note"]);
  share("a", "shared text");
  commitFails = true;
  saveFails = true;
  await ingestShares();
  expect(inbox.get("a")?.prepared).toMatchObject({ graph: "/g" });
  commitFails = false;
  saveFails = false;
  await restart("/moved/g");
  setGraphMeta({ ...graphMeta()!, key: "/g" as never });
  await ingestShares();
  expect(inbox.has("a")).toBe(false);
  expect(journal().join("\n")).toContain("shared text");
  // The folder it left is another graph since.
  share("b", "later", { prepared: { graph: "/g", day: day(), markdown: "- later", assets: [], armed: null, written: false } });
  await restart("/g");
  setGraphMeta({ ...graphMeta()!, key: "/g//2" as never });
  await ingestShares();
  expect(inbox.has("b")).toBe(true);
});

it("the mobile Guide explains the share landing and preserves in-app capture context", () => {
  const guide = readFileSync("crates/tine-ops/src/guide/templates/platforms-and-mobile.md", "utf8");
  for (const outcome of ["reveals the shared block", "last item in the batch", "Retries leave your current page open", "In-app quick capture keeps the page you are editing open", "in its inbox record, retries use that day", "the share stays pending"]) {
    expect(guide).toContain(outcome);
  }
});

it("appends a shared item at the bottom of today's journal, then removes it", async () => {
  writeFile(day(), ["earlier note"]);
  share("a", "from the share sheet");
  await ingestShares();
  expect(journal()[0]).toBe("earlier note");
  expect(journal().at(-1)).toMatch(/^\*\*\d\d:\d\d\*\* \[\[quick capture\]\]: from the share sheet$/);
  expect(inbox.size).toBe(0);
  expect(toasts().map((toast) => toast.message)).toContain(renderEnglish(msg("share-ingest-captured")));
});

it("keeps the item and shows an error when the write fails, and does not append it twice on retry", async () => {
  share("a", "keep me");
  saveFails = true;
  await ingestShares();
  expect(inbox.has("a")).toBe(true);
  expect(shared("keep me")).toHaveLength(0);
  expect(errorToasts().length).toBeGreaterThan(0);
  saveFails = false;
  await ingestShares();
  expect(shared("keep me")).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("a crash between the journal write and the removal does not duplicate the item", async () => {
  share("a", "exactly once");
  commitFails = true; // the process dies after the write reached disk
  await expect(ingestShares()).resolves.toBeUndefined();
  expect(shared("exactly once")).toHaveLength(1);
  expect(inbox.get("a")?.prepared).toMatchObject({ graph: "/g", day: day(), armed: { before: null }, written: true });
  await restart();
  commitFails = false;
  const before = saves;
  await ingestShares();
  expect(saves).toBe(before);
  expect(shared("exactly once")).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("an identical block already on the journal is not mistaken for the item", async () => {
  share("a", "same words");
  await ingestShares();
  share("b", "same words");
  await ingestShares();
  expect(shared("same words")).toHaveLength(2);
  expect(inbox.size).toBe(0);
  expect(loadedPage(day())!.roots.map((id) => node(id).raw).filter((raw) => raw.endsWith("same words"))).toHaveLength(2);
});

it("a crash after arming but before the append, then an edit of the journal, still appends the item (loss-free)", async () => {
  writeFile(day(), ["**08:30** [[quick capture]]: twice"]); // an identical earlier capture
  share("a", "twice");
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  apiInbox.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (prepared.armed) { apiInbox.prepare = prepare; throw new Error("crash after arming, before the append"); }
  };
  await ingestShares();
  expect(inbox.get("a")?.prepared?.armed).toEqual({ before: "r1" });
  expect(shared("twice")).toHaveLength(1);
  await restart();
  writeFile(day(), ["an edit elsewhere", ...journal()]);
  await ingestShares();
  expect(shared("twice")).toHaveLength(2);
  expect(inbox.size).toBe(0);
});

it("a written item is only acknowledged: a later edit or deletion of its block is the user's", async () => {
  share("a", "edited later");
  commitFails = true;
  await ingestShares();
  await restart();
  writeFile(day(), journal().map((raw) => `${raw} (edited)`));
  commitFails = false;
  const before = saves;
  await ingestShares();
  expect(saves).toBe(before);
  expect(journal()).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

/** Make the `written` marker fail once: the process dies after the journal
 *  flush and before that marker reached disk. */
function crashBeforeWritten() {
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  apiInbox.prepare = async (id, prepared) => {
    if (prepared.written) { apiInbox.prepare = prepare; throw new Error("crash before the written marker"); }
    await prepare(id, prepared);
  };
}

function shareState() {
  return {
    disk: journal(),
    inbox: [...inbox.values()].map(item => item.prepared?.written ? "written" : "pending"),
    saves,
    imports: imports.length,
    selections: vi.mocked(backend().journalDay).mock.calls.length,
  };
}

it.each([false, true])("serializes arrivals during an in-flight share, with attachments: %s", async media => {
  const entered = Promise.withResolvers<void>();
  const continuation = Promise.withResolvers<void>();
  share("a", "only once", { resources: media ? [
    { path: "/inbox/a/one.png", name: "one.png", type: "image/png" },
    { path: "/inbox/a/two.png", name: "two.png", type: "image/png" },
  ] : [] });
  whileArming(() => { entered.resolve(); return continuation.promise; });
  const first = requestShareIngest();
  await entered.promise;
  const replay = requestShareIngest();
  continuation.resolve();
  await Promise.all([first, replay]);
  expect(shareState()).toEqual({
    disk: [expect.stringContaining("only once")], inbox: [], saves: 1, imports: media ? 2 : 0, selections: media ? 2 : 1,
  });
  if (media) expect(journal()[0]).toMatch(/one\.png[\s\S]*two\.png/);
});

it("keeps a share when its inserted block is removed before the host takes it", async () => {
  writeFile(day(), ["earlier note"]);
  const started = Promise.withResolvers<void>();
  const resume = Promise.withResolvers<void>();
  const open = vi.mocked(backend().pageOpen).getMockImplementation()!;
  vi.mocked(backend().pageOpen).mockImplementationOnce(async (...args) => {
    started.resolve();
    await resume.promise;
    return open(...args);
  });
  share("a", "removed before save");
  const first = ingestShares();
  await started.promise;
  const id = loadedPage(day())!.roots.find(id => node(id).raw.endsWith("removed before save"));
  if (id) deleteBlock(id);
  resume.resolve();
  await first;
  expect(id).toBeDefined();
  expect(loadedPage(day())?.roots).not.toContain(id);
  expect(shareState()).toEqual({ disk: ["earlier note"], inbox: ["pending"], saves: 1, imports: 0, selections: 1 });
  await ingestShares();
  expect(shareState()).toEqual({ disk: ["earlier note"], inbox: ["pending"], saves: 1, imports: 0, selections: 2 });
});

it("keeps a failed share after using the external file", async () => {
  const name = day();
  writeFile(name, ["earlier note"]);
  share("a", "still in inbox");
  saveFails = true;
  await ingestShares();
  expect(inbox.get("a")?.prepared?.written).toBe(false);
  expect(journal()).toEqual(["earlier note"]);

  writeFile(name, ["edited externally"]);
  const external = dto(name)!;
  host.deliver({ key: `journals/${name}.md`, answer: null, page: mailPage(2, external, { conflict: true }) });
  expect(await resolveConflict(name, "disk")).toBe(true);
  expect(loadedPage(name)!.roots.map(id => node(id).raw)).toEqual(["edited externally"]);
  saveFails = false;
  await ingestShares();
  expect(shareState()).toEqual({ disk: ["edited externally"], inbox: ["pending"], saves: 0, imports: 0, selections: 2 });
});

it.each(["evicted", "reloaded"] as const)("replays a saved share after the page was %s", async replacement => {
  writeFile(day(), ["earlier note"]);
  const owed = vi.mocked(backend().pageOwed).getMockImplementation()!;
  const wait = vi.mocked(backend().pageWait).getMockImplementation()!;
  crashBeforeWritten();
  vi.mocked(backend().pageWait).mockImplementationOnce(async (...args) => {
    const result = await wait(...args);
    // The own publication is available but the barrier cannot finish its debt check.
    if (Array.isArray(result) && result.length) vi.mocked(backend().pageOwed).mockRejectedValueOnce(new Error("debt read failed"));
    return result;
  });
  share("a", "already saved");
  await ingestShares();
  expect(shared("already saved")).toHaveLength(1);
  expect(inbox.get("a")?.prepared?.written).toBe(false);
  vi.mocked(backend().pageOwed).mockImplementation(owed);
  if (replacement === "evicted") {
    for (let i = 0; i < 80; i++) {
      const name = `Visited ${i}`;
      ensurePageLoaded({ name, title: name, id: `pages/${name}.md`, kind: "page", pre_block: null, blocks: [] });
    }
    expect(loadedPage(day())).toBeUndefined();
  } else {
    writeFile(day(), ["edited externally"]);
    expect(ensurePageLoaded(dto(day())!)).toBeNull();
    expect(loadedPage(day())!.roots.map(id => node(id).raw)).toEqual(["edited externally"]);
  }
  const saved = [...journal()];
  await ingestShares();
  expect(shareState()).toEqual({ disk: saved, inbox: [], saves: 1, imports: 0, selections: 1 });
});

it("does not acknowledge a share when the graph changes while arming", async () => {
  share("a", "leave in A");
  whileArming(() => { resetStore(); bindStore(); bindGraph("/B"); });
  await ingestShares();
  expect(shareState()).toEqual({ disk: [], inbox: ["pending"], saves: 0, imports: 0, selections: 1 });
  expect(journal(day(), "/g")).toEqual([]);
});

it("retains a share in an unbound store", async () => {
  resetStore();
  bindStore();
  share("a", "no page host");
  await ingestShares();
  expect(shareState()).toEqual({ disk: [], inbox: ["pending"], saves: 0, imports: 0, selections: 1 });
  await ingestShares();
  expect(shareState()).toEqual({ disk: [], inbox: ["pending"], saves: 0, imports: 0, selections: 2 });
});

it.each([false, true])("a written share commits while a later edit has a save error (label-only: %s)", async legacy => {
  writeFile(day(), ["earlier note"]);
  share("a", "saved already", legacy ? { prepared: {
    day: day(), graph: "/g", markdown: "- saved already", assets: [], armed: null, written: false,
  } } : {});
  commitFails = true;
  await ingestShares();
  expect(inbox.get("a")?.prepared?.written).toBe(true);
  const note = loadedPage(day())!.roots[0];
  setRaw(note, "later edit");
  const saved = [...journal()];
  saveFails = true;
  commitFails = false;
  await ingestShares();
  expect(shareState()).toEqual({ disk: saved, inbox: [], saves: 1, imports: 0, selections: legacy ? 0 : 1 });
  expect(node(note).raw).toBe("later edit");
});

it.each([false, true])("replay after a flush before the written marker (existing file: %s)", async existing => {
  if (existing) writeFile(day(), []);
  share("a", "maybe twice");
  crashBeforeWritten();
  await ingestShares();
  expect(shared("maybe twice")).toHaveLength(1);
  expect(inbox.get("a")?.prepared?.written).toBe(false);
  await restart();
  await ingestShares();
  expect(shared("maybe twice")).toHaveLength(2);
  expect(inbox.size).toBe(0);
});

it("round2: acknowledgement rests on this process's own durable flush, never on what the live store shows", async () => {
  share("a", "keep original");
  crashBeforeWritten(); // the flush reached disk; only the marker failed
  await ingestShares();
  expect(shared("keep original")).toHaveLength(1);
  // An external editor then removes the block; its watcher notification has
  // not arrived, so the live store still shows it. No restart.
  writeFile(day(), []);
  const before = saves;
  await ingestShares();
  // The append did land (its own flush succeeded): the removal is the
  // editor's, and the item is acknowledged without writing again.
  expect(saves).toBe(before);
  expect(journal()).toHaveLength(0);
  expect(inbox.size).toBe(0);
  // In a fresh process with no `written` marker, the same item is appended
  // again, whatever the journal shows (the documented duplicate window). The
  // restart first lets the window read the editor's removal: under the page
  // host a write over a file changed since its Open conflicts instead.
  await restart();
  share("b", "fresh process");
  crashBeforeWritten();
  await ingestShares();
  await restart();
  await ingestShares();
  expect(shared("fresh process")).toHaveLength(2);
});

it("round2: an equal capture after arming must not consume a separate share", async () => {
  writeFile(day(), []);
  share("a", "two operations");
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  apiInbox.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (prepared.armed) { apiInbox.prepare = prepare; throw new Error("killed after durable arm, before insert"); }
  };
  await ingestShares();
  expect(inbox.get("a")?.prepared?.armed).toEqual({ before: "r1" });
  expect(journal()).toHaveLength(0);
  await restart();
  // A different writer's capture, byte-for-byte equal, after our arm.
  writeFile(day(), [inbox.get("a")!.prepared!.markdown!.slice(2)]);
  await ingestShares();
  expect(inbox.size).toBe(0);
  expect(shared("two operations")).toHaveLength(2);
});

it("review: a different writer's identical capture must not consume a pending share", async () => {
  writeFile(day(), []);
  share("a", "same words");
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  let inject = true;
  apiInbox.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    // After the share is shaped and before its append: another capture of
    // the same words lands, then the process dies.
    if (inject && prepared.markdown && !prepared.armed) {
      inject = false;
      await appendToTodayJournal(prepared.markdown);
      throw new Error("crash before this share's append");
    }
  };
  await ingestShares();
  expect(inbox.has("a")).toBe(true);
  await ingestShares();
  expect(shared("same words")).toHaveLength(2);
});

it("review: a committed share awaiting deletion must not replay into a switched graph", async () => {
  share("a", "belongs in A");
  commitFails = true;
  await ingestShares();
  expect(shared("belongs in A")).toHaveLength(1);
  expect(inbox.get("a")?.prepared?.written).toBe(true);
  // A is safely on disk; only the inbox commit failed. Bind a new empty graph B.
  await restart("/B");
  setToasts([]);
  commitFails = false;
  const before = saves;
  await ingestShares();
  // `written`: only acknowledged, nothing is written into B.
  expect(saves).toBe(before);
  expect(journal()).toHaveLength(0);
  expect(inbox.size).toBe(0);
  expect(toasts().filter((toast) => toast.kind === "error")).toHaveLength(0);
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
  await restart("/g");
  expect(shared("belongs in A")).toHaveLength(1);
});

it("review: an unwritten share bound to A waits silently in B and is appended once back in A", async () => {
  share("a", "belongs in A");
  saveFails = true;
  await ingestShares();
  await restart("/B");
  setToasts([]);
  saveFails = false;
  await ingestShares();
  await ingestShares();
  expect(journal()).toHaveLength(0);
  expect(inbox.has("a")).toBe(true);
  expect(toasts()).toHaveLength(0);
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Other" });
  await restart("/g");
  await ingestShares();
  expect(shared("belongs in A")).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("review: crossing midnight between prepare and append must not duplicate on recovery", async () => {
  let now = new Date(2026, 9, 10, 23, 59, 59, 900).getTime();
  vi.spyOn(Date, "now").mockImplementation(() => now);
  const yesterday = day();
  share("a", "midnight share");
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  let rollover = true;
  apiInbox.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (rollover) { rollover = false; now += 200; }
  };
  commitFails = true;
  await ingestShares();
  expect(day()).not.toBe(yesterday);
  // The append went into the frozen day, not into the new "today".
  expect(shared("midnight share", journal(yesterday))).toHaveLength(1);
  expect(journal()).toHaveLength(0);
  await restart(); commitFails = false;
  await ingestShares();
  expect(shared("midnight share", journal(yesterday))).toHaveLength(1);
  expect(journal()).toHaveLength(0);
  expect(inbox.size).toBe(0);
});

it("the {date} template value is the frozen day the item lands in", async () => {
  bindGraph("/g");
  setGraphMeta({ ...graphMeta()!, quick_capture_template_text: "{date}: {text}" } as any);
  share("a", "dated");
  await ingestShares();
  expect(journal()).toEqual([`${day()}: dated`]);
});

it("files are imported into the recorded graph once, and a retry reuses them", async () => {
  share("a", "", { text: null, resources: [{ path: "/inbox/a/p.png", name: "p.png", type: "image/png" }] });
  commitFails = true;
  await ingestShares();
  expect(imports).toHaveLength(1);
  expect(inbox.get("a")?.prepared?.assets).toHaveLength(1);
  await restart("/B");
  commitFails = false;
  await ingestShares();
  expect(imports).toHaveLength(1); // nothing imported into B
  await restart("/g");
  await ingestShares();
  expect(imports).toEqual([expect.stringMatching(/^\/g:/)]);
  expect(journal().filter((raw) => raw.includes("p.png"))).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("a share that arrives while the graph is being moved or left waits, and lands when that is over", async () => {
  setGraphTransitioning(true);
  share("a", "", { text: null, resources: [{ path: "/inbox/a/p.png", name: "p.png", type: "image/png" }] });
  await ingestShares();
  expect([imports.length, inbox.get("a")?.prepared, toasts().length]).toEqual([0, undefined, 0]);
  setGraphTransitioning(false);
  // The move starts while the item is being prepared: no file goes into the old folder.
  const prepare = recovery.prepare;
  recovery.prepare = async (id, prepared) => { await prepare(id, prepared); setGraphTransitioning(true); };
  await ingestShares();
  expect(inbox.get("a")?.prepared).toMatchObject({ markdown: null, assets: [] });
  expect(imports).toHaveLength(0);
  recovery.prepare = prepare;
  setGraphTransitioning(false);
  await ingestShares();
  expect(imports).toHaveLength(1);
  expect(journal().filter((raw) => raw.includes("p.png"))).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

function shareIntoPhysicalJournal(ordinal: number, now: Date, files: Map<string, PageDto>, claim: () => PageRead) {
  vi.spyOn(Date, "now").mockReturnValue(now.getTime());
  const inboxApi = backend().tineLinks!.inbox!;
  let selectedBodyReads = 0;
  const readHostBody = vi.fn((path: string) => files.get(path) ?? null);
  const select = vi.mocked(backend().journalDay).mockImplementation(async () => {
    const page = claim();
    if (!page.proposed) selectedBodyReads++;
    return { source: null, page, journal: { day: ordinal, proposed: page.proposed ?? false, unreadable: null } };
  });
  vi.mocked(backend().getPageByPath).mockImplementation(async path => {
    const page = files.get(path);
    return page ? { ...page, id: path, day: ordinal } as PageRead : null;
  });
  return {
    async bind() {
      installDiskHost(await bindTestHost(), {
        read: readHostBody,
        write: (path, page) => {
          files.set(path, { ...page, rev: "saved" });
          return "saved";
        },
      });
    },
    async append() {
      const { items: [item], appendToDay } = await inboxApi.list(() => true);
      return appendToDay(item.ordinal, item.id, item.content);
    },
    expectCalls(opens: number, submissions: number, selectedReads: number, hostReads: number, selections = 1) {
      expect(select.mock.calls).toEqual(Array(selections).fill([ordinal]));
      expect(backend().pageOpen).toHaveBeenCalledTimes(opens);
      expect(backend().pageSubmit).toHaveBeenCalledTimes(submissions);
      expect(selectedBodyReads).toBe(selectedReads);
      expect(readHostBody).toHaveBeenCalledTimes(hostReads);
    },
    clearCalls() {
      select.mockClear();
      selectedBodyReads = 0;
      readHostBody.mockClear();
      vi.mocked(backend().pageOpen).mockClear();
      vi.mocked(backend().pageSubmit).mockClear();
    },
  };
}

it.each([
  { path: "pages/archive/2026-11-09.md", format: "md", link: (name: string) => `![](../../assets/${name})` },
  { path: "journals/2026_11_09.org", format: "org", link: (name: string) => `[[../assets/${name}]]` },
] as const)("the day owner keeps the attachment usable in $path through replay", async ({ path, format, link }) => {
  const now = new Date(2026, 10, 9, 12);
  const ordinal = localDayKey(now);
  const name = journalTitle(now);
  writeFile(name, ["earlier note"]);
  const original: PageRead = { ...dto(name)!, id: path, day: ordinal, format };
  const alternate = { ...original, id: "journals/2026_11_09.md", format: "md" as const, rev: "alternate" };
  const physical = new Map<string, PageDto>([[original.id, original]]);
  let selected = original;
  const journal = shareIntoPhysicalJournal(ordinal, now, physical, () => selected);
  await journal.bind();
  share("media", "", { text: null, resources: [{ path: "/inbox/media/p.png", name: "p.png", type: "image/png" }] });
  const api = recovery;
  const prepare = api.prepare;
  api.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (prepared.markdown) throw new Error("interrupted after shaping and before append");
  };
  await expect(journal.append()).rejects.toThrow("interrupted after shaping and before append");
  journal.expectCalls(0, 0, 1, 0);
  expect(physical.get(path)).toEqual(original);
  api.prepare = prepare;

  await restart();
  await journal.bind();
  physical.set(alternate.id, alternate);
  selected = alternate;
  journal.clearCalls();
  expect(await journal.append()).toEqual({ kind: "pending", message: msg("share-ingest-two-day-files", { first: path, second: alternate.id }) });
  journal.expectCalls(0, 0, 1, 0);
  expect(physical.get(alternate.id)).toEqual(alternate);
  expect(physical.get(path)).toEqual(original);
  expect(inbox.has("media")).toBe(true);

  selected = original;
  journal.clearCalls();
  expect(await journal.append()).toMatchObject({ kind: "written", receipt: expect.any(Object) });
  journal.expectCalls(1, 1, 1, 4);
  expect(imports).toHaveLength(1);
  const asset = imports[0].slice("/g:".length);
  const saved = physical.get(path)!.blocks.map(block => block.raw);
  expect(saved).toHaveLength(2);
  expect(saved[0]).toBe("earlier note");
  expect(saved[1]).toContain(link(asset));
  expect(inbox.has("media")).toBe(false);
});

it("a share whose own first save made the day's file, killed before its marker, is appended once more", async () => {
  const now = new Date(2026, 10, 9, 12);
  const ordinal = localDayKey(now);
  const name = journalTitle(now);
  const path = "journals/2026_11_09.md";
  const proposal = { name, title: name, id: path, day: ordinal, rev: null, proposed: true,
    kind: "journal", pre_block: null, blocks: [] } as const;
  const physical = new Map<string, PageDto>();
  const journal = shareIntoPhysicalJournal(ordinal, now, physical, () => {
    const saved = physical.get(path);
    return saved ? { ...saved, id: path, day: ordinal } : { ...proposal, blocks: [] };
  });
  await journal.bind();
  share("media", "", { text: null, resources: [{ path: "/inbox/media/p.png", name: "p.png", type: "image/png" }] });
  crashBeforeWritten();
  await expect(journal.append()).rejects.toThrow("crash before the written marker");
  journal.expectCalls(1, 1, 0, 4, 2);
  const firstSave = structuredClone(physical.get(path)!);
  expect(firstSave.blocks).toHaveLength(1);
  expect(firstSave.blocks[0].raw).toContain(`![](../assets/${imports[0].slice("/g:".length)})`);

  await restart();
  await journal.bind();
  journal.clearCalls();
  expect(await journal.append()).toMatchObject({ kind: "written" });
  journal.expectCalls(1, 1, 1, 4);
  expect(imports).toHaveLength(1);
  const [raw] = firstSave.blocks.map(block => block.raw);
  expect(physical.get(path)!.blocks.map(block => block.raw)).toEqual([raw, raw]);
  expect(inbox.has("media")).toBe(false);
});

/** Run `during` once, while the share's append is armed (its recovery record is being written). */
function whileArming(during: () => unknown) {
  const apiInbox = recovery;
  const prepare = apiInbox.prepare;
  apiInbox.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (prepared.armed) { apiInbox.prepare = prepare; await during(); }
  };
}

it("a share stops when another file of the day replaced the journal while arming, and lands in the journal's own file on the next pass", async () => {
  writeFile(day(), ["earlier note"]);
  // A clean, path-pinned open of the day's `.org` twin takes the day's slot meanwhile.
  const twin = { ...dto(day())!, id: `journals/${day()}.org`, rev: "org", blocks: [{ id: "org-0", raw: "org twin", collapsed: false, children: [] }] };
  const writes = vi.spyOn(disk, "write");
  share("a", "pinned day");
  whileArming(() => expect(ensurePageLoaded(twin)).toBeNull());
  await ingestShares();
  expect(writes).not.toHaveBeenCalled();
  expect(loadedPage(day())!.id).toBe(twin.id);
  expect(loadedPage(day())!.roots.map((id) => node(id).raw)).toEqual(["org twin"]);
  expect(inbox.has("a")).toBe(true);
  await ingestShares();
  expect(writes.mock.calls.map(([key]) => key)).toEqual([`journals/${day()}.md`]);
  expect(shared("pinned day")).toHaveLength(1);
  expect(inbox.size).toBe(0);
});

it("a share lands after the text whose save made the day's file while it was arming", async () => {
  // The user typed into today's empty journal; its save creates the file while the share arms.
  const answer = await backend().journalDay(localDayKey());
  expect(loadFeed([{ ...answer.page!, blocks: [{ id: "typed", raw: "", collapsed: false, children: [] }] }])).toBe("published");
  setRaw("typed", "typed today");
  share("a", "after typing");
  whileArming(async () => {
    expect(await flushPage(day())).toBe(true);
    expect(loadedPage(day())!.id).toBe(`journals/${day()}.md`);
  });
  await ingestShares();
  expect(journal()).toEqual(["typed today", expect.stringContaining("after typing")]);
  expect(inbox.size).toBe(0);
});

const property = "project:: Apollo";
const properties = [property, "empty::", "a:: 1\nb:: 2", "alias:: Apollo Notes", "tine.fields:: x"];

it.each(properties.flatMap(text => ["vacant", "empty file"].map(target => [target, text])))("acknowledges a property-only share promoted into pre_block under a {text} template (%s)", async (target, text) => {
  const name = day();
  if (target === "empty file") writeFile(name, []);
  setGraphMeta({ ...graphMeta()!, quick_capture_template_text: "{text}" });
  share("prop", text);
  await ingestShares();
  expect(preBlocks.get(key(name))).toBe(text);
  expect(journal(name)).toEqual([]);
  expect(inbox.size).toBe(0);
  expect(saves).toBe(1);
  await replayAndRestart();
  await ingestShares();
  expect(saves).toBe(1);
});

it("flushes and commits a fileless label-only share on retry after its first save fails", async () => {
  const name = day();
  share("legacy-label", "label retry", {
    prepared: { graph: "/g", day: name, markdown: "- label retry", assets: [], armed: null, written: false },
  });
  saveFails = true;
  await ingestShares();
  expect(loadedPage(name)?.id).toBe(`journals/${name}.md`);
  expect(inbox.get("legacy-label")?.prepared?.written).toBe(false);
  expect(journal(name)).toEqual([]);

  saveFails = false;
  await ingestShares();
  expect(journal(name)).toEqual(["label retry"]);
  expect(inbox.size).toBe(0);
  expect(saves).toBe(1);
});

async function failedShare(text = property, before: string[] = [], labelOnly = false) {
  writeFile(day(), before);
  setGraphMeta({ ...graphMeta()!, quick_capture_template_text: "{text}" });
  share("a", text, labelOnly ? { prepared: { graph: "/g", day: day(), markdown: `- ${text}`, assets: [], armed: null, written: false } } : {});
  saveFails = true;
  await ingestShares();
  expect(inbox.get("a")?.prepared?.written).toBe(false);
  expect(saves).toBe(0);
  saveFails = false;
}

async function replayAndRestart(pending?: string) {
  const count = saves, blocks = journal(), pre = preBlocks.get(key(day()));
  await ingestShares();
  expect([...inbox.keys()]).toEqual(pending ? ["a"] : []);
  if (pending) expect(inbox.get("a")?.prepared?.written).toBe(false);
  expect(saves).toBe(count);
  await restart();
  await ingestShares();
  expect(inbox.size).toBe(0);
  expect(saves).toBe(count + Number(!!pending));
  expect(journal()).toEqual(pending ? [...blocks, pending] : blocks);
  expect(preBlocks.get(key(day()))).toBe(pre);
}

function rootIn(name: string, text: string) {
  const id = loadedPage(name)?.roots.find(id => node(id).raw === text);
  if (!id) throw new Error(`Missing ${text} on ${name}`);
  return id;
}

async function source() {
  writeFile("Src", ["movable", "anchor"]);
  ensurePageLoaded(dto("Src")!);
  await flushPage("Src");
}

async function move(id: string, target: string) {
  expect(await moveBlocksRelative([id], target, "after")).toBe(true);
  await vi.waitFor(() => expect(transferInProgress()).toBe(false));
}

it.each(properties)("acknowledges a folded share published by a cross-page move (%s)", async text => {
  await source();
  await failedShare(text);
  await move(rootIn("Src", "movable"), loadedPage(day())!.roots.at(-1)!);
  expect(journal("Src")).toEqual(["anchor"]);
  expect(journal()).toEqual(["movable"]);
  expect(preBlocks.get(key(day()))).toBe(text);
  await replayAndRestart();
});

it("acknowledges a folded share first published by an outbound move", async () => {
  await source();
  await failedShare(property, ["earlier"]);
  // Moving the predecessor exposes the captured root for the first time.
  await move(rootIn(day(), "earlier"), rootIn("Src", "anchor"));
  expect(journal("Src")).toEqual(["movable", "anchor", "earlier"]);
  expect(journal()).toEqual([]);
  expect(preBlocks.get(key(day()))).toBe(property);
  await replayAndRestart();
});

it("acknowledges a capture moved out of the journal and back before journal publication", async () => {
  await source();
  await failedShare("plain", ["earlier"]);
  const captured = rootIn(day(), "plain");
  await move(captured, rootIn("Src", "anchor"));
  expect(journal()).toEqual(["earlier"]);
  expect(journal("Src")).toEqual(["movable", "anchor", "plain"]);
  await move(captured, rootIn(day(), "earlier"));
  expect(journal()).toEqual(["earlier", "plain"]);
  expect(journal("Src")).toEqual(["movable", "anchor"]);
  await replayAndRestart();
});

it.each([false, true])("acknowledges a share that becomes the folded root when its predecessor is removed (label-only %s)", async labelOnly => {
  await failedShare(property, ["earlier"], labelOnly);
  deleteBlock(rootIn(day(), "earlier"));
  expect(await flushPage(day())).toBe(true);
  expect(preBlocks.get(key(day()))).toBe(property);
  expect(journal()).toEqual([]);
  await replayAndRestart();
});

it("acknowledges a plain capture edited into a property before publication", async () => {
  await failedShare("plain thought");
  setRaw(rootIn(day(), "plain thought"), property);
  expect(await flushPage(day())).toBe(true);
  expect(preBlocks.get(key(day()))).toBe(property);
  expect(journal()).toEqual([]);
  await replayAndRestart();
});

it("an edit of a folded share after a failed save is proved by its edited text", async () => {
  await failedShare();
  setRaw(rootIn(day(), property), "project:: Apollo 11");
  expect(await flushPage(day())).toBe(true);
  expect(preBlocks.get(key(day()))).toBe("project:: Apollo 11");
  expect(journal()).toEqual([]);
  await replayAndRestart();
});

async function useDisk(blocks: string[], pre: string | null = null) {
  writeFile(day(), blocks);
  preBlocks.set(key(day()), pre);
  host.deliver({ key: `journals/${day()}.md`, answer: null, page: mailPage(2, dto(day()), { conflict: true }) });
  expect(await resolveConflict(day(), "disk")).toBe(true);
}

it("keeps a share when Use disk installed its line from elsewhere and an unrelated save follows", async () => {
  await failedShare();
  await useDisk(["note"], property);
  setRaw(rootIn(day(), "note"), "edited");
  expect(await flushPage(day())).toBe(true);
  expect(journal()).toEqual(["edited"]);
  expect(preBlocks.get(key(day()))).toBe(property);
  await replayAndRestart(property);
});

it("keeps a share abandoned by Use disk when a later equal share is published", async () => {
  await failedShare();
  await useDisk(["note"]);
  deleteBlock(rootIn(day(), "note"));
  expect(await flushPage(day())).toBe(true);
  share("b", property);
  await ingestShares();
  expect([...inbox.keys()]).toEqual(["a"]);
  expect(preBlocks.get(key(day()))).toBe(property);
  expect(journal()).toEqual([]);
  await replayAndRestart(property);
});

it.each([false, true])("keeps a share after Use disk onto an equal page holding it (later edit %s)", async edit => {
  await failedShare("plain", ["note"]);
  const id = rootIn(day(), "plain");
  await useDisk(["note", "plain"]);
  expect(rootIn(day(), "plain")).toBe(id);
  if (edit) {
    setRaw(rootIn(day(), "note"), "edited");
    expect(await flushPage(day())).toBe(true);
  }
  expect(journal()).toEqual([edit ? "edited" : "note", "plain"]);
  await replayAndRestart("plain");
});

async function merge(choice: "mine" | "theirs" | "union", pre: string, fail = false) {
  await failedShare();
  const name = day(), path = `journals/${name}.md`;
  // For a failed resolution keep the host's baseline revision so the fake
  // can retry that exact version without a second revision conflict.
  if (!fail) writeFile(name, ["external"]);
  preBlocks.set(key(name), choice === "theirs" ? pre : "status:: done");
  host.deliver({ key: path, answer: null, page: mailPage(999, dto(name), {
    conflict: true, risk: true, text: { kind: "unchanged" },
  }) });
  const draft = liveConflictDraft(name)!;
  expect(draft.page.pre_block).toBe(property);
  const copy = (block: PageDto["blocks"][number]): NativeBlock =>
    ({ ...block, breadcrumb: block.breadcrumb ?? [], children: block.children.map(copy) });
  vi.spyOn(backend(), "mergeLiveConflict").mockImplementation(async (_path, reviewed) => ({
    ...reviewed, rev: reviewed.rev ?? null, format: "md", guide: false, read_only: false, pre_block: pre,
    blocks: [{ id: "m-ext", raw: "external", collapsed: false, children: [], breadcrumb: [] }, ...reviewed.blocks.map(copy)],
  }));
  saveFails = fail;
  const result = await applyLiveResolution(name, draft.generation, draft.page, path, dto(name)!.rev!, undefined, {}, choice);
  expect(result).toBe(fail ? "saving" : "installed");
  saveFails = false;
  expect(isConflicted(name)).toBe(false);
  if (!fail) {
    expect(preBlocks.get(key(name))).toBe(pre);
    expect(journal()).toEqual(["external"]);
  }
}

it.each(["mine", "union"] as const)("acknowledges a folded share published by a reviewed merge that keeps it (%s)", async choice => {
  await merge(choice, choice === "mine" ? property : property + "\nstatus:: done");
  await replayAndRestart();
});

it.each([property, "status:: done\n" + property])('keeps a share whose line a reviewed "theirs" took from the file (%s)', async pre => {
  await merge("theirs", pre);
  await replayAndRestart(property);
});

it.each(["status:: done\n" + property, "status:: done\n\n```text\n" + property + "\n```"])(
  "keeps a share whose union kept its line below the head of the pre-block, or only inside a fenced example (%s)", async pre => {
    await merge("union", pre);
    await replayAndRestart(property);
  });

it.each([
  ["keeps a share when a reviewed resolution's own save fails and the page is rebuilt", true],
  ["acknowledges a reviewed resolution published by retrying the same version", false],
] as const)("%s", async (_scenario, rebuild) => {
  await merge("mine", property, true);
  expect(saves).toBe(0);
  if (rebuild) setRaw(rootIn(day(), "external"), "edited");
  expect(await flushPage(day())).toBe(true);
  expect(journal()).toEqual([rebuild ? "edited" : "external"]);
  expect(preBlocks.get(key(day()))).toBe(property);
  await replayAndRestart(rebuild ? property : undefined);
});

it("keeps a share when a move drains a folded header's edit before planning, and the sequence stops", async () => {
  await source();
  await failedShare();
  const header = rootIn(day(), property);
  setRaw(header, property + "\n");
  const refused = vi.mocked(backend().pageMove).mockResolvedValueOnce({ reason: "failed", message: "draft unavailable" });
  await move(rootIn("Src", "movable"), header);
  expect(refused).toHaveBeenCalledOnce();
  expect(journal("Src")).toEqual(["movable", "anchor"]);
  expect(journal()).toEqual([]);
  expect(preBlocks.get(key(day()))).toBe(property);
  await replayAndRestart(property);
});

it("a share asks for its day again when the page changed while the day's new file was being recorded", async () => {
  share("a", "late");
  const name = day(), ordinal = localDayKey(journalClock.now());
  inbox.get("a")!.prepared = { graph: "/g", day: name, markdown: "- late", assets: [], armed: null, written: false, ordinal,
    destination: { path: `journals/${name}.md`, proposed: true } };
  writeFile(name, ["revision A"]);
  const prepare = recovery.prepare;
  let newer = 1;
  recovery.prepare = async (id, prepared) => {
    await prepare(id, prepared);
    if (!newer--) return;
    writeFile(name, ["revision B"]);
    expect(ensurePageLoaded({ ...dto(name)!, day: ordinal })).toBeNull();
    recovery.prepare = async (id, prepared) => {
      expect(loadedPage(name)!.roots.map(root => node(root).raw), "the older text never replaces the newer").toEqual(["revision B"]);
      await prepare(id, prepared);
      recovery.prepare = prepare;
    };
  };
  await ingestShares();
  expect([journal(), inbox.size, isConflicted(name)]).toEqual([["revision B", "late"], 0, false]);
  expect(vi.mocked(backend().journalDay).mock.calls).toEqual([[ordinal], [ordinal]]);
});
