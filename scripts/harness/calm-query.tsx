import { blockNow, pageNow } from "../../src/tests/shownNow.test.support";
import { fromRow } from "../../src/names";
import "../../src/styles/inter.css";
import "../../src/styles/theme.css";
import "../../src/styles/app.css";
import "../../src/styles/query.css";
import "../../src/styles/query-calm.css";
import { render } from "solid-js/web";
import { For } from "solid-js";
import { backend } from "../../src/interface";
import { initParser } from "../../src/text/parse";
import { setDoc } from "../../src/document/model";
import { current } from "../../src/navigation";
import { Block } from "../../src/render/BlockView";
import type { Filter, ParsedQuery } from "../../src/query/queryIr";
import { propertyFilter, taskFilter } from "../../src/query/queryBuilder";

await initParser();
const params = new URLSearchParams(location.search);
const queryIds = Array.from({ length: Math.min(40, Math.max(1, Number(params.get("queries") ?? 1))) }, (_, index) => index === 0 ? "query" : `query-${index}`);
const rowCount = Math.min(100, Math.max(3, Number(params.get("rows") ?? 3)));
// ?filter=nested draws the reporter's GH #619 c6 tree: or( or(task, B), or(deadline, contents), priority ).
const nested: Filter = { kind: "or", items: [
  { kind: "or", items: [taskFilter(["TODO", "DOING", "NOW"]), propertyFilter("priority", "B")] },
  { kind: "or", items: [propertyFilter("deadline", "soon"), propertyFilter("topic", "contents")] },
  propertyFilter("priority", "A"),
] };
const started = performance.now();
const blocks = Array.from({ length: rowCount }, (_, index) => ["Plan the trip", "Book the train", "Pack the bag"][index] ?? `Travel task ${index}`).map((text, index) => ({ id: `task-${index}`, raw: `TODO ${text}\nowner:: Martin`, marker: "TODO", collapsed: false, children: [], breadcrumb: [], properties: [["owner", "Martin"]] as [string, string][] }));
setDoc({ byId: Object.fromEntries([
  ...queryIds.map(id => [id, { id, raw: '{{query (task TODO) {:title "Travel tasks"}}}', page: "Travel", parent: null, children: [], collapsed: false, ...blockNow() }]),
  ...blocks.map(block => [block.id, { ...block, page: "Travel", parent: null, ...blockNow() }]),
]), pages: [{ name: "Travel", kind: "page", title: "Travel", preBlock: null, roots: [...queryIds, ...blocks.map(block => block.id)], format: "md", readOnly: false, guide: false, ...pageNow() }], feed: ["Travel"], loaded: true });
current().openPageTarget(fromRow({ name: "Travel", pageKind: "page" }));
const b = backend();
b.parseQuery = async (_text, _dialect, properties = []): Promise<ParsedQuery> => ({
  query: { anchor: "block", filter: params.get("filter") === "nested" ? nested : taskFilter(["TODO"]), diagnostics: [], source: { kind: "og", original: "(task TODO)", og_options: '{:title "Travel tasks"}' } },
  view: { view: (properties.find(([key]) => key === "tine.view")?.[1] ?? "list") as "list" | "table" | "board" | "search" },
});
b.queryOgExpressible = async () => true;
b.printQuery = async () => '(task TODO) {:title "Travel tasks"}';
b.queryRun = async (): ReturnType<typeof b.queryRun> => ({ rev: "0", answer: { anchor: "block", groups: [{ page: "Travel", kind: "page", blocks }], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: blocks.length, exceeded: false } });
b.queryRegistry = async () => ({ rev: "0", answer: { generation: 1, rows: [] } });
render(() => <main style="max-width:760px;margin:24px auto;padding:16px"><h1>Travel</h1><For each={queryIds}>{id => <Block id={id} />}</For></main>, document.getElementById("root")!);
(window as unknown as { __calmBenchStart: number }).__calmBenchStart = started;
