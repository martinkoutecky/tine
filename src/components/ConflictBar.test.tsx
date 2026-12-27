import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { ConflictBar } from "./ConflictBar";
import { conflicts, isDirty, loadFeed, node, loadedPage, resetStore } from "../document";
import { backend } from "../interface/backend";
import { endEdit } from "../document/editorController";
import { current } from "../navigation";
import type { PageTarget } from "../navigation/leaf";
import { bindTestHost, mailPage } from "../document/host/wiring.test.support";
import { baseRevFor } from "../document/host/wiring";
import { conflictedInHost, openAsLoaded, openInHost, reportConflict } from "./hostConflict.test.support";
import { conflictReviewRequest } from "../liveConflicts";
import { ConflictOverview } from "./ConflictOverview";
import { pageToDto as loadedPageDto } from "../document/convert";
import { ConflictQueueBadge } from "../shell/Sidebar";
import type { PaneRouter } from "../navigation/router";

let host: HTMLDivElement;
let dispose: (() => void) | undefined;
beforeEach(() => { resetStore(); host = document.createElement("div"); document.body.append(host); });
afterEach(() => { dispose?.(); host.remove(); vi.restoreAllMocks(); });

it.each(["md", "org", "journal"] as const)("GH #875: host retirement removes every conflict surface for %s", async (format) => {
  const kind = format === "journal" ? "journal" : "page";
  const id = `${kind === "journal" ? "journals" : "pages"}/Live.${format === "org" ? "org" : "md"}`;
  loadFeed([{ id, name: "Live", title: "Live", kind, format: format === "org" ? "org" : "md", pre_block: null, rev: "r1",
    blocks: [{ id: "live-1", raw: "mine", collapsed: false, children: [] }] }]);
  vi.spyOn(backend(), "conflictInventory").mockResolvedValue({ sync_conflicts: [], vcs_markers: [], queue: [] });
  const test = await bindTestHost();
  openAsLoaded(test);
  await conflictedInHost(test, "Live");
  const router = { openPageTarget: vi.fn() } as unknown as PaneRouter;
  dispose = render(() => <><ConflictBar /><ConflictOverview router={router} /><ConflictQueueBadge /></>, host);
  await vi.waitFor(() => expect(host.querySelectorAll(".conflict-overview-row")).toHaveLength(1));
  expect(host.querySelector(".conflict-banner")).not.toBeNull();
  expect(host.querySelector(".conflict-queue-badge")).not.toBeNull();
  test.deliver({ key: id, answer: null, page: {
    version: 2, conflict: false, risk: true, disk: { kind: "file", rev: "identical" }, text: { kind: "unchanged" },
  } });
  await vi.waitFor(() => expect(conflicts()).toEqual([]));
  expect(host.querySelector(".conflict-banner")).toBeNull();
  expect(host.querySelector(".conflict-overview-row")).toBeNull();
  expect(host.querySelector(".conflict-queue-badge")).toBeNull();
  expect(node("live-1")?.raw).toBe("mine");
});

it("22a, GH #1090: a live-draft conflict routes to the in-page review and offers both ways out", async () => {
  loadFeed([{ id: "pages/Live.md", name: "Live", title: "Live", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "live-1", raw: "mine", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await conflictedInHost(test, "Live");
  const opened: PageTarget[] = [];
  vi.spyOn(current(), "openPageTarget").mockImplementation((t) => { opened.push(t); });
  dispose = render(() => <ConflictBar />, host);
  const buttons = [...host.querySelectorAll("button")];
  expect(buttons.map((button) => button.textContent?.trim())).toEqual(["Review", "Keep mine", "Use disk version"]);
  buttons[0].click();
  expect(opened).toEqual([{ name: "Live", pageKind: "page", path: "pages/Live.md" }]);
  // GH #858: opening the page already open is a no-op, so Review also asks
  // that page's resolver to come into view.
  expect(conflictReviewRequest()?.path).toBe("pages/Live.md");
});

it("22a: a pathless draft's conflict keeps both choices on the bar", async () => {
  loadFeed([{ name: "Nowhere", title: "Nowhere", kind: "page", pre_block: null, rev: null,
    blocks: [{ id: "nowhere-1", raw: "draft", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await conflictedInHost(test, "Nowhere", "pages/Nowhere.md");
  dispose = render(() => <ConflictBar />, host);
  expect([...host.querySelectorAll("button")].map((button) => button.textContent?.trim())).toEqual([
    "Keep mine", "Use disk version",
  ]);
});

it("GH #1090: a deleted file that comes back is reviewed, not still called deleted", async () => {
  loadFeed([{ id: "pages/Back.md", name: "Back", title: "Back", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "back-1", raw: "mine", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await openInHost("Back");
  reportConflict(test, "pages/Back.md", null);
  endEdit("blur");
  dispose = render(() => <ConflictBar />, host);
  const buttons = () => [...host.querySelectorAll("button")].map((button) => button.textContent?.trim());
  expect(buttons()).toEqual(["Keep mine", "Use disk version"]);
  reportConflict(test, "pages/Back.md", "returned");
  await vi.waitFor(() => expect(buttons()).toEqual(["Review", "Keep mine", "Use disk version"]));
  expect(host.textContent).not.toContain("deleted");
  expect(node("back-1")?.raw).toBe("mine");
});

it("GH #541: a conflict whose file was deleted on disk offers the whole-page choices, and Use disk version accepts the deletion", async () => {
  loadFeed([{ id: "pages/Gone.md", name: "Gone", title: "Gone", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "gone-1", raw: "mine", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await openInHost("Gone");
  reportConflict(test, "pages/Gone.md", null);
  endEdit("blur");
  const discard = vi.spyOn(backend(), "pageDiscard").mockImplementation(async (_session, id, key) => {
    queueMicrotask(() => test.deliver({ key, answer: { id, version: 3, took: true, outcome: { kind: "applied" } },
      page: mailPage(3, null) }));
    return null;
  });
  dispose = render(() => <ConflictBar />, host);
  const buttons = [...host.querySelectorAll("button")];
  // A review against "the file on disk now" has no file to open (the page
  // route fails on the missing path): both whole-page choices stay here.
  expect(buttons.map((button) => button.textContent?.trim())).toEqual(["Keep mine", "Use disk version"]);
  expect(host.textContent).toContain("has no file on disk");
  buttons[1].click();
  await vi.waitFor(() => expect(conflicts()).toEqual([]));
  expect(discard).toHaveBeenCalledOnce();
  // The page is what a missing file shows: no file, none of the dropped text,
  // nothing left to save (so nothing recreates the deleted file).
  const page = loadedPage("Gone");
  expect(baseRevFor("Gone")).toBeNull();
  expect(page?.roots.map((id) => node(id)?.raw)).not.toContain("mine");
  expect(isDirty("Gone")).toBe(false);
});

it("GH #541: Keep mine on a deleted file's conflict recreates it from the window's text, on the proved missing file", async () => {
  loadFeed([{ id: "pages/Gone.md", name: "Gone", title: "Gone", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "gone-1", raw: "mine", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await openInHost("Gone");
  reportConflict(test, "pages/Gone.md", null);
  endEdit("blur");
  const submit = vi.spyOn(backend(), "pageSubmit").mockImplementation(async (_session, id, key) => {
    queueMicrotask(() => test.deliver({ key, answer: { id, version: 3, took: true, outcome: { kind: "applied" } },
      page: { version: 3, conflict: false, risk: true, disk: { kind: "no-file" }, text: { kind: "unchanged" } } }));
    return null;
  });
  dispose = render(() => <ConflictBar />, host);
  [...host.querySelectorAll("button")].find((button) => button.textContent?.includes("Keep mine"))!.click();
  await vi.waitFor(() => expect(conflicts()).toEqual([]));
  expect(submit).toHaveBeenCalledOnce();
  const [, , key, dto, , resolve] = submit.mock.calls[0];
  expect([key, resolve]).toEqual(["pages/Gone.md", { kind: "no-file" }]);
  expect(dto.blocks.map((block) => block.raw)).toEqual(["mine"]);
});

it("names the words another program took out of a page, and puts them back or leaves them out", async () => {
  loadFeed([{ id: "pages/Live.md", name: "Live", title: "Live", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "live-1", raw: "older", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await openInHost("Live");
  const answered = vi.spyOn(backend(), "pageAnswerTaken").mockResolvedValue(null);
  dispose = render(() => <ConflictBar />, host);
  const says = (taken: string[]) => test.notice("pages/Live.md", { taken });
  for (const [at, putBack] of [[0, true], [1, false]] as const) {
    says(["just  typed\nhere", "and there"]);
    await vi.waitFor(() => expect(host.querySelector(".conflict-quiet .conflict-msg")?.textContent)
      .toBe("Another program took words you had just written out of “Live”: “just typed here” and in 1 more block"));
    expect(conflicts()).toEqual([]);
    const buttons = [...host.querySelectorAll<HTMLButtonElement>(".conflict-quiet button")];
    expect(buttons.map((button) => button.textContent)).toEqual(["Put back", "Leave out"]);
    buttons[at].click();
    await vi.waitFor(() => expect(answered.mock.calls.at(-1)?.slice(2)).toEqual(["pages/Live.md", putBack]));
    if (putBack) test.deliver({ key: "pages/Live.md", answer: { id: answered.mock.calls[0][1], version: 3, took: true, outcome: { kind: "applied" } },
      page: mailPage(3, { ...loadedPageDto("Live")!, blocks: [{ id: "live-1", raw: "older, typed", collapsed: false, children: [] }] }) });
    else says([]);
    await vi.waitFor(() => expect(host.querySelector(".conflict-quiet")).toBeNull());
    expect(node("live-1")?.raw).toBe("older, typed");
  }
});

it("a deleted page that could not be moved says so, not that the file changed, and offers no review", async () => {
  loadFeed([{ id: "pages/Gone.md", name: "Gone", title: "Gone", kind: "page", pre_block: null, rev: "r1",
    blocks: [{ id: "gone-1", raw: "new", collapsed: false, children: [] }] }]);
  const test = await bindTestHost();
  openAsLoaded(test);
  await openInHost("Gone");
  test.deliver({ key: "pages/Gone.md", answer: null, notice: { conflictReported: true },
    page: { version: 2, conflict: true, unremoved: true, risk: true, disk: { kind: "file", rev: "old" }, text: { kind: "unchanged" } } });
  endEdit("blur");
  dispose = render(() => <ConflictBar />, host);
  expect(host.textContent).toContain("couldn't be moved to the trash");
  expect(host.textContent).not.toContain("changed on disk");
  expect([...host.querySelectorAll("button")].map((button) => button.textContent?.trim())).toEqual(["Keep mine", "Use disk version"]);
});
