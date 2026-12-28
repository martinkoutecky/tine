import { readNow } from "../../tests/shownNow.test.support";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";
import { invalidateBinding } from "../../binding";
import { ShareDialog, SHARE_REVIEW_DEBOUNCE_MS } from "./ShareDialog";
import { closeQueryExport, queryExportRequest } from "../../ui";
import { closeQuickShare, closeShareDialog, openShareDialog, queryExportAfter, quickShareDefinition, quickShareRequest, shareTarget } from "../../shareState";
import { clearTransientLayersForTest } from "../../actions/transientLayers";
import { setToasts } from "../../toasts";
import { blockRunResult } from "../../tests/queryReadingsTestkit";
import { resetSharedQueryResultsForTests } from "../../query/queryResultCache";

const doc = vi.hoisted(() => ({
  appended: [] as [string, string, unknown][],
  properties: new Map<string, string>(),
  set: [] as [string, string, string | null][],
  writable: true,
}));
vi.mock("../../document", async (original) => ({
  ...await original<typeof import("../../document")>(),
  appendQueryBlock: vi.fn(async (page: string, query: string, properties: unknown) => { doc.appended.push([page, query, properties]); return true; }),
  blockProperty: (id: string, key: string) => doc.properties.get(`${id}\0${key}`) ?? null,
  blockWritable: () => doc.writable,
  setBlockProperty: (id: string, key: string, value: string | null) => { doc.set.push([id, key, value]); },
}));
vi.mock("../../exportsPage", async (original) => ({
  ...await original<typeof import("../../exportsPage")>(),
  ensureExportsPage: vi.fn(async () => "Exports"),
}));
vi.mock("../../owned", async (orig) => ({ ...await orig<typeof import("../../owned")>(), graphOwner: () => () => true }));
vi.mock("../../query/QueryBuilderView", () => ({
  QueryBuilder: (props: { session: () => { query: { anchor: string } } | undefined; onChange: (next: unknown) => void }) => (
    <div data-testid="builder" data-anchor={props.session()?.query.anchor ?? "none"}>
      <button
        type="button"
        data-testid="edit"
        onClick={() => props.onChange({ query: { anchor: "page", filter: { kind: "true" }, source: { kind: "builder" } }, view: {} })}
      >
        edit
      </button>
    </div>
  ),
}));

const tick = () => new Promise((r) => setTimeout(r, 0));
const settle = async () => { for (let i = 0; i < 6; i++) await tick(); };
let dispose: (() => void) | undefined;
const spyPlan = () => vi.spyOn(backend(), "publishQueryPlan");

const planOf = (extra: Record<string, unknown> = {}) => ({
  anchor: "page",
  rowCount: 1,
  pages: [{ name: "Project", path: "pages/Project.md", journal: false }],
  leftOut: [],
  selectsHostPage: false,
  folder: "project",
  fingerprint: "reviewed",
  path: "/graph/published-queries/project",
  exists: false,
  suggestedFolder: null,
  ...extra,
});

const blockTarget = (macro: string, extra: Record<string, unknown> = {}) => ({
  macro,
  query: {
    argument: macro.replace(/^\{\{\S+ |\}\}$/g, ""),
    dialect: "macro_tql",
    properties: [["tine.view", "table"]],
    currentPage: "Notes",
    hostBlockId: "block-1",
    name: "My query",
    ...extra,
  } as never,
});

const radios = (root: HTMLElement, name: string) => [...document.querySelectorAll<HTMLInputElement>(`input[name="${name}"]`)];
const exportButton = (root: HTMLElement) => document.querySelector<HTMLButtonElement>(".share-export")!;

async function open(target: Parameters<typeof openShareDialog>[0]) {
  const root = document.createElement("div");
  document.body.append(root);
  openShareDialog(target);
  dispose = render(() => <ShareDialog target={shareTarget} />, root);
  await settle();
  return root;
}

beforeEach(() => {
  doc.appended.length = 0;
  doc.properties.clear();
  doc.set.length = 0;
  doc.writable = true;
  resetSharedQueryResultsForTests();
  vi.spyOn(backend(), "printQuery").mockImplementation(async (query) =>
    query.anchor === "page" && query.filter.kind === "leaf" && query.filter.leaf.kind === "attr" && query.filter.leaf.value.kind === "text"
      ? `@page and name = '${query.filter.leaf.value.text}'` : "@page");
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (source: string) => {
    const named = /name = '([^']*)'/.exec(source);
    return {
      query: named
        ? { anchor: "page", filter: { kind: "leaf", leaf: { kind: "attr", attr: "name", op: "eq", value: { kind: "text", text: named[1] } } }, source: { kind: "tql", original: source } }
        : source.includes("@page")
          ? { anchor: "page", filter: { kind: "true" }, source: { kind: "tql", original: source } }
          : { anchor: "block", filter: { kind: "true" }, source: { kind: "og", original: source } },
      view: {},
    } as never;
  });
  vi.spyOn(backend(), "queryOgExpressible").mockResolvedValue(false as never);
  spyPlan().mockResolvedValue(planOf() as never);
  vi.spyOn(backend(), "queryRun").mockImplementation(async (query) =>
    query.anchor === "page"
      ? {
          rev: "0",
          answer: {
            anchor: "page",
            pages: [{ path: "pages/Edited.md", name: "Edited", kind: "page", properties: [] }],
            diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 1, matched_total: 1, exceeded: false,
          },
        }
      : {
          rev: "0",
          answer: blockRunResult([{
            page: "P",
            kind: "page",
            format: "md",
            blocks: [{ id: "block-1", raw: "TODO [#A] work\nowner:: team", marker: "TODO", collapsed: false, children: [] }], ...readNow(),
          }]),
        });
});

afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  closeShareDialog();
  closeQuickShare();
  closeQueryExport();
  clearTransientLayersForTest();
  resetSharedQueryResultsForTests();
  setToasts([]);
  vi.restoreAllMocks();
});

describe("ShareDialog live QueryLivePreview mount (no host exclusion)", () => {
  it("renders the live preview row without writing before export and updates the block on unchanged folder output", async () => {
    const root = await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });
    expect(document.querySelector(".qs-live")?.textContent).not.toContain("owner:: team");
    expect([doc.set, doc.appended]).toEqual([[], []]);

    exportButton(root).click();
    await settle();
    expect(queryExportRequest()).toMatchObject({ hostBlockId: "block-1", currentPage: "Notes" });
    expect([doc.set, doc.appended]).toEqual([[], []]);

    await queryExportAfter(queryExportRequest()!)!({ folder: "todo-site" });
    expect(doc.set).toEqual([["block-1", "tine.export", "todo-site"]]);
    expect(doc.appended).toEqual([]);
  });

  it("updates the live preview on edit and writes a new definition on Exports after folder output", async () => {
    const root = await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });

    document.querySelector<HTMLButtonElement>('[data-testid="edit"]')!.click();
    await settle();
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("Edited"), { timeout: 3000 });
    await new Promise((r) => setTimeout(r, SHARE_REVIEW_DEBOUNCE_MS + 50));
    await settle();
    expect([doc.set, doc.appended]).toEqual([[], []]);

    exportButton(root).click();
    await settle();
    expect(queryExportRequest()).toMatchObject({ argument: "@page", hostBlockId: null, properties: [] });
    await queryExportAfter(queryExportRequest()!)!({ folder: "edited" });
    expect(doc.set).toEqual([]);
    expect(doc.appended).toEqual([["Exports", "{{tine-query @page}}", [["tine.export", "edited"]]]]);
  });

  it("cancelling closes the dialog and disposes the preview with zero writes", async () => {
    await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });

    document.querySelector<HTMLButtonElement>(".share-foot .export-btn-secondary")!.click();
    await settle();
    expect(shareTarget()).toBeNull();
    expect(document.querySelector(".qs-live")).toBeNull();
    expect([doc.set, doc.appended]).toEqual([[], []]);
  });

  it("drops the deferred definition write when the graph binding goes stale before folder completion", async () => {
    const root = await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });

    exportButton(root).click();
    await settle();
    const after = queryExportAfter(queryExportRequest()!)!;
    invalidateBinding();
    await after({ folder: "stale-site" });
    expect([doc.set, doc.appended]).toEqual([[], []]);
  });

  it("hands off unchanged and edited queries to quick-share link with local double and zero pre-link writes", async () => {
    vi.spyOn(backend(), "quickShareList").mockResolvedValue({ connectionTestAvailable: false, account: null, shares: [], error: null });
    let root = await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });
    radios(root, "share-where").find((r) => r.value === "link")!.click();
    await settle();
    exportButton(root).click();
    await settle();
    expect(quickShareDefinition(quickShareRequest()!)).toEqual({ hostBlockId: "block-1", macro: "{{tine-query @block and #todo}}" });
    expect([doc.set, doc.appended]).toEqual([[], []]);

    dispose?.(); dispose = undefined; closeQuickShare(); document.body.innerHTML = "";
    root = await open(blockTarget("{{tine-query @block and #todo}}"));
    await vi.waitFor(() => expect(document.querySelector(".qs-live")?.textContent).toContain("TODO work"), { timeout: 3000 });
    document.querySelector<HTMLButtonElement>('[data-testid="edit"]')!.click();
    await settle();
    await new Promise((r) => setTimeout(r, SHARE_REVIEW_DEBOUNCE_MS + 50));
    await settle();
    radios(root, "share-where").find((r) => r.value === "link")!.click();
    await settle();
    exportButton(root).click();
    await settle();
    expect(quickShareDefinition(quickShareRequest()!)).toEqual({ hostBlockId: null, macro: "{{tine-query @page}}" });
    expect([doc.set, doc.appended]).toEqual([[], []]);
  });
});
