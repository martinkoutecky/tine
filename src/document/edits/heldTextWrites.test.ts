import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../../interface/backend";
import { installDiskHost } from "../../diskHost.test.support";
import { renameHelperRequest } from "../../renameHelperDialogs";
import { moveDayNotes } from "../../renameHelpers";
import { initParser } from "../../text/parse";
import type { DayMoveOffer, PageDto, PageRead } from "../../types";
import { bindTestHost } from "../host/wiring.test.support";
import { bindHost, ensurePagePropertyOnKeyPage, flushAll, loadRoutedPage, resetStore } from "../index";
import { appendQueryBlock, appendToJournalDay, captureToPage } from "./capture";

// The page host still holds a text of page Kept, which nobody has opened. A
// write that makes a page without a file and writes to it at once is not held
// up by that: it waits for the host's answer about its own page, and lands.

const DAY = "Nov 18th, 2026", DAY_FILE = "journals/2026_11_18.md";
let files: Map<string, PageDto>;
let extension = "md";
let open: ReturnType<typeof installDiskHost>["open"];

beforeAll(() => initParser());
beforeEach(async () => {
  resetStore();
  files = new Map();
  extension = "md";
  let n = 0;
  const host = await bindTestHost();
  let session = host.session; // bindHost below starts another
  open = installDiskHost({ ...host, deliver: (mail) => host.deliver({ session, ...mail }) }, {
    read: (key) => files.get(key) ?? null,
    write: (key, dto) => { const rev = `w${++n}`; files.set(key, { ...structuredClone(dto), rev }); return rev; },
  }).open;
  // The host is slower than anything the window does in between.
  const answer = open.getMockImplementation()!;
  open.mockImplementation(async (...args) => { session = args[0]; await new Promise((resolve) => setTimeout(resolve, 20)); return answer(...args); });
  const find = (name: string) => [...files].find(([, page]) => page.name === name);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name) => {
    const found = find(name);
    return found ? { ...structuredClone(found[1]), id: found[0] } as PageRead : null;
  });
  vi.spyOn(backend(), "resolvePage").mockImplementation(async (name) => {
    const found = find(name);
    return found ? { kind: "existing", id: found[0], others: [] } : { kind: "absent", id: `pages/${name}.${extension}` };
  });
  await bindHost({ held: [{ key: "pages/Kept.md", path: "pages/Kept.md", version: 1, recovered: true, conflict: false, failing: false, page: null }] });
});
afterEach(() => { vi.restoreAllMocks(); resetStore(); });

const text = (path: string) => files.get(path) && [files.get(path)!.pre_block ?? "", ...files.get(path)!.blocks.map((block) => block.raw)].join("\n").trim();

it("a quick capture to a new page is written", async () => {
  expect(await captureToPage("New", "- captured")).toBe(true);
  expect(text("pages/New.md")).toBe("captured");
});

it("a quick capture to a new page of an Org graph is written, though the host's answer replaces the page loaded for it", async () => {
  extension = "org";
  expect(await captureToPage("New", "- captured")).toBe(true);
  expect(text("pages/New.org")).toBe("captured");
  expect(open.mock.calls.filter(([, , page]) => page.name === "New").length).toBeLessThanOrEqual(2);
});

it("a shared text addressed by a day's name is written", async () => {
  expect(await appendToJournalDay("Some day", "- shared", async () => true)).toBe(true);
  expect(text("pages/Some day.md")).toBe("shared");
});

it("a shared query is added to a page without a file", async () => {
  expect(await appendQueryBlock("Exports", "{{tine-query @page}}", [["tine.export", "a-site"]])).toBe(true);
  expect(text("pages/Exports.md")).toContain("{{tine-query @page}}");
});

it("the type of a property without a page is saved", async () => {
  await ensurePagePropertyOnKeyPage("cost", "tine.type", "number");
  expect(await flushAll()).toBe(true);
  expect(text("pages/cost.md")).toBe("tine.type:: number");
});

it("a type the page cannot take now is refused, not passed over", async () => {
  open.mockResolvedValue({ reason: "failed", message: "busy" });
  await expect(ensurePagePropertyOnKeyPage("cost", "tine.type", "number")).rejects.toThrow("does not take the type now");
  expect(files.size).toBe(0);
});

it("a day's notes move to a new page", async () => {
  const day: PageDto & { id: string } = { name: DAY, title: DAY, kind: "journal", id: DAY_FILE, rev: "r0", format: "md", pre_block: null,
    blocks: [{ id: "note", raw: "day note", collapsed: false, children: [] }] };
  files.set(DAY_FILE, day);
  expect(loadRoutedPage(day)).toBeNull();
  const offer: DayMoveOffer = { kind: "dayMove", reason: { kind: "day", name: DAY }, message: "", day: { name: DAY, path: DAY_FILE, journal: true, aliases: [] },
    name: "Trip", journal: false, into: null, path: "pages/Trip.md", references: [], referenceCount: 0, release: null, retargeted: null };
  const moved = moveDayNotes(DAY, offer);
  await vi.waitFor(() => expect(renameHelperRequest()).not.toBeNull());
  (renameHelperRequest()!.finish as (answer: true) => void)(true);
  expect(await moved).toEqual({ moved: "Trip", kind: "page", path: "pages/Trip.md" });
  expect(text("pages/Trip.md")).toBe("day note");
  expect(text(DAY_FILE)).toBe("Moved to [[Trip]]");
});
