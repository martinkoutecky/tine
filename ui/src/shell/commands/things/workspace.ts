// An arrangement with a name, in the list of them (chapter 10).
import { deleteWorkspace, renameWorkspace } from "../../workspaces";
import type { OnThing } from "./thing";

export const workspace: readonly OnThing[] = [
  { name: "workspace/rename", workspace: renameWorkspace },
  { name: "workspace/delete", workspace: deleteWorkspace },
];
