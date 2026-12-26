import { editorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { pluginManager } from "../plugins/manager";
import type { PluginEffect } from "../plugins/protocol";
import { initParser } from "../text/parse";
import { resetStore, setRaw } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc, setDoc } from "../document/model";
import type { GraphMeta, PageDto } from "../types";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { bumpGraphEpoch, setGraphMeta, setGraphTransitioning } from "../graphSession";
import { Block } from "./BlockView";

beforeAll(() => initParser());

function meta(root: string): GraphMeta {
  return {
    ...GRAPH_CONFIG_DEFAULTS, display_root: root, root, key: root as never, session_id: root, preferred_workflow: "now",
    shortcuts: {}, start_of_week: 6, block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2, default_journal_template: null,
    favorites: [], journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd",
    preferred_format: "md", macros: {}, enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false, enable_timetracking: true, show_brackets: true, logbook_with_second_support: true,
    logbook_enabled_in_timestamped_blocks: false, logbook_enabled_in_all_blocks: false, guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
  };
}

function page(raw = "/Delayed"): PageDto {
  return {
    name: "Shared", kind: "page", title: "Shared", pre_block: null,
    blocks: [{ id: "shared-id", raw, collapsed: false, children: [] }],
  };
}

function mountEditor() {
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Block id="shared-id" />, root);
  return { root, dispose, textarea: editorIn(root) };
}

async function choosePlugin(textarea: EditorDriver) {
  textarea.focus();
  textarea.select(textarea.value().length, textarea.value().length);
  textarea.reportInput({ bubbles: true, inputType: "insertText", data: "d" });
  await vi.waitFor(() => expect(document.body.querySelector(".autocomplete .ac-label")?.textContent).toBe("Delayed"));
  textarea.keydown({ key: "Enter", code: "Enter", bubbles: true, cancelable: true });
}

afterEach(() => {
  vi.restoreAllMocks();
  setGraphTransitioning(false);
  setGraphMeta(null);
  resetStore();
  document.body.innerHTML = "";
});

describe("plugin slash editor ownership", () => {
  it.each(["typing", "read-only"])("refuses a delayed plugin result after %s", async change => {
    vi.spyOn(pluginManager, "slashCommands").mockReturnValue([{
      pluginId: "page.tine.delayed",
      contribution: { id: "delayed", title: "Delayed" },
    }]);
    let finish!: (effects: PluginEffect[]) => void;
    vi.spyOn(pluginManager, "invokeSlashCommand").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    setGraphMeta(meta("/graph-a"));
    loadSingle(page());
    startEditing("shared-id", 8);
    const current = mountEditor();
    try {
      await choosePlugin(current.textarea);
      await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
      if (change === "typing") current.textarea.input("newer text");
      else setDoc("pages", p => p.name === "Shared", "readOnly", true);
      finish([{ kind: "insert-at-caret", text: "obsolete" }]);
      await Promise.resolve(); await Promise.resolve();
      expect(doc.byId["shared-id"].raw).toBe(change === "typing" ? "newer text" : "/Delayed");
    } finally { current.dispose(); }
  });
  it.each([
    { label: "id:: stamp (insert-at-caret)", write: (raw: string) => setDoc("byId", "shared-id", "raw", raw), next: "/Delayed\nid:: 11111111-1111-4111-8111-111111111111", insertText: undefined, effects: [{ kind: "insert-at-caret", text: "obsolete" }] as PluginEffect[] },
    { label: "id:: stamp (declarative insertText)", write: (raw: string) => setDoc("byId", "shared-id", "raw", raw), next: "/Delayed\nid:: 11111111-1111-4111-8111-111111111111", insertText: "obsolete", effects: [] as PluginEffect[] },
    { label: "hidden property via setRaw", write: (raw: string) => setRaw("shared-id", raw, { timetracking: false }), next: "/Delayed\ncollapsed:: true", insertText: undefined, effects: [{ kind: "insert-at-caret", text: "obsolete" }] as PluginEffect[] },
  ])("refuses a delayed plugin result after an in-place $label", async ({ write, next, insertText, effects }) => {
    vi.spyOn(pluginManager, "slashCommands").mockReturnValue([{
      pluginId: "page.tine.delayed",
      contribution: { id: "delayed", title: "Delayed", ...(insertText ? { insertText } : {}) },
    }]);
    let finish!: (effects: PluginEffect[]) => void;
    vi.spyOn(pluginManager, "invokeSlashCommand").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    setGraphMeta(meta("/graph-a"));
    loadSingle(page());
    startEditing("shared-id", 8);
    const current = mountEditor();
    try {
      await choosePlugin(current.textarea);
      await vi.waitFor(() => expect(finish).toBeTypeOf("function"));
      write(next);
      finish(effects);
      await Promise.resolve(); await Promise.resolve();
      expect(doc.byId["shared-id"].raw).toBe(next);
      expect(current.textarea.value()).toBe("/Delayed");
    } finally { current.dispose(); }
  });
  it("drops a delayed graph-A completion after unmount without changing or focusing equal graph-B content", async () => {
    vi.spyOn(pluginManager, "slashCommands").mockReturnValue([{
      pluginId: "page.tine.delayed",
      contribution: { id: "delayed", title: "Delayed" },
    }]);
    let resolve!: (effects: PluginEffect[]) => void;
    vi.spyOn(pluginManager, "invokeSlashCommand").mockReturnValue(new Promise((done) => { resolve = done; }));

    setGraphMeta(meta("/graph-a"));
    loadSingle(page());
    startEditing("shared-id", 8);
    const graphA = mountEditor();
    await choosePlugin(graphA.textarea);
    await vi.waitFor(() => expect(pluginManager.invokeSlashCommand).toHaveBeenCalledTimes(1));

    setGraphTransitioning(true);
    graphA.dispose();
    resetStore();
    bumpGraphEpoch();
    setGraphMeta(meta("/graph-b"));
    loadSingle(page());
    startEditing("shared-id", 8);
    setGraphTransitioning(false);
    const graphB = mountEditor();
    const focus = vi.spyOn(graphB.textarea.element, "focus");
    resolve([{ kind: "insert-at-caret", text: "inserted" }]);
    await Promise.resolve();
    await Promise.resolve();

    expect(doc.byId["shared-id"].raw).toBe("/Delayed");
    expect(graphB.textarea.value()).toBe("/Delayed");
    expect(focus).not.toHaveBeenCalled();
    graphB.dispose();
  });

  it("inserts and restores the caret for an unchanged current editor", async () => {
    vi.spyOn(pluginManager, "slashCommands").mockReturnValue([{
      pluginId: "page.tine.delayed",
      contribution: { id: "delayed", title: "Delayed" },
    }]);
    vi.spyOn(pluginManager, "invokeSlashCommand").mockResolvedValue([{ kind: "insert-at-caret", text: "inserted" }]);
    setGraphMeta(meta("/graph-a"));
    loadSingle(page());
    startEditing("shared-id", 8);
    const current = mountEditor();
    await choosePlugin(current.textarea);
    await vi.waitFor(() => expect(doc.byId["shared-id"].raw).toBe("inserted"));
    await Promise.resolve();
    expect(current.textarea.value()).toBe("inserted");
    expect(current.textarea.selection()[0]).toBe("inserted".length);
    expect(document.activeElement).toBe(current.textarea.element);
    current.dispose();
  });
});
