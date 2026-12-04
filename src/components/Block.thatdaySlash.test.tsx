import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../render/parse";
import { startEditing } from "../editorController";
import { pageByName, resetStore } from "../document";
import { loadFeed, loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { PageDto } from "../types";
import { setJournalTitleFormat } from "../journal";
import { Block } from "./Block";

beforeAll(async () => { await initParser(); });
afterEach(() => { setJournalTitleFormat(null); resetStore(); document.body.innerHTML = ""; });

it.each([
  ["journal", "2026-07-21", "[[Jul 21st, 2026]]", null],
  ["page", "Notes", "", null],
  ["journal", "2026-11", "[[Nov 9th, 2026]]", 20261109],
  ["journal", "1993-08", "[[Aug 21st, 1993]]", 19930821],
] as const)("/That day in a %s titled %s uses the containing file's date", async (kind, name, expected, day) => {
  const page: PageDto = {
    name, kind, title: name, pre_block: null, format: "md",
    blocks: [{ id: "thatday-host", raw: "/thatday", collapsed: false, children: [] }],
  };
  if (day !== null) {
    expect(loadFeed([
      { ...page, id: `journals/${day}.md`, day, rev: "later" },
      { ...page, id: `journals/${day - 6}.md`, day: day - 6, rev: "earlier", blocks: [] },
    ])).toBe("published");
  } else loadSingle(page);
  const slot = doc.byId["thatday-host"].page;
  startEditing("thatday-host", 8);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <For each={pageByName(slot)?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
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
