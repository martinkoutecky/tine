import { beforeAll, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { filePathUrl, localTarget } from "../names";

beforeAll(initParser);

const extPdf = (url: string) => {
  const pdf = localTarget({ text: url }, "md-embed").pdf;
  return pdf?.kind === "outside_reader" && pdf.path ? { kind: "pdf" as const, path: pdf.path } : { kind: "other" as const };
};

it.each([
  ["file:///tmp/paper.pdf", "/tmp/paper.pdf"],
  ["file:///home/a/文%20件.PDF", "/home/a/文 件.PDF"],
  ["file:///C:/My%20papers/文.pdf", "C:/My papers/文.pdf"],
  ["file:///C:///dir/notes.pdf", "C:///dir/notes.pdf"],
  ["file:///C:\\My%20papers\\paper.pdf", "C:/My papers/paper.pdf"],
  ["file://server/share/paper.pdf", "//server/share/paper.pdf"],
  ["file:///tmp/a%2520b%23c%3Fd.pdf", "/tmp/a%20b#c?d.pdf"],
  ["file:///tmp/paper%2Epdf", "/tmp/paper.pdf"],
])("parses an absolute PDF URL without reading: %s", (url, path) => {
  expect(extPdf(url)).toEqual({ kind: "pdf", path });
});

it.each(["file:paper.pdf", "file:../paper.pdf", "file:/tmp/paper.pdf", "../paper.pdf",
  "https://example.org/paper.pdf", "file:///tmp/paper.txt", "file:///tmp/a%00.pdf",
  "file:///tmp/paper.pdf#section", "file:///tmp/paper.pdf?query", "file:///tmp/a%zz.pdf",
  "file:///C:docs/paper.pdf", "C:docs/paper.pdf"])(
  "leaves unsupported/ambiguous links with their existing opener: %s", (url) => {
    expect(extPdf(url)).toEqual({ kind: "other" });
  });

// GH #732 follow-up: a relative file link resolves with the one graph-root
// resolver inside tine_names::link, then reads as the absolute file: URL it names.
const rel = (dest: string, root = "/home/user/graph") => {
  const target = localTarget({ text: dest }, "md-embed", root);
  if (target.route.kind === "file_url") return null;
  return target.pdf?.kind === "outside_reader" && target.pdf.path ? filePathUrl(target.pdf.path) : null;
};

// GH #732: a full path without `file://` names the same file, graph folder or none.
it.each([
  ["/tmp/paper.pdf", "file:///tmp/paper.pdf"],
  ["C:\\papers\\paper.pdf", "file:///C:/papers/paper.pdf"],
])("reads the full path %s as its file: URL", (dest, url) => {
  expect(rel(dest)).toBe(url);
  expect(rel(dest, "")).toBe(url);
});

it.each([
  ["file:../papers/a%20b.pdf", "file:///home/user/papers/a%20b.pdf"],
  ["../papers/a b.pdf", "file:///home/user/papers/a%20b.pdf"],
  ["..\\papers\\a%20b.PDF", "file:///home/user/papers/a%20b.PDF"],
  ["../../../../../x.pdf", "file:///x.pdf"],
  ["./docs/a.pdf", "file:///home/user/graph/docs/a.pdf"],
  ["docs/a%2520b%23c.pdf", "file:///home/user/graph/docs/a%2520b%23c.pdf"],
  ["file:docs/文.pdf", "file:///home/user/graph/docs/%E6%96%87.pdf"],
  ["file:a.pdf", "file:///home/user/graph/a.pdf"],
])("resolves the relative PDF link %s from the graph root", (dest, url) => {
  expect(rel(dest)).toBe(url);
  // The reader parses its own answer back to the same path, whatever the spelling.
  expect(extPdf(url!).kind).toBe("pdf");
});

it.each([
  ["../文.pdf", "C:\\Users\\me\\graph", "file:///C:/Users/me/%E6%96%87.pdf"],
  ["file:../a.pdf", "C:/Users/me/graph", "file:///C:/Users/me/a.pdf"],
  ["../a.pdf", "//server/share/graph", "file://server/share/a.pdf"],
])("resolves %s against the Windows root %s", (dest, root, url) => {
  expect(rel(dest, root)).toBe(url);
  expect(extPdf(url!).kind).toBe("pdf");
});

it.each(["paper.pdf", "file:assets/a.pdf", "file:docs/../Assets/a.pdf", "file:../graph/assets/sub/a.pdf", "../notes.txt", "file:../notes.pdf.txt",
  "../paper.pdf#page=2", "../paper.pdf?x=1", "https://example.org/paper.pdf", "file:///tmp/paper.pdf", "Some Page.pdf", "C:docs/paper.pdf"])(
  "leaves %s with its existing opener", (dest) => {
    expect(rel(dest)).toBeNull();
  });

it("needs a graph root to make a relative link absolute", () => {
  expect(rel("../a.pdf", "")).toBeNull();
});
