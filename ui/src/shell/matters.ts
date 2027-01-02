// What he is told, a row for each matter: its words, which button, whether Undo is offered, and what makes it go. Nowhere else is any of
// it decided: who has something to tell says `notices.put("itsRow", what it is about)`. What the core tells has a row by its type, so
// something new there doesn't compile until it stands here; so does what the surface says (`Around`) and is a notice and nothing else.
import { type Activity, type Asking, type Core, type DayStayed, nameIn, type OwnStyles, type PageId, type PageName, type PrintOutcome, type Reason, type Step, type Told, type Tray, type Unsaved, type WaitsFor, type WhyNotInCell } from "../channel";
import { say, sayCount, sayList } from "../speech";
import { type Around, type OnItsWay, pageName, said, whyReadOnly } from "../surface";
import { nameOfFile } from "./asset";
import { askToRestore, whenOf } from "./backups";
import type { Do } from "./do";
import { chooseProgram } from "./drawings";
import { few, nameOfBlock, some } from "./names";
import { hasScheme } from "./outside";
import type { Answer } from "./parts/press";
import { openSettings } from "./settings";
import { writesStyles } from "./styles-editor";

export interface Button {
  readonly says: string;
  readonly does: (all: Do) => Answer;
  /** The notice goes with it, once it is done. Else it goes when it is no longer true. */
  readonly goes?: true;
}

/** What makes a notice go by itself: `soon`, the next key or press or a moment, as he can do nothing about it; `withAPress` of the mouse, as
 *  he may be typing and hasn't looked up yet; `whenOld`, with a press too, but not with those of the first moments: by one of these he goes
 *  where he types next; `atNext`, the next key or press. Without it he puts it away himself. */
export type Passes = "soon" | "withAPress" | "whenOld" | "atNext";

/** Rows whose place others take, and refusals that have one of their own. */
type Shared = "answer" | "cameBack" | "DeviceNotSet" | "notAdded" | "notCopied" | "takesIn" | "TitleIsTaken" | "PlaceIsGone";

export interface Matter {
  readonly text: string;
  /** Another of the same row stands beside this one, if it is about something else. */
  readonly about?: string | number;
  /** It takes the place of what that row has said. */
  readonly as?: Shared;
  /** Words of the user's, to be copied. */
  readonly words?: string;
  readonly button?: Button;
  readonly other?: Button;
  /** What is done when he puts it away. */
  readonly closed?: (all: Do) => void;
  readonly passes?: Passes;
  /** What it says is of this step of Undo, and goes with it. */
  readonly of?: Step | null;
  /** It offers to take that step back. */
  readonly offersUndo?: true;
  /** A text of this page is kept: he is offered to put back what has come to the list since. */
  readonly kept?: PageId;
  /** An act that waits: it goes away by itself. */
  readonly waits?: true;
  /** It can't be put away, and nothing comes after it. */
  readonly stays?: true;
  /** What he typed waits and goes on where it was, when he has pressed its button. */
  readonly goesOn?: true;
  /** It tells how something is going on: nothing for the list of recent ones. */
  readonly isPassing?: true;
  /** In that list, where no name of his may stand; and as what it is counted, if at all. */
  readonly recent?: string;
  readonly kind?: Activity | null;
  /** Asked as long as it stands: it `goes` when it is no longer true, or it is `otherwise` by now. */
  readonly watch?: (core: Core, now: { readonly goes: () => void; readonly otherwise: (more: Partial<Matter>) => void }) => Asking;
}

type Names<T> = T extends string ? never : keyof T;
type Of<T, K> = T extends { [name in K & string]: infer V } ? V : never;
const undone = (of: Step | null) => ({ of, offersUndo: true }) as const;
/** An act has done more than he saw; he may have written on before he takes it back (chapter 02). */
const ofMuch = (step: Step | null): Pick<Matter, "of" | "offersUndo" | "passes"> => ({ ...undone(step), passes: step ? "whenOld" : "withAPress" });
const goThere = (to: (all: Do) => Answer): Button => ({ says: say("notice.goThere"), does: to });

/** What came of an act. null: that is no notice. Where links lead now is said with the way back, and stays until he has read it (chapter 04). */
const TOLD: { readonly [K in Names<Told>]: ((it: Of<Told, K>, of: Step | null) => Matter) | null } = {
  FieldRenamed: null, // the table shows it
  // done in the box that is gone by now: from here it can be taken back
  Captured: ({ name }, of) => ({ text: say("told.Captured", { page: said(name) }), ...undone(of), passes: "withAPress" }),
  Carried: ({ tasks, to, none_on }, of) => ({
    text: tasks ? sayCount("told.Carried", tasks, { to: said(to) }) : none_on ? say("told.Carried.noneOn", { on: said(none_on) }) : say("told.Carried.none"),
    ...ofMuch(of),
  }),
  PageDeleted: ({ name }, of) => ({ text: say("told.PageDeleted", { page: said(name) }), ...ofMuch(of) }),
  Replaced: ({ places }, of) => ({ text: say("told.Replaced", { n: String(places) }), ...ofMuch(of) }),
  Went: ({ cut, under, several }, of) => ({ text: sayCount(cut ? (several ? "told.cutUnderThem" : "told.cutUnder") : several ? "told.deletedUnderThem" : "told.deletedUnder", under), ...ofMuch(of) }),
  LinksTurn: ({ links, name, from }, of) => ({ text: sayCount("told.LinksTurn", links, { name: said(name), from: said(from) }), ...undone(of) }),
  LinksLeadTo: ({ links }, of) => ({ text: sayCount("told.LinksLeadTo", links), ...undone(of) }),
  // it is asked behind the change that it is about, and goes whoever has seen to that
  LinksLeadNowhere: ({ links, ids }, of) => ({
    text: sayCount("told.LinksLeadNowhere", links), ...undone(of),
    watch: (core, { goes }) => core.ask({ Quotes: { ids: [...ids] } }, ids.length, (answer) => void (answer && "Quotes" in answer.rows && answer.rows.Quotes.every((q) => q.of || !q.refers) && goes())),
  }),
  LinksDoNotFollow: ({ links }, of) => ({ text: sayCount("told.LinksDoNotFollow", links), of }),
  LinksWait: ({ links }) => ({ text: sayCount("told.LinksWait", links), passes: "atNext" }),
  TasksStayed: ({ days }, of) => ({ text: stayedOf(days), of }),
  Stayed: (_, of) => ({ text: say("told.Stayed"), of }),
  NoProperty: ({ all }, of) => ({ text: say(all ? "told.NoProperty.all" : "told.NoProperty"), of }),
  IdTakenApart: (_, of) => ({ text: say("told.IdTakenApart"), of }),
  TwoWordings: (_, of) => ({ text: say("told.TwoWordings"), of, kind: "ChangedElsewhere" }),
  HadChanged: (_, of) => ({ text: say("told.HadChanged"), of, kind: "ChangedElsewhere" }),
  DeletedElsewhere: ({ page }) => ({ text: say("told.DeletedElsewhere"), kept: page, kind: "ChangedElsewhere" }),
  Kept: ({ page }) => ({ text: say("told.Kept"), about: page, kept: page }),
  NoBackup: ({ of_act, why }) => ({ text: say(of_act ? "told.NoBackupOfAct" : "told.NoBackup", { why }), kind: "CannotBackUp" }),
  NoLog: ({ why }) => ({ text: say("told.NoLog", { why }), kind: "CannotLog" }),
  LogDamaged: ({ folder }, of) => ({ text: say("told.LogDamaged", { folder }), of }),
  NoHistory: ({ why }, of) => ({ text: say("told.NoHistory", { why }), of }),
  // it may come later, by a sync service on a new device: then the same notice offers it
  NoTemplate: ({ name, day }) => ({
    text: say("told.NoTemplate", { name }), recent: say("trouble.noTemplate"), kind: "MissingTemplate",
    watch: (core, { otherwise }) => core.ask({ TemplateNamed: { name } }, 1, (answer) => void (answer && "Blocks" in answer.rows && answer.rows.Blocks.length && otherwise({
      button: { says: say("notice.insertNow"), goes: true, does: async ({ frame: { window } }) => window.accept({ InsertTemplate: { at: { Blocks: { page: await window.page(day, window.signal), blocks: [] } }, name } }) },
    }))),
  }),
  NotDeleted: ({ why }, of) => ({ text: say("told.NotDeleted", { why }), of }),
  NotReplaced: ({ places }, of) => ({ text: sayCount("told.NotReplaced", places), of }),
  NotSet: (_, of) => ({ text: say("told.NotSet"), of }),
  OldNameStays: ({ places, pages }, of) => ({ text: sayCount("told.OldNameStays", places, { pages: some(pages) }), of }),
  KeepsItsName: ({ left_out }, of) => ({ text: say("told.KeepsItsName", { lines: left_out.join(", ") }), of }),
  LeftOut: ({ pages }, of) => ({ text: say("told.LeftOut", { pages: some(pages) }), of }),
  NotTakenBack: (_, of) => ({ text: say("told.NotTakenBack"), of }),
  SettingsLate: ({ why }, of) => ({ text: say("told.SettingsLate", { why }), of }),
  // one who took a restore back has the pages; what else it brought goes back by the backup made before it
  OnlyPagesBack: ({ backup }) => ({ text: say("told.OnlyPagesBack"), button: { says: say("notice.takeThemBack"), goes: true, does: ({ frame }) => askToRestore(frame, { of: null, name: backup }) } }),
  Restored: ({ files, left_out }, of) => ({ text: left_out.length === 0 ? sayCount("told.Restored", files) : sayCount("told.RestoredInPart", files, { files: few(left_out) }), of }),
  // he may be writing when it comes
  ReadAgain: ({ unread }, of) => (unread.length ? { text: say("told.ReadAgain.but", { pages: few(unread) }), of } : { text: say("told.ReadAgain"), passes: "withAPress" }),
  StandsApart: ({ page, block }, of) => ({ text: say("told.StandsApart"), of, button: goThere(({ frame }) => frame.goToBlockOf(page, block)) }),
  PutBack: (_, of) => ({ text: say("told.PutBack"), of }),
};

/** Why an act was refused. Here stands what is more than its words, which are `refused.` and its name. */
const REFUSED: { readonly [K in Names<Reason>]: (it: Of<Reason, K>) => Matter } = {
  BreaksTine: (version) => ({ text: say("refused.BreaksTine", { version }) }),
  CannotJoin: (clash) => (typeof clash === "string" ? { text: say(`refused.CannotJoin.${clash}`) } : { text: say("refused.CannotJoin.Property", { property: clash.Property }), recent: say("trouble.property") }),
  CannotReadBackup: (why) => ({ text: say("refused.CannotReadBackup", { why }), kind: "CannotRead" }),
  CannotWrite: ([, file]) => ({ text: say("refused.CannotWrite", { file }), kind: "Unsaved" }),
  ChangedSince: () => ({ text: say("refused.ChangedSince"), kind: "ChangedElsewhere" }),
  NoColumnName: (why) => ({ text: typeof why === "string" ? say(`refused.Column.${why}`) : say("refused.Column.IsUsed", { page: said(why.IsUsed) }) }),
  NotInCell: ({ why }) => ({ text: whyNotInCell(why), ...(why === "Changed" && { kind: "ChangedElsewhere" }) }),
  NameIsAlias: () => ({ text: say("refused.NameIsAlias") }),
  NameIsLinked: ({ links }) => ({ text: sayCount("refused.NameIsLinked", links) }),
  SaysOtherwiseThere: ({ words }) => ({ text: say("refused.SaysOtherwiseThere", { words }) }),
  EmptyTemplate: (name) => ({ text: say("refused.EmptyTemplate", { name }), recent: say("trouble.emptyTemplate") }),
  IsReferredTo: () => ({ text: say("refused.IsReferredTo") }),
  NameIsTaken: () => ({ text: say("refused.NameIsTaken") }),
  // links lead to a name without a page until that is settled (chapter 04): so it stays, one for each page
  TitleIsTaken: ({ page, name, old }) => ({
    text: say("refused.TitleIsTaken", { name: said(name), old: said(old) }), about: page, as: "TitleIsTaken", kind: "Notice",
    button: { says: say("notice.titleBack"), does: ({ frame }) => frame.window.accept({ PutTitleBack: { page, title: old } }) },
    // an ordinary renaming, which asks and takes the links along: they still have the old title
    other: { says: say("around.merge"), does: ({ frame }) => frame.window.accept({ RenamePage: { page, name, is_sure: false, into: [], takes_alias: false, had: old } }) },
  }),
  WouldMerge: () => ({ text: say("refused.NameIsTaken") }),
  NewerStep: ({ name }) => ({ text: say("refused.NewerStep", { page: said(name) }) }),
  UndoneLater: ({ name }) => ({ text: say("refused.UndoneLater", { page: said(name) }) }),
  NoAnswer: () => ({ text: say("refused.NoAnswer"), kind: "CannotRead" }),
  NoBackup: (why) => ({ text: say("refused.NoBackup", { why }), kind: "CannotBackUp" }),
  NoFile: () => ({ text: say("refused.NoFile") }),
  NoNextTime: () => ({ text: say("refused.NoNextTime") }),
  NoTemplate: (name) => ({ text: say("refused.NoTemplate", { name }), recent: say("trouble.noTemplate"), kind: "MissingTemplate" }),
  PlaceIsGone: ({ files }) => ({ text: say("refused.PlaceIsGone", { files: sayList(files) }), about: files.join("/"), as: "PlaceIsGone" }),
  OtherSyntax: () => ({ text: say("refused.OtherSyntax") }),
  PageChangedSince: () => ({ text: say("refused.PageChangedSince"), kind: "ChangedElsewhere" }),
  TemplateIsTaken: ({ name, page, block }) => ({
    text: say("refused.TemplateIsTaken", { name, page: said(page) }), recent: say("trouble.templateIsTaken"),
    button: { ...goThere(({ frame }) => frame.goToBlock(page, block, "here")), goes: true },
  }),
  ReadOnly: ([, why]) => ({ text: whyReadOnly(why), kind: "ReadOnly" }),
};
/** He can do nothing about these, and sees himself that nothing has come of it. */
const NOTHING_TO_DO: readonly Reason[] = ["NothingToUndo", "NothingToRedo", "NothingToUndoHere", "NothingToRedoHere", "StepIsGone", "NothingAbove", "CannotGoThere", "NoHeading"];

function refusedBy(why: Reason): Matter {
  if (typeof why === "string") return { text: say(`refused.${why}`) };
  const name = nameIn(why);
  return REFUSED[name](why[name as keyof typeof why]);
}
/** In words. `recent`: for the list of recent ones, where no name of his may stand. */
export const reasonOf = (why: Reason, recent = false): string => {
  const it = refusedBy(why);
  return (recent && it.recent) || it.text;
};
export const whyNotInCell = (why: WhyNotInCell): string => (why === "NoDate" ? say("refused.NoDate") : say(`refused.Cell.${why}`));

/** The days with the same reason in one sentence. */
function stayedOf(days: readonly DayStayed[]): string {
  const by = new Map<string, PageName[]>();
  for (const { name, why } of days) {
    const words = whyStayed(why);
    by.set(words, [...(by.get(words) ?? []), name]);
  }
  return [...by].map(([why, names]) => say("told.TasksStayed", { pages: some(names), why })).join(" ");
}
function whyStayed(why: Reason): string {
  if (why === "TooLarge") return say("stayed.tooLarge");
  if (typeof why === "object" && "CannotWrite" in why) return say("stayed.cannotWrite");
  if (typeof why === "object" && "NoAnswer" in why) return say("stayed.cannotRead");
  return typeof why === "object" && "ReadOnly" in why ? whyReadOnly(why.ReadOnly[1]) : reasonOf(why, true);
}

/** A matter of its own; null: it is over, and so is its notice; undefined: there is nothing to say. Several stand beside each other. */
type Said = Matter | null | undefined | readonly Matter[];
/** What comes from the core and is a notice, and nothing else: the row has its name. */
type OfHeard = "OfLink" | "NotWoken" | "PluginFailed" | "StillUnsaved" | "DeviceNotSet" | "NoTheme" | "NotOpened" | "DrawingNotOpened" | "NotAdded" | "WaitsFor" | "NeverCame" | "OpenedAsBefore" | "NoFile";
const HEARD: { readonly [K in OfHeard]: (it: Parameters<Around["hears"][K]>[0]) => Said } = {
  OfLink: ({ says, link }) => ({
    text: says,
    ...(link === null ? { passes: "withAPress" } : { button: { says: say("links.follow"), goes: true, does: ({ frame }) => frame.openAddress(link, true) } }),
  }),
  NotWoken: () => ({ text: say("workspaces.notWoken"), passes: "withAPress" }),
  PluginFailed: ([name, failed]) => {
    const [kind, why] = typeof failed === "string" ? [failed, ""] : "Fault" in failed ? (["Fault", failed.Fault] as const) : (["NotBegun", failed.NotBegun] as const);
    return { text: say(`notice.plugin${kind}`, { name, why }), about: name };
  },
  StillUnsaved: ({ graph, pages }) => ({ text: say("graphs.stillUnsaved", { graph, pages: some(pages.map(pageName)) }), about: graph }),
  DeviceNotSet: (why) => ({ text: say("notice.deviceNotSet", { why }) }),
  NoTheme: (why) => ({ text: "NotOne" in why ? say("theme.notOne", { why: why.NotOne }) : "Newer" in why ? say("theme.newer", { why: why.Newer }) : say("theme.notAllowed", { why: why.NotAllowed }) }),
  NotOpened: (address) => ({ text: say(hasScheme(address) ? "notice.notOpened" : "notice.notYetOpened"), about: address, words: address }),
  // once he chooses another program, the drawing opens in that
  DrawingNotOpened: ({ file, kind, program }) => ({
    text: program ? say("notice.drawingNotOpened.failed", { program, name: nameOfFile(file) }) : say(`notice.drawingNotOpened.${kind}`),
    about: file,
    button: { says: say("notice.chooseProgram"), goes: true, does: ({ frame }) => chooseProgram(frame.core, file, kind) },
    other: { says: say("settings.showFolder"), does: ({ frame }) => frame.core.tell({ ShowAsset: file }) },
  }),
  NotAdded: ([name, why]) => notAdded(name, why),
  WaitsFor: (files) => takesIn(files),
  NeverCame: (files) => files.map(({ name, page }) => ({ text: say(page ? "notice.neverCame" : "notice.neverCameAnywhere", { name, page: said(pageName(page)) }), about: `${name} ${page}` })),
  OpenedAsBefore: (page) => ({ text: say("notice.openedAsBefore", { page: said(page) }) }),
  NoFile: (page) => ({ text: say("notice.noFile", { page: said(page) }), passes: "soon" }),
};
type OfNews = "RestoreCut" | "FirstCopy" | "FileStays";
const NEWS: { readonly [K in OfNews]: (it: Parameters<Around["news"][K]>[0]) => Said } = {
  // it stays until he says which way: nothing goes on by itself, and it is over when the core says so
  RestoreCut: (cut) => cut && {
    text: say("notice.restoreCut", { from: whenOf(cut.backup.name) }),
    button: { says: say("notice.restoreAgain"), does: ({ frame }) => askToRestore(frame, cut.backup) },
    ...(cut.before && { other: { says: say("notice.restoreBack"), does: ({ frame }) => askToRestore(frame, cut.before!) } }),
    closed: ({ frame }) => frame.core.tell("LeaveRestoreCut"),
  },
  // in every window, until he has read where the copy is, or goes on without it
  FirstCopy: (stands) => {
    if (stands === null) return null;
    const leaves = ({ frame }: Do): void => frame.core.tell("LeaveFirstCopy");
    if ("Stuck" in stands) {
      const { why, has_notes } = stands.Stuck;
      return { text: say(has_notes ? "notice.copyOfFilesWaits" : "notice.copyWaits", { why }), button: { says: say("notice.withoutCopy"), does: leaves }, ...(!has_notes && { stays: true }) };
    }
    const { folder, missing, links } = stands.Whole;
    const all = [say("notice.copied", { folder }), ...(missing.length ? [say("notice.copiedWithout", { files: few(missing) })] : []), ...(links.length ? [say("notice.copiedLinks", { links: few(links) })] : [])];
    return { text: all.join(" "), button: { says: say("notice.showCopy"), does: ({ frame }) => frame.core.tell("ShowBackups") }, closed: leaves };
  },
  FileStays: ({ file, why }) => ({
    text: why === "Outside" ? say("picture.outside", { file }) : "NamedIn" in why ? say("picture.isUsed", { file, by: why.NamedIn }) : "Failed" in why ? say("picture.stays", { file, why: why.Failed }) : "BackAs" in why ? say("picture.backAs", { file, as: why.BackAs }) : say("picture.notBack", { file, why: why.NotBack }),
    as: "notAdded", about: file,
  }),
};

const notAdded = (name: string, why: string): Matter => ({ text: why ? say("notice.notAdded", { name, why }) : say("notice.notAddedAtAll", { name }), as: "notAdded", about: name });
const takesIn = (files: readonly string[]): Matter => ({ text: files.length ? say("notice.closingFiles", { names: some(files.map(pageName)) }) : say("notice.closing"), as: "takesIn" });
/** The same of what the surface tells its surroundings. */
type OfSurface = "silent" | "homeless" | "notCopied" | "notCut" | "notPasted" | "codeEnds" | "gone" | "cameBack" | "notSaved" | "notAdded" | "takesIn";
const AROUND: { readonly [K in OfSurface]: (...of: Parameters<Around[K]>) => Said } = {
  // the app hears that press itself (app/src/hand.rs): it would wait behind the keys
  silent: (is) => (is ? { text: say("notice.silent"), goesOn: true, kind: "InputMethod", button: { says: say("notice.goOn"), goes: true, does: () => {} } } : null),
  homeless: (words) => ({ text: say("notice.homeless"), about: words, words }),
  notCopied: () => ({ text: say("notice.notCopied") }),
  notCut: () => ({ text: say("notice.notCut"), as: "notCopied" }),
  notPasted: (why) => ({ text: typeof why === "string" ? say(`notice.notPasted.${why}`) : whyReadOnly(why.isReadOnly) }),
  codeEnds: () => ({ text: say("notice.codeEnds") }),
  gone: (words) => ({ text: say("notice.gone"), words, stays: true }),
  cameBack: (isWhole) => ({ text: say(isWhole ? "notice.cameBackWhole" : "notice.cameBack") }),
  notSaved: (words) => ({ text: say("notice.notSaved"), as: "cameBack", ...(words && { words }) }),
  notAdded,
  takesIn,
};

/** So many pages are named in one notice. */
export const NAMED = 3;
const WAITS = (on: WaitsFor): "Backup" | "File" | "Page" | "Plugin" | "Reading" | "Window" => (typeof on === "string" ? on : "Page");

/** What the window itself has to say. */
const OWN = {
  /** Why nothing came of what he has just done, or that it did, where he can't see it. */
  answer: (text: string, passes: Passes): Said => ({ text, passes }),
  /** Of a button that has failed. */
  failed: (text: string): Said => ({ text }),
  fromTrash: (text: string, page: PageName | null): Said => ({
    text, as: "answer", passes: "withAPress",
    ...(page !== null && { button: { says: say("command.page/open"), goes: true, does: ({ frame }: Do) => frame.go({ Page: page }) } }),
  }),
  emptied: (text: string): Said => ({ text }),
  git: (why: string | null): Said => why === null ? null : { text: why, button: { says: say("command.git/history"), does: (all) => all.choose("git/history") } },
  attachments: (folder: string | null): Said => folder === null ? null : {
    text: say("notice.attachments", { folder }),
    button: { says: say("notice.allow"), does: ({ frame }) => frame.core.tell({ Approve: folder }) },
    other: { says: say("notice.notHere"), does: ({ frame }) => frame.core.tell({ NotHere: folder }) },
  },
  /** An act of this window changed these, and doesn't show them. */
  elsewhere: (names: readonly PageName[], more: number): Said => ({ text: say("notice.elsewhere", { pages: sayList([...names.map(said), ...(more ? [sayCount("notice.morePages", more)] : [])]) }), passes: "withAPress" }),
  /** An act is held back (T17); `page`: the one whose file does not answer. */
  waits: (it: { readonly number: number; readonly pages: readonly PageName[]; readonly on: WaitsFor }, page: PageName | null): Said => {
    const [on, stopped, pages] = [WAITS(it.on), page ? said(page) : "", sayList(it.pages.map(said))];
    return {
      text: pages || on === "Window" || on === "Plugin" ? say(`waits.${on}`, { pages, page: stopped }) : say(`waits.${on}.byItself`, { page: stopped }),
      waits: true, isPassing: true,
      button: on === "Window" ? { says: say("waits.without"), does: ({ frame }) => frame.core.tell("Without") } : { says: say("waits.off"), does: ({ frame }) => frame.core.tell({ CallOff: it.number }) },
    };
  },
  /** Something of this window's own is on its way; Escape in the text ends it too. */
  comes: (by: number, on: OnItsWay, end: () => void): Said => ({ text: typeof on === "string" ? say(`comes.${on}`) : say("comes.page", { page: said(on.page) }), about: by, isPassing: true, button: { says: say("comes.end"), does: end } }),
  /** These went into no file for a while already. */
  unsaved: (pages: readonly Unsaved[]): Said => pages.length ? { text: say("notice.unsaved", { pages: sayList(pages.map((p) => say("notice.unsavedPage", { name: said(p.name), why: p.why }))) }), kind: null } : null,
  stillThere: ({ page, name, why }: Unsaved): Said => ({ text: say("notice.stillThere", { name: said(name), why }), about: page, kind: null, button: { says: say("notice.undelete"), does: ({ frame }) => frame.core.tell({ Undelete: page }) } }),
  /** What was written into a cell. */
  cellNotWritten: (name: string, { row, field, text, why }: { readonly row: string; readonly field: string; readonly text: string; readonly why: string }): Said => ({
    text: say("notice.cellNotWritten", { field, row: nameOfBlock(row), why }), about: name, words: text, recent: why, closed: ({ frame }) => frame.drafts.forget(name),
  }),
  lostPlace: (block: { readonly nth: number; readonly page: PageName; readonly words: string }): Said => ({ text: say("notice.lost", { page: said(block.page) }), about: `${block.nth} ${block.page}`, words: nameOfBlock(block.words) }),
  /** There is none on this computer, and he has asked for it. */
  tray: (now: Tray): Said => now === "Not" ? { text: say("tray.none"), passes: "withAPress" } : null,
  /** The window was to go into the tray, and something in it waits for him. */
  notHidden: (): Said => ({ text: say("tray.notHidden"), passes: "withAPress" }),
  drawnAgain: (): Said => ({ text: say("trouble.drawnAgain"), passes: "withAPress" }),
  stylesUnread: ({ trouble, text }: OwnStyles): Said => trouble && { text: trouble === "CutOff" ? say(text === null ? "styles.cutOffAll" : "styles.cutOff") : say(text === null ? "styles.unreadAll" : "styles.unread", { why: trouble.Unread }), kind: "CannotRead" },
  stylesTyped: (): Said => ({ text: say("styles.typed"), button: { says: say("styles.write.look"), does: ({ frame }) => writesStyles(frame.core) } }),
  stylesNew: (): Said => ({ text: say("styles.new") }),
  stylesWeb: (): Said => ({ text: say("styles.web") }),
  fontMissing: (fonts: readonly string[]): Said => ({ text: say("notice.fontMissing", { fonts: sayList(fonts) }), button: { says: say("command.ui/select-theme-color"), does: (all) => openSettings(all, "textFont") } }),
  printed: (outcome: PrintOutcome): Said => {
    if (outcome === "Cancelled") return undefined;
    if (typeof outcome === "object") return { text: say("print.failed", { why: outcome.Failed }) };
    return outcome === "NotThere" ? { text: say("print.notThere") } : { text: say(outcome === "Saved" ? "print.saved" : "print.printed"), passes: "soon" };
  },
  // it is said once (chapter 18), and the report can be had later too
  interrupted: (): Said => ({ text: say("trouble.interrupted"), passes: "whenOld", button: { says: say("command.ui/diagnostics"), goes: true, does: (all) => all.choose("ui/diagnostics") } }),
  logRedirected: (): Said => ({ text: say("trouble.redirected") }),
  deviceUnread: (file: string): Said => ({ text: say("notice.deviceUnread", { file }), as: "DeviceNotSet", kind: "CannotRead" }),
  workspacesUnread: (): Said => ({ text: say("workspaces.unread"), kind: "CannotRead" }),
};

/** What each row is told. */
type Takes = { readonly [K in OfHeard]: Parameters<Around["hears"][K]> } & { readonly [K in OfNews]: Parameters<Around["news"][K]> } & { readonly [K in OfSurface]: Parameters<Around[K]> } & { readonly [K in keyof typeof OWN]: Parameters<(typeof OWN)[K]> };
export type Row = keyof Takes;
export type About<K extends Row> = Takes[K];
const SAID: { readonly [K in Row]: (...of: About<K>) => Said } = { ...HEARD, ...NEWS, ...AROUND, ...OWN };
type Puts = <K extends Row>(row: K, ...of: About<K>) => void;
type Hearing<K extends Row> = { readonly [R in K]: (...of: About<R>) => void };
function hearing<K extends Row>(rows: Pick<typeof SAID, K>, put: Puts): Hearing<K> {
  const all: { [R in K]?: (...of: About<R>) => void } = {};
  for (const row of Object.keys(rows) as K[]) all[row] = (...of) => put(row, ...of);
  return all as Hearing<K>;
}
/** All who need nothing but their row. */
export interface Hearings {
  readonly hears: Hearing<OfHeard>;
  readonly news: Hearing<OfNews>;
  readonly around: Hearing<OfSurface>;
}
export const hearings = (put: Puts): Hearings => ({ hears: hearing(HEARD, put), news: hearing(NEWS, put), around: hearing(AROUND, put) });
/** `refused`: all refusals have one place, but for those with one of their own. */
export type Name = Row | Names<Told> | Extract<Told, string> | Shared | "refused";

/** A matter, and the notice it has: what comes later to the same takes its place. */
export interface Put {
  readonly name: Name;
  readonly matter: Matter;
}
export const describe = {
  said<K extends Row>(name: K, of: About<K>): readonly Put[] | null {
    const said = (SAID[name] as (...of: About<K>) => Said)(...of);
    const all = said === undefined ? [] : said === null ? null : "text" in said ? [said] : said;
    return all && all.map((matter) => ({ name: matter.as ?? name, matter }));
  },
  told(it: Told, step: Step | null): Put | null {
    if (typeof it === "string") return { name: it, matter: { text: say(`told.${it}`), ...undone(step) } };
    const name = nameIn(it);
    const matter = TOLD[name]?.(it[name as keyof typeof it], step);
    return matter ? { name, matter } : null;
  },
  refused(why: Reason): Put {
    if (NOTHING_TO_DO.includes(why)) return { name: "refused", matter: { text: reasonOf(why), passes: "soon" } };
    const matter = refusedBy(why);
    return { name: matter.as ?? "refused", matter: { kind: why === "ChangedByOthers" ? "ChangedElsewhere" : why === "CannotLog" ? "CannotLog" : "Refusal", ...matter } };
  },
};
