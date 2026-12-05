import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { closeSettings, graphTransitioning, openSettings, setGraphTransitioning } from "../ui";
import { setToasts, toasts } from "../toasts";
import { resetStore } from "../document";
import { setJournalConflicts } from "../ui";
import { setGraphMeta } from "../graphSession";
import { current, resetPaneLayoutToSingle } from "../navigation";
import { publishNames } from "../tests/namePublication.test.support";

const controls = vi.hoisted(() => ({ flush: vi.fn(), load: vi.fn() }));
vi.mock("../document", async (importOriginal) => ({
  ...await importOriginal<typeof import("../document")>(), flushAll: controls.flush,
}));
vi.mock("../graph", async (importOriginal) => ({
  ...await importOriginal<typeof import("../graph")>(), loadGraphPath: controls.load,
}));
import { Settings } from "./Settings";

/** A restore the native side completed: the page host relaunched under a new session. */
const RESTORED = { error: null, reloaded: { session: 2, nextId: 1 } };

afterEach(() => { closeSettings(); setToasts([]); vi.restoreAllMocks(); document.body.innerHTML = ""; });

it("opens the duplicate day's canonical file from a shared month title", async () => {
  const keeper = "journals/2026_01_05.md";
  const other = "journals/2026_01_05.org";
  const publication = await publishNames({
    "logseq/config.edn": '{:journal/page-title-format "yyyy-MM"}',
    "journals/2026_01_04.md": "- Another day in January\n",
    [keeper]: "- The keeper\n",
    [other]: "* Duplicate of the keeper\n",
  }, "2026-01-05");
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([]);
  vi.spyOn(backend(), "listJournalConflicts").mockResolvedValue([{ title: "2026-01", files: [
    { name: "2026_01_05.md", path: keeper, preview: "The keeper", canonical: true },
    { name: "2026_01_05.org", path: other, preview: "Duplicate of the keeper", canonical: false },
  ] }]);
  resetPaneLayoutToSingle();
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const heading = () => [...root.querySelectorAll<HTMLButtonElement>(".settings-asset-name")]
      .find(button => button.textContent?.trim() === "2026-01 →");
    await vi.waitFor(() => expect(heading()).toBeDefined());
    heading()!.click();
    expect(current().route()).toMatchObject({ kind: "page", pageKind: "journal", path: keeper });
  } finally {
    dispose();
    publication.close();
    setJournalConflicts([]);
    setGraphMeta(null);
    resetPaneLayoutToSingle();
  }
});

it("reports an aborted graph reload after restore without claiming success", async () => {
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([{ id: "zip:2026-07-22_12-00-00", stamp: "2026-07-22_12-00-00", files: 1, status: "ok" }]);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  vi.spyOn(backend(), "restoreBackup").mockResolvedValue(RESTORED);
  controls.flush.mockResolvedValue(true);
  controls.load.mockResolvedValue({ kind: "aborted" });
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const restore = () => [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "Restore");
    await vi.waitFor(() => expect(restore()?.disabled).toBe(false));
    restore()!.click();
    await vi.waitFor(() => expect(controls.load).toHaveBeenCalled());
    expect(toasts().some((toast) => toast.kind === "success" && toast.message.includes("Restored snapshot"))).toBe(false);
    expect(toasts().some((toast) => toast.kind === "error" && toast.message.includes("couldn't be reloaded"))).toBe(true);
  } finally { dispose(); }
});

it("does not restore a backup after its confirmation outlives the graph", async () => {
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([{ id: "zip:2026-07-22_12-00-00", stamp: "2026-07-22_12-00-00", files: 1, status: "ok" }]);
  let finish!: (confirmed: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const restoreBackup = vi.spyOn(backend(), "restoreBackup").mockResolvedValue(RESTORED);
  controls.flush.mockResolvedValue(true);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const restore = () => [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "Restore");
    await vi.waitFor(() => expect(restore()?.disabled).toBe(false));
    restore()!.click();
    resetStore();
    finish(true);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(restoreBackup).not.toHaveBeenCalled();
  } finally { dispose(); }
});

it("does not clear a newer graph transition when an old restore finishes", async () => {
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([{ id: "zip:2026-07-22_12-00-00", stamp: "2026-07-22_12-00-00", files: 1, status: "ok" }]);
  vi.spyOn(backend(), "confirm").mockResolvedValue(true);
  let finish!: () => void;
  vi.spyOn(backend(), "restoreBackup").mockImplementationOnce(() => new Promise((resolve) => { finish = () => resolve(RESTORED); }));
  controls.flush.mockResolvedValue(true);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const restore = () => [...root.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.trim() === "Restore");
    await vi.waitFor(() => expect(restore()?.disabled).toBe(false));
    restore()!.click();
    await vi.waitFor(() => expect(backend().restoreBackup).toHaveBeenCalledWith("zip:2026-07-22_12-00-00", "replace-page", expect.any(Number)));
    resetStore();
    setGraphTransitioning(true);
    finish();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(graphTransitioning()).toBe(true);
  } finally { dispose(); setGraphTransitioning(false); }
});

it("does not trash a duplicate journal after its confirmation outlives the graph", async () => {
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([]);
  const conflicts = [{ title: "Day", files: [
    { name: "2026_07_22.md", path: "journals/2026_07_22.md", preview: "main", canonical: true },
    { name: "Day.md", path: "journals/Day.md", preview: "stray", canonical: false },
  ] }];
  vi.spyOn(backend(), "listJournalConflicts").mockResolvedValue(conflicts);
  setJournalConflicts(conflicts);
  let finish!: (confirmed: boolean) => void;
  vi.spyOn(backend(), "confirm").mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  const trash = vi.spyOn(backend(), "trashJournalFile").mockResolvedValue();
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const button = () => root.querySelector<HTMLButtonElement>('[data-journal-conflict="journals/Day.md"] .settings-btn-danger');
    await vi.waitFor(() => expect(button()).not.toBeNull());
    button()!.click();
    resetStore();
    finish(true);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(trash).not.toHaveBeenCalled();
  } finally { dispose(); setJournalConflicts([]); }
});

it("merges a duplicate day's stray through the keeper check and shows its refusal as the review does", async () => {
  vi.spyOn(backend(), "getBackupKeep").mockResolvedValue(12);
  vi.spyOn(backend(), "listBackups").mockResolvedValue([]);
  const conflicts = [{ title: "Day", files: [
    { name: "2026_07_22.md", path: "journals/2026_07_22.md", preview: "main", canonical: true },
    { name: "Day.md", path: "journals/Day.md", preview: "stray", canonical: false },
  ] }];
  vi.spyOn(backend(), "listJournalConflicts").mockResolvedValue(conflicts);
  setJournalConflicts(conflicts);
  const generic = vi.spyOn(backend(), "mergePages");
  const merge = vi.spyOn(backend(), "mergeDuplicateJournalDay").mockRejectedValue("that file is not the day's canonical file");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  try {
    openSettings("backups");
    const button = () => [...root.querySelectorAll<HTMLButtonElement>('[data-journal-conflict="journals/Day.md"] button')]
      .find((b) => b.textContent?.trim() === "Merge");
    await vi.waitFor(() => expect(button()).toBeDefined());
    button()!.click();
    await vi.waitFor(() => expect(toasts().some((toast) => toast.kind === "error"
      && toast.message === "Couldn’t resolve it: that file is not the day's canonical file")).toBe(true));
    expect(merge).toHaveBeenCalledWith("journals/2026_07_22.md", "journals/Day.md", ["insert-blocks", "delete-page"], undefined);
    expect(generic).not.toHaveBeenCalled();
    expect(toasts().some((toast) => toast.kind === "success")).toBe(false);
  } finally { dispose(); setJournalConflicts([]); }
});
