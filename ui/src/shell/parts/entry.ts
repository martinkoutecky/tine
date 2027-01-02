// What stands in a menu.
export interface Choice {
  readonly words: string;
  /** As they are to be read: `readable(keys)`. */
  readonly keys?: () => string | undefined;
  /** For what can be on or off. */
  readonly on?: boolean;
  /** Why it can't be chosen now. */
  readonly not?: string | undefined;
  readonly does: () => boolean | Promise<boolean>;
  /** It opens another menu in the place of this one. */
  readonly leads?: true;
  /** It takes something away. */
  readonly harms?: boolean;
}
/** Some that stand side by side, each drawn small; its words are read, and shown on pointing. */
export interface Strip {
  readonly strip: "colour" | "heading";
  readonly words: string;
  readonly choices: readonly { readonly choice: Choice; readonly sign: string }[];
}
export type Entry = Choice | Strip | "line";

/** A choice whose words are asked whenever they are read, so that what stands open follows a change of language. */
export const choiceOf = (words: () => string, rest: Omit<Choice, "words">): Choice => ({
  ...rest,
  get words() {
    return words();
  },
});
