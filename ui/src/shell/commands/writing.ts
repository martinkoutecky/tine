import { erase, one } from "./blocks";
import type { Command } from "./command";

/** The keys that every text has. With a cursor, Backspace and Delete come here only at the edge of a row. */
export const writing: readonly Command[] = [
  {
    name: "editor/new-block",
    keys: ["enter"],
    fixed: true,
    act: {
      what: (on) => {
        const spot = on?.at?.spot;
        return spot ? (on.entersLines ? { EnterInText: { spot } } : { Enter: { spot } }) : null;
      },
    },
  },
  {
    // where one writes `glass` itself types the line, so that it goes with the letters round it; but in document mode
    name: "editor/new-line",
    keys: ["shift+enter"],
    fixed: true,
    act: {
      what: (on) => {
        const spot = on?.at?.spot;
        return spot ? (on.entersLines ? { Enter: { spot } } : { Type: { spot, text: "\n", instead_of: null } }) : null;
      },
    },
  },
  { name: "editor/split-lines", keys: ["mod+alt+enter"], act: { what: (on) => one(on, (page, block) => ({ SplitLines: { page, block } })) } },
  {
    name: "editor/backspace",
    keys: ["backspace"],
    fixed: true,
    act: {
      what: (on, near) => {
        if (!on) return null;
        if (!on.at) return erase(on, near);
        const { block } = on.at;
        return near.is_numbered(block) ? { Number: { page: on.page, blocks: [block], on: false } } : { Join: { page: on.page, upper: on.above, lower: block } };
      },
    },
  },
  {
    name: "editor/delete",
    keys: ["delete"],
    fixed: true,
    act: {
      what: (on, near) => {
        if (!on) return null;
        if (!on.at) return erase(on, near);
        return on.below === null ? null : { Join: { page: on.page, upper: on.at.block, lower: on.below } };
      },
    },
  },
];
