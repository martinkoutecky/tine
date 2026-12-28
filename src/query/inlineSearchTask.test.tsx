import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { ensurePageLoaded, resetStore } from "../document";
import { doc } from "../document/model";
import { loadSingle } from "../document/workingSet";
import { Block } from "../render/BlockView";
import { setToasts, toasts } from "../toasts";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import type { BlockDto, PageDto } from "../types";
import type { ParsedQuery } from "./queryIr";

beforeAll(initParser);
const disposals: (() => void)[] = [];
afterEach(() => {
  disposals.splice(0).forEach(dispose => dispose());
  resetSharedQueryResultsForTests(); resetStore(); vi.restoreAllMocks(); setToasts([]); document.body.replaceChildren();
});

const U = "4e719cb2-ec4b-4ff7-9fd9-8f3ae6dfffea";
const path = "pages/Source.md";
const task = (id: string, text: string, repeated: boolean) => ({
  id, raw: `TODO ${text}${repeated ? `\nid:: ${U}` : ""}`, marker: "TODO", collapsed: false, children: [], breadcrumb: [] as string[],
  ...(repeated ? { properties: [["id", U]] as [string, string][] } : { has_id: false }),
});
const source = (rev: string, blocks: BlockDto[]): PageDto & { id: string } =>
  ({ id: path, name: "Source", title: "Source", kind: "page", format: "md", pre_block: null, blocks, rev });

/** A page's inline query in its Search presentation, showing both tasks of page Source at outline s0. */
async function shown(kind: "native" | "DSL", rows: ReturnType<typeof task>[]) {
  const form = kind === "native" ? '(search "TODO")' : "(task TODO)";
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({
    query: { anchor: "block", filter: { kind: "raw", text: form, diagnostic_kind: "not_applicable" }, diagnostics: [], source: { kind: "og", original: form, og_options: "" } },
    view: { view: "search" }, legacy_table: false,
  } as ParsedQuery);
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([{ page: "Source", kind: "page", path, format: "md", blocks: rows, ...readNow() }]) });
  const search = vi.spyOn(backend(), "runGraphSearch").mockResolvedValue({ rev: "0", answer: {
    hits: rows.map(block => ({ entity: "block" as const, page: "Source", kind: "page" as const, path, block, is_comment: false, score: 0,
      match_class: "body_evidence" as const, display_text: block.raw, evidence: [] })),
    diagnostics: [], explanation: { branches: [] }, has_more: { pages: false, blocks: false }, cancelled: false,
  } });
  loadSingle({ name: "Host", title: "Host", kind: "page", format: "md", pre_block: null,
    blocks: [{ id: "query", raw: `{{query ${form}}}\ntine.view:: search`, collapsed: false, children: [] }] });
  const root = document.createElement("div"); document.body.append(root);
  disposals.push(render(() => <Block id="query" />, root));
  await vi.waitFor(() => expect(root.querySelectorAll(".query-search-hit .block-task-checkbox")).toHaveLength(2));
  expect(search).toHaveBeenCalledTimes(kind === "native" ? 1 : 0);
  return () => root.querySelectorAll(".query-search-hit .block-task-checkbox")[1]
    .dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
}

const cases = (["native", "DSL"] as const).flatMap(kind => [false, true].flatMap(repeated => [false, true].map(loaded => ({ kind, repeated, loaded }))));

it.each(cases)("an inline Search result's task ticks its block on an unchanged page ($kind, repeated id: $repeated, loaded: $loaded)", async ({ kind, repeated, loaded }) => {
  const rows = [task("a", "alpha", repeated), task("b", "beta", repeated)], page = source("s0", rows);
  for (const read of ["getPage", "getPageByPath"] as const) vi.spyOn(backend(), read).mockResolvedValue(page);
  if (loaded) ensurePageLoaded(page);
  const tick = await shown(kind, rows);
  tick();
  await vi.waitFor(() => expect(doc.byId.b?.raw).toContain("DONE beta"));
  expect(doc.byId.a.raw).toContain("TODO alpha");
  expect(toasts()).toEqual([]);
});

it.each(cases)("an inline Search result's task, its page changed outside, ticks its own block or nothing ($kind, repeated id: $repeated, loaded: $loaded)", async ({ kind, repeated, loaded }) => {
  const rows = [task("a", "alpha", repeated), task("b", "beta", repeated)];
  // The core's keys: a block keeps its own, and one of two with the same `id::` gets a new one.
  const [a, b] = repeated ? ["a2", "b2"] : ["a", "b"];
  const page = source("outside", [task("n", "inserted", repeated), task(a, "alpha", repeated), task(b, "beta", repeated)]);
  for (const read of ["getPage", "getPageByPath"] as const) vi.spyOn(backend(), read).mockResolvedValue(page);
  const tick = await shown(kind, rows);
  if (loaded) ensurePageLoaded(page);
  tick();
  if (repeated) await vi.waitFor(() => expect(toasts()).toHaveLength(1));
  else await vi.waitFor(() => expect(doc.byId.b?.raw).toContain("DONE beta"));
  const kept = page.blocks.slice(0, repeated ? 3 : 2);
  expect(kept.map(block => doc.byId[block.id].raw)).toEqual(kept.map(block => block.raw));
  expect(toasts()).toHaveLength(repeated ? 1 : 0);
});
