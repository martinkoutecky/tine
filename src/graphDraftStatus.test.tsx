import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { loadGraphPath } from "./graph";
import { flushPage, loadedPage, resetStore, setRaw } from "./document";
import { loadSingle } from "./document/workingSet";
import { setGraphMeta } from "./graphSession";
import { submittedPages } from "./document/host/wiring.test.support";
import { setToasts, toasts } from "./toasts";
import { closeUnsavedRecovery, unsavedRecoveryOpen } from "./unsavedRecovery";
import { renderEnglish, type UiText } from "./i18n";

import type { DraftStatus } from "./interface/ipc.gen";
import type { GraphMeta } from "./types";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";

const toastLabel = (text: string | UiText) => typeof text === "string" ? text : renderEnglish(text);

// Crash drafts belong to the page host (STEP3 §9). The window's part is to say
// what the host could not use, never to block the open over it (B-Q1): an
// unreadable draft file stays in place and is named; storage the host cannot
// use turns crash recovery off with a Retry while edits keep saving; a v1 draft
// file stays untouched as a backup and is named once (D-1).

const ROOT = "/tmp/draft-status-graph";
const meta = (): GraphMeta => ({
  ...GRAPH_CONFIG_DEFAULTS, display_root: ROOT, root: ROOT, key: ROOT as never, session_id: "graph-draft-status", preferred_workflow: "now", shortcuts: {},
  start_of_week: 6, block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2, default_journal_template: null, favorites: [],
  journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd", preferred_format: "md",
  macros: {}, enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false, enable_timetracking: true, show_brackets: true, logbook_with_second_support: true,
  logbook_enabled_in_timestamped_blocks: false, logbook_enabled_in_all_blocks: false, guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
});

function openGraph(draftStatus: DraftStatus | null) {
  const api = backend();
  vi.spyOn(api, "inspectGraphAccess").mockResolvedValue({ graph_root: ROOT, external_assets_path: null, approved: true, same_graph: false });
  vi.spyOn(api, "loadGraph").mockResolvedValue({ kind: "loaded", meta: meta(), binding_generation: 1, draft_status: draftStatus });
  vi.spyOn(api, "getPage").mockResolvedValue(null);
  vi.spyOn(api, "readCustomCss").mockResolvedValue("");
  vi.spyOn(api, "appPlatform").mockResolvedValue("desktop");
  return loadGraphPath(ROOT);
}

const errors = () => toasts().filter((t) => t.kind === "error");
const said = (text: string) => toasts().filter((t) => t.message.includes(text));

beforeEach(() => { resetStore(); setGraphMeta(null); setToasts([]); });
afterEach(() => { vi.restoreAllMocks(); resetStore(); setGraphMeta(null); setToasts([]); localStorage.clear(); });

describe("crash-recovery status at graph open (STEP3 §9, B-Q1)", () => {
  it("unreadable crash-recovery files are named in a sticky error, and the graph still opens", async () => {
    const result = await openGraph({ unavailable: null, unreadable: ["P.draft", "Q.draft"], left: [], unsaved: [] });
    expect(result.kind).toBe("loaded");
    const [toast] = said("unreadable crash-recovery file");
    expect(toast).toMatchObject({ kind: "error", sticky: true,
      message: "Tine left 2 unreadable crash-recovery file(s) in place: P.draft, Q.draft." });
  });

  it("storage the host cannot use turns crash recovery off with a Retry; the graph opens and edits still save", async () => {
    const submit = vi.spyOn(backend(), "pageSubmit");
    const result = await openGraph({ unavailable: "drafts directory: permission denied", unreadable: [], left: [], unsaved: [] });
    expect(result.kind).toBe("loaded");
    const [off] = said("Crash recovery is off");
    expect(off).toMatchObject({ kind: "error", sticky: true,
      message: "Crash recovery is off for this graph: drafts directory: permission denied. Your edits still save." });
    expect(toastLabel(off.action!.label)).toBe("Retry");

    loadSingle({ id: "pages/P.md", name: "P", title: "P", kind: "page", pre_block: null, rev: "r1",
      blocks: [{ id: "b", raw: "before", collapsed: false, children: [] }] });
    setRaw(loadedPage("P")!.roots[0], "after");
    expect(await flushPage("P")).toBe(true);
    expect(submittedPages(submit, "P").at(-1)?.blocks[0].raw).toBe("after");

    const retry = vi.spyOn(backend(), "pageDraftsRetry");
    off.action!.run();
    await vi.waitFor(() => expect(said("Crash recovery is on again.")).toHaveLength(1));
    expect(retry).toHaveBeenCalledOnce();
    expect(said("Crash recovery is off")).toHaveLength(0);
  });

  it("a Retry that still fails stays a sticky error and offers a restart on desktop", async () => {
    await openGraph({ unavailable: "drafts directory: permission denied", unreadable: [], left: [], unsaved: [] });
    vi.spyOn(backend(), "pageDraftsRetry").mockRejectedValue("still denied");
    said("Crash recovery is off")[0].action!.run();
    await vi.waitFor(() => expect(said("Crash recovery is still off")).toHaveLength(1));
    const [still] = said("Crash recovery is still off");
    expect(still).toMatchObject({ kind: "error", sticky: true, message: "Crash recovery is still off: still denied." });
    expect(toastLabel(still.action!.label)).toBe("Restart Tine");
  });

  it("pages launch recovered from crash-recovery copies are named in a sticky notice (STEP3 §9)", async () => {
    await openGraph({ unavailable: null, unreadable: [], left: [], unsaved: [
      { key: "pages/P.md", path: "pages/P.md", version: 1, recovered: true, conflict: false, failing: false, page: null },
      { key: "pages/Q.md", path: "pages/Q.md", version: 1, recovered: true, conflict: false, failing: false, page: null },
    ] });
    expect(said("Recovered unsaved edits")).toEqual([expect.objectContaining({ kind: "info", sticky: true,
      message: "Recovered unsaved edits on 2 page(s) — Tine is saving them: pages/P.md, pages/Q.md." })]);
    expect(errors()).toEqual([]);
  });

  it("a recovered page that waits for a choice is not said to be saving", async () => {
    await openGraph({ unavailable: null, unreadable: [], left: [], unsaved: [
      { key: "pages/P.md", path: "pages/P.md", version: 1, recovered: true, conflict: true, failing: false, page: null },
    ] });
    expect(said("Tine is saving them")).toEqual([]);
    expect(said("open it to choose")).toEqual([expect.objectContaining({ kind: "error", sticky: true })]);
  });

  it("pages a kept host still holds are named with why, as an error when one needs the user (B-QA)", async () => {
    await openGraph({ unavailable: null, unreadable: [], left: [], unsaved: [
      { key: "pages/P.md", path: "pages/P.md", version: 1, recovered: false, conflict: true, failing: false, page: null },
      { key: "pages/Q.md", path: "pages/Q.md", version: 1, recovered: false, conflict: false, failing: true, page: null },
      { key: "pages/R.md", path: "pages/R.md", version: 1, recovered: false, conflict: false, failing: false, page: null },
    ] });
    expect(said("not on disk")).toEqual([expect.objectContaining({ kind: "error", sticky: true,
      message: "3 page(s) still have edits that are not on disk; Tine keeps saving them: "
        + "pages/P.md (changed on disk; open it to choose), pages/Q.md (saving fails), pages/R.md." })]);
  });

  it("text whose page has no file is named by its page and leads to the list where it is kept or thrown away", async () => {
    const page = { name: "New/Page", kind: "page" as const, title: "New/Page", pre_block: null, blocks: [], rev: null, format: "md" as const, read_only: false, guide: false };
    await openGraph({ unavailable: null, unreadable: [], left: [], unsaved: [
      { key: "pages/New___Page.md", path: "pages/New___Page.md", version: 1, recovered: true, conflict: true, failing: false, page },
    ] });
    const [toast] = said("New/Page");
    expect(toast).toMatchObject({ kind: "error", sticky: true, message:
      "The text of 1 page(s) was never saved to a file, or the file is gone: New/Page. Keep it as a page or throw it away." });
    expect(said("not on disk")).toEqual([]);
    toast.action!.run();
    expect(unsavedRecoveryOpen()).toBe(true);
    closeUnsavedRecovery();
  });

  it("the old pages a cut-off rename left standing are named, the first three and a count", async () => {
    await openGraph({ unavailable: null, unreadable: [], unsaved: [], left: ["pages/A.md", "pages/B.md", "pages/C.md", "pages/D.md"] });
    expect(said("cut off while renaming")).toEqual([expect.objectContaining({ kind: "info", sticky: true, message:
      "Tine was cut off while renaming or merging, and 4 page(s) under an old name stay: pages/A.md, pages/B.md, pages/C.md, and 1 more. "
        + "Check whether you still need them." })]);
  });

  it("a usable draft store says nothing", async () => {
    await openGraph({ unavailable: null, unreadable: [], left: [], unsaved: [] });
    expect(errors()).toEqual([]);
  });

  it("the v1 crash-draft file is named once as an untouched backup, not again when the same graph reopens (D-1)", async () => {
    const legacy = vi.spyOn(backend(), "legacyDraftsFile")
      .mockResolvedValueOnce(`${ROOT}/.tine/drafts.json`)
      .mockResolvedValueOnce(`${ROOT}/.tine/drafts.json`)
      .mockResolvedValueOnce(`${ROOT}/.tine/other.json`);
    await openGraph(null);
    await vi.waitFor(() => expect(said("from an older Tine")).toHaveLength(1));
    expect(said("from an older Tine")[0]).toMatchObject({ kind: "info",
      message: `Crash-recovery copies from an older Tine are kept untouched in ${ROOT}/.tine/drafts.json.` });
    setToasts([]);
    await loadGraphPath(ROOT, { forceRefresh: true });
    // A third open naming another file is the anchor: once it is said, the
    // reopen's check (started first, same steps) has finished in silence.
    await loadGraphPath(ROOT, { forceRefresh: true });
    await vi.waitFor(() => expect(said("from an older Tine")).toHaveLength(1));
    expect(legacy).toHaveBeenCalledTimes(3);
    expect(said("from an older Tine")[0].message).toContain("other.json");
  });
});
