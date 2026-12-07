// The comment margin's visibility (GH #845), kept like wide and document mode
// (ui.ts): one device preference for every page and pane, in the same
// preference door with the same refused-write toast. Shown by default, so only
// the opt-out ("1") is stored. Hidden means no comment thread is drawn anywhere
// (the margin column, the inline copies, the quote highlights, the count
// markers); the comment blocks stay in the files and nothing is written to the
// graph. Callers other than views go through `commentMargin.ts`, which also moves
// a caret out of a thread being hidden.

import { createSignal } from "solid-js";
import { pref, setPref } from "../prefs";

const [inPopup, setInPopup] = createSignal(pref("commentsInPopup"));
export const commentsInPopup = inPopup;

/** Viewer preference, like Wide mode: one local write, no graph I/O or IPC.
 * A refused write still applies, with a toast. */
export function changeCommentsInPopup(value: boolean): void {
  setInPopup(setPref("commentsInPopup", value));
}

const [hidden, setHidden] = createSignal(pref("commentMarginHidden"));
export const commentMarginHidden = hidden;

/** Persist and apply the margin's visibility; a refused write still applies, with a
 * toast. Returns true. */
export function persistCommentMarginHidden(value: boolean): boolean {
  setHidden(setPref("commentMarginHidden", value));
  return true;
}

/** Show the margin: a comment just written must never land in something invisible. */
export function forceCommentMarginShown(): void {
  persistCommentMarginHidden(false);
}
