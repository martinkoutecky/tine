import { maybeEditorIn } from "../../tests/editorDriver";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal, For, Show } from "solid-js";
import { initParser } from "../../text/parse";
import { ensurePageLoaded, loadedPage, resetStore, ResultsTicket } from "../../document";
import { doc } from "../../document/model";
import { installPageContent } from "../../document/workingSet";
import { editingId, endEdit } from "../../document/editorController";
import { Block } from "../../render/BlockView";
import { LiveRefGroup } from "./LiveRefGroup";
import type { BlockDto, PageDto } from "../../types";

// While a block is edited, the file changes outside. The editor may continue only on that same block: its text
// stands once in both versions, or nothing before it changed and it is not pushed away. A row that names it keeps its editor; a moved block
// gets it back when the answer is read again; otherwise the editor closes. No keystroke reaches another block.
beforeAll(initParser);
afterEach(() => { endEdit("blur"); resetStore(); vi.restoreAllMocks(); document.body.replaceChildren(); });
type Tree = [string, Tree[]?];
/** Keys as the store gives them: by place. */
const keyed = (trees: Tree[], at = "k"): BlockDto[] => trees.map(([raw, kids = []], i) => ({ id: `${at}${i}`, raw, collapsed: false, children: keyed(kids, `${at}${i}.`) }));
const page = (stamp: string, trees: Tree[]): PageDto & { id: string } => ({ id: "pages/B.md", name: "B", title: "B", kind: "page", format: "md", pre_block: null, blocks: keyed(trees), rev: stamp, stamp });
const start: Tree[] = [["alpha"], ["beta", [["kid"], [""]]], ["gamma"], ["same"], ["same"]];
const beta: Tree = start[1];

/** `now`: the key the edited block has after each change; null when the change does not tell. */
const cases: Record<string, { edit: string; after: Tree[][]; now: string | null; row?: number }> = {
  "a later block changes": { edit: "k1", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "k1" },
  "an earlier block changes": { edit: "k1", after: [[["alpha!"], beta, ["gamma"], ["same"], ["same"]]], now: "k1" },
  "two changes, before the answer is read": { edit: "k1", after: [[["alpha!"], beta, ["gamma"], ["same"], ["same"]], [["alpha!"], beta, ["gamma!"]]], now: "k1" },
  "its own text changes": { edit: "k1", after: [[["alpha"], ["beta!", beta[1]], ["gamma"], ["same"], ["same"]]], now: "k1" },
  "its own and a later text change together": { edit: "k1", after: [[["alpha"], ["beta!", beta[1]], ["gamma!"], ["same"], ["same"]]], now: "k1" },
  "a block is put above": { edit: "k1", after: [[["new"], ...start]], now: "k2" },
  "a block above goes": { edit: "k1", after: [start.slice(1)], now: "k0" },
  "another block takes its place": { edit: "k1", after: [[["alpha"], ["gamma"], beta]], now: "k2" },
  "it is deleted": { edit: "k1", after: [[["alpha"], ["gamma"], ["same"], ["same"]]], now: null },
  "its text changes and a block is put above": { edit: "k1", after: [[["new"], ["alpha"], ["beta!"], ["gamma"]]], now: null },
  "its text changes and a block is put just above it": { edit: "k1", after: [[["alpha"], ["new"], ["beta!"], ["gamma"]]], now: null },
  "a child, and a later block changes": { edit: "k1.0", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "k1.0" },
  "a child, and a block is put above": { edit: "k1.0", after: [[["new"], ...start]], now: "k2.0" },
  "an empty child, and a later block changes": { edit: "k1.1", after: [[["alpha"], beta, ["gamma!"], ["same"], ["same"]]], now: "k1.1" },
  "one of two equal blocks, and a later one changes": { edit: "k3", after: [[["alpha"], beta, ["gamma"], ["same"], ["same!"]]], now: "k3", row: 3 },
  "one of two equal blocks, and a new one is put just above it": { edit: "k3", after: [[["alpha"], beta, ["gamma"], ["new"], ["same"], ["same"]]], now: null, row: 3 },
  "one of two equal blocks, and an equal one is put above": { edit: "k3", after: [[["same"], ["alpha"], beta, ["same"], ["gamma"], ["same"]]], now: null, row: 3 },
};
/** `rows`: a query whose answer has several rows. */
const surfaces = ["main", "ref", "embed", "preview", "query", "rows"] as const;

describe.each(surfaces)("an outside change during an edit in %s", (surface) => {
  it.each(Object.keys(cases))("%s", async (name) => {
    const { edit, after, now, row = 1 } = cases[name], query = surface === "query" || surface === "rows";
    const loaded = page("s0", start), at = (dto: PageDto, i: number) => surface === "rows" ? dto.blocks : [dto.blocks[i]].filter(Boolean);
    ensurePageLoaded(loaded);
    const [answer, setAnswer] = createSignal({ stamp: "s0", blocks: at(loaded, row) });
    if (query) ResultsTicket.capture().adopt(answer().blocks);
    const root = document.body.appendChild(document.createElement("div"));
    const dispose = render(() => surface === "main"
      ? <Show when={loadedPage("B")} keyed>{(p) => <For each={p.roots}>{(id) => <Block id={id} />}</For>}</Show>
      : <LiveRefGroup page="B" kind="page" path="pages/B.md" blocks={answer().blocks} stamp={answer().stamp} surface={query ? "query" : surface as "ref"} eager />, root);
    const live = (id: string) => root.querySelector<HTMLElement>(`.ls-block:not(.ref-block)[data-block-id="${id}"]`);
    const type = () => { const editor = maybeEditorIn(root); if (editor) editor.input(`${editor.value()}X`); return !!editor; };
    const typed = () => Object.values(doc.byId).filter(({ raw }) => raw.endsWith("X")).map(({ id }) => id);
    try {
      await vi.waitFor(() => expect(live(edit)).not.toBeNull());
      const content = live(edit)!.querySelector<HTMLElement>(".block-content")!;
      for (const kind of ["mousedown", "mouseup"]) content.dispatchEvent(new MouseEvent(kind, { bubbles: true, button: 0 }));
      content.click();
      await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
      let dto = loaded;
      after.forEach((trees, i) => installPageContent("B", dto = page(`s${i + 1}`, trees)));
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(editingId()).toBe(now);
      const stays = now !== null && (surface === "main" || now === edit);
      expect(type()).toBe(stays);
      expect(typed()).toEqual(stays ? [now] : []);
      if (stays || surface === "main") return;
      // The answer read again shows the block where it is now, with its editor.
      const root0 = now?.split(".")[0];
      setAnswer({ stamp: `s${after.length}`, blocks: surface === "rows" ? dto.blocks : dto.blocks.filter(({ id }) => id === root0) });
      if (query) ResultsTicket.capture().adopt(answer().blocks);
      await new Promise(resolve => setTimeout(resolve, 0));
      expect(type()).toBe(now !== null);
      expect(typed()).toEqual(now === null ? [] : [now]);
    } finally { dispose(); }
  });
});

it("only the edited row and its ancestors stay live; every other row waits for its answer", async () => {
  const loaded = page("s0", start);
  ensurePageLoaded(loaded);
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <LiveRefGroup page="B" kind="page" path="pages/B.md" blocks={loaded.blocks.slice(0, 3)} stamp="s0" surface="ref" eager />, root);
  const live = () => [...root.querySelectorAll<HTMLElement>(".ls-block:not(.ref-block)")].map(el => el.dataset.blockId);
  try {
    await vi.waitFor(() => expect(live()).toContain("k1.0"));
    const content = root.querySelector<HTMLElement>('[data-block-id="k1.0"] .block-content')!;
    for (const kind of ["mousedown", "mouseup"]) content.dispatchEvent(new MouseEvent(kind, { bubbles: true, button: 0 }));
    content.click();
    await vi.waitFor(() => expect(maybeEditorIn(root)).not.toBeNull());
    // The parent row's place goes to another block, and the child under it keeps its text and key.
    installPageContent("B", page("s1", [["alpha"], ["stranger", beta[1]], ["beta"], ["gamma"]]));
    expect(live()).not.toContain("k1");
    expect(root.textContent).not.toContain("stranger");
  } finally { dispose(); }
});
