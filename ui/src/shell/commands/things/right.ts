// All that stands in the right side bar (chapter 10).
import type { Parked } from "../../../channel";
import { say } from "../../../speech";
import type { OnThing } from "./thing";

const isOpen = (all: readonly Parked[]): boolean => all.some((one) => !one.folded);

export const right: readonly OnThing[] = [
  {
    name: "right/fold-all",
    right(frame, all) {
      const folds = isOpen(all);
      for (const one of [...all]) if (one.folded !== folds) frame.foldParked(one);
    },
    now: (_, all) => (isOpen(all) ? {} : { words: say("right.unfoldAll") }),
  },
  { name: "right/close-all", right: (frame, all) => [...all].forEach((one) => frame.closeParked(one)) },
];
