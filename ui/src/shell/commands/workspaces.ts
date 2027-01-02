import { say } from "../../speech";
import type { Frame } from "../frame";
import { nameWorkspace, newWorkspace, openWorkspaces, workspaceHere } from "../workspaces";
import type { Command, Now } from "./command";

const isSeen = (frame: Frame): Now => (frame.device.workspaces ? {} : null);

/** Arrangements with names (chapter 10). */
export const workspaces: readonly Command[] = [
  { name: "workspaces/choose", keys: ["mod+alt+w", "g w"], unlessHidden: openWorkspaces, now: isSeen },
  { name: "workspaces/name", keys: [], unlessHidden: nameWorkspace, now: (frame) => isSeen(frame) && (workspaceHere(frame) ? { words: say("workspaces.renameHere") } : {}) },
  { name: "workspaces/new", keys: [], unlessHidden: newWorkspace, now: isSeen },
];
