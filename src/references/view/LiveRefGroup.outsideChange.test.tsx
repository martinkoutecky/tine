import { readNow } from "../../tests/shownNow.test.support";
import { maybeEditorIn } from "../../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal, For, Show } from "solid-js";
import { initParser } from "../../text/parse";
import { ensurePageLoaded, loadedPage, resetStore, ResultsTicket } from "../../document";
import { doc } from "../../document/model";
import { installPageContent } from "../../document/workingSet";
import { editingId, endEdit, startEditing } from "../../document/editorController";
import { Block } from "../../render/BlockView";
import { LiveRefGroup } from "./LiveRefGroup";
import type { BlockDto, PageRead } from "../../types";
import { loadCore, openCorePage, outlineFile, type CorePage, type Tree } from "../../document/coreKeys.test.support";

// While a block is edited, the file changes outside. The editor may continue only on that same block: its text
// stands once in both versions, or it was rewritten in its place and nothing tells the two apart. A row that names it keeps its editor; a moved block
// gets it back when the answer is read again; otherwise the editor closes. No keystroke reaches another block.
beforeAll(initParser);
beforeAll(loadCore);
let file: CorePage | undefined;
afterEach(() => { endEdit("blur"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); file?.graph.free(); file = undefined; });
/** The page as another program writes it, with the keys the core gives. */
const page = (trees: Tree[]): PageRead => { const text = outlineFile(trees); return (file ??= openCorePage("pages/B.md", text)).outside(text); };
/** The key at a place ("1.0": the first child of the second block). */
const keyAt = (dto: PageRead, place: string) => place.split(".").reduce<{ id: string; children: BlockDto[] }>((block, i) => block.children[+i], { id: "", children: dto.blocks }).id;
const start: Tree[] = [["alpha"], ["beta", [["kid"], [""]]], ["gamma"], ["same"], ["same"]];
const beta: Tree = start[1];
const [U1, U2] = ["1", "2"].map(n => `id:: ${n}2345678-1234-4234-8234-123456789012`);
const named: Tree[] = [["alpha"], [`beta\n${U1}`, [[`kid\n${U2}`]]], ["gamma"]];

/** `now`: where the edited block is after the last change; null when the change does not tell. `unnamed`: the `id::`
 * by which an embed names it is gone, so the embed shows it again only with a new answer. */
const cases: Record<string, { edit: string; from?: Tree[]; after: Tree[][]; now: string | null; row?: number; unnamed?: true }> = {
  "a later block changes": { edit: "1", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "1" },
  "an earlier block changes": { edit: "1", after: [[["alpha!"], beta, ["gamma"], ["same"], ["same"]]], now: "1" },
  "two changes, before the answer is read": { edit: "1", after: [[["alpha!"], beta, ["gamma"], ["same"], ["same"]], [["alpha!"], beta, ["gamma!"]]], now: "1" },
  "its own text changes": { edit: "1", after: [[["alpha"], ["beta!", beta[1]], ["gamma"], ["same"], ["same"]]], now: "1" },
  "its own and a later text change together": { edit: "1", after: [[["alpha"], ["beta!", beta[1]], ["gamma!"], ["same"], ["same"]]], now: "1" },
  "a block is put above": { edit: "1", after: [[["new"], ...start]], now: "2" },
  "a block above goes": { edit: "1", after: [start.slice(1)], now: "0" },
  "another block takes its place": { edit: "1", after: [[["alpha"], ["gamma"], beta]], now: "2" },
  "it is deleted": { edit: "1", after: [[["alpha"], ["gamma"], ["same"], ["same"]]], now: null },
  "its text changes and a block is put above": { edit: "1", after: [[["new"], ["alpha"], ["beta!"], ["gamma"]]], now: "2" },
  "its text changes and a block is put just above it": { edit: "1", after: [[["alpha"], ["new"], ["beta!"], ["gamma"]]], now: null },
  "a child, and a later block changes": { edit: "1.0", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "1.0" },
  "a child, and a block is put above": { edit: "1.0", after: [[["new"], ...start]], now: "2.0" },
  "an empty child, and a later block changes": { edit: "1.1", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "1.1" },
  "one of two equal blocks, and a later one changes": { edit: "3", after: [[["alpha"], beta, ["gamma"], ["same"], ["same!"]]], now: "3", row: 3 },
  "one of two equal blocks, and a new one is put just above it": { edit: "3", after: [[["alpha"], beta, ["gamma"], ["new"], ["same"], ["same"]]], now: "4", row: 3 },
  "one of two equal blocks, and an equal one is put above": { edit: "3", after: [[["same"], ["alpha"], beta, ["same"], ["gamma"], ["same"]]], now: null, row: 3 },
  "its id:: goes and a block with another id:: stands there": { from: named, edit: "1", after: [[["alpha"], [`other\n${U2}`], ["gamma"]]], now: null },
  "its id:: goes and a block without one stands there": { from: named, edit: "1", after: [[["alpha"], ["other"], ["gamma"]]], now: "1", unnamed: true },
  "a child's id:: goes and another block stands there": { from: named, edit: "1.0", after: [[["alpha"], [`beta\n${U1}`, [["other"]]], ["gamma"]]], now: "1.0" },
  "it keeps its id:: and its text changes": { from: named, edit: "1", after: [[["alpha"], [`beta!\n${U1}`, named[1][1]], ["gamma"]]], now: "1" },
  "it is given an id::": { edit: "1", after: [[["alpha"], [`beta\n${U1}`, beta[1]], ["gamma"], ["same"], ["same"]]], now: "1" },
  "a block known by its id:: takes its place with a new text": { from: [["alpha"], ["beta"], [`gamma\n${U2}`]], edit: "1", after: [[["alpha"], [`gamma!\n${U2}`], ["delta"]]], now: null },
};
/** `rows`: a query whose answer has several rows. */
const surfaces = ["main", "ref", "embed", "preview", "query", "rows"] as const;

describe.each(surfaces)("an outside change during an edit in %s", (surface) => {
  it.each(Object.keys(cases))("%s", async (name) => {
    const { edit: opened, from = start, after, now: place, row = 1, unnamed } = cases[name], query = surface === "query" || surface === "rows";
    const loaded = page(from), at = (dto: PageRead, i: number) => surface === "rows" ? dto.blocks : [dto.blocks[i]].filter(Boolean);
    const edit = keyAt(loaded, opened);
    ensurePageLoaded(loaded);
    const [answer, setAnswer] = createSignal({ blocks: at(loaded, row) });
    if (query) ResultsTicket.capture().adopt(answer().blocks);
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => surface === "main"
      ? <Show when={loadedPage("B")} keyed>{(p) => <For each={p.roots}>{(id) => <Block id={id} />}</For>}</Show>
      : <LiveRefGroup readAt={readNow().readAt} page="B" kind="page" path="pages/B.md" blocks={answer().blocks} surface={query ? "query" : surface as "ref"} eager />, root);
    const live = (id: string) => root.querySelector<HTMLElement>(`.ls-block:not(.ref-block)[data-block-id="${id}"]`);
    const type = () => { const editor = maybeEditorIn(root); if (editor) editor.input(`${editor.value()}X`); return !!editor; };
    const typed = () => Object.values(doc.byId).filter(({ raw }) => raw.includes("X")).map(({ id }) => id);
    try {
      await vi.waitFor(() => expect(live(edit)).not.toBeNull());
      const content = live(edit)!.querySelector<HTMLElement>(".block-content")!;
      for (const kind of ["mousedown", "mouseup"]) content.dispatchEvent(new MouseEvent(kind, { bubbles: true, button: 0 }));
      content.click();
      await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
      let dto = loaded;
      for (const trees of after) installPageContent("B", dto = page(trees));
      const now = place === null ? null : keyAt(dto, place);
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(editingId()).toBe(now);
      const stays = now !== null && (surface === "main" || now === edit) && !(unnamed && surface === "embed");
      expect(type()).toBe(stays);
      expect(typed()).toEqual(stays ? [now] : []);
      // What was typed stands on the text the other program wrote, not on the older one.
      const written = (key: string, blocks = dto.blocks): string[] => blocks.flatMap(({ id, raw, children }) => id === key ? [raw.split("\n")[0]] : written(key, children));
      if (stays) expect(doc.byId[now].raw.split("\n")[0]).toBe(`${written(now)[0]}X`);
      if (stays || surface === "main") return;
      // The answer read again shows the block where it is now, with its editor.
      setAnswer({ blocks: surface === "rows" ? dto.blocks : dto.blocks.filter((block) => block.id === now || JSON.stringify(block.children).includes(`"${now}"`)) });
      if (query) ResultsTicket.capture().adopt(answer().blocks);
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(type()).toBe(now !== null);
      expect(typed()).toEqual(now === null ? [] : [now]);
    } finally { dispose(); }
  });
});

it("a row whose text another program rewrote shows the text that stands there", async () => {
  const loaded = page(start), kid = keyAt(loaded, "1.0"), parent = keyAt(loaded, "1");
  ensurePageLoaded(loaded);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <LiveRefGroup readAt={readNow().readAt} page="B" kind="page" path="pages/B.md" blocks={loaded.blocks.slice(0, 3)} surface="ref" eager />, root);
  const live = () => [...root.querySelectorAll<HTMLElement>(".ls-block:not(.ref-block)")].map(el => el.dataset.blockId);
  try {
    await vi.waitFor(() => expect(live()).toContain(kid));
    const content = root.querySelector<HTMLElement>(`[data-block-id="${kid}"] .block-content`)!;
    for (const kind of ["mousedown", "mouseup"]) content.dispatchEvent(new MouseEvent(kind, { bubbles: true, button: 0 }));
    content.click();
    await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
    // Another block takes the parent row's place, and the child under it keeps its text and key.
    installPageContent("B", page([["alpha"], ["stranger", beta[1]], ["gamma"], ["same"], ["same"]]));
    expect(live()).toContain(parent);
    expect(root.textContent).toContain("stranger");
  } finally { dispose(); }
});

it("finding the edited block's keys walks the page once, whatever its depth", () => {
  const work = (depth: number) => {
    const wide: Tree[] = Array.from({ length: 2000 - depth }, (_, i) => [`w${i}`]);
    let deep: Tree = ["deepest"];
    for (let i = 1; i < depth; i++) deep = [`d${i}`, [deep]];
    resetStore();
    file?.graph.free(); file = undefined;
    const loaded = page([...wide, deep]);
    ensurePageLoaded(loaded);
    startEditing(keyAt(loaded, `${wide.length}${".0".repeat(depth - 1)}`), 0);
    const next = page([["changed"], ...wide.slice(1), deep]);
    let seen = 0;
    const spies = (["findIndex", "filter", "some", "every", "map", "forEach"] as const).map(name => {
      const real = Array.prototype[name] as (...args: unknown[]) => unknown;
      return vi.spyOn(Array.prototype, name).mockImplementation(function (this: unknown[], ...args: unknown[]) { seen += this.length; return real.apply(this, args); } as never);
    });
    try { installPageContent("B", next); } finally { spies.forEach(spy => spy.mockRestore()); }
    expect(editingId()).not.toBeNull();
    return seen;
  };
  const shallow = work(1);
  expect(work(100)).toBeLessThan(shallow * 1.5);
});
