// The attachments of the graph lie in a folder outside of it that the user has not allowed on this device (chapter 03): he is asked
// once; after a no, whatever is not shown for it says so and leads to the question again.
import { createSignal } from "solid-js";
import type { Outside } from "../channel";
import type { Notices } from "./notices";

const [folder, setFolder] = createSignal<string | null>(null);
/** The folder that is not allowed. */
export const notAllowed = (): string | null => folder();

let ask = (): void => {};
/** For what is not shown for it. */
export const askForFolder = (): void => ask();

/** `null`: there is nothing to allow any more. */
export function takeOutside(outside: Outside | null, notices: Notices): void {
  setFolder(outside?.folder ?? null);
  if (outside) ask = () => notices.put("attachments", outside.folder);
  notices.put("attachments", outside?.asks ? outside.folder : null);
}
