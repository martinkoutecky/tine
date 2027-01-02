// The one list of all commands (H2): a line here for each file beside this one, by the alphabet; behind them what plugins add.
import { type Accessor, createSignal } from "solid-js";
import { arranging } from "./arranging";
import { blocks } from "./blocks";
import { carrying } from "./carrying";
import { clipboard } from "./clipboard";
import type { Added, AnyCommand, AnyName, Command } from "./command";
import { code } from "./code";
import { dates } from "./dates";
import { finding } from "./finding";
import { folding } from "./folding";
import { format } from "./format";
import { git } from "./git";
import { going } from "./going";
import { graphs } from "./graphs";
import { headings } from "./headings";
import { help } from "./help";
import { inserting } from "./inserting";
import { moving } from "./moving";
import { pdf } from "./pdf";
import { pictures } from "./pictures";
import { print } from "./print";
import { queries } from "./queries";
import { references } from "./references";
import { take } from "./take";
import { tasks } from "./tasks";
import { templates } from "./templates";
import { undo } from "./undo";
import { workspaces } from "./workspaces";
import { writing } from "./writing";

export { ADDED, isAdded } from "./command";
export type { Added, Answer, AnyCommand, AnyName, Command, CommandName, Now, OfBlocks, OfPage, OfPictures, OfPlace, OfQueries, OfTabs, OnColumn, OnFrame, OnText, OfReference } from "./command";
export { alsoOf, englishOf, wordsOf } from "./words";
export { type OfThing, type OnThing, type Things, things } from "./things";

const own: readonly Command[] = [
  ...arranging, //
  ...blocks,
  ...carrying,
  ...clipboard,
  ...code,
  ...dates,
  ...finding,
  ...folding,
  ...format,
  ...git,
  ...going,
  ...graphs,
  ...headings,
  ...help,
  ...inserting,
  ...moving,
  ...pdf,
  ...pictures,
  ...print,
  ...queries,
  ...references,
  ...take,
  ...tasks,
  ...templates,
  ...undo,
  ...workspaces,
  ...writing,
];

const withAdded = (added: readonly Added[]): ReadonlyMap<AnyName, AnyCommand> => new Map([...own, ...added].map((c) => [c.name, c]));
const [now, setNow] = createSignal(withAdded([]));
/** Those there are now, by name, Tine's own first. Ask when you need it, and keep none: a plugin's may be gone by then, which is "not here". */
export const commands: Accessor<ReadonlyMap<AnyName, AnyCommand>> = now;
/** All that plugins add, in the place of what there was. */
export const takeAdded = (all: readonly Added[]): void => void setNow(withAdded(all));
