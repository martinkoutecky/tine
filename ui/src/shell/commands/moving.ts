import { isMac } from "../keys";
import type { Command } from "./command";

/** Logseq's keys for these. On a Mac Alt with a letter writes a sign: there it has others, and none where the system has its own. */
const keys = (usual: string, onMac?: string): readonly string[] => (!isMac ? [usual] : onMac ? [onMac] : []);

/** Where the cursor or the selection goes, and what is erased from where it stands. */
export const moving: readonly Command[] = [
  // Logseq has no commands for these three, so the names are ours
  { name: "editor/go-to-parent-block", keys: ["alt+home"], move: (column) => column.goTo("parent") },
  { name: "editor/go-to-previous-sibling", keys: ["alt+pageup"], move: (column) => column.goTo("previous") },
  { name: "editor/go-to-next-sibling", keys: ["alt+pagedown"], move: (column) => column.goTo("next") },
  { name: "editor/beginning-of-block", keys: keys("alt+a"), move: (column) => column.goInBlock("start") },
  { name: "editor/end-of-block", keys: keys("alt+e"), move: (column) => column.goInBlock("end") },
  { name: "editor/backward-word", keys: keys("alt+b", "ctrl+shift+b"), move: (column) => column.goInBlock("wordBefore") },
  { name: "editor/forward-word", keys: keys("alt+f", "ctrl+shift+f"), move: (column) => column.goInBlock("wordBehind") },
  { name: "editor/backward-kill-word", keys: keys("alt+w"), writes: true, move: (column) => column.eraseTo("wordBefore") },
  { name: "editor/forward-kill-word", keys: keys("alt+d", "ctrl+w"), writes: true, move: (column) => column.eraseTo("wordBehind") },
  { name: "editor/kill-line-before", keys: keys("alt+u", "ctrl+u"), writes: true, move: (column) => column.eraseTo("lineStart") },
  { name: "editor/kill-line-after", keys: keys("alt+k"), writes: true, move: (column) => column.eraseTo("lineEnd") },
  { name: "editor/clear-block", keys: keys("alt+l", "ctrl+l"), writes: true, move: (column) => column.eraseTo("all") },
  { name: "editor/select-all-blocks", keys: ["mod+a"], move: (column) => column.selectMore() },
];
