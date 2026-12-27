// What is typed into a box that waits for its button, over made-up sequences: type, leave, send, save, a save that
// fails, Undo, delete, move to another page, another program putting another block at the same place, its version
// taken, a restart, a second window. After each step, for a reply, a formula and a query as text:
// - a typed text is gone only when another was typed over it, or a file that Tine wrote held it;
// - it stands in no box but that of the block it was typed for;
// - one that was sent and is not in the page any more waits again.
// KEPT_SEQUENCES=<how many> runs more of them, KEPT_SEED=<n> only one.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { For } from "solid-js";
import { backend } from "./interface/backend";
import { installDiskHost } from "./diskHost.test.support";
import { acceptPageMoves, bindTestHost } from "./document/host/wiring.test.support";
import { loadSingle, resetStore } from "./document/workingSet";
import { endEdit } from "./document/editorController";
import { deleteBlock, flushPage, isConflicted, isDirty, loadedPage, node, resolveConflict, undo } from "./document";
import { moveBlocksRelative } from "./document/edits/moves";
import { setGraphMeta } from "./graphSession";
import { clearTransientLayersForTest } from "./actions/transientLayers";
import { FormulaEditor } from "./sheet/FormulaEditor";
import { closeFormulaEditor, openFormulaEditor } from "./ui";
import { CommentSurface } from "./comments/view/CommentSurface";
import { Block } from "./render/BlockView";
import { initParser, blockRegions } from "./text/parse";
import { blockRunResult } from "./tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "./query/queryResultCache";
import { resetQueryTextOpenForTests } from "./prefs/navSettings";
import { setToasts } from "./toasts";
import { flushKeptTexts, loadKeptTexts, resetKeptTextsForTests, waitingTexts } from "./keptText";
import type { Filter, Query } from "./query/queryIr";
import type { BlockDto, GraphMeta, PageRead } from "./types";

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
const $ = <E extends HTMLElement>(selector: string) => document.querySelector<E>(selector);
const block = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, children, collapsed: false,
  properties: blockRegions(raw, "md").properties.filter((p) => p.primary).map((p) => [p.key, p.value]) } as unknown as BlockDto);
const put = (field: HTMLTextAreaElement, text: string) => { field.focus(); field.value = text; field.dispatchEvent(new Event("input", { bubbles: true })); };

const leaf = (text: string): Filter => ({ kind: "leaf", leaf: { kind: "attr", attr: "content", op: "eq", value: { kind: "text", text } } });
const wordsOf = (filter: Filter): string[] => filter.kind === "and" ? filter.items.flatMap(wordsOf)
  : filter.kind === "leaf" && filter.leaf.kind === "attr" && filter.leaf.value.kind === "text" ? [filter.leaf.value.text] : [];
const said = (...words: string[]) => `@block and ${words.map((word) => `content = '${word}'`).join(" and ")}`;
const read = (text: string): Query => ({ anchor: "block", filter: { kind: "and", items: [...text.matchAll(/content = '(\w+)'/g)].map((found) => leaf(found[1])) },
  diagnostics: [], source: { kind: "tql", original: text, og_options: "" } });

/** One kind of box. `p` is the block that is deleted and moved, with everything in it. */
interface Kind {
  /** The block `p`; `n` tells one block from every other. */
  blocks(n: number): BlockDto;
  /** The number of the block that the box stands at, as its page reads now. */
  at: string;
  text(k: number): string;
  /** Come to the box; null when it is not there. */
  open(): Promise<HTMLTextAreaElement | null>;
  /** The field while it is on screen. */
  field(): HTMLTextAreaElement | null;
  leave(): void;
  send(): Promise<void>;
}
const inSight = () => node("p") !== undefined;
const KINDS: Record<string, Kind> = {
  reply: {
    blocks: (n) => block("p", "first then last", [block("box", `Needle ${n}\ntine.quote:: first`)]), at: "box",
    text: (k) => `text ${k}`,
    field: () => $('textarea.comment-reply-draft[data-reply-root="box"]'),
    async open() { const field = this.field(); field?.focus(); return field; },
    leave() { this.field()?.blur(); },
    async send() { this.field()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true })); await wait(5); },
  },
  formula: {
    blocks: (n) => block("p", `Table ${n}\ntine.view:: table\ntine.formula.sum:: owner`), at: "p",
    text: (k) => `owner + ${k}`,
    field: () => $("textarea.formula-editor-textarea"),
    async open() {
      if (this.field()) return this.field();
      const expr = /^tine\.formula\.sum:: ?(.*)$/m.exec(node("p")?.raw ?? "")?.[1].replace(/^"|"$/g, "");
      if (expr === undefined) return null;
      openFormulaEditor({ mode: "edit", ownerId: "p", x: 10, y: 10, expr, formulas: [["sum", expr]], fields: [], name: "sum", home: { kind: "block", id: "p" } });
      await wait(5);
      if (!this.field()) $(".formula-editor-raw-toggle")?.click();
      return this.field();
    },
    leave: closeFormulaEditor,
    async send() { $<HTMLFormElement>(".formula-editor form")?.requestSubmit(); await wait(5); },
  },
  query: {
    blocks: (n) => block("p", `Query ${n} {{tine-query ${said("one")}}}`), at: "p",
    text: (k) => said(`w${k}`),
    field: () => $(".query-text-pane-input"),
    async open() {
      if (!inSight() || this.field()) return this.field();
      const until = async <T,>(find: () => T | null | undefined) => { for (let i = 0; i < 60; i++) { const found = find(); if (found) return found; await wait(5); } return null; };
      const menu = await until(() => $(".qc-actions > summary"));
      if (menu && !menu.closest("details")!.open) menu.click();
      (await until(() => [...document.querySelectorAll<HTMLButtonElement>("button")].filter((one) => one.textContent!.trim() === "Edit as text").at(-1)))?.click();
      await until(() => this.field()?.value);
      return this.field();
    },
    leave() { this.field()?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); },
    async send() { await wait(200); $<HTMLButtonElement>(".query-text-pane-save")?.click(); await wait(10); },
  },
};

let dispose: (() => void) | undefined;
function killed(): void {
  dispose?.(); dispose = undefined;
  closeFormulaEditor(); clearTransientLayersForTest(); resetKeptTextsForTests(); resetSharedQueryResultsForTests(); resetStore();
  document.body.innerHTML = "";
}
beforeAll(async () => { await initParser(); HTMLElement.prototype.scrollIntoView = () => {}; localStorage.setItem("tine.comment-name-asked", "1"); });
afterEach(async () => {
  endEdit("page-navigation");
  killed();
  vi.restoreAllMocks();
  for (const { id, rev } of (await backend().keptTexts("g")).texts) await backend().dropKeptText("g", id, [rev]);
  setToasts([]); setGraphMeta(null);
});

/** The numbers 0..below, the same ones for the same seed. */
const dice = (seed: number) => (below: number) => {
  seed = seed + 0x6d2b79f5 | 0;
  let t = Math.imul(seed ^ seed >>> 15, 1 | seed);
  t = t + Math.imul(t ^ t >>> 7, 61 | t) ^ t;
  return ((t ^ t >>> 14) >>> 0) % below;
};
const STEPS = ["type", "type", "type", "leave", "send", "send", "save", "fail", "undo", "undo", "delete", "move", "outside", "outside", "theirs", "restart", "window"] as const;

async function run(kind: Kind, seed: number): Promise<void> {
  const roll = dice(seed), done: string[] = [];
  const disk = { P: undefined as unknown as PageRead, Q: undefined as unknown as PageRead };
  let blocks = 1, texts = 100, revs = 0, failing = false;
  /** Every typed text that is not typed over, with the number of its block. */
  const typed = new Map<string, number>();
  /** What another window typed: it is in its file, and this window can go on without it until the next start. */
  const theirs = new Set<string>();
  /** All that Tine wrote into a file. */
  let written = "";
  const pageOf = (name: string, of: BlockDto[]) => ({ id: `pages/${name}.md`, rev: `r${++revs}`, name, title: name, kind: "page", format: "md", pre_block: null, blocks: of }) as unknown as PageRead;
  disk.P = pageOf("P", [block("top", "top"), kind.blocks(blocks)]);
  disk.Q = pageOf("Q", [block("q", "there")]);
  const nameOf = (key: string) => key.includes("/Q") ? "Q" as const : "P" as const;
  const start = async () => {
    vi.restoreAllMocks();
    vi.spyOn(backend(), "graphBindingGeneration").mockReturnValue(11);
    vi.spyOn(backend(), "queryFacets").mockResolvedValue([]);
    vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
    vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false);
    vi.spyOn(backend(), "parseQuery").mockImplementation(async (text) => ({ query: read(text), view: {} }));
    vi.spyOn(backend(), "printQuery").mockImplementation(async (query) => said(...wordsOf(query.filter)));
    vi.spyOn(backend(), "getPage").mockImplementation(async (name) => structuredClone(disk[name as "P"] ?? null));
    const host = await bindTestHost();
    for (const page of [disk.Q, disk.P]) loadSingle(structuredClone(page));
    installDiskHost(host, { read: (key) => structuredClone(disk[nameOf(key)]), write: (key, dto) => {
      if (failing) throw new Error("disk full");
      disk[nameOf(key)] = { ...structuredClone(dto), id: key, rev: `r${++revs}` } as PageRead;
      written += JSON.stringify(dto.blocks);
      return disk[nameOf(key)].rev!;
    } }, { retryFailed: true });
    acceptPageMoves();
    setGraphMeta({ key: "g", root: "/g" } as unknown as GraphMeta);
    resetQueryTextOpenForTests(true);
    await loadKeptTexts();
    const root = document.createElement("main");
    root.className = "main-content"; root.dataset.paneId = "main";
    document.body.append(root);
    Object.defineProperty(root, "clientWidth", { value: 1400 });
    dispose = render(() => <><For each={["P", "Q"]}>{(name) => <CommentSurface main page={loadedPage(name)}><For each={loadedPage(name)?.roots}>{(id) => <Block id={id} />}</For></CommentSurface>}</For><FormulaEditor /></>, root);
    await wait(20);
  };
  const files = async () => (await backend().keptTexts("g")).texts;
  const numberHere = () => Number(/^\w+ (\d+)/.exec(node(kind.at)?.raw ?? "")?.[1]);
  const pageNow = () => node("p")?.page as "P" | "Q" | undefined;
  const steps: Record<typeof STEPS[number], () => Promise<unknown> | unknown> = {
    async type() {
      const field = await kind.open();
      if (!field) return;
      const over = field.value, text = kind.text(++texts);
      if (typed.get(over) === numberHere()) typed.delete(over);
      put(field, text);
      if (kind.field()?.value === text) typed.set(text, numberHere());
      done.push(`(${text} at ${numberHere()}${over && ` over ${over}`})`);
    },
    leave: () => kind.leave(),
    async send() { if (await kind.open()) await kind.send(); },
    async save() { failing = false; for (const name of ["P", "Q"]) await flushPage(name); },
    fail: () => { failing = true; },
    undo: () => { undo(); },
    delete: () => { if (inSight()) deleteBlock("p"); },
    async move() { if (inSight()) await moveBlocksRelative(["p"], pageNow() === "P" ? "q" : "top", "after"); },
    outside() {
      // Another block, or the same with one above it, on the page where it is or was last.
      const name = pageNow() ?? "P", other = roll(2) === 0;
      const rest = disk[name].blocks.filter(({ id }) => id !== "p"), was = disk[name].blocks.find(({ id }) => id === "p");
      const now = pageOf(name, [block(`new${++revs}`, "written outside"), ...rest, ...other ? [kind.blocks(++blocks)] : was ? [was] : []]);
      disk[name] = now;
      done.push(other ? `(another: ${blocks})` : "(the same)");
      if (!isDirty(name) && !isConflicted(name)) loadSingle(structuredClone(now));
    },
    async theirs() { for (const name of ["P", "Q"]) if (isConflicted(name)) await resolveConflict(name, "disk"); },
    async restart() { await flushKeptTexts(); killed(); failing = false; theirs.clear(); await start(); },
    async window() {
      const at = roll(3), all = await files(), of = all[at], text = kind.text(++texts);
      if (!of || !typed.has(of.text)) return;
      if (!await backend().keepText("g", { ...of, rev: `w${++revs}`, text, at: Date.now() }, [of.rev])) return;
      typed.set(text, typed.get(of.text)!);
      typed.delete(of.text);
      theirs.add(text);
      done.push(`(${text} over ${of.text})`);
      await loadKeptTexts();
    },
  };
  await start();
  for (let i = 0; i < 14; i++) {
    const step = STEPS[roll(STEPS.length)];
    done.push(step);
    await steps[step]();
    await wait(5);
    const story = `seed ${seed}: ${done.join(", ")}`;
    await flushKeptTexts();
    // It is nowhere but in its own box.
    const shown = kind.field()?.value ?? "";
    if (typed.has(shown)) expect(typed.get(shown), `${story}\n${shown} stands at another block`).toBe(numberHere());
    // It is kept, or it was in a file.
    const kept = new Set((await files()).map(({ text }) => text));
    for (const text of typed.keys()) if (!kept.has(text)) {
      const word = /w?\d+/.exec(text.replace(/^.*content = /, ""))![0];
      expect(written.includes(text) || written.includes(word), `${story}\n${text} is in no place`).toBe(true);
      typed.delete(text);
    }
    // It waits, or what it was sent to can still be saved.
    await vi.waitFor(() => {
      const waiting = new Set(waitingTexts().map(({ text }) => text)), pages = JSON.stringify(["top", "q", "p", "box"].flatMap((id) => [node(id)?.raw, ...node(id)?.children.map((child) => node(child)?.raw) ?? []]));
      for (const text of typed.keys()) if (kept.has(text) && !waiting.has(text) && !theirs.has(text)) expect(pages, `${story}\n${text} neither waits nor is in the page`).toContain(/w?\d+/.exec(text.replace(/^.*content = /, ""))![0]);
    }, { timeout: 3000 });
  }
}

const one = process.env.KEPT_SEED, many = Number(process.env.KEPT_SEQUENCES ?? 6);
it.each(Object.keys(KINDS).flatMap((kind) => (one ? [Number(one)] : Array.from({ length: many }, (_, seed) => seed + 1)).map((seed) => [kind, seed] as const)))("%s, sequence %i", async (kind, seed) => {
  await run(KINDS[kind], seed);
}, 30000);
