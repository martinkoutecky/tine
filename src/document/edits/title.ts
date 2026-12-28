import { batch } from "solid-js";
import { graphConfig } from "../../graphSession";
import { rawText } from "../../i18n";
import { applyMarkerTransition } from "../../logbook";
import { headerTokens, leadingMarker, taskCheckboxState, WORKFLOW_CHAIN } from "../../markers";
import { workflow } from "../../taskWorkflow";
import { advanceRepeat } from "../../text";
import { blockRegions, editBlock } from "../../text/parse";
import { pushToast } from "../../toasts";
import type { Format } from "../../types";
import { blockTakesWrite, refuseWrite } from "../history";
import { commitBlockEdit } from "../kernel";
import { doc, formatForBlock, loadedPage, setDoc } from "../model";
import { pageHeaderRoot } from "./properties";

export type HeadingState = number | true | null;
/** What a command wants of a block's title: an absent part stays, null takes it away. `tag` is written after the
 *  title's text; empty, it only puts the title first. */
export type TitleChange = { heading?: HeadingState; marker?: string | null; priority?: string | null; tag?: string };

/** `next` with the clock started or stopped for the state it has in place of the one in `before`. */
export function withClock(before: string, next: string, format: Format): string {
  const { enable_timetracking, logbook_with_second_support } = graphConfig();
  return applyMarkerTransition(before, next, format, enable_timetracking, logbook_with_second_support);
}

type TitleMarks = { marker: string | null; priority: string | null };
type Change = TitleChange | ((now: TitleMarks) => TitleChange);

/** `raw` with its title first, as a mark set on it finds it. */
const titleFirst = (raw: string, format: Format) => editBlock(raw, format, { kind: "title_first" });
/** The marks of a title that stands first. */
function marksOf(first: string, format: Format): TitleMarks {
  const { marker, priority } = headerTokens(first, format);
  return { marker: marker?.text ?? null, priority: priority?.text ?? null };
}

/** The state and the priority the title of block `id` has for a command, also below a property, where the block shows
 *  none. What decides a write asks this, or gets it as the argument of a `Change`. At most one parse. */
export function titleMarks(id: string): TitleMarks {
  const { raw } = doc.byId[id], format = formatForBlock(id);
  return blockRegions(raw, format).quarantined ? { marker: null, priority: null } : marksOf(titleFirst(raw, format), format);
}

/** `raw` with its title changed, null when it holds no title that can take the state or priority. Which line that is,
 *  and how it is written, is the parser's (`Edit::Title`). `before` is the block before this edit began: an open task in
 *  it whose dates repeat is not done but moves on, its dates advance and it is open again. */
function titled(raw: string, before: string, format: Format, change: Change): string | null {
  const first = titleFirst(raw, format), begun = before === raw ? first : titleFirst(before, format), now = marksOf(first, format);
  let { heading, marker, priority, tag } = typeof change === "function" ? change(now) : change;
  const rolled = marker === "DONE" && taskCheckboxState(leadingMarker(begun, format)) === false ? advanceRepeat(raw, format) : null;
  if (rolled !== null) marker = WORKFLOW_CHAIN[workflow()][0];
  const part = (value: HeadingState | string | undefined) => value === undefined ? undefined : String(value ?? "");
  const next = editBlock(rolled ?? raw, format, { kind: "title", heading: part(heading), marker: part(marker), priority: part(priority), append: tag });
  // Left as it was, and not because it stands as asked.
  if (next === raw && (marker !== undefined && marker !== now.marker || priority !== undefined && priority !== now.priority)) return null;
  return marker === undefined ? next : withClock(begun, next, format);
}

/** The text of block `id`, or `raw` in its place, with its title changed, and nothing written. `before` is
 *  the block before this edit began. Null: no title that can take the change, as in a block that opens with code or the
 *  page's properties. False: refused, and the user is told. */
export function retitled(id: string, change: Change, raw = doc.byId[id].raw, before = raw): string | null | false {
  const { page, originatedFromPageHeader } = doc.byId[id], format = formatForBlock(id);
  if (originatedFromPageHeader || pageHeaderRoot(loadedPage(page)!)?.id === id) return null;
  try {
    return titled(raw, before, format, change);
  } catch (error) {
    pushToast(rawText(String(error)), "error");
    return false;
  }
}

/** Change the title of one block or of all of `target`, as one undo step: the one way every command sets, changes
 *  or takes away a heading, a state, a priority or adds a tag. `change` may depend on the block's own state and
 *  priority. A block without a title is left out. False: refused, or no block took it; nothing written. */
export function changeTitle(target: string | readonly string[], change: Change): boolean {
  const ids = typeof target === "string" ? [target] : target;
  if (!ids.length || !ids.every(blockTakesWrite)) return false;
  const changes: { id: string; raw: string }[] = [];
  let taken = false;
  for (const id of ids) {
    const raw = retitled(id, change);
    if (raw === false) return refuseWrite(null);
    if (raw === null) continue;
    taken = true;
    if (raw !== doc.byId[id].raw) changes.push({ id, raw });
  }
  if (changes.length) commitBlockEdit(`title:${ids[0]}`, [...new Set(changes.map(({ id }) => doc.byId[id].page))], () =>
    batch(() => { for (const { id, raw } of changes) setDoc("byId", id, "raw", raw); }));
  return taken;
}
