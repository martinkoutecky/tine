import { expect, it, vi } from "vitest";
import * as parser from "../../text/parse";
import { exportDepthProjection, exportPreviewTargets, type ExportNode } from "./index";
import { exportHtml } from "./exportHtml";
import { exportOpml } from "./exportOpml";
import { DEFAULT_EXPORT_OPTIONS, exportOutline } from "./exportText";

const options = { stripLinks: false, removeEmphasis: false, removeTags: false };
it.each(["md", "org"] as const)("warms %s body and visible property targets in order", format => {
  const a = "12345678-1234-1234-1234-123456789abc", b = "22345678-1234-1234-1234-123456789abc";
  const value = `{{EmBed ((${b}))}} {{custom one, two}}`;
  const props = format === "md" ? `note:: ${value}\nid:: {{hidden}}` :
    `:PROPERTIES:\n:note: ${value}\n:id: {{hidden}}\n:END:`;
  const values = vi.spyOn(parser, "propertyValueInline");
  try {
    const targets = exportPreviewTargets([{ raw: `((${a}))\n${props}`, format, children: [] }], error => { throw error; });
    expect(values).toHaveBeenCalledOnce();
    expect([...targets.refs]).toEqual([a]); // the embed target is read once, by warmMacro
    expect([...targets.macros.values()]).toEqual([
      { name: "EmBed", args: [`((${b}))`] }, { name: "custom", args: ["one", "two"] },
    ]);
  } finally { values.mockRestore(); }
});

it("reports a failed pre-warm block and continues through its children and later resolutions", () => {
  const error = new Error("malformed block");
  const report = vi.fn();
  const parse = vi.spyOn(parser, "parseBlock").mockImplementationOnce(() => { throw error; });
  try {
    const targets = exportPreviewTargets([{ raw: "bad", children: [{ raw: "{{first}}", children: [] }] }], report);
    targets.addBlock("{{second}}", "org");
    targets.addNodes([{ raw: "{{FIRST}} {{third}}", children: [] }]);
    expect(report).toHaveBeenCalledExactlyOnceWith(error);
    expect([...targets.macros.values()].map(m => m.name)).toEqual(["first", "second", "FIRST", "third"]);
  } finally { parse.mockRestore(); }
});

it("counts page labels separately and indexes checked descendants only once across depth changes", () => {
  let reads = 0;
  const deep: ExportNode = { raw: "deep", checked: true, children: [] };
  const middle: ExportNode = { raw: "middle", get children() { reads++; return [deep]; } };
  const nodes = [{ raw: "Page", children: [{ raw: "root", children: [middle] }] }];
  const project = exportDepthProjection(nodes, true);
  expect(project("all").nodes).toBe(nodes);
  expect(exportDepthProjection(nodes)(1)).toEqual({ nodes, maxDepth: 1 });
  expect(reads).toBe(0);
  const first = project(1);
  expect(first.maxDepth).toBe(2);
  expect(first.nodes[0].children.map(n => n.raw)).toEqual(["root", "deep"]);
  expect(reads).toBe(1);
  expect(project("all").nodes).toBe(nodes);
  expect(project(1)).toEqual(first);
  expect(reads).toBe(1);
  expect(project(3)).toEqual({ nodes, maxDepth: 4 });
});

it.each(["md", "org"] as const)("source Text, HTML and OPML retain %s literal metadata and body drawers", format => {
  const raw = format === "md" ? "Title\n```\nid:: literal\n```\nid:: real" :
    "Title\n:PROPERTIES:\n:id: real\n:END:\n#+BEGIN_SRC\n:id: literal\n#+END_SRC\nBody\n:PROPERTIES:\n:note: prose\n:END:";
  const nodes = [{ raw, format, children: [] }];
  const exports = [exportHtml(nodes, options), exportOpml(nodes, options),
    exportOutline(nodes, { ...DEFAULT_EXPORT_OPTIONS, ...options, content: "source", removeProperties: true })];
  for (const output of exports) {
    expect(output).toContain(format === "md" ? "id:: literal" : ":id: literal");
    expect(output).not.toContain(format === "md" ? "id:: real" : ":id: real");
    if (format === "org") expect(output).toContain(":note: prose");
  }
});
