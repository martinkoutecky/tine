import { insertTemplate, makeTemplate } from "../templates";
import type { Command } from "./command";

/** Chapter 05. */
export const templates: readonly Command[] = [
  { name: "editor/insert-template", keys: [], opens: insertTemplate },
  { name: "editor/make-template", keys: [], opens: makeTemplate },
];
