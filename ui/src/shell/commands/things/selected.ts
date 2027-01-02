// What is selected where no menu of its own is: in a field, or words anywhere else (chapter 10).
import type { OnThing } from "./thing";

export interface Selected {
  /** In a field one can write, too. */
  readonly inField: boolean;
  /** There is something; else it is only a place in a field. */
  readonly isSome: boolean;
}

export const selected: readonly OnThing[] = [
  { name: "selected/cut", selected: () => document.execCommand("cut"), now: (_, { inField, isSome }) => (inField && isSome ? {} : null) },
  { name: "selected/copy", selected: () => document.execCommand("copy"), now: (_, { isSome }) => (isSome ? {} : null) },
  { name: "selected/paste", selected: ({ core }) => core.asks("Paste"), now: (_, { inField }) => (inField ? {} : null) },
];
