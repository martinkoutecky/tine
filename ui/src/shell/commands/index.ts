// The one list of all commands (H2): a line here for each file beside this one, by the alphabet.
import { arranging } from "./arranging";
import { blocks } from "./blocks";
import { carrying } from "./carrying";
import { clipboard } from "./clipboard";
import type { Command } from "./command";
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

export type { Answer, Command, CommandName, Now, OfBlocks, OfPage, OfPictures, OfPlace, OfQueries, OfTabs, OnColumn, OnFrame, OnText, OfReference } from "./command";
export { type OfThing, type OnThing, type Things, things } from "./things";

export const commands: readonly Command[] = [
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
