// Priority A, B or C of a block, or none, from a small menu (chapter 06).
import type { Priority } from "../channel";
import type { Aim, Column } from "../surface";
import { say } from "../speech";
import { type Box, openChoices, room } from "./parts";

/** The compiler asks for each. */
const EACH: Readonly<Record<Priority, null>> = { A: null, B: null, C: null };
const PRIORITIES = Object.keys(EACH) as Priority[];

/** For all blocks that are selected. False: there is none. */
export function openPriority(column: Column, aim: Aim, at: Box | null = column.aims.boxOf(aim)): false | Promise<boolean> {
  const { on } = aim;
  if (!on?.blocks.length) return false;
  const { page, section, blocks } = on;
  const [now, ...others] = new Set(blocks.map((block) => column.inRow.priorityOf({ section, block })));
  const isOn = (priority: Priority | null): boolean => !others.length && now === priority;
  const values = [...PRIORITIES.map((p) => ({ words: p, on: isOn(p), is: p })), { words: say("priority.none"), on: isOn(null), is: null }];
  return openChoices<Priority | null>(at ?? { ...room(), bottom: room().top }, say("priority.menu"), values).then(
    (priority) => priority !== undefined && column.act({ what: () => ({ SetPriority: { page, blocks: [...blocks], priority } }) }, aim),
  );
}
