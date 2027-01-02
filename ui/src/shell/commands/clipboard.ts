import { copyBlockLink } from "../external-link";
import type { Command } from "./command";

/** Ctrl+V itself is no command: the browser gives what is pasted only for its own key. */
export const clipboard: readonly Command[] = [
  { name: "editor/copy", keys: ["mod+c", "mod+insert"], move: (column, aim) => column.transfer.take(false, aim) },
  { name: "editor/copy-embed", keys: ["mod+e"], move: (column, aim) => column.transfer.refer(true, aim) },
  { name: "editor/copy-external-link", keys: [], run: (frame, { column }, _, aim = column.aims.now()) => column.aims.hasStill(aim) && copyBlockLink(frame, column, aim) },
  { name: "editor/copy-reference", keys: [], move: (column, aim) => column.transfer.refer(false, aim) },
  { name: "editor/cut", keys: ["mod+x", "shift+delete"], writes: true, move: (column, aim) => column.transfer.take(true, aim) },
  { name: "editor/paste", keys: [], move: (column) => column.transfer.paste("Usual") },
  { name: "editor/paste-as-link", keys: [], move: (column) => column.transfer.paste("Link") },
  { name: "editor/paste-text-in-one-block-at-point", keys: ["mod+shift+v"], move: (column) => column.transfer.paste("Plain") },
];
