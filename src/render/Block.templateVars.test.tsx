import { flushChangeKeys } from "../changeKeys";
import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { GraphMeta, PageDto } from "../types";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { bumpGraphEpoch, setGraphMeta } from "../graphSession";
import { applyChangeSummary } from "../changeSummary";
import { Block } from "./BlockView";

const META: GraphMeta = {
  ...GRAPH_CONFIG_DEFAULTS, display_root: "/tmp/template-graph", root: "/tmp/template-graph", key: "/tmp/template-graph" as never, session_id: "template-graph", preferred_workflow: "now",
  shortcuts: {}, start_of_week: 6, block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2, default_journal_template: null,
  favorites: [], journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd",
  preferred_format: "md", macros: {}, enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false, enable_timetracking: true, show_brackets: true, logbook_with_second_support: true,
  logbook_enabled_in_timestamped_blocks: false, logbook_enabled_in_all_blocks: false, guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
};

beforeAll(() => initParser());

it.each(["md", "org"] as const)("keeps template collapse at the rendered insertion boundary (%s)", async (format) => {
  const property = (value: string) => format === "org"
    ? `\n:PROPERTIES:\n:collapsed: ${value}\n:END:` : `\ncollapsed:: ${value}`;
  const leaf = (raw: string) => ({ id: "", raw, collapsed: false, children: [] });
  vi.spyOn(backend(), "listTemplates").mockResolvedValue([{
    name: "Collapse", page: "Templates", kind: "page", blocks: [
      { ...leaf(`Folded${property("true")}`), collapsed: true, children: [
        { ...leaf(`Nested${property("true")}`), collapsed: true, children: [leaf("hidden grandchild")] },
      ] },
      { ...leaf(`Expanded${property("false")}`), children: [leaf("visible false child")] },
      { ...leaf("Default"), children: [leaf("visible default child")] },
    ],
  }]);
  setGraphMeta(META);
  bumpGraphEpoch();
  loadSingle({ name: "Shared", kind: "page", title: "Shared", pre_block: null, format,
    blocks: [{ id: "collapse-host", raw: "/Collapse", collapsed: false, children: [] }] });
  startEditing("collapse-host", 9);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <For each={loadedPage("Shared")?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
  try {
    const textarea = editorIn(root);
    textarea.focus();
    textarea.reportInput({ bubbles: true, inputType: "insertText", data: "e" });
    await vi.waitFor(() => expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Template: Collapse"));
    textarea.keydown({ key: "Enter", code: "Enter", bubbles: true, cancelable: true });
    await vi.waitFor(() => expect(Object.values(doc.byId).find((b) => b.raw.startsWith("Folded"))?.collapsed).toBe(true));
    expect(Object.values(doc.byId).find((b) => b.raw.startsWith("Nested"))?.collapsed).toBe(true);
    expect(root.textContent).not.toContain("hidden grandchild");
    expect(root.textContent).toContain("visible false child");
    expect(root.textContent).toContain("visible default child");
  } finally { dispose(); }
});

afterEach(() => {
  vi.restoreAllMocks();
  setGraphMeta(null);
  bumpGraphEpoch();
  resetStore();
  document.body.innerHTML = "";
});

it("routes slash-template insertion through applyTemplateVars with the current page", async () => {
  vi.spyOn(backend(), "listTemplates").mockResolvedValue([{
    name: "Daily",
    page: "Templates",
    kind: "page",
    blocks: [{ id: "template", raw: "on <% current page %>", collapsed: false, children: [] }],
  }]);
  setGraphMeta(META);
  const page: PageDto = {
    name: "Shared", kind: "page", title: "Shared", pre_block: null,
    blocks: [{ id: "host", raw: "/Daily", collapsed: false, children: [] }],
  };
  loadSingle(page);
  startEditing("host", "/Daily".length);

  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => (
    <For each={loadedPage("Shared")?.roots ?? []}>{(id) => <Block id={id} />}</For>
  ), root);
  try {
    const textarea = editorIn(root);
    textarea.focus();
    textarea.reportInput({
      bubbles: true, inputType: "insertText", data: "y",
    });
    await vi.waitFor(() => expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Template: Daily"));
    textarea.keydown({
      key: "Enter", code: "Enter", bubbles: true, cancelable: true,
    });
    await vi.waitFor(() => expect(Object.values(doc.byId).map((block) => block.raw)).toContain("on [[Shared]]"));
  } finally {
    dispose();
  }
});

it("reuses slash templates after unrelated saves and refreshes related edits, full and gaps", async () => {
  bumpGraphEpoch();
  let rev = 0;
  const publish = (templates = false, full = false) => {
    applyChangeSummary({ rev: String(++rev), pages: [], blocks: [], linksTo: [], props: {}, inventoryChanged: false, full, templates });
    flushChangeKeys(true);
  };
  publish();
  const list = vi.spyOn(backend(), "listTemplates").mockResolvedValue([]);
  setGraphMeta(META);
  loadSingle({ name: "Shared", kind: "page", title: "Shared", pre_block: null,
    blocks: [{ id: "keyed-template-host", raw: "/", collapsed: false, children: [] }] });
  startEditing("keyed-template-host", 1);
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <Block id="keyed-template-host" />, root);
  const textarea = editorIn(root);
  const request = () => { textarea.focus(); textarea.reportInput({ bubbles: true, inputType: "insertText", data: "/" }); };
  try {
    request(); await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(1));
    publish(); request(); await Promise.resolve();
    expect(list).toHaveBeenCalledTimes(1);
    for (const reason of ["related", "full", "gap"]) {
      if (reason === "gap") rev += 2;
      publish(reason === "related", reason === "full"); request();
      await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(["related", "full", "gap"].indexOf(reason) + 2));
    }
  } finally { dispose(); }
});

it("does not offer the previous graph's cached templates after a graph switch", async () => {
  const list = vi.spyOn(backend(), "listTemplates")
    .mockResolvedValueOnce([{ name: "From A", page: "Templates", kind: "page", blocks: [] }])
    .mockResolvedValueOnce([{ name: "From B", page: "Templates", kind: "page", blocks: [] }]);
  const open = async (rootPath: string, blockId: string) => {
    setGraphMeta({ ...META, root: rootPath });
    bumpGraphEpoch();
    loadSingle({ name: "Shared", kind: "page", title: "Shared", pre_block: null,
      blocks: [{ id: blockId, raw: "/", collapsed: false, children: [] }] });
    startEditing(blockId, 1);
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Block id={blockId} />, root);
    const textarea = editorIn(root);
    textarea.focus();
    textarea.reportInput({ bubbles: true, inputType: "insertText", data: "x" });
    return { root, dispose };
  };
  const a = await open("/tmp/template-A", "host-A");
  await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(1));
  a.dispose();
  resetStore();
  const b = await open("/tmp/template-B", "host-B");
  try {
    await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(2));
  } finally {
    b.dispose();
  }
});

it("reports a failed template listing and retries it instead of caching 'no templates' (C5 I-9)", async () => {
  const { toasts, setToasts } = await import("../toasts");
  setToasts([]);
  const list = vi.spyOn(backend(), "listTemplates")
    .mockRejectedValueOnce(new Error("templates unreadable"))
    .mockResolvedValueOnce([{ name: "Later", page: "Templates", kind: "page", blocks: [] }]);
  setGraphMeta({ ...META, root: "/tmp/template-fail" });
  bumpGraphEpoch();
  loadSingle({ name: "Shared", kind: "page", title: "Shared", pre_block: null,
    blocks: [{ id: "host-fail", raw: "/", collapsed: false, children: [] }] });
  startEditing("host-fail", 1);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Block id="host-fail" />, root);
  try {
    const textarea = editorIn(root);
    textarea.focus();
    textarea.reportInput({ bubbles: true, inputType: "insertText", data: "L" });
    await vi.waitFor(() => expect(toasts().some((t) => t.kind === "error" && t.message.includes("templates unreadable"))).toBe(true));
    textarea.input("/La", 3, { inputType: "insertText", data: "a" });
    await vi.waitFor(() => expect(list).toHaveBeenCalledTimes(2));
  } finally {
    dispose();
    setToasts([]);
  }
});
