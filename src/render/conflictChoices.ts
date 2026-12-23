// What the box of a live conflict keeps when its two texts are compared again
// (GH #1090): the choices the user made, and which rows were unfolded.
import { seedSuggestedOrNoLoss, visibleDiffRows } from "../components/DiffRows";
import type { MergeDecision } from "../types";
import type { SyncConflictDiff } from "../interface/ipc.gen";

type DiffRow = SyncConflictDiff["rows"][number];

/** The page-properties choice among the chosen rows: no row id. */
export const PRE = "pre";

const allRows = (rows: DiffRow[]) => visibleDiffRows(rows, true).map(({ row }) => row);
/** What a row shows: its kind, its two texts and the blocks it only counts. */
const shownTexts = ({ kind, mine, theirs, below }: DiffRow) => JSON.stringify([kind, mine?.text, theirs?.text, below]);

function differingByTexts(rows: DiffRow[]): Map<string, DiffRow[]> {
  const out = new Map<string, DiffRow[]>();
  for (const row of allRows(rows)) {
    if (row.kind === "unchanged") continue;
    const key = shownTexts(row), same = out.get(key);
    if (same) same.push(row); else out.set(key, [row]);
  }
  return out;
}

/** The choices for `after`, by the comparison's own defaults and the choices the
 *  user made (`chosen`: row ids and `PRE`) on `before`. A made choice is carried
 *  only to the one row that shows what its row showed, when each comparison has
 *  one such row. `lost`: a made choice was not carried, and its row may still
 *  differ. A row that is gone owes nothing; which row that is cannot be told once
 *  the new comparison also shows a new one, so that counts as lost. O(rows + text). */
export function carryChoices(before: SyncConflictDiff, after: SyncConflictDiff, chosen: ReadonlySet<string>,
  decisions: Record<string, MergeDecision>): { chosen: Set<string>; decisions: Record<string, MergeDecision>; lost: boolean } {
  const out = { chosen: new Set<string>(), decisions: seedSuggestedOrNoLoss(after.rows), lost: false };
  const old = differingByTexts(before.rows), now = differingByTexts(after.rows);
  const anyNew = [...now].some(([key, rows]) => rows.length > (old.get(key)?.length ?? 0));
  for (const [key, rows] of old) for (const row of rows) {
    if (!chosen.has(row.id)) continue;
    const next = now.get(key) ?? [], decision = decisions[row.id];
    // A chosen merge is a choice of the merged text.
    if (rows.length === 1 && next.length === 1 && (decision !== "merged" || row.merged?.text === next[0].merged?.text)) {
      out.chosen.add(next[0].id);
      out.decisions[next[0].id] = decision;
    } else if (next.length || anyNew) out.lost = true;
  }
  if (chosen.has(PRE)) {
    if (before.mine_pre === after.mine_pre && before.theirs_pre === after.theirs_pre) out.chosen.add(PRE);
    else if (after.pre_differs) out.lost = true;
  }
  return out;
}

/** The rows of `after` to show unfolded: those that show what an unfolded row
 *  showed, and a changed one in its place. O(rows + text). */
export function carryUnfolded(before: DiffRow[], after: DiffRow[], unfolded: ReadonlySet<string>): Set<string> {
  if (!unfolded.size) return new Set();
  const rows = allRows(after), now = new Set(rows.map(shownTexts));
  const was = allRows(before).filter(({ id }) => unfolded.has(id)).map((row) => ({ id: row.id, texts: shownTexts(row) }));
  const texts = new Set(was.map((row) => row.texts)), places = new Set(was.filter((row) => !now.has(row.texts)).map(({ id }) => id));
  return new Set(rows.filter((row) => texts.has(shownTexts(row)) || places.has(row.id)).map(({ id }) => id));
}
