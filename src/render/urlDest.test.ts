import { beforeAll, expect, it } from "vitest";
import { initParser } from "../text/parse";
import { linkDestination } from "../names";

beforeAll(initParser);

it("formats destinations through tine_names::link, preserving empty-protocol and ambiguous-drive forms", () => {
  for (const type of ["page_ref", "block_ref", "search", "file", "embed_data"] as const) expect(linkDestination({ type, v: "x" })).toBe("x");
  expect(linkDestination({ type: "complex", protocol: "https", link: "example.org" })).toBe("https://example.org");
  expect(linkDestination({ type: "complex", protocol: "", link: "x" })).toBe("x");
  expect(linkDestination({ type: "complex", link: "x" })).toBe("x");
  expect(linkDestination({ type: "complex" })).toBe("");
  expect(linkDestination({ type: "complex", protocol: "C", link: "docs/note.txt" }, "C:docs/note.txt")).toBe("C:docs/note.txt");
  expect(linkDestination({ type: "complex", protocol: "C", link: "docs/note.txt" }, "[[C:docs/note.txt][x]]")).toBe("C:docs/note.txt");
  expect(linkDestination({ type: "complex", protocol: "C", link: "docs/note.txt" }, "[[C://docs/note.txt][x]]")).toBe("C://docs/note.txt");
});
