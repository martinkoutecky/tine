// master 695527da9 ("preserve delete semantics after rebase"): a by-name delete
// of a page that is not loaded must still delete it, and deleting a page the user
// has left in conflict must not first write its draft over the external bytes.
// og's deletePage (document/workingSet.ts) never had master's quiescence gate,
// so these pin the equivalent outcome rather than a fix. Writes go through the
// page host (step 3b): a page's text is sent with `pageSubmit`, a delete is `pageDelete`.
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "../render/parse";
import { backend } from "../interface/backend";
import { deletePage, flushPage, isConflicted, isDirty, pageByName, resetStore, setRaw } from ".";
import { loadSingle } from "./workingSet";
import { bindTestHost, type TestHost } from "./host/wiring.test.support";
import { pageWritable } from "./edits/properties";
import { msg, render, setActiveLocale, type UiText } from "../i18n";
import { tryFreezeGraphRewrite } from "./graphRewriteState";

const notices = [
  ["en", "Tine is still finishing another change to the graph, so the delete did not start. Try again in a moment.",
    "Tine is still finishing another change to “Plain”, so the delete did not start. Try again in a moment.",
    "“Plain” has changes Tine could not save. Save or discard them, then try the delete again."],
  ["zh-CN", "Tine 仍在完成对图谱的另一项更改，因此删除尚未开始。请稍后重试。",
    "Tine 仍在完成对“Plain”的另一项更改，因此删除尚未开始。请稍后重试。",
    "“Plain”有 Tine 无法保存的更改。请先保存或放弃这些更改，再重试删除。"],
  ["fa", "Tine هنوز در حال تکمیل تغییر دیگری در گراف است، بنابراین حذف آغاز نشد. کمی بعد دوباره امتحان کنید.",
    "Tine هنوز در حال تکمیل تغییر دیگری در «Plain» است، بنابراین حذف آغاز نشد. کمی بعد دوباره امتحان کنید.",
    "«Plain» تغییراتی دارد که Tine نتوانست ذخیره کند. آن‌ها را ذخیره یا کنار بگذارید، سپس دوباره برای حذف تلاش کنید."],
] as const;

function reportedText(reason: UiText): string {
  return render(reason).replace(/[\u2068\u2069]/g, "");
}

let host: TestHost;
beforeAll(() => initParser());
beforeEach(async () => {
  resetStore();
  vi.restoreAllMocks();
  host = await bindTestHost();
});
afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
  return setActiveLocale("en");
});

describe("delete semantics (master 695527da9)", () => {
  describe.each(notices)("delete notices in %s", (locale, rewrite, waiting, unsaved) => {
    beforeEach(async () => {
      await setActiveLocale(locale);
      loadSingle({ name: "Plain", kind: "page", title: "Plain", pre_block: null, id: "pages/Plain.md", rev: "r1",
        blocks: [{ id: "p1", raw: "base", collapsed: false, children: [] }] });
    });

    it("reports the graph rewrite before contacting storage", async () => {
      const remove = vi.spyOn(backend(), "pageDelete");
      const report = vi.fn<(reason: UiText) => void>();
      const thaw = tryFreezeGraphRewrite()!;
      try {
        expect(await deletePage("Plain", "page", undefined, undefined, report)).toBe(false);
        expect(remove).not.toHaveBeenCalled();
        expect(reportedText(report.mock.calls[0][0])).toBe(rewrite);
      } finally { thaw(); }
    });

    it("reports a busy page after the host still needs to wait on retry", async () => {
      const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("waiting");
      const report = vi.fn<(reason: UiText) => void>();
      expect(await deletePage("Plain", "page", undefined, undefined, report)).toBe(false);
      expect(remove).toHaveBeenCalledTimes(2);
      expect(pageByName("Plain")).toBeDefined();
      expect(reportedText(report.mock.calls[0][0])).toBe(waiting);
    });

    it("reports unsaved edits when the host cannot publish them", async () => {
      vi.spyOn(backend(), "pageOwed").mockResolvedValue([{ key: "pages/Plain.md", version: 2 }]);
      vi.spyOn(backend(), "pageWait").mockResolvedValue({ refused: ["pages/Plain.md"] });
      const remove = vi.spyOn(backend(), "pageDelete");
      const report = vi.fn<(reason: UiText) => void>();
      expect(await deletePage("Plain", "page", undefined, undefined, report)).toBe(false);
      expect(remove).not.toHaveBeenCalled();
      expect(pageByName("Plain")).toBeDefined();
      expect(reportedText(report.mock.calls[0][0])).toBe(unsaved);
    });
  });

  it("A3: an unanswered conflicted drain times out, unlocks input and never deletes after a late answer", async () => {
    loadSingle({ name: "Clash", kind: "page", title: "Clash", pre_block: null, id: "pages/Clash.md", rev: "r1",
      blocks: [{ id: "c1", raw: "base", collapsed: false, children: [] }] });
    const pending: Array<{ id: number; key: string }> = [];
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => { pending.push({ id, key }); return null; });
    const answer = (i: number) => host.deliver({ key: pending[i].key,
      answer: { id: pending[i].id, version: 9 + i, took: true, outcome: { kind: "applied" } },
      page: { version: 9 + i, conflict: true, risk: false, disk: { kind: "file", rev: "external" }, text: { kind: "unchanged" } } });
    setRaw("c1", "first draft");
    void flushPage("Clash");
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    answer(0);
    await Promise.resolve();
    setRaw("c1", "last irreplaceable keystroke");
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    vi.useFakeTimers();
    try {
      let result: boolean | undefined;
      const report = vi.fn<(reason: UiText) => void>();
      void deletePage("Clash", "page", "pages/Clash.md", undefined, report).then(value => { result = value; });
      expect(pageWritable("Clash")).toBe(false);
      await vi.runAllTimersAsync();
      expect(result).toBe(false);
      expect(pageWritable("Clash")).toBe(true);
      const { doc } = await import("./model");
      expect(doc.byId.c1.raw).toBe("last irreplaceable keystroke");
      answer(1);
      await vi.runAllTimersAsync();
      expect(remove).not.toHaveBeenCalled();
      setRaw("c1", "editable after timeout");
      expect(doc.byId.c1.raw).toBe("editable after timeout");
      expect(reportedText(report.mock.calls[0][0])).toBe(
        "“Clash” has changes Tine could not save. Save or discard them, then try the delete again.",
      );
    } finally { vi.useRealTimers(); }
  });
  it.each([{ inFlight: false, rejected: false }, { inFlight: true, rejected: false }, { inFlight: false, rejected: true }])(
    "FU1: recovery includes debounced input (in-flight $inFlight, rejected $rejected)", async ({ inFlight, rejected }) => {
    loadSingle({ name: "Clash", kind: "page", title: "Clash", pre_block: null, id: "pages/Clash.md", rev: "r1",
      blocks: [{ id: "c1", raw: "base", collapsed: false, children: [] }] });
    const pending: Array<{ id: number; key: string; raw: string }> = [];
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key, dto) => {
      pending.push({ id, key, raw: dto.blocks[0].raw });
      return rejected && pending.length > 1 ? { reason: "not-admitted" } : null;
    });
    const answer = (i: number) => host.deliver({ key: pending[i].key,
      answer: { id: pending[i].id, version: 9 + i, took: true, outcome: { kind: "applied" } },
      page: { version: 9 + i, conflict: true, risk: false, disk: { kind: "file", rev: "external" }, text: { kind: "unchanged" } } });
    setRaw("c1", "first draft");
    void flushPage("Clash");
    await vi.waitFor(() => expect(pending).toHaveLength(1));
    answer(0);
    await Promise.resolve();
    if (inFlight) {
      setRaw("c1", "in-flight draft");
      void flushPage("Clash");
      await vi.waitFor(() => expect(pending).toHaveLength(2));
    }
    setRaw("c1", "last irreplaceable keystroke");
    let recovery = "";
    const remove = vi.spyOn(backend(), "pageDelete").mockImplementation(async () => {
      recovery = pending.at(-1)!.raw; return "applied";
    });
    const deleting = deletePage("Clash", "page", "pages/Clash.md");
    expect(pageWritable("Clash")).toBe(false);
    setRaw("c1", "typing during drain must be refused");
    if (rejected) {
      expect(await deleting).toBe(false);
      expect(remove).not.toHaveBeenCalled();
      expect(pageByName("Clash")).toBeDefined();
      expect(pageWritable("Clash")).toBe(true);
      const { doc } = await import("./model");
      expect(doc.byId.c1.raw).toBe("last irreplaceable keystroke");
      return;
    }
    if (inFlight) { expect(remove).not.toHaveBeenCalled(); answer(1); }
    await vi.waitFor(() => expect(pending.at(-1)!.raw).toBe("last irreplaceable keystroke"));
    expect(remove).not.toHaveBeenCalled();
    answer(pending.length - 1);
    expect(await deleting).toBe(true);
    expect(recovery).toBe("last irreplaceable keystroke");
  });
  it.each(["refused", "stale", "waiting", "pending", "uncertain", "superseded", "throw"])("L2-04: a %s delete retains conflicted input", async (outcome) => {
    loadSingle({ name: "Clash", kind: "page", title: "Clash", pre_block: null, id: "pages/Clash.md", rev: "r1",
      blocks: [{ id: "c1", raw: "base", collapsed: false, children: [] }] });
    const admitted: Array<{ id: number; key: string }> = [];
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => { admitted.push({ id, key }); return null; });
    setRaw("c1", "my irreplaceable draft");
    void flushPage("Clash");
    await vi.waitFor(() => expect(admitted).toHaveLength(1));
    host.deliver({ key: admitted[0].key, answer: { id: admitted[0].id, version: 9, took: true, outcome: { kind: "applied" } },
      notice: { conflictReported: true },
      page: { version: 9, conflict: true, risk: false, disk: { kind: "file", rev: "external" }, text: { kind: "unchanged" } } });
    const discard = vi.spyOn(backend(), "pageDiscard");
    vi.spyOn(backend(), "pageDelete").mockImplementation(async () => {
      if (outcome === "throw") throw new Error("disk error");
      return outcome as "refused";
    });
    expect(await deletePage("Clash", "page", "pages/Clash.md")).toBe(false);
    expect(discard).not.toHaveBeenCalled();
    expect(isConflicted("Clash")).toBe(true);
    const { doc } = await import("./model");
    expect(doc.byId.c1.raw).toBe("my irreplaceable draft");
  });
  it("a delete the host finds stale says the page target changed and keeps the page", async () => {
    loadSingle({ name: "Plain", kind: "page", title: "Plain", pre_block: null, id: "pages/Plain.md", rev: "r1",
      blocks: [{ id: "p1", raw: "base", collapsed: false, children: [] }] });
    vi.spyOn(backend(), "pageDelete").mockResolvedValue("stale");
    const report = vi.fn();
    expect(await deletePage("Plain", "page", "pages/Plain.md", undefined, report)).toBe(false);
    expect(report).toHaveBeenCalledWith(msg("delete-reason-target"));
    expect(pageWritable("Plain")).toBe(true);
    expect(pageByName("Plain")).toBeDefined();
  });
  it("deletes by name with an explicit no-file expectation for an unloaded view", async () => {
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    const save = vi.spyOn(backend(), "pageSubmit");
    expect(pageByName("Elsewhere")).toBeUndefined();
    expect(await deletePage("Elsewhere", "page")).toBe(true);
    expect(remove).toHaveBeenCalledWith(host.session, "Elsewhere", "page", null);
    expect(save).not.toHaveBeenCalled();
  });

  it("deletes a conflicted page without first writing its draft over the disk copy", async () => {
    loadSingle({
      name: "Clash", kind: "page", title: "Clash", pre_block: null, id: "pages/Clash.md", rev: "r1",
      blocks: [{ id: "c1", raw: "base", collapsed: false, children: [] }],
    } as never);
    // The host took the draft, then the file changed on disk under it: a conflict
    // the user has left unresolved (the host keeps "my draft" unsaved).
    const admitted: Array<{ id: number; key: string }> = [];
    const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => { admitted.push({ id, key }); return null; });
    setRaw("c1", "my draft");
    void flushPage("Clash");
    await vi.waitFor(() => expect(admitted).toHaveLength(1));
    host.deliver({ key: admitted[0].key, answer: { id: admitted[0].id, version: 9, took: true, outcome: { kind: "applied" } },
      notice: { conflictReported: true },
      page: { version: 9, conflict: true, risk: false, disk: { kind: "file", rev: "external" }, text: { kind: "unchanged" } } });
    expect(isConflicted("Clash")).toBe(true);
    submit.mockClear();
    const remove = vi.spyOn(backend(), "pageDelete").mockResolvedValue("applied");
    expect(await deletePage("Clash", "page", "pages/Clash.md")).toBe(true);
    expect(submit).not.toHaveBeenCalled();
    expect(remove).toHaveBeenCalledWith(host.session, "Clash", "page", "pages/Clash.md");
    expect(pageByName("Clash")).toBeUndefined();
    expect(isDirty("Clash")).toBe(false);
  });
});
