import { devices } from "../devices";
import { copyExternalLink } from "../external-link";
import { openPublish } from "../publish";
import { copyPath, makeGraphFrom, openFolderFrom, openGraphs, showFolder } from "../graphs";
import type { Command } from "./command";

/** Several graphs (chapters 10, 13). */
export const graphs: readonly Command[] = [
  { name: "graph/compare", keys: [], run: devices },
  { name: "graph/reread", keys: [], run: (frame) => frame.core.tell("Reread") },
  { name: "graph/switch", keys: ["mod+alt+g", "g g"], run: openGraphs },
  { name: "graph/open", keys: [], run: openFolderFrom },
  { name: "graph/new", keys: [], run: makeGraphFrom },
  { name: "graph/publish", keys: [], run: (frame) => openPublish(frame) },
  { name: "graph/show-folder", keys: [], run: (frame) => showFolder((words) => frame.tell(words, "withAPress"), frame.core.opening.folder) },
  { name: "graph/copy-path", keys: [], run: (frame) => copyPath((words) => frame.tell(words, "soon"), frame.core.opening.folder) },
  { name: "graph/copy-link", keys: [], run: (frame) => copyExternalLink(frame, "Graph") },
];
