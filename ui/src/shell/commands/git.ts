import { commitNow, openHistory } from "../history";
import type { Command } from "./command";

export const git: readonly Command[] = [
  { name: "git/history", keys: [], run: openHistory },
  { name: "git/commit", keys: [], run: commitNow },
];
