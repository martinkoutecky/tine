// What a view is (design/22, O5): whatever a tab, a split or the right side bar shows that is no column.
import type { JSX } from "solid-js";
import type { About } from "../../channel";
import type { Column } from "../../surface";
import type { Frame } from "../frame";

/** What a view is given. */
export interface On {
  readonly frame: Frame;
  /** It follows a rename, and a block wherever it goes; a view is drawn only while its block is there. */
  readonly about: About | null;
  /** It is about this now: the visit stays the same one. */
  readonly isAbout: (about: About) => void;
  /** How it was left here, in its own words; null, or nothing it can read: it begins afresh. Names of pages in it
   *  (`OF_PAGE`) follow a rename, also while the view is drawn. */
  readonly kept: string | null;
  /** To be there again after Back, a change of tabs, a restart: whenever it likes, and nobody else reads it but for those names. */
  readonly keep: (text: string) => void;
  /** This is how it takes the keys; when, says the frame (17, H11). */
  readonly focus: (take: () => void) => void;
  /** If it has ways of its own to go back and forward on, these come before the tab's; false: there is none that way. */
  readonly steps: (step: (by: 1 | -1) => boolean) => void;
  /** So it goes to a page of what it shows: at once to the one it was opened at, if it was at any, and to each that is asked for later. */
  readonly turns: (turn: (page: number) => void) => void;
  /** Whether this view stands in the split or parked slot of `column`. */
  readonly isOf: (column: Column) => boolean;
}

export interface View {
  /** What one that is about something is called. One without is a place of its own, which the search lists. */
  readonly title?: (about: About | null) => string;
  readonly draw: (on: On) => JSX.Element;
}
