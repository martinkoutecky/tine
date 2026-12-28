import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "../../interface/backend";
import { initParser } from "../../text/parse";
import { loadRoutedPage } from "../workingSet";
import * as toasts from "../../toasts";
import { unsettledPages } from "./wiring";
import { bindHost, conflicts, decideWithoutFile, isConflicted, loadedPage, node, pageEditable, readUnsavedReport, resetStore, resolveConflict, setRaw } from "../index";
import { bindTestHost, mailPage, submittedPages } from "./wiring.test.support";
import type { MailPage, PageDto as HostPageDto, PublishedWait, UnsavedPage } from "../../interface/ipc.gen";
import type { PageDto } from "../../types";

// The page host holds a text beside the file after a crash (or from a closed
// window). The window shows it as soon as the page loads and takes no key
// before that, so typing never takes the recovered text's place.

const dto = (name: string, raw: string) => ({ name, kind: "page", title: name, id: `pages/${name}.md`, rev: raw,
  pre_block: null, blocks: [{ id: `block-${name}`, raw, collapsed: false, children: [] }] }) as unknown as PageDto & HostPageDto & { id: string };
const held = (name: string, extra: Partial<UnsavedPage> = {}): UnsavedPage =>
  ({ key: `pages/${name}.md`, path: `pages/${name}.md`, version: 1, recovered: true, conflict: false, failing: false, page: null, ...extra });
const text = (name: string) => loadedPage(name)?.roots.map((id) => node(id)?.raw);

/** The host's answer to every Open: `text` at `version`, now or when `answer()` is called. */
async function hostHolding(page: Partial<MailPage> & { dto: PageDto; version: number }, late = false) {
  const delivery = await bindTestHost();
  const waiting: (() => void)[] = [];
  const { dto: body, version, ...extra } = page;
  const open = vi.spyOn(backend(), "pageOpen").mockImplementation(async (session, id, target) => {
    const path = target.path ?? `pages/${target.name}.md`;
    const send = () => delivery.deliver({ session, key: path, answer: { id, version, took: false, outcome: { kind: "applied" } },
      page: mailPage(version, body, { risk: true, ...extra }) });
    if (late) waiting.push(send); else setTimeout(send, 0);
    return { key: path, path, baselineEntry: false };
  });
  return { delivery, open, answer: () => { for (const send of waiting.splice(0)) send(); } };
}

beforeAll(() => initParser());
beforeEach(() => { resetStore(); });
afterEach(() => { resetStore(); vi.restoreAllMocks(); });

describe("text the host holds beside a file when the window opens", () => {
  it("is in the page as soon as it loads, and a key pressed before that changes nothing", async () => {
    const host = await hostHolding({ dto: dto("P", "recovered"), version: 7 }, true);
    const submit = vi.spyOn(backend(), "pageSubmit");
    await bindHost({ held: [held("P")] });
    loadRoutedPage(dto("P", "on disk"));
    expect(pageEditable("P")).toBe(false);
    const block = loadedPage("P")!.roots[0];
    setRaw(block, "typed too early");
    expect(text("P")).toEqual(["on disk"]);
    await vi.waitFor(() => expect(host.open).toHaveBeenCalledOnce());
    await Promise.resolve();
    host.answer();
    await vi.waitFor(() => expect(pageEditable("P")).toBe(true));
    expect(text("P")).toEqual(["recovered"]);
    // The next key goes into the recovered text, on the version that holds it.
    setRaw(loadedPage("P")!.roots[0], "recovered and typed");
    await vi.waitFor(() => { host.answer(); expect(submit).toHaveBeenCalledOnce(); });
    expect(submittedPages(submit, "P")[0].blocks[0].raw).toBe("recovered and typed");
    expect(submit.mock.calls[0][4]).toBe(7);
  });

  it("stays in the page while its file still has the old text, however often the page is opened", async () => {
    const host = await hostHolding({ dto: dto("P", "recovered"), version: 7 });
    const saved = Promise.withResolvers<PublishedWait>();
    const wait = vi.spyOn(backend(), "pageWait").mockReturnValue(saved.promise);
    const close = vi.spyOn(backend(), "pageClose");
    await bindHost({ held: [held("P")] });
    loadRoutedPage(dto("P", "on disk"));
    await vi.waitFor(() => expect(text("P")).toEqual(["recovered"]));
    await vi.waitFor(() => expect(wait.mock.calls[0]?.[1]).toEqual([{ key: "pages/P.md", version: 7 }]));
    loadRoutedPage(dto("P", "on disk"));
    expect(text("P")).toEqual(["recovered"]);
    expect(unsettledPages()).toEqual(["P"]);
    // Saved: the window lets the page go.
    expect(close).not.toHaveBeenCalled();
    saved.resolve([{ key: "pages/P.md", version: 7, path: "pages/P.md", rev: "recovered" }]);
    await vi.waitFor(() => expect(close).toHaveBeenCalledOnce());
    expect(host.open).toHaveBeenCalledOnce();
  });

  it("is asked for again when the host could not give it, and the page waits", async () => {
    vi.useFakeTimers();
    try {
      const host = await hostHolding({ dto: dto("P", "recovered"), version: 7 });
      const answered = host.open.getMockImplementation()!;
      host.open.mockResolvedValueOnce({ reason: "failed", message: "busy" });
      await bindHost({ held: [held("P")] });
      loadRoutedPage(dto("P", "on disk"));
      await vi.advanceTimersByTimeAsync(500);
      expect(pageEditable("P")).toBe(false);
      host.open.mockImplementation(answered);
      await vi.advanceTimersByTimeAsync(1500);
      expect(pageEditable("P")).toBe(true);
      expect(text("P")).toEqual(["recovered"]);
    } finally { vi.useRealTimers(); }
  });

  it("costs a page without such a text nothing", async () => {
    const host = await hostHolding({ dto: dto("P", "recovered"), version: 7 });
    await bindHost({ held: [held("P")] });
    loadRoutedPage(dto("Q", "on disk"));
    expect(pageEditable("Q")).toBe(true);
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(host.open).not.toHaveBeenCalled();
  });

  it("is shown under a page opened by name when there is no file", async () => {
    const host = await hostHolding({ dto: dto("New", "first text"), version: 3, conflict: true, disk: { kind: "no-file" } });
    await bindHost({ held: [held("New", { conflict: true, page: dto("New", "first text") })] });
    loadRoutedPage({ name: "New", kind: "page", title: "New", pre_block: null, blocks: [] });
    expect(pageEditable("New")).toBe(false);
    await vi.waitFor(() => expect(text("New")).toEqual(["first text"]));
    expect(host.open.mock.calls[0][2].path).toBe("pages/New.md");
    expect(isConflicted("New")).toBe(true);
  });

  it("is asked for by a page without a file while the list knows only a file, which may be deleted since", async () => {
    const host = await hostHolding({ dto: dto("New", "first text"), version: 3, conflict: true, disk: { kind: "no-file" } });
    await bindHost({ held: [held("New", { conflict: true })] });
    loadRoutedPage({ name: "New", kind: "page", title: "New", pre_block: null, blocks: [] });
    expect(pageEditable("New")).toBe(false);
    await vi.waitFor(() => expect(text("New")).toEqual(["first text"]));
    expect(pageEditable("New")).toBe(true);
    expect(host.open).toHaveBeenCalledOnce();
  });

  it.each(["has none", "opens no page of that name"])("holds up a new page only until the host says it %s", async (answer) => {
    const { delivery, open } = await hostHolding({ dto: dto("P", "recovered"), version: 7 });
    open.mockImplementation(async (session, id) => {
      if (answer !== "has none") return { reason: "invalid-target", message: "no such page" };
      const key = "pages/Other.md";
      setTimeout(() => delivery.deliver({ session, key, answer: { id, version: 0, took: false, outcome: { kind: "applied" } },
        page: { version: 0, conflict: false, risk: false, disk: { kind: "no-file" }, text: { kind: "no-file" } } }), 0);
      return { key, path: key, baselineEntry: false };
    });
    await bindHost({ held: [held("P")] });
    loadRoutedPage({ name: "Other", kind: "page", title: "Other", pre_block: null, blocks: [] });
    expect(pageEditable("Other")).toBe(false);
    await vi.waitFor(() => expect(pageEditable("Other")).toBe(true), { timeout: 500 });
    expect(open).toHaveBeenCalledOnce();
    // The held text still waits for its own page.
    loadRoutedPage(dto("P", "on disk"));
    expect(pageEditable("P")).toBe(false);
  });
});

describe("the text of a page without a file", () => {
  const page = () => held("New", { conflict: true, page: dto("New", "first text") });

  it("waits in Unsaved changes under its page's name", async () => {
    await hostHolding({ dto: dto("New", "first text"), version: 3 });
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([page()]);
    expect((await readUnsavedReport()).entries).toEqual([
      expect.objectContaining({ name: "New", state: "NoFile", path: "pages/New.md", page: expect.objectContaining({ name: "New" }) })]);
  });

  it.each([true, false])("gets the answer for the file and the text the list showed (keep: %s)", async (keep) => {
    const { delivery, open } = await hostHolding({ dto: dto("New", "first text"), version: 3 });
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ ...page(), version: 3 }]);
    const discard = vi.spyOn(backend(), "pageDiscard").mockImplementation(async (session, id, key) => {
      setTimeout(() => delivery.deliver({ session, key, answer: { id, version: 4, took: keep, outcome: { kind: "applied" } }, page: null }), 0);
      return null;
    });
    await decideWithoutFile((await readUnsavedReport()).entries[0], keep);
    expect(discard.mock.calls.map((call) => call.slice(2))).toEqual([["pages/New.md", 3, keep]]);
    expect(open).not.toHaveBeenCalled();
  });

  it("is another text once more was typed on the open page", async () => {
    const host = await hostHolding({ dto: dto("New", "first text"), version: 3, conflict: true, disk: { kind: "no-file" } });
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([{ ...page(), version: 3 }]);
    const order: string[] = [];
    vi.spyOn(backend(), "pageSubmit").mockImplementation(async (session, id, key, sent) => {
      order.push(`typed: ${sent.blocks[0].raw}`);
      setTimeout(() => host.delivery.deliver({ session, key, answer: { id, version: 4, took: true, outcome: { kind: "applied" } },
        page: mailPage(4, null, { conflict: true, risk: true, disk: { kind: "no-file" }, text: { kind: "unchanged" } }) }), 0);
      return null;
    });
    vi.spyOn(backend(), "pageDiscard").mockImplementation(async (session, id, key, version) => {
      order.push(`answer for ${version}`);
      setTimeout(() => host.delivery.deliver({ session, key, answer: { id, version: 4, took: false, outcome: { kind: "refused", reason: "stale" } }, page: null }), 0);
      return null;
    });
    await bindHost({ held: [held("New", { conflict: true, page: dto("New", "first text") })] });
    loadRoutedPage({ name: "New", kind: "page", title: "New", pre_block: null, blocks: [] });
    await vi.waitFor(() => expect(text("New")).toEqual(["first text"]));
    const [entry] = (await readUnsavedReport()).entries;
    setRaw(loadedPage("New")!.roots[0], "first text and more");
    await decideWithoutFile(entry, false);
    expect(order).toEqual(["typed: first text and more", "answer for 3"]);
    expect(text("New")).toEqual(["first text and more"]);
  });
});

describe("an answer the host refuses after the click", () => {
  it.each([["read-failed", true], ["read-failed", false], ["stale", true], ["stale", false]] as const)("is said once: %s (page open: %s)", async (reason, open) => {
    const host = await hostHolding({ dto: dto("New", "first text"), version: 3, conflict: true, disk: { kind: "no-file" } });
    const entry = held("New", { conflict: true, version: 3, page: dto("New", "first text") });
    vi.spyOn(backend(), "pageUnsaved").mockResolvedValue([entry]);
    vi.spyOn(backend(), "pageDiscard").mockImplementation(async (session, id, key) => {
      setTimeout(() => host.delivery.deliver({ session, key, answer: { id, version: 3, took: false, outcome: { kind: "refused", reason } },
        page: mailPage(3, null, { conflict: true, risk: true, disk: { kind: "no-file" }, text: { kind: "unchanged" } }) }), 0);
      return null;
    });
    await bindHost({ held: [entry] });
    if (open) {
      loadRoutedPage({ name: "New", kind: "page", title: "New", pre_block: null, blocks: [] });
      await vi.waitFor(() => expect(text("New")).toEqual(["first text"]));
    }
    const said = vi.spyOn(toasts, "pushToast");
    await decideWithoutFile((await readUnsavedReport()).entries[0], true);
    expect(said).toHaveBeenCalledOnce();
    if (open) expect(text("New")).toEqual(["first text"]);
  });
});

it("Use disk decides nothing once the host holds another text: that text stays, and the question comes again", async () => {
  const { delivery } = await hostHolding({ dto: dto("P", "mine"), version: 7, conflict: true, disk: { kind: "file", rev: "theirs" } });
  await bindHost({ held: [held("P", { conflict: true })] });
  loadRoutedPage(dto("P", "theirs"));
  await vi.waitFor(() => expect(text("P")).toEqual(["mine"]));
  // Another text arrives in the host before the answer does.
  const discard = vi.spyOn(backend(), "pageDiscard").mockImplementation(async (session, id, key) => {
    setTimeout(() => delivery.deliver({ session, key, answer: { id, version: 8, took: false, outcome: { kind: "refused", reason: "stale" } },
      page: mailPage(8, dto("P", "mine and more"), { conflict: true, risk: true, disk: { kind: "file", rev: "theirs" } }),
      notice: { conflictReported: true } }), 0);
    return null;
  });
  expect(await resolveConflict("P", "disk")).toBe(false);
  expect(discard.mock.calls[0][3]).toBe(7);
  expect(text("P")).toEqual(["mine and more"]);
  expect(conflicts()).toEqual(["P"]);
});
