// The two tables and "Turn into a grid" in the `/` menu (GH #1046, GH #1058).
import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore, undo } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { PageDto } from "../types";
import { Block } from "./BlockView";
import "../sheet";

beforeAll(async () => { await initParser(); });

let dispose = () => {};
afterEach(() => { dispose(); resetStore(); document.body.innerHTML = ""; });

const HOST = "table-slash-host";
const labels = () => [...document.body.querySelectorAll(".autocomplete .ac-label")].map((el) => el.textContent);

/** Type `trigger` at the `^` in `marked` and wait for the menu. */
async function type(marked: string, trigger: string, format: "md" | "org" = "md") {
  const at = marked.indexOf("^");
  const raw = marked.slice(0, at) + trigger + marked.slice(at + 1);
  const caret = at + trigger.length;
  loadSingle({
    name: "Table slash", kind: "page", title: "Table slash", pre_block: null, format,
    blocks: [{ id: HOST, raw, collapsed: false, children: [] }],
  } satisfies PageDto);
  startEditing(HOST, caret);
  const root = document.createElement("div");
  document.body.appendChild(root);
  dispose = render(() => <For each={loadedPage("Table slash")?.roots ?? []}>{(id) => <Block id={id} />}</For>, root);
  const textarea = editorIn(root);
  textarea.focus();
  textarea.input(raw, caret, { inputType: "insertText", data: raw[caret - 1] });
  await vi.waitFor(() => expect(labels().length).toBeGreaterThan(0));
  return textarea;
}

function choose(label: string) {
  const item = [...document.body.querySelectorAll<HTMLElement>(".autocomplete .ac-item")]
    .find((candidate) => candidate.querySelector(".ac-label")?.textContent === label);
  expect(item).toBeDefined();
  item!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
}

const TABLE = "| a |\n| --- |\n| 1 |";

describe("/ menu tables", () => {
  it("lists Tine's table and a Markdown table for /table", async () => {
    await type("^", "/table");
    expect(labels().slice(0, 2)).toEqual(["Tine table", "Markdown table"]);
  });

  it.each([
    ["on an empty block", "^", "|  |  |\n| --- | --- |\n|  |  |", 2],
    ["after text on the line", "Budget ^", "Budget \n|  |  |\n| --- | --- |\n|  |  |", 10],
    ["before text on the line", "^ later", "|  |  |\n| --- | --- |\n|  |  |\n later", 2],
  ])("inserts an editable pipe table %s", async (_name, marked, raw, caret) => {
    const textarea = await type(marked, "/markdown");
    choose("Markdown table");
    await vi.waitFor(() => expect(doc.byId[HOST].raw).toBe(raw));
    await vi.waitFor(() => expect(textarea.selection()).toEqual([caret, caret]));
  });

  it("turns the block's table into a grid, and one undo brings the table back", async () => {
    await type(`Savings\n${TABLE}\n^`, "/turn");
    choose("Turn into a grid");
    await vi.waitFor(() => expect(doc.byId[HOST].raw).toBe("Savings\ntine.view:: grid\ntine.header:: true"));
    expect(doc.byId[HOST].children).toHaveLength(2);
    undo();
    expect(doc.byId[HOST].raw.trimEnd()).toBe(`Savings\n${TABLE}`);
    expect(doc.byId[HOST].children).toEqual([]);
  });

  it("offers Turn into a grid only where there is a table, and no Markdown table on an Org page", async () => {
    await type("Savings ^", "/");
    expect(labels()).toContain("Markdown table");
    expect(labels()).not.toContain("Turn into a grid");
    dispose(); resetStore(); document.body.innerHTML = "";
    await type("Savings ^", "/table", "org");
    expect(labels()).toContain("Tine table");
    expect(labels()).not.toContain("Markdown table");
  });
});
