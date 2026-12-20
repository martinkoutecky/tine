import { afterEach, expect, it, vi } from "vitest";
import { renameRefusalMessage } from "./renameRefusal";
import { render, setActiveLocale } from "./i18n";
import { setToasts, toasts } from "./toasts";

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke, convertFileSrc: (path: string) => path }));
afterEach(async () => {
  setToasts([]);
  await setActiveLocale("en");
  vi.unstubAllGlobals();
  invoke.mockReset();
});

it.each([
  ["en", { kind: "pageWriteBusy" }, "Tine is still finishing another change to these pages, so the rename did not start. Try again in a moment."],
  ["zh-CN", { kind: "pageWriteBusy" }, "Tine 仍在完成对这些页面的另一项更改，因此重命名尚未开始。请稍后重试。"],
  ["en", { kind: "pageWriteUnsaved", page: "Draft" }, "“Draft” has changes Tine could not save. Save or discard them, then try the rename again."],
  ["zh-CN", { kind: "pageWriteUnsaved", page: "Draft" }, "“Draft”有 Tine 无法保存的更改。请先保存或放弃这些更改，再重试重命名。"],
] as const)("shows a localized rename notice in %s for %j", async (locale, reason, sentence) => {
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
  invoke.mockImplementation(async (command: string) => {
    if (command === "rename_offer") return { kind: "rename" };
    if (command === "rename_page") throw { refused: reason };
  });
  const { renameOrMergePage } = await import("./graph");
  await setActiveLocale(locale);
  await expect(renameOrMergePage("Old", "New")).resolves.toBe("cancelled");
  expect(toasts().map(({ text, kind, sticky }) => ({ text: render(text), kind, sticky }))).toEqual([
    { text: sentence, kind: "error", sticky: true },
  ]);
});

it.each([
  ["page header", "rename_offer", "Old", "New"],
  ["context menu", "rename_offer", "Old", "New"],
  ["All pages", "rename_offer", "Old", "New"],
  ["alias rename", "rename_offer", "Shortcut", "Quick"],
  ["Favorites", "rename_offer", "Old", "New"],
  ["namespace rename", "rename_page", "Old", "New"],
  ["confirmed name merge", "rename_page", "Old", "New"],
  ["file merge", "merge_pages", "pages/Old.md", "pages/New.md"],
  ["duplicate-file rename", "rename_file_to_page", "journals/stray.md", "Rescued"],
])("keeps typed refusals through the %s command boundary", async (_entry, command, from, to) => {
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
  const failure = { refused: { kind: "unindexed" as const, file: "pages/unreadable.md" } };
  invoke.mockRejectedValue(failure);
  const { backend } = await import("./interface/backend");
  const api = backend();
  const request = command === "rename_offer" ? api.renameOffer(from, to)
    : command === "rename_page" ? api.renamePage(from, to, "rename-page")
    : command === "rename_file_to_page" ? api.renameFileToPage(from, to, "rename-page")
    : api.mergePages(from, to, ["insert-blocks", "delete-page"]);
  const caught = await request.catch((error: unknown) => error);
  expect(caught).toBe(failure);
  expect(invoke.mock.calls.some(([called]) => called === command)).toBe(true);
  await setActiveLocale("zh-CN");
  const message = render(renameRefusalMessage(failure.refused));
  expect(message).toContain("无法安全读取 pages/unreadable.md");
  expect(message).not.toContain("[object Object]");
});

it("hands the window's unsent keys to the rename command unchanged", async () => {
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
  invoke.mockResolvedValue({ outcome: "renamed", touched: [], renamed: [] });
  const { backend } = await import("./interface/backend");
  await backend().renamePage("Old", "New", "rename-page", undefined, undefined, ["pages/a.md"], undefined, ["pages/a.md", "pages/b.md\u00002"]);
  const [command, args] = invoke.mock.calls.find(([called]) => called === "rename_page")!;
  expect(command).toBe("rename_page");
  expect(args).toMatchObject({ unsavedPaths: ["pages/a.md"], unsavedKeys: ["pages/a.md", "pages/b.md\u00002"] });
});
