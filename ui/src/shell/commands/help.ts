import { openGuide, openHelp, freshGuide } from "../help";
import type { Command } from "./command";

/** Help, the Guide graph, release notes, the first-run screen, and About (chapter 18). */
export const help: readonly Command[] = [
  { name: "help/open", keys: ["f1"], run: (frame, at, all) => openHelp(frame, all, at, "keys") },
  { name: "help/guide", keys: [], run: (frame) => openGuide(frame) },
  { name: "help/keys", keys: [], run: (frame, at, all) => openHelp(frame, all, at, "keys") },
  { name: "help/features", keys: [], run: (frame) => openGuide(frame, "Guide/What Tine can do") },
  { name: "help/release-notes", keys: [], run: (frame, at, all) => openHelp(frame, all, at, "release") },
  { name: "help/first-run", keys: [], run: (frame, at, all) => openHelp(frame, all, at, "welcome") },
  { name: "help/about", keys: [], run: (frame, at, all) => openHelp(frame, all, at, "about") },
  { name: "help/reset-guide", keys: [], run: (frame) => freshGuide(frame) },
];
