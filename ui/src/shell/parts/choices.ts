// A value is chosen from a small menu: a priority, a unit, one of several links. What is chosen comes back and nothing is done with it here:
// what can be *done* with a thing stands in `menus.ts` and is opened by `Do.menu` (22, O3).
import { choiceOf } from "./entry";
import { openMenu } from "./menu";
import type { Box } from "./place";

export interface Value<T> {
  readonly words: string;
  /** For what is so now, or is not. */
  readonly on?: boolean;
  readonly is: T;
}

/** Undefined: none was chosen. `typed`: these letters were pressed already, and choose among them. */
export const openChoices = <T>(at: Box, label: string, values: readonly Value<T>[], typed = ""): Promise<T | undefined> =>
  new Promise((answer) => {
    const entries = values.map((one) => choiceOf(() => one.words, { ...(one.on === undefined ? {} : { on: one.on }), does: () => (answer(one.is), true) }));
    openMenu(at, label, entries, () => queueMicrotask(() => answer(undefined)), typed); // it closes before it does what was chosen
  });
