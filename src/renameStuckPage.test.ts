// GH #535 (master 861cfb435d89): one page whose save is refused on EVERY
// attempt used to block every rename, because the rename needed the whole
// graph saved before it reset the whole working set. It now blocks only a
// rename that would change that page, and every page the rename did not touch
// keeps its state, unsaved edits included.
import { blockNow, pageNow } from "./tests/shownNow.test.support";
import { fromRow } from "./names";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { initParser } from "./text/parse";
import { backend } from "./interface/backend";
import { renameOrMergePage, renameOutcomeMessage } from "./graph";
import { render, renderEnglish, setActiveLocale } from "./i18n";
import { renameRefusalMessage } from "./renameRefusal";
import { doc, setDoc } from "./document/model";
import { resetStore } from "./document";
import { activatePageInstance } from "./document/instance";
import { hostBlocksReload } from "./document/host/wiring";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { setRaw } from "./document/edits/blocks";
import { undo } from "./document/history";
import type { PageDto, PageRead } from "./types";

beforeAll(() => initParser());

afterEach(async () => {
  vi.restoreAllMocks();
  resetStore();
  await setActiveLocale("en");
});

const node = (id: string, raw: string, page: string) =>
  ({ id, raw, collapsed: false, parent: null, page, children: [] as string[], ...blockNow() });
const page = (name: string, root: string) =>
  ({ name, id: `pages/${name}.md`, kind: "page" as const, title: name, preBlock: null, roots: [root], format: "md" as const, readOnly: false, guide: false, ...pageNow() });

it.each([
  [{ kind: "pageWriteBusy", scope: "graph" }, "Tine هنوز در حال تکمیل تغییر دیگری در گراف است، بنابراین تغییر نام آغاز نشد. کمی بعد دوباره امتحان کنید."],
  [{ kind: "pageWriteBusy" }, "Tine هنوز در حال تکمیل تغییر دیگری در این صفحه‌ها است، بنابراین تغییر نام آغاز نشد. کمی بعد دوباره امتحان کنید."],
  [{ kind: "pageWriteUnsaved", page: "Draft" }, "«Draft» تغییراتی دارد که Tine نتوانست ذخیره کند. آن‌ها را ذخیره یا کنار بگذارید، سپس دوباره برای تغییر نام تلاش کنید."],
  [{ kind: "pageWriteUnsaved", page: "Draft", mention: "Old" }, "«Draft» تغییراتی دارد که Tine نتوانست ذخیره کند، و این تغییرات به «Old» اشاره دارند. آن‌ها را ذخیره یا کنار بگذارید، سپس دوباره برای تغییر نام تلاش کنید."],
] as const)("formats a shared rename notice in Persian (%j)", async (reason, words) => {
  await setActiveLocale("fa");
  expect(render(renameRefusalMessage(reason)).replace(/[\u2068\u2069]/g, "")).toBe(words);
});

function graph(otherText: string) {
  setDoc({
    byId: {
      old: node("old", "Body", "Old"),
      other: node("other", otherText, "Other"),
      ref: node("ref", "see [[Old]]", "Referrer"),
    },
    pages: [page("Old", "old"), page("Other", "other"), page("Referrer", "ref")],
    feed: ["Old"],
    loaded: true,
  });
  for (const name of ["Old", "Other", "Referrer"]) activatePageInstance(name);
}

/** Bind the window over a disk where `stuck`'s file refuses every save
 *  attempt: an I/O refusal (the write throws), or a conflict (the file's
 *  revision moves under every read, so each submit is stale). Returns the
 *  submit spy and the paths actually written. */
async function stuckDisk(stuck: string, family: "io:PermissionDenied" | "conflict") {
  let moved = 0;
  const written: string[] = [];
  const spies = installDiskHost(await bindTestHost(), {
    read: (key, name) => ({ id: key, name, kind: "page", title: name, pre_block: null, blocks: [],
      rev: key === `pages/${stuck}.md` && family === "conflict" ? `moved-${++moved}` : "r1" }) as PageDto,
    write: (key) => {
      if (key === `pages/${stuck}.md` && family === "io:PermissionDenied") throw new Error(family);
      written.push(key);
      return "r2";
    },
  });
  return { save: spies.submit, written };
}

const cases = [
  ["unrelated page refused on every save", "io:PermissionDenied"],
  ["unrelated page conflicted on every save", "conflict"],
  ["stuck page mentions the old name", "io:PermissionDenied"],
  ["renamed page itself stuck", "io:PermissionDenied"],
] as const;

it.each(cases)("a stuck page blocks a rename only when the rename would touch it: %s", async (label, family) => {
  const mentions = label === "stuck page mentions the old name";
  const itself = label === "renamed page itself stuck";
  graph("Other");
  const { save, written } = await stuckDisk(itself ? "Old" : "Other", family);
  vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
  // The desktop host answers whether a rename would change a text (the browser
  // mock refuses it, ADR 0081): here, a text that links the old name.
  vi.spyOn(backend(), "renameWouldChange").mockImplementation(async (_from, _to, texts) =>
    texts.map((text) => /\[\[old\]\]/i.test(text.raw)));
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({
    home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed",
    touched: [{ path: "pages/Old.md", moved: true }, { path: "pages/Referrer.md", moved: false }],
    renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }],
  });
  const rewritten: PageRead = {
    id: "pages/Referrer.md", name: "Referrer", kind: "page", title: "Referrer", pre_block: null, rev: "r2",
    blocks: [{ id: "ref2", raw: "see [[New]]", collapsed: false, children: [] }],
  } as PageRead;
  vi.spyOn(backend(), "getPageByPath").mockResolvedValue(rewritten);
  // A real edit, refused on every save attempt.
  setRaw(itself ? "old" : "other", mentions ? "draft about [[old]]" : "Other draft", { timetracking: false });

  const outcome = await renameOrMergePage("Old", "New", fromRow({ name: "Old", pageKind: "page", path: "pages/Old.md" }));

  expect(save).toHaveBeenCalled();
  expect(written).toEqual([]);
  if (itself || mentions) {
    expect(rename).not.toHaveBeenCalled();
    const blocker = itself ? "Old" : "Other";
    expect(outcome).toEqual({ unsaved: blocker, mentions });
    const notice = renameOutcomeMessage(outcome, "Old", "New")!;
    const message = renderEnglish(notice);
    expect(message).toContain(`“${blocker}”`);
    if (mentions) {
      expect(message).toBe("“Other” has changes Tine could not save, and they mention “Old”. Save or discard them, then try the rename again.");
      await setActiveLocale("zh-CN");
      expect(render(notice)).toBe("“Other”有 Tine 无法保存的更改，且其中引用了“Old”。请先保存或放弃这些更改，再重试重命名。");
    } else {
      expect(message).toBe(`“${blocker}” has changes Tine could not save. Save or discard them, then try the rename again.`);
    }
    expect(doc.byId[itself ? "old" : "other"].raw).toBe(mentions ? "draft about [[old]]" : "Other draft");
    return;
  }
  expect(outcome).toBe("renamed");
  // The stuck page's file is handed to the backend, which refuses to rewrite it.
  expect(rename).toHaveBeenCalledWith("Old", "New", "rename-page", "pages/Old.md", undefined, ["pages/Other.md"], undefined, ["pages/Other.md"]);
  // Still stuck, and its unsaved text and undo survive the rename's refresh.
  expect(hostBlocksReload("Other")).toBe(true);
  expect(doc.byId.other.raw).toBe("Other draft");
  // The moved page leaves under its old name; the rewritten one is reloaded.
  expect(doc.pages.some((loaded) => loaded.name === "Old")).toBe(false);
  expect(doc.pages.find((loaded) => loaded.name === "Referrer")?.roots.map((id) => doc.byId[id].raw)).toEqual(["see [[New]]"]);
  if (family !== "conflict") {
    undo();
    expect(doc.byId.other.raw).toBe("Other");
  }
});

it("a rename with every page saved sends no unsaved paths and keeps untouched pages", async () => {
  graph("Other");
  vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: "pages/Old.md" }], touched: [{ path: "pages/Old.md", moved: true }] });
  const other = doc.byId.other;
  expect(await renameOrMergePage("Old", "New")).toBe("renamed");
  expect(rename).toHaveBeenCalledWith("Old", "New", "rename-page", undefined, undefined, [], undefined, []);
  // Same object: the untouched page was not reloaded or rebuilt.
  expect(doc.byId.other).toBe(other);
  expect(doc.pages.map((loaded) => loaded.name).sort()).toEqual(["Other", "Referrer"]);
});

it("a rewritten page that cannot be re-read leaves the working set instead of staying stale", async () => {
  graph("Other");
  vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
  vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: null }], touched: [{ path: "pages/Referrer.md", moved: false }] });
  vi.spyOn(backend(), "getPageByPath").mockRejectedValue(new Error("io:NotFound"));
  expect(await renameOrMergePage("Old", "New")).toBe("renamed");
  expect(doc.pages.some((loaded) => loaded.name === "Referrer")).toBe(false);
  expect(doc.byId.other.raw).toBe("Other");
});

// G3 finding 1 (og 12b follow-up): the stuck-page check asks the question the
// backend rename answers: does this text hold a reference the rename rewrites?
// Conceptual model step 2 (batch 6): it asks the rename itself
// (`renameWouldChange`, the `rename_would_change` command), so no frontend
// walker can disagree with the rewrite. The reference cases this test used to
// pin on a frontend walker are pinned on that answer in Rust
// (`crates/tine-ops/tests/rename_would_change.rs`); here, the
// window sends the stuck page's texts as it holds them and follows the answer.
it.each([true, false])("a stuck page blocks a rename exactly when the rename would rewrite its text (answer %s)", async (changes) => {
  graph("Other");
  await stuckDisk("Other", "io:PermissionDenied");
  vi.spyOn(backend(), "renameOffer").mockResolvedValue({ kind: "rename" });
  const rename = vi.spyOn(backend(), "renamePage").mockResolvedValue({ home_page: null, skipped_conflicted_referrers: [], site_exceptions: [], outcome: "renamed", renamed: [{ from: "Old", to: "New", path: null }], touched: [] });
  const asked = vi.spyOn(backend(), "renameWouldChange").mockResolvedValue([false, changes]);
  setDoc("pages", doc.pages.findIndex((loaded) => loaded.name === "Other"), "preBlock", "title:: Other");
  setRaw("other", "draft about [[old]]", { timetracking: false });

  const outcome = await renameOrMergePage("Old", "New");

  expect(asked).toHaveBeenCalledWith("Old", "New", [
    { raw: "title:: Other", org: false, preBlock: true },
    { raw: "draft about [[old]]", org: false, preBlock: false },
  ]);
  if (changes) {
    expect(outcome).toEqual({ unsaved: "Other", mentions: true });
    expect(rename).not.toHaveBeenCalled();
  } else {
    expect(outcome).toBe("renamed");
    expect(rename).toHaveBeenCalledWith("Old", "New", "rename-page", undefined, undefined, ["pages/Other.md"], undefined, ["pages/Other.md"]);
  }
  expect(doc.byId.other.raw).toBe("draft about [[old]]");
});
