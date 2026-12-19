import { describe, expect, it } from "vitest";
import { fromFile as file, fromRow } from "./names";
import type { Route } from "./navigation/routeTypes";

if (false) {
  // @ts-expect-error A file target requires a path.
  file(undefined, "Notes", "page");
  // @ts-expect-error Omitting the path leaves too few arguments.
  file("Notes", "page");
  // @ts-expect-error An empty path does not identify a file.
  file("", "Notes", "page");
}

describe("page route inputs", () => {
  it("keeps the existing route identity and its saved block position", () => {
    const route = { kind: "page", name: "Notes", pageKind: "page", blockPos: [0, 1] } satisfies Route;
    expect(fromRow(route)).toEqual({ name: "Notes", pageKind: "page", blockPos: [0, 1] });
  });

  it("keeps the selected file and block", () => {
    expect(file("journals/2026_12_08.md", "Dec 8th, 2026", "journal", "block-id"))
      .toEqual({ path: "journals/2026_12_08.md", name: "Dec 8th, 2026", pageKind: "journal", block: "block-id" });
  });
});
