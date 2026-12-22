import { editorIn, type EditorDriver } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { applyConfigDerivedState } from "../graph";
import { setGraphMeta } from "../graphSession";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { setJournalFormats } from "../journal";
import { mockBackend } from "../backends/mock";
import { setToasts } from "../toasts";
import type { BlockDto, PageDto } from "../types";
import { Block } from "./BlockView";

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  setGraphMeta(null);
  setJournalFormats(GRAPH_CONFIG_DEFAULTS.journal_page_title_format, GRAPH_CONFIG_DEFAULTS.journal_file_name_format);
  setToasts([]);
  vi.useRealTimers();
  resetStore();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  return { root, dispose: render(node, root) };
}

function page(raw: string): PageDto {
  const block: BlockDto = { id: "today-host", raw, collapsed: false, children: [] };
  return {
    name: "Slash today",
    kind: "page",
    title: "Slash today",
    pre_block: null,
    format: "md",
    blocks: [block],
  };
}

function inputAt(textarea: EditorDriver, value: string, caret = value.length) {
  textarea.focus();
  textarea.input(value, caret, {
    inputType: "insertText",
    data: value[caret - 1] ?? null,
  });
}

function choose(label: string) {
  const item = [...document.body.querySelectorAll<HTMLElement>(".autocomplete .ac-item")]
    .find((candidate) => candidate.querySelector(".ac-label")?.textContent === label);
  expect(item).toBeDefined();
  item!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
}

describe("/Today slash command (GH #220)", () => {
  it.each([
    ["yyyy-MM-dd", "[[2026-11-02]]"],
    ["yy-MM-dd", "[[Nov 2nd, 2026]]"],
    ["dd.MM.yy", "[[Nov 2nd, 2026]]"],
  ])("inserts the day link using the effective format for %s", async (pattern, expected) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date(2026, 10, 2, 12));
    const graph = mockBackend({ files: {
      "logseq/config.edn": `{:journal/page-title-format "${pattern}"}`,
    } });
    const loaded = await graph.loadGraph("");
    if (loaded.kind !== "loaded") throw new Error("Expected a loaded graph");
    applyConfigDerivedState(loaded.meta, null);
    loadSingle(page("/today"));
    startEditing("today-host", 6);
    const { root, dispose } = mount(() => (
      <For each={loadedPage("Slash today")?.roots ?? []}>{(id) => <Block id={id} />}</For>
    ));

    try {
      const textarea = editorIn(root);
      inputAt(textarea, "/today");
      await vi.waitFor(() => {
        const labels = [...document.body.querySelectorAll(".autocomplete .ac-label")]
          .map((element) => element.textContent);
        expect(labels).toContain("Today");
      });

      choose("Today");

      // trailing space comes from the space-after-ref completion default (GH #35)
      await vi.waitFor(() => expect(doc.byId["today-host"].raw.trimEnd()).toBe(expected));
    } finally {
      dispose();
    }
  });
});
