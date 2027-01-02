import type { Folding } from "../../channel";
import type { Act, Column } from "../../surface";
import type { Command } from "./command";

/** What is done to the blocks one aims at, and to what is under them. */
const these = (how: Folding): Act => ({ ofWhole: true, what: (on, near) => on && near.folding(on.section, on.blocks, how) });

/** What is done to all of the page. */
const page = (how: Folding) => ({ move: (column: Column): boolean => column.folds.foldPage(how) });

/** Folding (chapter 02); each is one step to undo. */
export const folding: readonly Command[] = [
  { name: "editor/collapse-block-children", keys: ["mod+up"], act: these("Shut") },
  { name: "editor/expand-block-children", keys: ["mod+down"], act: these("Open") },
  { name: "editor/fold-level", keys: [], act: these("ShutLevel") },
  { name: "editor/unfold-level", keys: [], act: these("OpenLevel") },
  { name: "editor/show-children", keys: [], act: these({ Depth: 1 }) },
  { name: "editor/fold-all-under", keys: [], act: these("ShutAll") },
  { name: "editor/unfold-all-under", keys: [], act: these({ Depth: null }) },
  { name: "editor/toggle-open-blocks", keys: ["t o"], ...page("Under") },
  { name: "page/fold-all", keys: [], ...page("ShutAll") },
  { name: "page/unfold-all", keys: [], ...page({ Depth: null }) },
  { name: "page/fold-level", keys: [], ...page("ShutLevel") },
  { name: "page/unfold-level", keys: [], ...page("OpenLevel") },
  { name: "page/show-one-level", keys: [], ...page({ Depth: 1 }) },
  { name: "page/show-two-levels", keys: [], ...page({ Depth: 2 }) },
  { name: "page/show-three-levels", keys: [], ...page({ Depth: 3 }) },
];
