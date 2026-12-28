import { batch } from "solid-js";
import { graphConfig } from "../../graphSession";
import { rawText } from "../../i18n";
import { applyMarkerTransition } from "../../logbook";
import { headerTokens, leadingMarker, WORKFLOW_CHAIN } from "../../markers";
import { workflow } from "../../taskWorkflow";
import { advanceRepeat } from "../../text";
import { editBlock } from "../../text/parse";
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

/** `raw` with its title changed. Which line that is, and how it is written, is the parser's (`Edit::Title`). A task
 *  whose dates repeat is not done but moves on: its dates advance and it is open again. */
function titled(raw: string, format: Format, { heading, marker, priority, tag }: TitleChange): string {
  const rolled = marker === "DONE" && leadingMarker(raw, format) !== "DONE" ? advanceRepeat(raw, format) : null;
  if (rolled !== null) marker = WORKFLOW_CHAIN[workflow()][0];
  const part = (value: HeadingState | string | undefined) => value === undefined ? undefined : String(value ?? "");
  const next = editBlock(rolled ?? raw, format, { kind: "title", heading: part(heading), marker: part(marker), priority: part(priority), append: tag });
  if (marker === undefined) return next;
  return leadingMarker(next, format) === marker ? withClock(raw, next, format) : raw;
}

type Change = TitleChange | ((now: { marker: string | null; priority: string | null }) => TitleChange);

/** The text of block `id`, or `raw` in its place, with its title changed, and nothing written. A block that opens
 *  with code, and the page's properties, have no title and stay as they are. False: refused, and the user is told. */
export function retitled(id: string, change: Change, raw = doc.byId[id].raw): string | false {
  const { page, originatedFromPageHeader } = doc.byId[id], format = formatForBlock(id);
  if (originatedFromPageHeader || pageHeaderRoot(loadedPage(page)!)?.id === id) return raw;
  try {
    const { marker, priority } = headerTokens(raw, format);
    return titled(raw, format, typeof change === "function" ? change({ marker: marker?.text ?? null, priority: priority?.text ?? null }) : change);
  } catch (error) {
    pushToast(rawText(String(error)), "error");
    return false;
  }
}

/** Change the title of one block or of all of `target`, as one undo step: the one way every command sets, changes
 *  or takes away a heading, a state, a priority or adds a tag. `change` may depend on the block's own state and
 *  priority. False: refused, nothing written. */
export function changeTitle(target: string | readonly string[], change: Change): boolean {
  const ids = typeof target === "string" ? [target] : target;
  if (!ids.length || !ids.every(blockTakesWrite)) return false;
  const changes: { id: string; raw: string }[] = [];
  for (const id of ids) {
    const raw = retitled(id, change);
    if (raw === false) return refuseWrite(null);
    if (raw !== doc.byId[id].raw) changes.push({ id, raw });
  }
  if (changes.length) commitBlockEdit(`title:${ids[0]}`, [...new Set(changes.map(({ id }) => doc.byId[id].page))], () =>
    batch(() => { for (const { id, raw } of changes) setDoc("byId", id, "raw", raw); }));
  return true;
}
