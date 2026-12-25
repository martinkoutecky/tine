// GH #540 (master dc3f2104b): a close with unsaved pages names them, and "No"
// opens a recovery panel that retries the ordinary save, opens the page, or
// copies the draft. A failed save's toast leads to the same panel.
//
// The page host owns saving (STEP3 §4): it took P's input, its save keeps
// failing, and it says so with a save-error notice (three failed attempts) and
// waits for publication in vain until a retry publishes.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "./interface/backend";
import { initParser } from "./text/parse";
import { flushAll, flushAllUnsettled, flushPage, loadFeed, loadedPage, readUnsavedReport, resetStore, setRaw } from "./document";
import { bindTestHost, submittedPages, type TestHost } from "./document/host/wiring.test.support";
import { startEditing } from "./document/editorController";
import { safeClose } from "./App";
import { UnsavedRecovery } from "./components/UnsavedRecovery";
import { closeUnsavedRecovery, openUnsavedRecovery, unsavedRecoveryOpen } from "./unsavedRecovery";
import { setToasts, toasts } from "./toasts";
import { render as renderMessage, setActiveLocale } from "./i18n";
import type { BlockDto } from "./types";

const PATH = "pages/P.md";
const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, collapsed: false, children });
const flush = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };
const reviewToasts = () => toasts().filter((t) => t.action && (typeof t.action.label === "string" ? t.action.label : renderMessage(t.action.label)) === "Review unsaved");

let failing = true;
let host: TestHost;
beforeAll(() => initParser());
beforeEach(async () => {
  resetStore();
  setToasts([]);
  failing = true;
  loadFeed([{ id: PATH, name: "P", title: "P", kind: "page", pre_block: null, rev: "r1",
    blocks: [block("p1", "first", [block("p2", "child")])] } as never]);
  host = await bindTestHost();
  // While failing, the host never publishes; a retry that works publishes the
  // taken version and clears the page's save-error notice.
  vi.spyOn(backend(), "pageOwed").mockImplementation(async () => failing ? [{ key: PATH, version: 2 }] : []);
  vi.spyOn(backend(), "pageUnsaved").mockImplementation(async () =>
    failing ? [{ key: PATH, path: PATH, recovered: false, conflict: false, failing: true }] : []);
  vi.spyOn(backend(), "pageWait").mockImplementation(async () => failing ? false : []);
  vi.spyOn(backend(), "pageSaveNow").mockImplementation(async (_session, keys) => {
    if (!failing) for (const key of keys) host.notice(key, {}, { version: 2 });
  });
  const submit = vi.spyOn(backend(), "pageSubmit");
  setRaw("p1", "typed draft");
  startEditing("p1");
  await vi.waitFor(() => expect(submit).toHaveBeenCalledOnce(), { timeout: 1000 });
  expect(submittedPages(submit, "P")[0].blocks[0].raw).toBe("typed draft");
  host.notice(PATH, { failures: 3, saveError: true }, { version: 2, risk: true });
  await vi.waitFor(() => expect(reviewToasts()).toHaveLength(1));
});
afterEach(() => {
  closeUnsavedRecovery();
  safeClose.reset();
  vi.restoreAllMocks();
  resetStore();
  setToasts([]);
  document.body.innerHTML = "";
});

describe("unsaved-changes recovery (GH #540)", () => {
  it("the close prompt names the page, and No opens the recovery panel", async () => {
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    expect(await safeClose.prepare()).toBe("rejected");
    expect(confirm).toHaveBeenCalledOnce();
    expect(confirm.mock.calls[0][0]).toContain("• P — Not saved");
    expect(confirm.mock.calls[0][1]?.title).toBe("Quit without saving 1 page?");
    expect(unsavedRecoveryOpen()).toBe(true);
    expect((await readUnsavedReport()).entries.map((d) => [d.name, d.state])).toEqual([["P", "Not saved"]]);
  });

  it("names the state in the language of the interface", async () => {
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    await setActiveLocale("zh-CN");
    try {
      await safeClose.prepare();
      expect(confirm.mock.calls[0][0]).toContain("• P — 未保存");
    } finally { await setActiveLocale("en"); }
  });

  it("shows the draft as source text, copies it, and retries the ordinary save", async () => {
    const write = vi.spyOn(backend(), "writeText").mockResolvedValue();
    const [toast] = reviewToasts();
    expect(toast.sticky).toBe(true);
    expect(toast.message).toBe("Couldn't save “P” yet; Tine keeps trying and keeps a crash-recovery copy.");
    toast.action!.run(); // the failed-save toast leads to the panel
    expect(unsavedRecoveryOpen()).toBe(true);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnsavedRecovery />, root);
    try {
      await vi.waitFor(() => expect(document.querySelector("h3")?.textContent).toBe("P — Not saved"));
      expect(document.querySelector("pre")?.textContent).toBe("- typed draft\n\t- child");
      const button = (label: string) => [...document.querySelectorAll("button")].find((b) => b.textContent === label)!;
      button("Copy draft").click();
      await flush();
      expect(write).toHaveBeenCalledWith("- typed draft\n\t- child");
      // Copying never acknowledges a save.
      expect((await readUnsavedReport()).entries.map((d) => [d.name, d.state])).toEqual([["P", "Not saved"]]);

      button("Retry saving").click();
      await vi.waitFor(() => expect(document.body.textContent).toContain("Some changes still need attention"));
      expect((await readUnsavedReport()).entries.map((d) => d.name)).toEqual(["P"]);

      failing = false;
      button("Retry saving").click();
      await vi.waitFor(() => expect(document.body.textContent).toContain("All pending changes saved"));
      expect((await readUnsavedReport()).entries).toEqual([]);
      expect(reviewToasts()).toEqual([]);
    } finally {
      dispose();
    }
  });

  it("claims nothing before the host's first answer", async () => {
    let answer!: (pages: { key: string; path: string; recovered: boolean; conflict: boolean; failing: boolean }[]) => void;
    vi.spyOn(backend(), "pageUnsaved").mockImplementation(() => new Promise((resolve) => { answer = resolve; }));
    reviewToasts()[0].action!.run();
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnsavedRecovery />, root);
    try {
      await vi.waitFor(() => expect(answer).toBeDefined());
      expect(document.body.textContent).toContain("Loading…");
      expect(document.body.textContent).not.toContain("No pending page drafts");
      answer([{ key: PATH, path: PATH, recovered: false, conflict: false, failing: true }]);
      await vi.waitFor(() => expect(document.querySelector("h3")?.textContent).toBe("P — Not saved"));
      expect(document.body.textContent).not.toContain("Loading…");
    } finally {
      dispose();
    }
  });

  it("a crash-recovery copy the host cannot write is one sticky error that leads to the panel", async () => {
    host.notice(PATH, { failures: 0, saveError: false, draftError: true }, { version: 2, risk: true });
    host.notice(PATH, { failures: 0, saveError: false, draftError: true }, { version: 2, risk: true });
    await vi.waitFor(() => expect(reviewToasts().map((t) => t.message))
      .toEqual(["Couldn't write the crash-recovery copy of “P”."]));
    const [toast] = reviewToasts();
    expect(toast).toMatchObject({ kind: "error", sticky: true });
    toast.action!.run();
    expect(unsavedRecoveryOpen()).toBe(true);
  });

  // Q2: a rename or delete its caller reported as unconfirmed later ended
  // with its draft durably absent; the page's notice says it did not happen.
  it("an unconfirmed operation that did not happen is one sticky error", async () => {
    host.notice(PATH, { failures: 0, saveError: false, dropped: true }, { version: 2 });
    await vi.waitFor(() => expect(toasts().filter((t) => t.message.includes("did not happen"))).toHaveLength(1));
    expect(toasts().find((t) => t.message.includes("did not happen"))).toMatchObject({ kind: "error", sticky: true });
  });

  it("lists the texts that are on no page, and throws away only the one shown", async () => {
    let texts = [{ id: "a1", page: "pages/Gone.md", text: "- first\n", memory: false }, { id: "b2", page: "pages/Gone.md", text: "- second\n", memory: false }];
    let stays = true;
    const kept = vi.spyOn(backend(), "pageKept").mockImplementation(async (gone) => {
      if (gone && !stays) texts = texts.filter(({ id, text }) => !gone.texts.some((shown) => shown.id === id && shown.text === text));
      return { texts, unreadable: ["kept/x.kept"] };
    });
    // Safe on the device: they hold up no closing.
    failing = false;
    host.notice(PATH, {}, { version: 2 });
    expect((await readUnsavedReport()).entries).toEqual([]);
    reviewToasts()[0]?.action!.run();
    if (!unsavedRecoveryOpen()) openUnsavedRecovery();
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnsavedRecovery />, root);
    const shown = () => [...document.body.querySelectorAll("pre")].map((pre) => pre.textContent);
    const throwFirst = () => [...document.body.querySelectorAll("button")].find((b) => b.textContent === "Throw away")!.click();
    try {
      await vi.waitFor(() => expect(shown()).toEqual(["- first\n", "- second\n"]));
      expect(document.body.textContent).toContain("kept/x.kept");
      throwFirst();
      await vi.waitFor(() => expect(document.body.textContent).toContain("could not be thrown away yet"));
      expect(shown()).toEqual(["- first\n", "- second\n"]);
      stays = false;
      throwFirst();
      await vi.waitFor(() => expect(shown()).toEqual(["- second\n"]));
      expect(kept).toHaveBeenLastCalledWith(null);
    } finally { dispose(); }
  });

  // REG-TYPED-TEXT-ALWAYS-TAKEN
  it("a kept text only in the running Tine says so, and closing, switching and a restore stop for it", async () => {
    failing = false;
    host.notice(PATH, {}, { version: 2 });
    let texts = [{ id: "a1", page: "pages/Gone.md", text: "- first\n", memory: true }];
    vi.spyOn(backend(), "pageKept").mockImplementation(async () => ({ texts, unreadable: [] }));
    expect(await flushAllUnsettled(false)).toEqual({ kind: "stuck", files: ["pages/Gone.md"] });
    // Not a rename, printing or the Git step.
    expect(await flushAll()).toBe(true);
    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    expect(await safeClose.prepare()).toBe("rejected");
    expect(confirm.mock.calls[0][0]).toContain("• pages/Gone.md — This text couldn't be written to the disk.");
    expect(unsavedRecoveryOpen()).toBe(true);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnsavedRecovery />, root);
    const says = () => document.body.textContent!.includes("Only the running Tine has it");
    try {
      await vi.waitFor(() => expect(says()).toBe(true));
      texts = [{ ...texts[0], memory: false }];
      await vi.waitFor(() => expect(says()).toBe(false));
      expect(document.body.textContent).toContain("- first");
    } finally { dispose(); }
    expect(await safeClose.prepare()).toBe("accepted");
    safeClose.reset();
  });

  it("says so when the list of kept texts can't be read, instead of showing none", async () => {
    vi.spyOn(backend(), "pageKept").mockRejectedValue("kept: permission denied");
    const report = await readUnsavedReport();
    expect([report.kept, report.keptUnreadable]).toEqual([[], ["kept: permission denied"]]);
  });

  it("belongs to the graph it was opened for", async () => {
    vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    await safeClose.prepare();
    expect(unsavedRecoveryOpen()).toBe(true);
    resetStore(); // graph switch
    expect(unsavedRecoveryOpen()).toBe(false);
    expect(loadedPage("P")).toBeUndefined();
  });

  it("input the host has not taken is not saved, whatever older text it is saving", async () => {
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([
      { key: PATH, path: PATH, recovered: false, conflict: false, failing: false },
    ]);
    const states = async () => (await readUnsavedReport()).entries.map((entry) => [entry.name, entry.state]);
    expect(await states()).toEqual([["P", "Saving"]]);
    setRaw("p1", "typed since");
    expect(await states()).toEqual([["P", "Not saved"]]);
  });

  it("includes host-held unopened recovered drafts via page_unsaved (c11)", async () => {
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([
      { key: "pages/Unopened.md", path: "pages/Unopened.md", recovered: true, conflict: false, failing: false },
    ]);
    const report = await readUnsavedReport();
    expect(report.complete).toBe(true);
    expect(report.entries).toEqual([
      { name: "pages/Unopened.md", state: "Saving", path: "pages/Unopened.md", page: null },
    ]);
    expect(report.loadedPages).toEqual([]);
  });

  it("IPC failure marks report incomplete, omits count in quit title (R7), never reuses stale cache (M4), and keeps loaded pages copyable (M1/M3)", async () => {
    // First a good call populates no cache.
    expect((await readUnsavedReport()).complete).toBe(true);
    vi.spyOn(backend(), "pageUnsaved").mockRejectedValue(new Error("ipc down"));
    const report = await readUnsavedReport();
    expect(report.complete).toBe(false);
    expect(report.entries).toEqual([]);
    expect(report.loadedPages.map((p) => p.name)).toEqual(["P"]);

    const confirm = vi.spyOn(backend(), "confirm").mockResolvedValue(false);
    expect(await safeClose.prepare()).toBe("rejected");
    expect(confirm.mock.calls[0][1]?.title).toBe("Quit without saving?");
    expect(confirm.mock.calls[0][0]).toContain("couldn't verify all unsaved changes");

    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnsavedRecovery />, root);
    try {
      await vi.waitFor(() => expect(document.querySelector('[role="alert"]')?.textContent).toContain("couldn't reach the save host"));
      expect(document.body.textContent).toContain("Open pages in this window");
      expect(document.querySelector("pre")?.textContent).toBe("- typed draft\n\t- child");
    } finally {
      dispose();
    }
  });

  it("captures concurrent submit hand-off by snapshotting untaken local edits before awaiting IPC (Quint M2)", async () => {
    let finishUnsaved!: (pages: []) => void;
    vi.spyOn(backend(), "pageUnsaved").mockImplementation(() => new Promise((r) => { finishUnsaved = r; }));
    setRaw("p1", "in-flight handoff");
    const pendingReport = readUnsavedReport();
    // Submit hands off to host while page_unsaved is awaiting and host answers empty.
    void flushPage("P");
    await flush();
    finishUnsaved([]);
    const report = await pendingReport;
    expect(report.complete).toBe(true);
    expect(report.entries.map((e) => e.name)).toContain("P");
  });

  it("discards a slow page_unsaved reply from a retired graph binding (Quint M5)", async () => {
    let finishUnsaved!: (pages: { key: string; path: string; recovered: boolean; conflict: boolean; failing: boolean }[]) => void;
    vi.spyOn(backend(), "pageUnsaved").mockImplementation(() => new Promise((r) => { finishUnsaved = r; }));
    const pendingReport = readUnsavedReport();
    resetStore();
    finishUnsaved([{ key: "pages/OldGraph.md", path: "pages/OldGraph.md", recovered: true, conflict: false, failing: false }]);
    const report = await pendingReport;
    expect(report.complete).toBe(false);
    expect(report.entries).toEqual([]);
  });
});
