import { blockNow, pageNow } from "../../src/tests/shownNow.test.support";
import { fromRow } from "../../src/names";
import "../../src/styles/inter.css";
import "../../src/styles/theme.css";
import "../../src/styles/app.css";
import "../../src/styles/settingsControls.css";
import "../../src/styles/query.css";
import "../../src/styles/query-calm.css";
import { render } from "solid-js/web";
import { backend } from "../../src/interface";
import { initParser } from "../../src/text/parse";
import { doc, setDoc } from "../../src/document/model";
import { current } from "../../src/navigation";
import { Block } from "../../src/render/BlockView";
import { taskFilter } from "../../src/query/queryBuilder";
import type { ParsedQuery } from "../../src/query/queryIr";

await initParser();
const task = { id: "task", raw: "TODO Buy apples", children: [], collapsed: false };
const next = { ...task, id: "next", raw: "TODO Buy pears" };
const other = { ...task, id: "other", raw: "TODO Buy bread" };
setDoc({ byId: {
  query: { id: "query", raw: "{{query (task TODO)}}", page: "Shopping", parent: null, children: [], collapsed: false, ...blockNow() },
  parent: { id: "parent", raw: "Weekly groceries", page: "Shopping", parent: null, children: ["task", "next"], collapsed: false, ...blockNow() },
  task: { ...task, page: "Shopping", parent: "parent", ...blockNow() },
  next: { ...next, page: "Shopping", parent: "parent", ...blockNow() },
  other: { ...other, page: "Bakery", parent: null, ...blockNow() },
}, pages: [{ name: "Shopping", title: "Shopping", kind: "page", roots: ["query", "parent"], preBlock: null,
  format: "md", readOnly: false, guide: false, ...pageNow() },
{ name: "Bakery", title: "Bakery", kind: "page", roots: ["other"], preBlock: null,
  format: "md", readOnly: false, guide: false, ...pageNow() }], feed: ["Shopping"], loaded: true });
current().openPageTarget(fromRow({ name: "Shopping", pageKind: "page" }));
const b = backend();
b.parseQuery = async (_text, _name, properties = []): Promise<ParsedQuery> => ({
  query: { anchor: "block", filter: taskFilter(["TODO"]), source: { kind: "og", original: "(task TODO)", og_options: "" } },
  view: { view: (properties.find(([key]) => key === "tine.view")?.[1] ?? "list") as "list" | "table" },
});
b.queryRun = async (): ReturnType<typeof b.queryRun> => ({ rev: "0", answer: { anchor: "block", groups: [
  { page: "Shopping", kind: "page", blocks: [task, next].map(block => ({ ...block, breadcrumb: ["Weekly groceries"] })) },
  { page: "Bakery", kind: "page", blocks: [{ ...other, breadcrumb: [] }] },
], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 3, exceeded: false } });
b.queryRegistry = async () => ({ rev: "0", answer: { generation: 1, rows: [] } });
b.queryOgExpressible = async () => true;
b.printQuery = async () => "(task TODO)";
render(() => <main style="max-width:760px;margin:24px auto;padding:16px"><h1>Shopping</h1><Block id="query" /></main>, document.getElementById("root")!);
Object.assign(window, { breadcrumbSource: () => doc.byId.query.raw });
