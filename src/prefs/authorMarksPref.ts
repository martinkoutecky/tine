// GH #896: independent of comments, shown by default like the existing marks.
// Reuse the device display-preference door; never write to the graph.
import { createSignal } from "solid-js";
import { pref, setPref } from "./index";

const [hidden, setHidden] = createSignal(pref("authorMarksHidden"));
export const authorMarksHidden = hidden;
// GH #892: the thread look reserves its gutter on every row, which only a stylesheet can end, so the window
// carries a class while marks are hidden (comments.css; a documented hook: docs/contracts/theme-tokens.md section 8).
export function applyAuthorMarks(): void {
  if (typeof document !== "undefined") document.documentElement.classList.toggle("tine-author-marks-off", hidden());
}

export function setAuthorMarksHidden(value: boolean): boolean {
  setHidden(setPref("authorMarksHidden", value));
  applyAuthorMarks();
  return true;
}
export function toggleAuthorMarks(): void { setAuthorMarksHidden(!hidden()); }
