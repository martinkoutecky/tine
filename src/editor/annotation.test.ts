import { describe, it, expect, afterEach } from "vitest";
import { setDoc } from "../document/model";
import { corePage } from "../document/coreKeys.test.support";
import { annotationInfoForBlock, pdfAssetFile, pdfFileForPage, isAnnotationBlock } from "../document";

const pdfFileFromPreBlock = (pre_block: string, format: "md" | "org" = "md") => pdfFileForPage({pre_block, format});

// pdfFileForPage reduces an hls__ page's `file-path::` to a basename. A graph
// edited on Windows can carry backslash paths, so the split must handle BOTH
// separators (gh #61) — otherwise the whole path is handed to the asset reader.
describe("pdfFileForPage", () => {
  afterEach(() => setDoc("pages", []));
  const seed = (preBlock: string) =>
    setDoc("pages", [{ name: "hls__book", preBlock, roots: [], format: preBlock.startsWith("#+") ? "org" : "md" } as any]);

  it.each([
    "assets/paper.pdf", "./assets/paper.pdf", "paper.pdf", "../assets/./paper.pdf",
    "..\\assets\\paper.pdf", "file:../assets/paper.pdf", "file%3A..%2Fassets%2Fpaper.pdf",
  ])("opens the same PDF for %s from a link and either highlights-page format", (path) => {
    expect(pdfAssetFile(path)).toBe("paper.pdf");
    expect(pdfFileFromPreBlock(`file-path:: ${path}`)).toBe("paper.pdf");
    expect(pdfFileFromPreBlock(`#+FILE-PATH: ${path}`, "org")).toBe("paper.pdf");
  });

  it("basenames a forward-slash relative path", () => {
    seed("file-path:: ../assets/book_123.pdf");
    expect(pdfFileForPage("hls__book")).toBe("book_123.pdf");
  });

  it("reads the OG Org #+FILE-PATH pre-block form", () => {
    seed("#+FILE: [[../assets/A Book.pdf][A Book]]\n#+FILE-PATH: ../assets/A Book.pdf");
    expect(pdfFileForPage("hls__book")).toBe("A Book.pdf");
  });

  it("basenames a Windows backslash relative path", () => {
    seed("file-path:: ..\\assets\\book_123.pdf");
    expect(pdfFileForPage("hls__book")).toBe("book_123.pdf");
  });

  it("basenames an absolute Windows path", () => {
    seed("file-path:: C:\\Users\\me\\graph\\assets\\book_123.pdf");
    expect(pdfFileForPage("hls__book")).toBe("book_123.pdf");
  });

  it("keeps spaces while reading the complete file-path property", () => {
    seed("file-path:: C:\\Users\\me\\graph\\assets\\A Book With Spaces.pdf");
    expect(pdfFileForPage("hls__book")).toBe("A Book With Spaces.pdf");
  });

  // UI-OG-C5-P6-PDFLINK: the hls page's file-path keeps the directory under assets/,
  // so reopening a nested PDF's highlight opens the nested PDF, not the root one.
  it("keeps the directory under assets/ so a nested PDF reopens as itself", () => {
    seed("file-path:: ../assets/nested/report.pdf");
    expect(pdfFileForPage("hls__book")).toBe("nested/report.pdf");
    seed("file-path:: ..\\assets\\nested\\report.pdf");
    expect(pdfFileForPage("hls__book")).toBe("nested/report.pdf");
    expect(pdfFileFromPreBlock("file-path:: ../assets/nested/report.pdf")).toBe("nested/report.pdf");
  });

  it("returns null when the page has no file-path", () => {
    seed("some:: other\n");
    expect(pdfFileForPage("hls__book")).toBeNull();
  });
});

describe("annotation block metadata", () => {
  it("uses parsed properties when present", () => {
    expect(annotationInfoForBlock({
      raw: "highlight",
      properties: [["ls-type", "annotation"], ["hl-page", "42"], ["hl-color", "red"]],
    })).toEqual({ color: "red", hlPage: 42 });
  });

  it("falls back to raw properties for older DTOs", () => {
    expect(annotationInfoForBlock({
      raw: "highlight\nhl-page:: 7\nhl-color:: blue\nls-type:: annotation",
    })).toEqual({ color: "blue", hlPage: 7 });
  });

  it("rejects ordinary blocks and malformed empty file paths", () => {
    expect(annotationInfoForBlock({ raw: "ordinary block" })).toBeNull();
    expect(pdfFileFromPreBlock("file-path::   ")).toBeNull();
  });
});

// OG-DUPD1 D08: an empty parsed result is authoritative.
describe("parser-owned annotation classification", () => {
  it("does not promote literal or rejected metadata", () => {
    for (const raw of ["```\nls-type:: annotation\nhl-page:: 42\n```", "ls-type::annotation"]) {
      expect(annotationInfoForBlock({ raw, properties: [] })).toBeNull();
      expect(annotationInfoForBlock({ raw })).toBeNull();
    }
  });
  it("does not find a PDF path inside a literal preamble", () => {
    expect(pdfFileFromPreBlock("```\nfile-path:: ../assets/hidden.pdf\n```")).toBeNull();
  });
});

it("recognizes accepted Org annotation drawers and excludes source directives", () => {
  const raw = "highlight\n:PROPERTIES:\n:ls-type: annotation\n:hl-page: 42\n:END:";
  expect(isAnnotationBlock(raw, "org")).toBe(true);
  expect(annotationInfoForBlock({ raw }, "org")).toEqual({ color: "yellow", hlPage: 42 });
  expect(pdfFileFromPreBlock("#+BEGIN_SRC\n#+FILE-PATH: hidden.pdf\n#+END_SRC", "org")).toBeNull();
});

it.each(["md", "org"] as const)("%s: an area's picture has the id as the block spells it, in the host's answer and in its text", async format => {
  const rows = [["id", "86900000-0000-4000-8000-00000000ABCD"], ["ls-type", "annotation"], ["hl-page", "2"], ["hl-type", "area"], ["hl-stamp", "17"]];
  const text = format === "md" ? `- area\n${rows.map(([key, value]) => `  ${key}:: ${value}\n`).join("")}`
    : `* area\n:PROPERTIES:\n${rows.map(([key, value]) => `:${key}: ${value}\n`).join("")}:END:\n`;
  const core = await corePage(`pages/hls__book.${format}`, text), [block] = core.read().blocks;
  core.graph.free();
  expect(block.properties?.length).toBeGreaterThan(0);
  for (const from of [block, { raw: block.raw }])
    expect(annotationInfoForBlock(from, format)).toEqual({ color: "yellow", hlPage: 2, areaImage: "2_86900000-0000-4000-8000-00000000ABCD_17.png" });
});
