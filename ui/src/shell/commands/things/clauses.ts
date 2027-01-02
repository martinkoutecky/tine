// A condition of a query, or a group of them, in its builder (chapter 08).
import type { Clause, EditCondition } from "../../../channel";
import { say } from "../../../speech";
import type { Now } from "../command";
import type { OnThing } from "./thing";

/** A group, as one counts them in reading. */
export interface Group {
  readonly id: number;
  readonly n: number;
}
export interface Condition {
  readonly row: Clause;
  /** All that stand with it in its group. */
  readonly beside: readonly Clause[];
  /** The groups it can go into. */
  readonly groups: readonly Group[];
  /** A line for each of them has its own here. */
  readonly into?: Group;
  /** It is the outermost: that can go only if nothing is left to be joined. */
  readonly isWhole: boolean;
  /** The state a new condition for tasks begins with; null: the query finds pages. */
  readonly state: string | null;
  readonly change: (edit: EditCondition) => void;
}

const here = (is: boolean): Now => (is ? {} : null);
const beside = ({ row, beside }: Condition, by: 1 | -1): Clause | undefined => beside[beside.indexOf(row) + by];

export const clauses: readonly OnThing[] = [
  { name: "clause/switch", clause: (_, { row, change }) => change({ Toggle: row.id }), now: (_, { row }) => (row.join || row.active || row.off || row.wrong ? { words: say(row.off ? "build.on" : "build.off") } : null) },
  { name: "clause/ungroup", clause: (_, { row, change }) => change({ Ungroup: row.id }), now: (_, { row, isWhole }) => here(row.join !== null && (!isWhole || row.children.length === 1)) },
  { name: "clause/add-task", clause: (_, { row, state, change }) => change({ Add: [row.id, { field: "Task", op: "Equal", value: state!, to: "" }] }), now: (_, { row, state }) => here(row.join !== null && state !== null) },
  { name: "clause/group", clause: (_, { row, change }) => change({ Group: [row.id, "All"] }), now: (_, { row }) => here(!row.join) },
  { name: "clause/exclude", clause: (_, { row, change }) => change({ Group: [row.id, "NotAll"] }), now: (_, { row }) => here(!row.join) },
  { name: "clause/up", clause: (_, it) => it.change({ Swap: [it.row.id, beside(it, -1)!.id] }), now: (_, it) => here(beside(it, -1) !== undefined) },
  { name: "clause/down", clause: (_, it) => it.change({ Swap: [it.row.id, beside(it, 1)!.id] }), now: (_, it) => here(beside(it, 1) !== undefined) },
  { name: "clause/into", each: (it) => it.groups.map((into) => ({ ...it, into })), clause: (_, { row, into, change }) => change({ Move: [row.id, into!.id] }), now: (_, { into }) => (into ? { words: say("build.into", { n: into.n }) } : null) },
  { name: "clause/remove", clause: (_, { row, change }) => change({ Delete: row.id }) },
];
