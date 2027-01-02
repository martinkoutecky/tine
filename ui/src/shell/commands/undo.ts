import type { UndoWhich, What } from "../../channel";
import { say } from "../../speech";
import type { Act } from "../../surface";
import type { Command } from "./command";

const goes = (nowhere: () => string, way: (which: UndoWhich) => What): Act => ({
  nowhere,
  what(on, near) {
    const which = near.undoes(on);
    return which && way(which);
  },
});

export const undo: readonly Command[] = [
  { name: "editor/undo", keys: ["mod+z"], act: goes(() => say("command.noPageToUndo"), (which) => ({ OfCore: { Undo: which } })) },
  { name: "editor/redo", keys: ["mod+shift+z", "mod+y"], act: goes(() => say("command.noPageToRedo"), (which) => ({ OfCore: { Redo: which } })) },
  { name: "editor/toggle-undo-redo-mode", keys: [], run: (frame) => frame.setDevice({ UndoesHere: !frame.device.undoes_here }) },
];
