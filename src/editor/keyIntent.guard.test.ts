import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it.each(["editor/ClassicBlockEditor.tsx", "editor/cm6Structure.ts", "editor/cm6SheetKeys.ts"])(
  "%s uses the shared structural-key decisions",
  adapter => {
    const source = readFileSync(new URL(`../${adapter}`, import.meta.url), "utf8");
    const keyVerbs = [
      "codeBodyExitTrim", "multilineExitTrim", "exitMultilineBlock", "splitBlockInView",
      "pairOnBackspace", "stopOwnNumberedListOnEmptyEnter", "removeOwnNumberedList",
      "mergeWithPrev", "mergeWithNext", "deleteEmptyLeaf",
      "listLineAt", "indentBlock", "outdentBlock",
      "appendSheetCellChild", "moveCellAfterEdit", "selectTopRowSeamAfterEdit",
    ];
    for (const verb of keyVerbs) expect(source, verb).not.toMatch(new RegExp(`\\b${verb}\\s*\\(`));
  },
);

it("CodeMirror structural keys use the occurrence's row ownership", () => {
  const source = readFileSync(new URL("./cm6Structure.ts", import.meta.url), "utf8");
  expect(source).not.toMatch(/\b(?:detectMacro|isBlockEmbedMacro)\s*\(/);
});
