import { describe, expect, it } from "vitest";
import { renameDestination } from "./renameRefusal";

// The three rename forms (page title, page menu, conflict-file rescue) each
// decided `raw.trim()` plus a blank and same-name veto; this is that decision.
const oldForm = (raw: string, from?: string): string | null => {
  const next = raw.trim();
  return !next || (from !== undefined && next === from) ? null : next;
};

describe("renameDestination", () => {
  it("answers exactly the former form decision over padding, case and edge whitespace", () => {
    const alphabet = [" ", "﻿", "\u0085", " ", "o", "O", "/", "\n"];
    let layer = [""];
    for (let depth = 0; depth <= 4; depth++) {
      for (const raw of layer) {
        for (const from of [undefined, "", "o", "O", "Oo", "oo", "/o", "\u0085o"]) {
          expect(renameDestination(raw, from), JSON.stringify([raw, from])).toBe(oldForm(raw, from));
        }
      }
      layer = layer.flatMap((raw) => alphabet.map((c) => raw + c));
    }
  });

  it("keeps case-only renames, JS trim and rescue without a source veto", () => {
    expect(renameDestination("  old  ", "Old")).toBe("old");
    expect(renameDestination("﻿New﻿", "Old")).toBe("New");
    expect(renameDestination("\u0085New", "Old")).toBe("\u0085New");
    expect(renameDestination(" Old ", "Old")).toBeNull();
    expect(renameDestination("   ", "Old")).toBeNull();
    expect(renameDestination("Loose")).toBe("Loose");
    expect(renameDestination("")).toBeNull();
  });
});
