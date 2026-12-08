import { describe, expect, it } from "vitest";
import { blockPageTarget, file, stored, type Route } from "./routeTypes";

if (false) {
  // @ts-expect-error A fresh name and kind do not constitute a stored route.
  stored({ name: "Notes", pageKind: "page" });
  // @ts-expect-error A file target requires a path.
  file(undefined, "Notes", "page");
  // @ts-expect-error Omitting the path leaves too few arguments.
  file("Notes", "page");
  // @ts-expect-error An empty path does not identify a file.
  file("", "Notes", "page");
}

describe("page route inputs", () => {
  it("keeps the existing route and its saved block position", () => {
    const route = { kind: "page", name: "Notes", pageKind: "page", blockPos: [0, 1] } satisfies Route;
    expect(stored(route)).toBe(route);
  });

  it("keeps the selected file and block", () => {
    expect(file("journals/2026_12_08.md", "Dec 8th, 2026", "journal", "block-id"))
      .toEqual({ path: "journals/2026_12_08.md", name: "Dec 8th, 2026", pageKind: "journal", block: "block-id" });
  });
});

it("a block target without a file carries no path key, so merging it over a held address keeps that file", () => {
  const held = { name: "Notes", pageKind: "page" as const, path: "pages/Notes.md" };
  expect({ ...held, ...blockPageTarget({ page: "Notes", pageKind: "page" }, "b1") }.path).toBe("pages/Notes.md");
  expect("block" in blockPageTarget({ page: "Notes", pageKind: "page" })).toBe(false);
});
