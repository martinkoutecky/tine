import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

function sources(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return sources(path);
    return /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) ? [path] : [];
  });
}

describe("document editing operations", () => {
  it("keeps every document-layer startEditing/admitEditing call surface-aware (GH #477)", () => {
    // A document operation that reopens the editor must be told WHICH rendering
    // of the block the caret belongs to. When it is not, `editing()` in Block.tsx
    // falls back to the non-`ref:`/`embed:` copy by design, so Tab inside a block
    // embed silently moved the caret to the source copy of the same block
    // further down the page. `indentBlock` (src/document/edits/blocks.ts) is the
    // exemplar to imitate.
    const calls: Array<{ fn: "startEditing" | "admitEditing"; args: number; minArgs: number; where: string }> = [];
    for (const file of sources("src/document")) {
      if (file.endsWith("editorController.ts")) continue;
      const lines = readFileSync(file, "utf8").split("\n");
      for (let i = 0; i < lines.length; i++) {
        const line = lines[i].trim();
        if (line.startsWith("startEditing(")) {
          const inner = line.slice("startEditing(".length, line.indexOf(")", "startEditing(".length));
          calls.push({ fn: "startEditing", args: inner.split(",").length, minArgs: 4, where: `${file}:${i + 1}` });
        }
        const m = /\badmitEditing\(([^()]*)\)/.exec(line);
        if (m) {
          calls.push({ fn: "admitEditing", args: m[1].split(",").length, minArgs: 3, where: `${file}:${i + 1}` });
        }
      }
    }
    // Non-vacuity: this guard is worthless if the scan stops finding the calls.
    // (4 since outline-kernel M1: split, merge, indent, outdent; split's two
    // branches became one kernel answer.)
    expect(calls.length, "I-12: the startEditing/admitEditing scan of src/document found nothing").toBeGreaterThanOrEqual(4);
    for (const call of calls) {
      expect(
        call.args,
        `I-12: ${call.where} (${call.fn}) reopens the editor without naming a surface, so the caret leaves a block `
          + `embed for the source copy (GH #477). Take an \`editingSurface\` parameter and forward it as argument #${call.minArgs}, like indentBlock does.`,
      ).toBeGreaterThanOrEqual(call.minArgs);
    }
  });
});
