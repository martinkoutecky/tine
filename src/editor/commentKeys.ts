import { imeOwnsKey } from "../shortcutKey";
import type { EditorOriginalKey } from "../ctrlArrowAlias";
import { bodyScopeOf } from "../document";

/** Annotation text never invokes an outline Enter command, in either editor. */
export function commentKey(e: EditorOriginalKey, id: string, newline: () => void, leave: () => void): boolean {
  if ((e.key !== "Enter" && e.key !== "Escape") || imeOwnsKey(e) || bodyScopeOf(id) !== undefined) return false;
  if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) leave();
  else if (e.key === "Enter") newline();
  else return false;
  e.preventDefault();
  return true;
}
