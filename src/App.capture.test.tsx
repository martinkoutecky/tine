import { pageTarget } from "./routeTypes";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { installQuickCaptureReceiver } from "./App";
import { backend } from "./backend";
import { loadSingle } from "./document/workingSet";
import { resetStore, pageByName, indentBlock } from "./document";
import { installDiskHost } from "./diskHost.test.support";
import { doc } from "./document/model";
import { answerOpensFromDocument } from "./document/host/documentHost.test.support";
import { journalTitle, journalClock, localDayKey } from "./journal";
import { bindTestHost, submittedPages } from "./document/host/wiring.test.support";
import { mainPaneRouter } from "./navigation/router";
import { setGraphMeta } from "./graphSession";
import type { GraphMeta, PageDto } from "./types";

import { initParser } from "./render/parse";
import { current as currentRouter } from "./navigation";
beforeAll(() => initParser());

const h = vi.hoisted(() => ({ receive: null as null | ((event: { payload: unknown }) => Promise<void>), ack: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, receive: typeof h.receive) => {
    if (name !== "quick-capture") return () => {};
    h.receive = receive; return () => { h.receive = null; };
  },
  emitTo: h.ack,
}));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "main" }) }));

afterEach(() => { setGraphMeta(null); resetStore(); vi.restoreAllMocks(); h.ack.mockClear(); });

it.each(["Destination", ""])("L9-08: retries a landed capture without inserting twice (title %s)", async (title) => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const name = title || journalTitle(journalClock.now());
  const page = { name, kind: title ? "page" as const : "journal" as const, title: name, id: title ? "pages/Destination.md" : "journals/today.md", rev: "before", pre_block: null, blocks: [] };
  loadSingle(page);
  answerOpensFromDocument(await bindTestHost());
  vi.spyOn(backend(), "getPage").mockResolvedValue(page);
  if (!title) {
    const day = localDayKey();
    vi.spyOn(backend(), "journalDay").mockResolvedValue({ source: null, page: { ...page, day }, journal: { day, proposed: false, unreadable: null } });
  }
  const wait = vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
  const dispose = await installQuickCaptureReceiver();
  const payload = { id: `retry-landed-${title}`, target: "main", bindingGeneration: 11, title, text: "- captured thought" };
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: false, landed: true });
  // The host's own save wrote the version it took: its wait says so.
  wait.mockImplementation(async (_session, needs) => needs.map(({ key, version }) => ({ key, path: key, version, rev: "after" })));
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: true });
  expect(pageByName(name)!.roots.map(id => doc.byId[id].raw).filter(raw => raw === "captured thought")).toHaveLength(1);
  dispose();
});

it("keeps the original day's file when a capture read is retried after midnight", async () => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date(2026, 10, 9, 23, 59));
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const day = 20261109, name = "2026-11", path = "journals/2026_11_09.md";
  const page = { name, title: name, id: path, day, kind: "journal" as const, rev: "before", pre_block: null, blocks: [] };
  setGraphMeta({ root: "/g", quick_capture_redirect_page: true } as GraphMeta);
  mainPaneRouter.openPageTarget(pageTarget({ name, path: "journals/2026_11_03.md", pageKind: "journal" }));
  loadSingle(page);
  answerOpensFromDocument(await bindTestHost());
  const read = vi.spyOn(backend(), "journalDay").mockRejectedValueOnce(new Error("unavailable"))
    .mockResolvedValue({ source: null, page, journal: { day, proposed: false, unreadable: null } });
  const dispose = await installQuickCaptureReceiver();
  try {
    const payload = { id: "capture-across-midnight", target: "main", bindingGeneration: 11, title: "", text: "- retained day" };
    await h.receive!({ payload });
    expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: false });
    vi.setSystemTime(new Date(2026, 10, 10, 0, 1));
    await h.receive!({ payload });
    expect(read.mock.calls).toEqual([[day], [day]]);
    expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: true });
    expect(pageByName(name)?.roots.map(id => doc.byId[id].raw)).toContain("retained day");
    expect(currentRouter().route()).toMatchObject({ kind: "page", name, path });
  } finally { mainPaneRouter.resetTabsToJournals(); dispose(); vi.useRealTimers(); }
});

it("F1: a reinstalled receiver does not insert a pending capture a second time", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const name = "Reload destination";
  const page = { name, kind: "page" as const, title: name, id: "pages/Reload.md", rev: "before", pre_block: null, blocks: [] };
  loadSingle(page);
  answerOpensFromDocument(await bindTestHost());
  vi.spyOn(backend(), "getPage").mockResolvedValue(page);
  vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
  const dispose = await installQuickCaptureReceiver();
  const payload = { id: "reload-pending", target: "main", bindingGeneration: 11, title: name, text: "- once" };
  await h.receive!({ payload });
  dispose();
  const disposeReload = await installQuickCaptureReceiver();
  await h.receive!({ payload });
  expect(pageByName(name)!.roots.map(id => doc.byId[id].raw).filter(raw => raw === "once")).toHaveLength(1);
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: false, landed: true, closedGraph: true });
  disposeReload();
});

it.each(["Destination", ""])("refuses graph A's delayed capture in graph B (title %s)", async (title) => {
  let generation = 11;
  vi.spyOn(backend(), "graphBindingGeneration").mockImplementation(() => generation);
  const save = vi.spyOn(backend(), "pageSubmit");
  const get = vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) => ({ name, kind: kind ?? "page", title: name, id: `pages/${name}.md`, rev: "before", pre_block: null, blocks: [] }));
  const dispose = await installQuickCaptureReceiver();
  resetStore(); generation = 12;
  loadSingle({ name: "B", kind: "page", title: "B", id: "pages/B.md", pre_block: null, blocks: [] });
  await bindTestHost();
  await h.receive!({ payload: { id: "delayed", target: "main", bindingGeneration: 11, title, text: "- belongs to A" } });
  expect(save).not.toHaveBeenCalled();
  expect(get).not.toHaveBeenCalled();
  expect(pageByName("Destination")).toBeUndefined();
  expect(h.ack).toHaveBeenCalledWith("capture", "quick-capture-ack", { id: "delayed", ok: false });
  dispose();
});

it("saves one bound capture and acknowledges its retry without writing again", async () => {
  let generation = 11;
  vi.spyOn(backend(), "graphBindingGeneration").mockImplementation(() => generation);
  const save = vi.spyOn(backend(), "pageSubmit");
  vi.spyOn(backend(), "getPage").mockResolvedValue({ name: "Destination", kind: "page", title: "Destination", id: "pages/Destination.md", rev: "before", pre_block: null, blocks: [] });
  loadSingle({ name: "A", kind: "page", title: "A", id: "pages/A.md", pre_block: null, blocks: [] });
  // Graph A's binding: its page-host session is the write's binding.
  const host = await bindTestHost();
  mainPaneRouter.openPageTarget(pageTarget({ name: "A", pageKind: "page" }));
  const editingRoute = currentRouter().route();
  const dispose = await installQuickCaptureReceiver();
  const payload = { id: "current", target: "main", bindingGeneration: 11, title: "Destination", text: "- belongs to A" };
  await h.receive!({ payload });
  expect(save).toHaveBeenCalledOnce();
  expect(submittedPages(save)[0].blocks[0].raw).toBe("belongs to A");
  expect(save.mock.calls[0][0]).toBe(host.session);
  expect(currentRouter().route()).toEqual(editingRoute);
  resetStore(); generation = 12;
  await h.receive!({ payload });
  expect(save).toHaveBeenCalledOnce();
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: "current", ok: true });
  dispose();
});

it("FU2: an old-generation request with a native pending claim remains uncertain", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(12);
  await backend().captureReceipt("old-pending", "claim", 11);
  const save = vi.spyOn(backend(), "pageSubmit");
  const dispose = await installQuickCaptureReceiver();
  await h.receive!({ payload: { id: "old-pending", target: "main", bindingGeneration: 11, title: "A", text: "- once" } });
  expect(save).not.toHaveBeenCalled();
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", {
    id: "old-pending", ok: false, landed: true, closedGraph: true,
  });
  dispose();
});

it("FU2: a claim rejected during rebind without insertion has no previous-graph warning", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const original = backend().captureReceipt.bind(backend());
  vi.spyOn(backend(), "captureReceipt").mockImplementation(async (id, action, generation) => {
    if (action === "claim") { resetStore(); throw new Error("stale binding"); }
    return original(id, action, generation);
  });
  const dispose = await installQuickCaptureReceiver();
  await h.receive!({ payload: { id: "never-claimed", target: "main", bindingGeneration: 11, text: "- unsent" } });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: "never-claimed", ok: false });
  dispose();
});

it("FU2: an unavailable receipt lookup keeps identity for plain retry without alleging insertion", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(12);
  vi.spyOn(backend(), "captureReceipt").mockRejectedValue(new Error("transport unavailable"));
  const dispose = await installQuickCaptureReceiver();
  await h.receive!({ payload: { id: "unknown-claim", target: "main", bindingGeneration: 11, text: "- unconfirmed" } });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: "unknown-claim", ok: false, landed: true });
  dispose();
});

it.each(["claim", "destination"])("A2: owner retiring during %s before insertion forgets the new claim without a previous-graph warning", async (during) => {
  let generation = 11;
  let statusAvailable = false;
  vi.spyOn(backend(), "graphBindingGeneration").mockImplementation(() => generation);
  const original = backend().captureReceipt.bind(backend());
  const receipts = vi.spyOn(backend(), "captureReceipt").mockImplementation(async (id, action, binding) => {
    if (action === "status" && !statusAvailable) throw new Error("old status lease is stale");
    const result = await original(id, action, binding);
    if (during === "claim" && action === "claim") { resetStore(); generation = 12; }
    return result;
  });
  const insert = vi.spyOn(backend(), "getPage").mockImplementation(async name => {
    resetStore(); generation = 12;
    return { name, kind: "page", title: name, id: `pages/${name}.md`, rev: "before", pre_block: null, blocks: [] };
  });
  const dispose = await installQuickCaptureReceiver();
  const payload = { id: `claimed-never-inserted-${during}`, target: "main", bindingGeneration: 11, title: "Destination", text: "- unsent" };
  await h.receive!({ payload });
  expect(insert).toHaveBeenCalledTimes(during === "claim" ? 0 : 1);
  expect(receipts).toHaveBeenCalledWith(payload.id, "forget", 11);
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: false });
  statusAvailable = true;
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: false });
  dispose();
});

it("preserves the existing one-shot capture path for an idless delivery", async () => {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const page = { name: "One shot", kind: "page" as const, title: "One shot", id: "pages/One shot.md", rev: "before", pre_block: null, blocks: [] };
  loadSingle(page);
  answerOpensFromDocument(await bindTestHost());
  vi.spyOn(backend(), "getPage").mockResolvedValue(page);
  const dispose = await installQuickCaptureReceiver();
  await h.receive!({ payload: { target: "main", bindingGeneration: 11, title: page.name, text: "- one shot" } });
  expect(pageByName(page.name)!.roots.map(id => doc.byId[id].raw)).toContain("one shot");
  expect(h.ack).not.toHaveBeenCalled();
  dispose();
});

/** GH #832 / #833: OG's `:quick-capture-options` and `:quick-capture-templates`. */
async function receiveConfigured(meta: Partial<GraphMeta>, payload: { title?: string; text: string }, pages: string[]) {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  setGraphMeta({ preferred_format: "md", ...meta } as GraphMeta);
  for (const name of pages) {
    loadSingle({ name, kind: "page", title: name, id: `pages/${name}.md`, rev: "before", pre_block: null, blocks: [] });
  }
  answerOpensFromDocument(await bindTestHost());
  vi.spyOn(backend(), "getPage").mockImplementation(async (name, kind) => ({ name, kind: kind ?? "page", title: name, id: `pages/${name}.md`, rev: "before", pre_block: null, blocks: [] }));
  vi.spyOn(backend(), "pageWait").mockResolvedValue([]);
  const dispose = await installQuickCaptureReceiver();
  await h.receive!({ payload: { id: `cfg-${Math.random()}`, target: "main", bindingGeneration: 11, ...payload } });
  dispose();
}
const rootsOf = (name: string) => pageByName(name)!.roots.map(id => doc.byId[id].raw);

it("GH #832: an untitled capture goes to the configured default page", async () => {
  await receiveConfigured({ quick_capture_default_page: "Inbox" }, { text: "- idea" }, ["Inbox"]);
  expect(rootsOf("Inbox")).toEqual(["idea"]);
  expect(pageByName(journalTitle(journalClock.now()))).toBeUndefined();
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", expect.objectContaining({ ok: true }));
});

it("GH #832: a typed title beats the default page; insert-today? beats it for an untitled capture", async () => {
  await receiveConfigured({ quick_capture_default_page: "Inbox" }, { title: "Typed", text: "- one" }, ["Inbox", "Typed"]);
  expect(rootsOf("Typed")).toEqual(["one"]);
  expect(rootsOf("Inbox")).toEqual([]);
  resetStore();
  const today = journalTitle(journalClock.now());
  vi.restoreAllMocks();
  await receiveConfigured({ quick_capture_default_page: "Inbox", quick_capture_insert_today: true }, { text: "- two" }, ["Inbox"]);
  expect(rootsOf(today)).toEqual(["two"]);
  expect(rootsOf("Inbox")).toEqual([]);
});

it("GH #833: the configured text template stamps the captured entry", async () => {
  await receiveConfigured({ quick_capture_default_page: "Inbox", quick_capture_template_text: "[{time}] {text}" }, { text: "- Follow up with client\n- second" }, ["Inbox"]);
  const [first, second] = rootsOf("Inbox");
  expect(first).toMatch(/^\[\d{2}:\d{2}\] Follow up with client$/);
  expect(second).toBe("second");
});

it("with no options a capture lands in today's journal, untemplated, and does not navigate", async () => {
  const today = journalTitle(journalClock.now());
  mainPaneRouter.openPageTarget(pageTarget({ name: "Elsewhere", pageKind: "page" }));
  const before = currentRouter().route();
  await receiveConfigured({}, { text: "- plain" }, []);
  expect(rootsOf(today)).toEqual(["plain"]);
  expect(currentRouter().route()).toEqual(before);
});

it("a capture saves when the system language is not a language tag (Linux LANG=C)", async () => {
  // WebKitGTK under LANG=C reports navigator.language "C", which Intl rejects.
  vi.spyOn(navigator, "language", "get").mockReturnValue("C");
  const today = journalTitle(journalClock.now());
  await receiveConfigured({}, { text: "- under C" }, []);
  expect(rootsOf(today)).toEqual(["under C"]);
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", expect.objectContaining({ ok: true }));
});

it("GH #832: redirect-page? opens the page the capture landed on", async () => {
  mainPaneRouter.openPageTarget(pageTarget({ name: "Elsewhere", pageKind: "page" }));
  await receiveConfigured({ quick_capture_default_page: "Inbox", quick_capture_redirect_page: true }, { text: "- go" }, ["Inbox"]);
  expect(currentRouter().route()).toMatchObject({ kind: "page", name: "Inbox" });
});

/** Quick Capture into `pages/Inbox.md` (typed as `title`, which names that page) whose first delivery's saves fail;
 *  the disk recovers before the retry, and the host writes what it owes once a flush asks for that page. */
async function captureWithFailedFirstSave(title: string, id: string) {
  vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
  const files = new Map<string, PageDto & { rev: string }>([["pages/Inbox.md",
    { name: "Inbox", kind: "page", title: "Inbox", pre_block: null, rev: "r0", blocks: [{ id: "earlier", raw: "earlier", collapsed: false, children: [] }] }]]);
  loadSingle({ name: "Elsewhere", kind: "page", title: "Elsewhere", id: "pages/Elsewhere.md", pre_block: null, blocks: [] });
  let failing = true;
  installDiskHost(await bindTestHost(), {
    read: (path) => structuredClone(files.get(path)) ?? null,
    write: (path, dto) => {
      if (failing) throw new Error("disk full");
      files.set(path, { ...structuredClone(dto), rev: `r${files.size + 1}` });
      return files.get(path)!.rev;
    },
  }, { retryFailed: true });
  // The resolver: any spelling of the name reads the one file.
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) =>
    name.toLowerCase() === "inbox" ? { ...structuredClone(files.get("pages/Inbox.md")!), id: "pages/Inbox.md" } : null);
  const dispose = await installQuickCaptureReceiver();
  const payload = { id, target: "main", bindingGeneration: 11, title, text: "- captured thought" };
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id, ok: false, landed: true });
  failing = false;
  const onDisk = () => files.get("pages/Inbox.md")!.blocks;
  return { payload, onDisk, dispose };
}

it("a retried capture to another spelling of a page acknowledges only once that page's file holds it", async () => {
  const { payload, onDisk, dispose } = await captureWithFailedFirstSave("inbox", "retry-spelling");
  expect(onDisk().map((b) => b.raw)).toEqual(["earlier"]);
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: true });
  expect(onDisk().map((b) => b.raw)).toEqual(["earlier", "captured thought"]);
  dispose();
});

it("a retried capture the user has since indented still acknowledges, once its page's file holds it", async () => {
  const { payload, onDisk, dispose } = await captureWithFailedFirstSave("Inbox", "retry-moved");
  const captured = pageByName("Inbox")!.roots.find((id) => doc.byId[id].raw === "captured thought")!;
  indentBlock(captured, 0);
  await h.receive!({ payload });
  expect(h.ack).toHaveBeenLastCalledWith("capture", "quick-capture-ack", { id: payload.id, ok: true });
  expect(onDisk().map((b) => b.raw)).toEqual(["earlier"]);
  expect(onDisk()[0].children.map((b) => b.raw)).toEqual(["captured thought"]);
  dispose();
});
