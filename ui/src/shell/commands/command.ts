// Every action of the user is a command (H2): a key, a menu, a button and the list of all commands only name it. Each says what it
// is for, and `do.ts` alone finds that in what it was given (22, O2).
import type { PageId, PageName, Parked, Show } from "../../channel";
import type { Act, Aim, Column, On, Reference } from "../../surface";
import type { Key } from "../../speech";
import type { Answer } from "../parts/press";
import type { Do } from "../do";
import type { Frame, Here, OfTab } from "../frame";
import type { ShownQuery } from "../look";

/** Its sentence is `command.NAME` in words/en/commands.txt. A command that Logseq has too has Logseq's name. */
export type CommandName = Key extends infer K ? (K extends `command.${infer Name}/${infer Rest}` ? `${Name}/${Rest}` : never) : never;
type Of<Begin extends string> = Extract<CommandName, `${Begin}/${string}`>;

/** The names say it themselves, so that a menu can hold only what it has something for. Opening whatever can be shown: … */
export type OfPlace = Extract<CommandName, `page/open${string}`> | "sidebar/park-page";
/** … what is done with a whole page; … */
export type OfPage = Exclude<Of<"page">, OfPlace> | "command/toggle-favorite";
/** … with a tab, in its split; … */
export type OfTabs = Of<"tab" | "split"> | "go/backward" | "go/forward";
/** … with how the answer of a query looks; … */
export type OfQueries = Of<"query">;
/** … with the blocks under the hand. */
export type OfBlocks = Exclude<Of<"editor">, OfReference>;
/** With a reference to a block, as it stands in a text. */
export type OfReference = Of<"reference"> | Extract<CommandName, "editor/replace-block-reference-at-point">;

/** … with a picture in them. */
export type OfPictures = Of<"picture">;

/** With a part of the program that one can hide; then its commands are not there either. */
export type OfHidden = Of<"workspaces">;

/** Done, or "not here", or thought better of: that comes later from one that asks first. Done is that the wish was accepted. */
export type { Answer };
/** How it stands at this moment: with other words, with a tick, or why it can't be chosen; null: it is not here. */
export type Now = { readonly words?: string; readonly on?: boolean; readonly not?: string } | null;

interface Named {
  readonly name: CommandName;
  /** The keys it has from the start, as Logseq writes them: "mod+shift+up"; "g j" is one after the other. */
  readonly keys: readonly string[];
  /** Its keys can't be changed. */
  readonly fixed?: true;
  /** It is not in the list of all commands: another one says it better there, or it makes sense only in a menu. */
  readonly unlisted?: true;
}
interface For<T> extends Named {
  readonly now?: (frame: Frame, it: T) => Now;
}
/** To a whole page: that of the menu, or the one with the cursor. `pageId` is carried when a shown page is known directly. */
export interface OnPage extends For<PageName> {
  readonly name: OfPage;
  readonly page: (frame: Frame, name: PageName, all: Do, pageId?: PageId | null) => Answer;
}
/** With whatever can be shown: a page, a block, a view, the journal. */
export interface OnPlace extends For<Show> {
  readonly name: OfPlace;
  readonly place: (frame: Frame, show: Show) => Answer;
}
/** With this tab and no other, even if another shows the same page. */
export interface OnTab extends For<OfTab> {
  readonly name: OfTabs;
  readonly tab: (frame: Frame, at: OfTab) => Answer;
  /** The same for one who is in the side bar, with what stands there. Without it, it is for the tab where he was before. */
  readonly parked?: (frame: Frame, at: Parked) => Answer;
}
/** To the query of the menu, or the one he is in. */
export interface OnQuery extends For<ShownQuery> {
  readonly name: OfQueries;
  readonly query: (frame: Frame, query: ShownQuery) => Answer;
}
/** It does something to the notes: one wish, for what the user saw (W2). */
export interface OnText extends Named {
  readonly act: Act;
}
/** The same, for blocks that must stand somewhere special, or are to be named. */
export interface OnBlocks extends For<On | null> {
  readonly name: OfBlocks;
  readonly act: Act;
}
/** It moves the cursor or the selection, or asks the column for something else that is no wish; false: there is nowhere to go. */
export interface OnColumn extends Named {
  readonly move: (column: Column, aim?: Aim) => boolean;
  /** It is for what can be written, as every act is. */
  readonly writes?: true;
}
/** It changes what the window shows. `at` is where the user is, or what a menu was opened for, and then `aim` what in it. */
export interface OnFrame extends Named {
  readonly run: (frame: Frame, at: Here, all: Do, aim: Aim | undefined) => Answer;
}
/** The same, if the part it belongs to is not hidden. */
export interface OnHidden extends For<Frame> {
  readonly name: OfHidden;
  readonly unlessHidden: (frame: Frame) => Answer;
}
/** It opens a small window that asks for more, and acts on `aim` when that is answered (W2); false: there is nothing to act on. */
export interface Opens extends For<On | null> {
  readonly name: OfBlocks | OfPictures | Of<"code">;
  readonly opens: (column: Column, aim: Aim, frame: Frame, all: Do) => boolean | Promise<boolean>;
}
/** On the reference that was pressed for a menu, or that at the cursor. */
export interface OnReference extends Named {
  readonly name: OfReference;
  readonly reference: (frame: Frame, column: Column, it: Reference, all: Do) => Answer;
  readonly writes?: true;
}
/** The result on the line where the command was invoked. */
export interface OnResult extends Named {
  readonly result: (frame: Frame, text: string) => Answer;
}
/** What a plugin has added. It comes and goes while Tine runs, and its name begins as none of Tine's own does. */
export interface Added extends Omit<Named, "name"> {
  /** Also in `logseq/config.edn`, if he gives it a key, and there Logseq has to read it: with a second `/` it would refuse the whole
   *  file. `plugin.ID/…` is what Logseq's own plugins are called there. */
  readonly name: `${typeof ADDED}${string}/${string}`;
  readonly words: string;
  readonly act: Act;
}
export const ADDED = "tine-plugin.";
export const isAdded = (name: string): name is Added["name"] => name.startsWith(ADDED) && name.includes("/");

export type Command = OnResult | OnReference | OnPage | OnPlace | OnTab | OnQuery | OnText | OnBlocks | OnColumn | OnFrame | OnHidden | Opens;
/** Tine's own, or a plugin's. */
export type AnyCommand = Command | Added;
export type AnyName = AnyCommand["name"];
