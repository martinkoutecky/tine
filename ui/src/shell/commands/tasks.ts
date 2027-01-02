import type { State } from "../../channel";
import { openWorked } from "../worked";
import type { Command, CommandName } from "./command";

const state = (name: CommandName, state: State | null): Command => ({ name, keys: [], act: { what: (on) => (on?.blocks.length ? { SetState: { page: on.page, blocks: [...on.blocks], state } } : null) } });

export const tasks: readonly Command[] = [
  {
    name: "editor/cycle-todo",
    keys: ["mod+enter"],
    act: { what: (on) => (on?.blocks.length ? { Cycle: { page: on.page, blocks: [...on.blocks] } } : null), goesByWords: true },
  },
  state("editor/state-canceled", "Canceled"),
  state("editor/state-doing", "Doing"),
  state("editor/state-done", "Done"),
  state("editor/state-later", "Later"),
  state("editor/state-none", null),
  state("editor/state-now", "Now"),
  state("editor/state-todo", "Todo"),
  state("editor/state-waiting", "Waiting"),
  { name: "editor/time-spent", keys: [], opens: openWorked },
];
