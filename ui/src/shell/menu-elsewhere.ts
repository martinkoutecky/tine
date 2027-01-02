// The other button where nothing has a menu of its own: the browser's never comes (chapter 10). In a field one can cut, copy and
// paste, and what is selected anywhere else can be copied.
import { say } from "../speech";
import type { Do } from "./do";
import { pointOf } from "./parts";

const isField = (at: Element | null): at is HTMLInputElement | HTMLTextAreaElement => at instanceof HTMLTextAreaElement || (at instanceof HTMLInputElement && at.selectionStart !== null);

export function menuElsewhere(all: Do, e: MouseEvent): void {
  e.preventDefault();
  const at = e.target instanceof Element ? e.target.closest("input, textarea") : null;
  const field = isField(at) ? at : null;
  const isSome = field ? field.selectionStart !== field.selectionEnd : getSelection()?.isCollapsed === false;
  if (field || isSome) all.menu("selected", say("text.menu"), { selected: { inField: field !== null, isSome } }, pointOf(e));
}
