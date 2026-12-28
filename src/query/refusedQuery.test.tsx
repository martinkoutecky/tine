// A query Tine cannot read as a whole has no conditions, so only its text can be changed.
import { afterAll, afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { openCalmQuery } from "../tests/calmQueryActions";
import { Block } from "../render/BlockView";
import { initParser } from "../text/parse";
import { backend } from "../interface/backend";
import { loadBrowserCore } from "../interface/browserCore";
import { resetSharedQueryResultsForTests } from "./queryResultCache";
import { doc, setDoc } from "../document/model";
import { resetStore } from "../document";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { typedPrintStandIn } from "../tests/typedPrint.test.support";
import { resetQueryTextOpenForTests } from "../prefs/navSettings";
import type { Filter, Query } from "./index";

vi.mock("../document/host/wiring", async (actual) => ({ ...await actual<object>(), markDirty: vi.fn() }));

let graph: InstanceType<Awaited<ReturnType<typeof loadBrowserCore>>["BrowserGraph"]>;
beforeAll(async () => {
  await initParser();
  graph = new (await loadBrowserCore()).BrowserGraph([], [], JSON.stringify({ editable: false }));
});
afterAll(() => graph.free());
beforeEach(() => { resetQueryTextOpenForTests(false); typedPrintStandIn(); });
afterEach(() => {
  vi.restoreAllMocks();
  resetSharedQueryResultsForTests();
  resetStore();
  document.body.innerHTML = "";
});

// (An open quote, `content = 'x`, leaves the macro without an end, so such a block shows no query.)
const REFUSED = ["#a and", "(#a", "#a extra", "name in (select 1)"];

/** The block with its query opened from the menu, read by the real core. The browser core has no
 *  printer, so a stand-in writes the added condition behind whatever tree it is given. */
async function open(source: string, action = "Edit") {
  const raw = `{{tine-query @block and ${source}}}`;
  setDoc({
    byId: { query: { id: "query", raw, collapsed: false, parent: null, page: "Sheet", children: [], ...blockNow() } },
    pages: [{ name: "Sheet", kind: "page", title: "Sheet", preBlock: null, roots: ["query"], format: "md", readOnly: false, guide: false, ...pageNow() }],
    feed: ["Sheet"], loaded: true,
  });
  const host = backend();
  vi.spyOn(host, "parseQuery").mockImplementation(async (text, dialect) => JSON.parse(graph.parse_query_json(text, dialect, undefined)));
  vi.spyOn(host, "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult([]) });
  vi.spyOn(host, "queryOgExpressible").mockResolvedValue(false);
  const authored = (query: Query) => (query.source as { original: string }).original;
  const words = (f: Filter): string => f.kind === "and" ? f.items.map(words).join(" and ") : f.kind === "leaf" ? "task = 'TODO'" : f.kind;
  vi.spyOn(host, "printQuery").mockImplementation(async (query) => query.filter.kind === "false" ? authored(query) : `@block and ${words(query.filter)}`);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Block id="query" />, root);
  return { raw, root, dispose, panel: await openCalmQuery(root, action) };
}

it.each(REFUSED)("%s opens as text, and its conditions come once the text can be read", async (source) => {
  const { raw, root, dispose, panel } = await open(source);
  try {
    const input = await vi.waitFor(() => {
      const found = panel.querySelector<HTMLTextAreaElement>(".query-text-pane-input");
      expect(found?.value).toBe(`@block and ${source}`);
      return found!;
    });
    expect(panel.querySelector(".qs-sheet")).toBeNull();
    const save = () => root.querySelector<HTMLButtonElement>(".query-text-pane-save")!;
    const type = (value: string) => { input.value = value; input.dispatchEvent(new Event("input", { bubbles: true })); };
    type(`@block and ${source} `);
    await vi.waitFor(() => expect(root.querySelector(".query-text-pane-pending")).toBeNull());
    expect(doc.byId.query.raw).toBe(raw);
    type("@block and task = 'TODO'");
    await vi.waitFor(() => expect(save().disabled).toBe(false));
    save().click();
    await vi.waitFor(() => expect(doc.byId.query.raw).toBe("{{tine-query @block and task = 'TODO'}}"));
    await vi.waitFor(() => expect(root.querySelector(".qs-sheet")).not.toBeNull());
  } finally { dispose(); }
});

it("control: a query with one refused condition still opens its conditions", async () => {
  const { dispose, panel } = await open("frob = 'x' and #b");
  try {
    await vi.waitFor(() => expect(panel.querySelectorAll(".qs-row").length).toBeGreaterThan(1));
  } finally { dispose(); }
});
