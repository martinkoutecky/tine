import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";
import { QuickShareAll } from "./QuickShareAll";
import { invalidateBinding } from "../../binding";
import * as documentLayer from "../../document";
import * as commentChoices from "../../comments/exportComments";
import * as definitions from "../../quickShare/definitions";
import type { QuickSharePrepared } from "../../quickShare/commands";
vi.mock("../../sheet/exportSheets", () => ({ exportSheets: vi.fn(async () => []) }));

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); vi.restoreAllMocks(); document.body.replaceChildren(); });
const tick = () => new Promise(resolve => setTimeout(resolve, 0));
function prepared(id: string): QuickSharePrepared {
  return { prepareId: id, shareId: id, preview: { title: id, pages: [], leftOut: [], payloadBytes: 1, envelopeBytes: 1,
    includeComments: true, configSettingsOmitted: false },
    membership: { added: [`${id} new page`], removed: ["old page"], currentSnapshotAt: "2026-10-25T12:00:00Z" } };
}
function mount() {
  vi.spyOn(backend(), "quickShareList").mockResolvedValue({ connectionTestAvailable: false, error: null, account: { login: "octo", accountId: 7 },
    shares: ["first", "second", "bad"].map(id => ({ shareId: id, state: "live", login: "octo", gistId: id,
      title: id, pages: 1, createdAt: "today", accountMatches: true })) });
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({ query: {} } as never);
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: { anchor: "block", exceeded: false, groups: [{ page: "Project", kind: "page",
    blocks: ["first", "second", "bad", "no-key"].map(id => ({ id, raw: "{{tine-query @page}}", collapsed: false, children: [],
      properties: [["tine.share", `octo/${id}`]] })) }] } } as never);
  const prepare = vi.spyOn(backend(), "quickSharePrepare").mockImplementation(async (_request, id) => {
    if (id === "bad") throw { kind: "notFound" };
    return prepared(id!);
  });
  const discard = vi.spyOn(backend(), "quickShareDiscard").mockResolvedValue();
  const upload = vi.spyOn(backend(), "quickShareCreate");
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(() => <QuickShareAll />, root);
  return { root, prepare, upload, discard };
}
it("previews every share and skip reason without uploading; a failed update does not stop the next", async () => {
  const { root, prepare, upload } = mount();
  let reject!: (error: unknown) => void;
  upload.mockImplementationOnce(() => new Promise((_resolve, failure) => { reject = failure; }))
    .mockResolvedValueOnce({ shareId: "second", gistId: "second", login: "octo", copied: true });
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull());
  root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  expect(prepare).toHaveBeenCalledTimes(3);
  expect(document.body.textContent).toContain("+1 new / −1 gone");
  expect(document.body.textContent).toContain("first new page");
  expect(document.body.textContent).toContain("no-key");
  expect(document.body.textContent).toContain("key");
  expect(document.body.textContent).toContain("GitHub has no such share");
  expect(upload).not.toHaveBeenCalled();
  document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.click();
  await vi.waitFor(() => expect(upload).toHaveBeenCalledTimes(1));
  await tick(); expect(upload).toHaveBeenCalledTimes(1);
  reject({ kind: "maybeUpdated" });
  await vi.waitFor(() => expect(upload).toHaveBeenCalledTimes(2));
  await vi.waitFor(() => expect(document.body.textContent).toContain("Re-shared. The same link"));
  expect(document.body.textContent).toContain("The update may have finished");
  expect(upload.mock.calls.map(args => args[0])).toEqual(["first", "second"]);
  expect(document.querySelector(".quick-share-all-confirm")).toBeNull();
});
it("closing the preview discards every unconsumed payload", async () => {
  const { root, discard, upload } = mount();
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull()); root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  document.querySelector<HTMLButtonElement>(".quick-share-all-close")!.click();
  await vi.waitFor(() => expect(discard).toHaveBeenCalledTimes(2));
  expect(upload).not.toHaveBeenCalled();
});

it("a batch records a new pending definition before uploading a generation-1 re-share", async () => {
  const { root, prepare, upload } = mount();
  prepare.mockResolvedValueOnce({ ...prepared("first"), shareId: "new-record" });
  const mark = vi.spyOn(definitions, "markSharePending").mockResolvedValue("Exports");
  const finish = vi.spyOn(definitions, "finishSharePending").mockResolvedValue(["Exports"]);
  upload.mockResolvedValue({ shareId: "new-record", gistId: "new-gist", login: "octo", copied: true });
  root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  expect(document.body.textContent).toContain("Re-sharing creates a new link.");
  expect(upload).not.toHaveBeenCalled();
  document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.click();
  await vi.waitFor(() => expect(finish).toHaveBeenCalledWith("new-record", "octo/new-gist", expect.any(Function), ["Exports"]));
  expect(mark).toHaveBeenCalledWith(expect.objectContaining({ macro: "{{tine-query @page}}" }), "new-record", expect.any(Function));
  expect(mark.mock.invocationCallOrder[0]).toBeLessThan(upload.mock.invocationCallOrder[0]);
});
it("shows mixed saved choices and reviews fresh payloads for either explicit comments choice", async () => {
  const { root, prepare, discard, upload } = mount();
  prepare.mockImplementation(async (request, id) => {
    if (id === "bad") throw { kind: "notFound" };
    const result = prepared(id!);
    result.preview.includeComments = request.includeComments ?? id !== "first";
    return result;
  });
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull());
  root.querySelector("button")!.click();
  const checkbox = () => [...document.querySelectorAll("label")].find(label => label.textContent?.includes("Include comments"))!
    .querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  expect(checkbox().indeterminate).toBe(true);
  expect(prepare.mock.calls.every(([request]) => request.includeComments === undefined)).toBe(true);
  for (const includeComments of [true, false]) {
    checkbox().click();
    await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
    expect(checkbox().checked).toBe(includeComments);
    expect(checkbox().indeterminate).toBe(false);
    expect(prepare.mock.calls.slice(-3).every(([request]) => request.includeComments === includeComments)).toBe(true);
  }
  expect(discard).toHaveBeenCalledTimes(4);
  expect(upload).not.toHaveBeenCalled();
});
it("saves completed choices together once per definition page after the outputs finish", async () => {
  const { root, upload } = mount();
  vi.spyOn(documentLayer, "loadedPage").mockReturnValue({ kind: "page" } as never);
  const stage = vi.spyOn(commentChoices, "stageExportComments").mockReturnValue("Project");
  const flush = vi.spyOn(documentLayer, "flushPage").mockResolvedValue(true);
  let finish!: (value: never) => void;
  upload.mockResolvedValueOnce({} as never).mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull());
  root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  [...document.querySelectorAll("label")].find(label => label.textContent?.includes("Include comments"))!
    .querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.click();
  await vi.waitFor(() => expect(upload).toHaveBeenCalledTimes(2));
  expect(stage).not.toHaveBeenCalled();
  expect(flush).not.toHaveBeenCalled();
  finish({} as never);
  await vi.waitFor(() => expect(flush).toHaveBeenCalledExactlyOnceWith("Project"));
  expect(stage.mock.calls.map(([id, include]) => [id, include])).toEqual([["first", false], ["second", false]]);
});
it.each([[true, "page"], [false, "page"], [true, "block"], [false, "block"]] as const)("previews folders alongside shares without writing (sharing enabled: %s, anchor: %s)", async (enabled, anchor) => {
  const { root, upload } = mount();
  if (!enabled) vi.mocked(backend().quickShareList).mockRejectedValue({ kind: "disabled" });
  const run = vi.mocked(backend().queryRun);
  run.mockResolvedValue({ rev: "0", answer: { anchor: "block", exceeded: false, groups: [{ page: "Project", kind: "page", blocks: [
    { id: "folder", raw: "{{tine-query @page}}", properties: [["tine.export", "saved-leaf"]], children: [] },
    { id: "second", raw: "{{tine-query @page}}", properties: [["tine.share", "octo/second"]], children: [] },
  ] }] } } as never);
  const plan = vi.spyOn(backend(), "publishQueryPlan").mockResolvedValue({ anchor, rowCount: 1,
    pages: [{ name: "Public", path: "pages/Public.md", journal: false }], leftOut: [{ name: "Private", reason: "private" }],
    folder: "saved-leaf", path: "/graph/published-queries/saved-leaf", exists: true, fingerprint: "review", previousPages: ["Gone"] } as never);
  const publish = vi.spyOn(backend(), "publishQuery").mockRejectedValue(new Error("folder failed"));
  upload.mockResolvedValue({} as never);
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull()); root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector(".folder-export-membership")).not.toBeNull());
  if (anchor === "block") {
    expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.disabled).toBe(true);
    expect(publish).not.toHaveBeenCalled();
    document.querySelector<HTMLInputElement>('.quick-share-all-dialog input[type="checkbox"]')!.click();
  }
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  expect(plan).toHaveBeenCalledWith(expect.objectContaining({ folder: "saved-leaf", replace: true }));
  expect(document.body.textContent).toContain("saved-leaf"); expect(document.body.textContent).toContain("Private");
  expect(document.querySelector(".folder-export-membership")?.textContent).toContain("+1 new / −1 gone");
  expect(upload).not.toHaveBeenCalled(); expect(publish).not.toHaveBeenCalled();
  document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.click();
  await vi.waitFor(() => expect(document.body.textContent).toContain("folder failed"));
  if (enabled) await vi.waitFor(() => expect(upload).toHaveBeenCalledTimes(1));
});
it("a graph switch during the first update prevents subsequent uploads", async () => {
  const { root, upload, discard } = mount();
  let finish!: (value: never) => void;
  upload.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  await vi.waitFor(() => expect(root.querySelector("button")).not.toBeNull()); root.querySelector("button")!.click();
  await vi.waitFor(() => expect(document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")?.disabled).toBe(false));
  document.querySelector<HTMLButtonElement>(".quick-share-all-confirm")!.click();
  await vi.waitFor(() => expect(upload).toHaveBeenCalledTimes(1));
  invalidateBinding(); finish({} as never);
  await tick(); await tick();
  expect(upload).toHaveBeenCalledTimes(1);
  expect(discard).toHaveBeenCalledWith("second");
});
