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

it.each(["Cm6BlockEditor.tsx", "cm6Structure.ts", "cm6SheetKeys.ts"])("%s asks cm6ArrowLeave which drawn line a caret is on", file => {
  // CodeMirror's line boundary is a place on the screen: in a line of two directions it is not the line's first or last character.
  expect(readFileSync(new URL(`./${file}`, import.meta.url), "utf8")).not.toMatch(/\bmoveToLineBoundary\b/);
});

it("CodeMirror structural keys use the occurrence's row ownership", () => {
  const source = readFileSync(new URL("./cm6Structure.ts", import.meta.url), "utf8");
  expect(source).not.toMatch(/\b(?:detectMacro|isBlockEmbedMacro)\s*\(/);
});
