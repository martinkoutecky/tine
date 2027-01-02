import { openFind, stepFind } from "../finding";
import { sendToPdf } from "../pdf-host";
import { isMac } from "../keys";
import type { Command } from "./command";

/** Find in what is open. */
export const finding: readonly Command[] = [
  { name: "go/electron-find-in-page", keys: ["mod+f"], run: (frame, at) => (sendToPdf(at.column, "Find") ? true : openFind(frame, at)) },
  { name: "go/electron-jump-to-the-next", keys: ["mod+g", "f3"], move: (column) => (sendToPdf(column, "FindNext") ? true : stepFind(1)) },
  { name: "go/electron-jump-to-the-previous", keys: ["mod+shift+g", "shift+f3"], move: (column) => (sendToPdf(column, "FindPrev") ? true : stepFind(-1)) },
  { name: "go/replace-in-page", keys: [isMac ? "mod+alt+f" : "mod+h"], run: (frame, at) => openFind(frame, at, true) },
];
