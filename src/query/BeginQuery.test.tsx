import { blockNow, pageNow, readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import type { JSX } from "solid-js";
import { backend } from "../interface/backend";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { type FeedPage, type Node as StoreNode } from "../document/model";
import { setDoc } from "../document/model";
import type { BlockDto, RefGroup } from "../types";
import { blockRunResult } from "../tests/queryReadingsTestkit";
import { Block } from "../render/BlockView";
import { inspectBeginQuery, wholeBeginQueryPayload } from "../render/beginQuery";
import containerGolden from "../../tests/fixtures/i12-begin-query-container-golden.json";
import { LiveRefGroup } from "../references/view/LiveRefGroup";
import { RefBlocks } from "../render/RefBlocks";

/** The engine's answer for an advanced BEGIN_QUERY (`query_parse` + `query_run`);
 *  the real parser and evaluator are pinned by the Rust query tests. */
function stubAdvancedEngine(groups: RefGroup[], report: { ran: string[]; ignored: string[]; supported: boolean }) {
  vi.spyOn(backend(), "parseQuery").mockImplementation(async (text) => {
    const options = /\s*(\{:table-view\? true\})\s*$/.exec(text);
    const original = options ? text.slice(0, options.index) : text;
    return {
      query: {
        anchor: "block",
        filter: { kind: "raw", text: original, diagnostic_kind: "not_applicable" },
        source: { kind: "advanced", original, og_options: options?.[1] ?? "" },
      },
      // Rust answers OG's table? (wire_parse.rs); BEGIN_QUERY appends {:table-view? true}.
      legacy_table: options !== null,
      view: {},
    };
  });
  return vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: blockRunResult(groups, report) });
}

const BEGIN_QUERY = `#+BEGIN_QUERY
{:title "Class pages"
 :query [:find (pull ?p [*])
         :where
         [?p :block/properties ?props]
         [(get ?props :class)]]}
#+END_QUERY`;

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  vi.restoreAllMocks();
  resetStore();
  localStorage.clear();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): { root: HTMLDivElement; dispose: () => void } {
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(node, root);
  return { root, dispose };
}

function node(id: string, raw: string): StoreNode {
  return { id, raw, collapsed: false, parent: null, page: "Source", children: [], ...blockNow() };
}

function page(roots: string[]): FeedPage {
  return {
    name: "Source",
    kind: "page",
    title: "Source",
    preBlock: null,
    roots,
    format: "md",
    readOnly: false,
    guide: false, ...pageNow(),
  };
}

function dto(id: string, raw: string): BlockDto {
  return { id, raw, collapsed: false, children: [] };
}

function seedQuery(): BlockDto {
  setDoc({
    byId: {
      query: node("query", BEGIN_QUERY),
      result: node("result", "A matching class page"),
    },
    pages: [page(["query", "result"])],
    feed: ["Source"],
    loaded: true,
  });
  const groups: RefGroup[] = [{
    page: "Source",
    kind: "page",
    blocks: [dto("result", "A matching class page")], ...readNow(),
  }];
  stubAdvancedEngine(groups, { ran: ["page-property"], ignored: [], supported: true });
  return dto("query", BEGIN_QUERY);
}

async function expectRenderedQuery(root: HTMLElement): Promise<void> {
  await vi.waitFor(() => expect(root.querySelector(".query-title")?.textContent).toBe("Class pages"));
  await vi.waitFor(() => expect(root.querySelectorAll(".query-table")).toHaveLength(1));
  expect(root.textContent).toContain("A matching class page");
  expect(root.textContent).not.toContain("#+BEGIN_QUERY");
  expect(root.textContent).not.toContain("#+END_QUERY");
  expect(root.textContent).not.toContain(":block/properties");
}

describe("terminated whole-block BEGIN_QUERY", () => {
  it("preserves a typed :inputs vector alongside the advanced query", () => {
    const source = `#+BEGIN_QUERY
{:title "Current page pins"
 :query [:find (pull ?b [*])
         :in $ ?current-page
         :where
         [?p :block/name ?current-page]
         [?b :block/refs ?p]]
 :inputs [:current-page]}
#+END_QUERY`;

    expect(inspectBeginQuery(source, "md")).toEqual({
      kind: "supported",
      title: "Current page pins",
      query: expect.stringContaining(":inputs [:current-page]"),
    });
  });

  // GH #651 follow-up: `:remove-block-children? false` in the BEGIN_QUERY map must reach the engine, for the
  // simple DSL in the map (the reporter's form) as well as a datalog vector. The engine side is pinned in
  // tine-store og_gh651_nested_task_rows; this pins what the view sends it.
  it("forwards :remove-block-children? false to the query macro", async () => {
    const dsl = (option: string) => `#+BEGIN_QUERY\n{:query (task TODO DOING)${option}}\n#+END_QUERY`;
    expect(inspectBeginQuery(dsl(""), "md")).toEqual({ kind: "supported", query: "(task TODO DOING)" });
    expect(inspectBeginQuery(dsl(" :remove-block-children? true"), "md")).toEqual({ kind: "supported", query: "(task TODO DOING)" });
    expect(inspectBeginQuery(dsl(" :remove-block-children? false"), "md")).toEqual({
      kind: "supported", query: "(task TODO DOING)", keeps_block_children: true,
    });
    const sent: string[] = [];
    for (const option of ["", " :remove-block-children? false"]) {
      setDoc({ byId: { query: node("query", dsl(option)) }, pages: [page(["query"])], feed: ["Source"], loaded: true });
      vi.spyOn(backend(), "parseQuery").mockImplementation(async (text) => {
        sent.push(text);
        return { query: { anchor: "block", filter: { kind: "raw", text, diagnostic_kind: "not_applicable" }, source: { kind: "og", original: text, og_options: "" } }, view: {} } as never;
      });
      vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: { anchor: "block", groups: [], diagnostics: [], report: { ran: [], ignored: [], supported: true }, total: 0, exceeded: false } });
      const { dispose } = mount(() => <Block id="query" />);
      try {
        await vi.waitFor(() => expect(sent.length).toBeGreaterThan(option ? 1 : 0));
      } finally {
        dispose();
        vi.restoreAllMocks();
      }
    }
    expect(sent[0]).toBe("(task TODO DOING) {:table-view? true}");
    expect(sent[sent.length - 1]).toBe("(task TODO DOING) {:table-view? true :remove-block-children? false}");
  });

  it("renders its authored title and table on the main page", async () => {
    seedQuery();
    const { root, dispose } = mount(() => <Block id="query" />);
    try {
      await expectRenderedQuery(root);
      expect(backend().queryRun).toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("renders through a hydrated Linked References group", async () => {
    const query = seedQuery();
    const { root, dispose } = mount(() => (
      <LiveRefGroup readAt={readNow().readAt} page="Source" kind="page" blocks={[query]} surface="ref" />
    ));
    try {
      await expectRenderedQuery(root);
    } finally {
      dispose();
    }
  });

  it("renders through the RefBlocks fallback", async () => {
    const query = seedQuery();
    const { root, dispose } = mount(() => <RefBlocks readAt={readNow().readAt} blocks={[query]} page="Source" pageKind="page" />);
    try {
      await expectRenderedQuery(root);
    } finally {
      dispose();
    }
  });

  it("fails visibly for a malformed payload without exposing raw delimiters", async () => {
    const malformed = dto("bad-query", "#+BEGIN_QUERY\n{:title \"Broken\" :query nope}\n#+END_QUERY");
    const runAdvanced = vi.spyOn(backend(), "queryRun");
    const { root, dispose } = mount(() => <RefBlocks readAt={readNow().readAt} blocks={[malformed]} page="Source" pageKind="page" />);
    try {
      await vi.waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain("Unsupported BEGIN_QUERY"));
      expect(root.textContent).not.toContain("#+BEGIN_QUERY");
      expect(root.textContent).not.toContain(":query nope");
      expect(runAdvanced).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("does not render a guessed partial result when the evaluator ignored a clause", async () => {
    const partialSource = BEGIN_QUERY
      .replace("Class pages", "Partial pages")
      .replace(":class)", ":partial-class)");
    const query = dto("partial-query", partialSource);
    stubAdvancedEngine(
      [{ page: "Source", kind: "page", blocks: [dto("result", "A matching class page")], ...readNow() }],
      { ran: ["page-property"], ignored: ["pattern"], supported: true },
    );
    const { root, dispose } = mount(() => <RefBlocks readAt={readNow().readAt} blocks={[query]} page="Source" pageKind="page" />);
    try {
      await vi.waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain("Unsupported BEGIN_QUERY"));
      expect(root.textContent).not.toContain("A matching class page");
      expect(root.textContent).not.toContain(":block/properties");
    } finally {
      dispose();
    }
  });

  it("leaves non-query custom blocks on the generic renderer", () => {
    const ordinary = dto("ordinary", "#+BEGIN_WIDGET\nwidget body\n#+END_WIDGET");
    const runAdvanced = vi.spyOn(backend(), "queryRun");
    const { root, dispose } = mount(() => <RefBlocks readAt={readNow().readAt} blocks={[ordinary]} page="Source" pageKind="page" />);
    try {
      // M-19: the generic renderer is AstBody, just as on the source page.
      // Its custom-block delimiters are syntax; the body must remain visible
      // without being mistaken for an executable query.
      expect(root.textContent).toContain("widget body");
      expect(runAdvanced).not.toHaveBeenCalled();
    } finally {
      dispose();
    }
  });

  it("shows the evaluator's refusal and TQL suggestion without rendering partial rows", async () => {
    const refusedSource = BEGIN_QUERY.replace(":class)", ":suggestion-class)")
      .replace("]]}", "]] :result-transform (fn [rows] (take 1 rows))}");
    const run = stubAdvancedEngine([], { ran: [], ignored: ["result-transform"], supported: false });
    run.mockResolvedValue({ rev: "0", answer: { anchor: "block", groups: [], report: { ran: [], ignored: ["result-transform"], supported: false }, total: 0, exceeded: false,
      diagnostics: [{ kind: "syntax", message: "This query returns no results. To query the underlying rows without :result-transform, use TQL: task = 'TODO'" }] } });
    const { root, dispose } = mount(() => <RefBlocks readAt={readNow().readAt} blocks={[dto("suggestion-query", refusedSource)]} page="Source" pageKind="page" />);
    try {
      await vi.waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain("use TQL: task = 'TODO'"));
      expect(root.textContent).toContain("Unsupported BEGIN_QUERY");
    } finally { dispose(); }
  });
});

it("shares decoded titles, discards and input refusals with native export", () => {
  const query = '[:find (pull ?b [*]) :where (task ?b "TODO")]';
  const inspect = (payload: string) => inspectBeginQuery(`#+BEGIN_QUERY\n${payload}\n#+END_QUERY`, "md");
  const payload = `{#_ :ignored :title "Line\\nTwo\\t\\u03bb" :query ${query} :inputs [:current-page]}`;
  expect(inspect(payload)).toEqual({
    kind: "supported", query: payload, title: "Line\nTwo\tλ",
  });
  expect(inspect(`{:query ${query} :inputs nope}`)).toEqual({ kind: "unsupported", reason: "expected :inputs to be a vector or list" });
  const discardedTitle = `{#_ [:title "hidden"] :query ${query}}`;
  expect(inspect(discardedTitle)).toEqual({ kind: "supported", query: discardedTitle });
});

describe("I-12 BEGIN_QUERY container", () => {
  const own = "#+BEGIN_QUERY\n{:query (task TODO)}\n#+END_QUERY", id = "66666666-6666-6666-6666-666666666666";
  it.each([
    ["md", `${own}\ncollapsed:: true`], ["md", `id:: ${id}\ncollapsed:: true\n${own}`], ["md", `${own}\né:: any property\nid:: ${id}`],
    ["org", `${own}\n:PROPERTIES:\n:collapsed: true\n:END:`], ["org", `:PROPERTIES:\n:id: ${id}\n:END:\n${own}`],
    ["md", `${own}\n:LOGBOOK:\n:END:`], ["org", `${own}\nSCHEDULED: <2026-01-01 Thu>`], ["md", `TODO ${own}`],
  ] as const)("is the query whatever rows of its own the block has (%s: %j)", (format, raw) => {
    expect(inspectBeginQuery(raw, format)).toEqual({ kind: "supported", query: "(task TODO)" });
  });

  it.each([`title\n${own}`, `${own}\nmore text`, `${own}\n${own}`])("is not the query beside other text (%j)", (raw) => {
    expect(inspectBeginQuery(raw, "md")?.kind).not.toBe("supported");
  });

  it("leaves consecutive markers without a payload line to ordinary rendering", () => {
    expect(inspectBeginQuery("#+BEGIN_QUERY\r\n#+END_QUERY", "md")).toBeNull();
  });

  it("reads the same container payloads as the native renderer (shared golden)", () => {
    for (const [raw, payload] of containerGolden.cases as [string, string | null][]) {
      expect(wholeBeginQueryPayload(raw), JSON.stringify(raw)).toBe(payload);
    }
  });
});
