// The two tables in the `/` menu (GH #1046).
import { editorIn } from "../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { render } from "solid-js/web";
import { startEditing } from "../document/editorController";
import { initParser } from "../text/parse";
import { loadedPage, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { doc } from "../document/model";
import type { PageDto } from "../types";
import { Block } from "./BlockView";
import "../sheet";

beforeAll(async () => { await initParser(); });

let dispose = () => {};
afterEach(() => { dispose(); resetStore(); document.body.innerHTML = ""; });

const HOST = "table-slash-host";
const TABLE = "|  |  |\n| --- | --- |\n|  |  |";
const labels = () => [...document.body.querySelectorAll(".autocomplete .ac-label")].map((el) => el.textContent);

/** Type `trigger` at the `^` in `marked` and wait for the menu. */
async function type(marked: string, trigger: string, format: "md" | "org" = "md", hidden = "") {
  const at = marked.indexOf("^");
  const raw = marked.slice(0, at) + trigger + marked.slice(at + 1);
  const caret = at + trigger.length;
  loadSingle({
    name: "Table slash", kind: "page", title: "Table slash", pre_block: null, format,
    blocks: [{ id: HOST, raw: hidden ? `${raw}\n${hidden}` : raw, collapsed: false, children: [] }],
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

describe("/ menu tables", () => {
  it("lists Tine's table and a Markdown table for /table", async () => {
    await type("^", "/table");
    expect(labels().slice(0, 2)).toEqual(["Tine table", "Markdown table"]);
  });

  it("makes the block a Tine table, as the former Table command did", async () => {
    await type("Savings ^", "/table");
    choose("Tine table");
    await vi.waitFor(() => expect(doc.byId[HOST].raw).toBe("Savings \ntine.view:: table"));
    expect(doc.byId[HOST].children).toEqual([]);
  });

  it("inserts an editable pipe table into an empty block", async () => {
    const textarea = await type("^", "/markdown");
    choose("Markdown table");
    await vi.waitFor(() => expect(doc.byId[HOST].raw).toBe(TABLE));
    await vi.waitFor(() => expect(textarea.selection()).toEqual([2, 2]));
  });

  it("keeps a hidden property of an empty block out of the table's rows", async () => {
    const id = "id:: 12345678-1234-1234-1234-123456789abc";
    await type("^", "/table", "md", id);
    choose("Markdown table");
    await vi.waitFor(() => expect(doc.byId[HOST].raw).toContain(TABLE));
    expect(doc.byId[HOST].raw.split("\n")).toContain(id);
  });

  // Anywhere else the parser may read the lines together: one table with a
  // neighbour, quote content, a child bullet, a block property.
  it.each([
    ["below a table", "| a |\n| --- |\n| 1 |\n^"],
    ["above a table", "^\n| a |\n| --- |\n| 1 |"],
    ["below a quote", "> quote\n^"],
    ["before a dash", "Budget ^- later"],
    ["before a property written in a sentence", "Example: use ^id:: 12345678-1234-1234-1234-123456789abc"],
    ["after text", "Budget ^"],
  ])("offers no Markdown table %s and leaves the text alone", async (_name, marked) => {
    const textarea = await type(marked, "/table");
    expect(labels()).toContain("Tine table");
    expect(labels()).not.toContain("Markdown table");
    expect(textarea.value()).toBe(marked.replace("^", "/table"));
  });

  it("offers no Markdown table on an Org page", async () => {
    await type("Savings ^", "/table", "org");
    expect(labels()).toContain("Tine table");
    expect(labels()).not.toContain("Markdown table");
  });
});
