import { answerRead } from "../document";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QueryWorkspace, type QueryWorkspaceDependencies } from "./QueryWorkspace";
import type { PaneRouter } from "../navigation/router";
import type { QueryRoute } from "../navigation/routeTypes";
import { blockRunResult } from "../tests/queryReadingsTestkit";

afterEach(() => { document.body.replaceChildren(); vi.restoreAllMocks(); });
it.each([
  ["@block", "@block", "macro_query"],
  ["{{tine-query @block and scheduled > today}}", "@block and scheduled > today", "macro_tql"],
])("keeps the source dialect of %s in the Search workspace", async (source, argument, dialect) => {
  const parseQuery = vi.fn(async () => ({ query: { anchor: "block" as const, filter: { kind: "true" as const }, diagnostics: [], source: { kind: "og" as const, original: argument } }, view: {} }));
  const deps = { parseQuery, queryRun: () => answerRead(async () => ({ rev: "0", answer: blockRunResult([]) })), queryExplainEmpty: vi.fn(),
    resolvePage: vi.fn(), createPage: vi.fn(), runGraphSearch: vi.fn(), serializeDsl: vi.fn() } as QueryWorkspaceDependencies;
  const route: QueryRoute = { kind: "query", id: "dialect-proof", sourceKind: "dsl", source, presentation: "list" };
  const router = { route: () => route } as unknown as PaneRouter;
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <QueryWorkspace route={route} router={router} deps={deps} />, root);
  try { await vi.waitFor(() => expect(parseQuery).toHaveBeenCalledWith(argument, dialect)); }
  finally { dispose(); }
});

it.each(["search", "list", "table", "board"] as const)("shows the block body for a DSL result in %s", async presentation => {
  const raw = "TODO [#A] **Draft**\nid:: local\nSCHEDULED: <2026-07-06 Mon>\nReview the outline";
  const route: QueryRoute = { kind: "query", id: "body-excerpt", sourceKind: "dsl", source: "@block", presentation };
  const router = { route: () => route } as unknown as PaneRouter;
  const deps = {
    parseQuery: async () => ({ query: { anchor: "block", filter: { kind: "true" }, diagnostics: [], source: { kind: "og", original: "@block" } }, view: {} }),
    queryRun: () => answerRead(async () => ({ rev: "0", answer: blockRunResult([{ page: "Drafts", kind: "page", format: "md", blocks: [
      { id: "draft", raw, marker: "TODO", collapsed: false, children: [] },
    ] }]) })),
    queryExplainEmpty: vi.fn(), resolvePage: vi.fn(), createPage: vi.fn(), runGraphSearch: vi.fn(), serializeDsl: vi.fn(),
  } satisfies QueryWorkspaceDependencies;
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <QueryWorkspace route={route} router={router} deps={deps} />, root);
  try {
    await vi.waitFor(() => expect(root.textContent).toContain("Review the outline"));
    expect(root.textContent).toContain("**Draft** Review the outline");
    expect(root.textContent).not.toContain("id:: local");
    expect(root.textContent).not.toContain("SCHEDULED:");
  } finally { dispose(); }
});
