// "Can the user edit this page": the owner's answer over the page kinds, and
// the write gate's answer beside it. Every window affordance of a page asks
// pageEditable; every write asks pageWritable.
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { createMemo, createRoot } from "solid-js";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { setGraphConfigProblem } from "../graphConfig";
import { deletePage, pageEditable, propertyHomeEditable, resetStore, tryFreezeGraphRewrite } from "./index";
import { pageWritable } from "./edits/properties";
import { loadGuidePages, loadRoutedPage } from "./workingSet";
import { bindTestHost } from "./host/wiring.test.support";
import type { PageOperation } from "../interface/ipc.gen";

type Kind = "ordinary" | "journal" | "guide" | "read-only file" | "config.edn unreadable" | "not loaded" | "delete in flight" | "graph rewrite";

beforeAll(() => initParser());
afterEach(() => { setGraphConfigProblem(null); resetStore(); vi.restoreAllMocks(); });

const page = (name: string, extra: object = {}) => ({ name, kind: "page", title: name, id: `pages/${name}.md`, rev: "r1", pre_block: null,
  blocks: [{ id: `${name}-b`, raw: "text", collapsed: false, children: [] }], ...extra }) as never;

/** Puts page "P" in the state of `kind`; returns a release for the states that hold. */
async function arrange(kind: Kind): Promise<() => Promise<void>> {
  if (kind === "not loaded") return async () => {};
  if (kind === "guide") loadGuidePages([page("P")]);
  else loadRoutedPage(page("P", kind === "journal" ? { kind: "journal" } : kind === "read-only file" ? { read_only: true } : {}));
  if (kind === "config.edn unreadable") setGraphConfigProblem({ kind: "config-read", message: "unreadable" });
  if (kind === "graph rewrite") { const thaw = tryFreezeGraphRewrite()!; return async () => thaw(); }
  if (kind === "delete in flight") {
    await bindTestHost();
    let answer!: (op: PageOperation) => void;
    const remove = vi.spyOn(backend(), "pageDelete").mockImplementation(() => new Promise((done) => { answer = done; }));
    const deleting = deletePage("P", "page", "pages/P.md");
    await vi.waitFor(() => expect(remove).toHaveBeenCalledOnce());
    return async () => { answer("refused"); await deleting; };
  }
  return async () => {};
}

it.each<[Kind, boolean, boolean]>([
  // kind, pageEditable (every affordance), pageWritable (every write)
  ["ordinary", true, true],
  ["journal", true, true],
  ["guide", false, false],
  ["read-only file", false, false],
  ["config.edn unreadable", false, false],
  ["not loaded", false, false],
  ["delete in flight", false, false],
  // The graph-wide rewrite holds writes only: affordances keep their answer
  // (it is not reactive, so hiding them would outlast the rewrite).
  ["graph rewrite", true, false],
])("%s: editable %s, writable %s", async (kind, editable, writable) => {
  const release = await arrange(kind);
  try {
    expect(pageEditable("P")).toBe(editable);
    expect(pageWritable("P")).toBe(writable);
    expect(propertyHomeEditable({ kind: "page", name: "P" })).toBe(editable);
    if (kind !== "not loaded") expect(propertyHomeEditable({ kind: "block", id: "P-b" })).toBe(editable);
  } finally { await release(); }
});

it("a missing property home is not editable", () => {
  expect(propertyHomeEditable(null)).toBe(false);
  expect(propertyHomeEditable({ kind: "block", id: "gone" })).toBe(false);
});

it("is reactive: an affordance follows the page loading and config.edn failing and recovering", () => {
  createRoot(dispose => {
    const editable = createMemo(() => pageEditable("P"));
    expect(editable()).toBe(false);
    loadRoutedPage(page("P"));
    expect(editable()).toBe(true);
    setGraphConfigProblem({ kind: "config-read", message: "unreadable" });
    expect(editable()).toBe(false);
    setGraphConfigProblem(null);
    expect(editable()).toBe(true);
    dispose();
  });
});

it("is reactive: an affordance hides while a delete is in flight and returns when it is refused", async () => {
  loadRoutedPage(page("P"));
  await bindTestHost();
  let answer!: (op: PageOperation) => void;
  const remove = vi.spyOn(backend(), "pageDelete").mockImplementation(() => new Promise((done) => { answer = done; }));
  await createRoot(async dispose => {
    const editable = createMemo(() => pageEditable("P"));
    expect(editable()).toBe(true);
    const deleting = deletePage("P", "page", "pages/P.md");
    await vi.waitFor(() => expect(remove).toHaveBeenCalledOnce());
    expect(editable()).toBe(false);
    answer("refused");
    expect(await deleting).toBe(false);
    expect(editable()).toBe(true);
    dispose();
  });
});
