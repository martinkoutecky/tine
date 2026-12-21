import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { startEditing } from "../document/editorController";
import { pageByName, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { setJournalTitleFormat } from "../journal";
import { Block } from "./BlockView";

beforeAll(async () => { await initParser(); });
afterEach(() => { setJournalTitleFormat(GRAPH_CONFIG_DEFAULTS.journal_page_title_format); resetStore(); document.body.innerHTML = ""; });

it.each([
  ["journal", "2026-07-21", "[[Jul 21st, 2026]]"],
  ["page", "Notes", ""],
] as const)("/That day uses its containing %s's date", async (kind, name, expected) => {
  loadSingle({
    name, kind, title: name, pre_block: null, format: "md",
    blocks: [{ id: "thatday-host", raw: "/thatday", collapsed: false, children: [] }],
  });
  startEditing("thatday-host", 8);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <For each={pageByName(name)?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
  try {
    const textarea = editorIn(root);
    textarea.focus();
    textarea.input("/thatday", 8, { inputType: "insertText", data: "y" });
    await vi.waitFor(() => expect([...document.body.querySelectorAll(".autocomplete .ac-label")].map((el) => el.textContent)).toContain("That day"));
    const item = [...document.body.querySelectorAll<HTMLElement>(".autocomplete .ac-item")]
      .find((el) => el.querySelector(".ac-label")?.textContent === "That day")!;
    item.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(doc.byId["thatday-host"].raw.trimEnd()).toBe(expected));
  } finally {
    dispose();
  }
});
