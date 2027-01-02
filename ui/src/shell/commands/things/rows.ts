// A row of a table (chapter 09).
import { say } from "../../../speech";
import type { Goal } from "../../answer-table";
import type { Frame } from "../../frame";
import type { OnThing } from "./thing";

export interface Row {
  /** Null: it is a page. */
  readonly goal: Goal | null;
  /** Goes to the row that is to come; null: the table has no place for one. */
  readonly toNew: (() => void) | null;
}

async function remove({ window, drafts, signal }: Frame, goal: Goal): Promise<boolean> {
  const its = await window.standing(goal.page, signal, [goal.block]);
  if (!its?.seen.length || its.page !== goal.on) return drafts.tell(say("row.gone")), false;
  drafts.ask({ Delete: { page: its.page, blocks: [...its.seen], unseen: true } });
  return true;
}

export const rows: readonly OnThing[] = [
  { name: "row/new", row: (_, { toNew }) => toNew!(), now: (_, { toNew }) => (toNew ? {} : { not: say("row.noPlace") }) },
  { name: "row/delete", row: (frame, { goal }) => remove(frame, goal!), now: (_, { goal }) => (goal ? {} : { not: say("row.isPage") }) },
];
