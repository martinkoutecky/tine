// What the user is told, one notice for each matter; coming again, it is brought up to date (H4). None takes the focus.
import { Action } from "./parts";
import { type Accessor, createSignal, For, type JSX, Show, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { copyText, type Activity, type BackupId, type BlockId, type DayStayed, type FirstCopy, type PageId, type PageName, type Reason, type RestoreCut, type Step, type Told, type Unsaved, type Waiting, type WaitsFor, type WhyNotInCell, type Asking, type GivenId } from "../channel";
import { type OnItsWay, said, type Waiter, whyReadOnly } from "../surface";
import { say, sayCount, sayList } from "../speech";
import { type Answer, presses } from "./parts/press";
import { whenOf } from "./backups";
import type { Passes } from "./do";
import type { KeptActs, KeptTexts } from "./kept";
import { few, some } from "./names";
import "./notices.css";

interface Button {
  readonly says: string;
  readonly does: () => Answer;
}

interface Recent {
  readonly text: string;
  readonly count: number;
}

interface Notice {
  readonly count?: number;
  readonly matter: string;
  readonly text: string;
  /** Words of the user's, to be copied. */
  readonly words?: string;
  /** Texts of this page are kept since `before` was the list; the core tells it before the list has them. */
  readonly kept?: { readonly page: PageId; readonly before: ReadonlySet<string> };
  /** An act that waits: it goes away by itself. */
  readonly waits?: true;
  readonly button?: Button;
  readonly other?: Button;
  /** When it is put away. */
  readonly closed?: () => void;
  /** It can't be put away. */
  readonly stays?: true;
  readonly passes?: Passes;
  /** What it says is of this step of Undo. */
  readonly step?: Step | undefined;
  /** Since when it stands, by `performance.now()`. */
  readonly since: number;
}

/** So long, in ms, a notice that passes can be read. */
const MOMENT = 5_000;
/** After so long, in ms, whoever wanted the way back it offers has taken it. */
const OLD = 10_000;
/** In ms. */
const READABLE = 1_000;
const PASSING: readonly Reason[] = ["NothingToUndo", "NothingToRedo", "NothingToUndoHere", "NothingToRedoHere", "StepIsGone", "NothingAbove", "CannotGoThere", "NoHeading"];

/** He is told where links lead now, with the way back (chapter 04): it stays until he has read it. */
const ofLinks = ["LinksTurn", "LinksLeadNowhere", "LinksLeadTo", "LinksMayLeadNowhere"];
/** Done in the box that is gone by now: from here it can be taken back. */
const CAPTURED = "Captured";
/** What an act has done to more than he saw, with the way back; he may have written on before he takes it (chapter 02). */
const ofMuch = ["Carried", "PageDeleted", "Replaced", "Went"];

const isOld = (n: Notice): boolean => performance.now() - n.since > OLD;
const goesWithAPress = (n: Notice): boolean => n.passes === "soon" || n.passes === "withAPress" || (n.passes === "whenOld" && isOld(n));

export class Notices {
  // For this window alone. Neither a message nor its identity is a diagnostic.
  private readonly history = createSignal<readonly Recent[]>([]);
  readonly recent: Accessor<readonly Recent[]> = this.history[0];

  /** `isRepaired`: it was drawn again at once (16, W17). Else it says so itself, in its place. */
  drawingFailed(isRepaired: boolean): void {
    this.remember(say(isRepaired ? "trouble.drawnAgain" : "trouble.draw"), "DrawingFailed");
    if (isRepaired) this.put("drawn", say("trouble.drawnAgain"), { passes: "withAPress" });
  }

  private remember(text: string, kind: Activity | null = "Notice"): number {
    const earlier = untrack(this.recent);
    if (text.length > 2048) text = text.slice(0, 2048) + "…";
    const count = (earlier.find((n) => n.text === text)?.count ?? 0) + 1;
    this.history[1]([{ text, count }, ...earlier.filter((n) => n.text !== text)].slice(0, 20));
    if (kind) this.wants.notice(kind);
    return count;
  }

  clearRecent(): void {
    this.history[1]([]);
  }

  readonly list: readonly Notice[];
  private readonly set: (change: (list: readonly Notice[]) => Notice[]) => void;
  private readonly keptTexts: KeptTexts;
  private readonly wants: Wants;
  private readonly run = presses<string, Step | undefined>();

  /** Brought up to date meanwhile, it is the same notice. */
  press({ matter, step }: Notice, button: Button): void {
    void this.run(matter, step, button.does);
  }

  private passing = 0;
  private readonly waited = new WeakMap<Waiter, number>();
  private waitedLast = 0;
  private newest: Waiting | undefined;
  /** Whoever watches whether what a notice says of links is still true. */
  private readonly watched = new Map<string, Asking>();
  /** The steps whose Undo was pressed in a notice, and is not answered yet. */
  private readonly asked = new Set<Step>();
  private late: ReturnType<typeof setTimeout> | undefined;

  constructor(keptTexts: KeptTexts, wants: Wants) {
    this.keptTexts = keptTexts;
    this.wants = wants;
    const [list, set] = createStore<Notice[]>([]);
    this.list = list;
    this.set = (change) => set((l) => change(l));
    window.addEventListener("keydown", () => this.pass("soon", "atNext"), true);
    // a press on a notice is one on its button, which must still be there for it, and in its place: the others go after it
    let after: Notice[] = [];
    window.addEventListener("click", () => {
      const gone = after.splice(0);
      if (gone.length) this.set((list) => list.filter((n) => !gone.includes(n)));
    });
    // the second press of a double click belongs to the first, and leaves what that has said
    window.addEventListener("mousedown", (e) => {
      if (e.detail >= 2) return;
      if ((e.target as Element).closest(".notices")) after = this.list.filter((n) => goesWithAPress(n));
      else this.pass("soon", "withAPress", "whenOld", "atNext");
    }, true);
  }

  put(matter: string, text: string, more: Pick<Notice, "words" | "kept" | "waits" | "button" | "other" | "closed" | "passes" | "step"> & { recent?: string; kind?: Activity | null } = {}): void {
    if (this.list.some((n) => n.stays)) return;
    // he types on, and what he types is in it: it is the same one still
    const same = more.words === undefined ? undefined : this.list.find((n) => n.matter === matter && n.text === text && n.words !== more.words);
    const count = more.passes || more.waits || matter.startsWith("comes ") ? 0 : same ? same.count ?? 1 : this.remember(more.recent ?? text, more.kind);
    this.set((list) => [...list.filter((n) => n.matter !== matter), { matter, text, count, since: performance.now(), ...more }]);
    if (more.passes !== "soon") return;
    clearTimeout(this.passing);
    this.passing = setTimeout(() => this.pass("soon"), MOMENT);
  }

  private pass(...which: readonly Passes[]): void {
    const goes = (n: Notice): boolean => n.passes !== undefined && which.includes(n.passes) && (n.passes !== "whenOld" || isOld(n));
    if (this.list.some(goes)) this.set((list) => list.filter((n) => !goes(n)));
  }

  /** The last notice there will be. */
  stay(text: string, words: string): void {
    this.set(() => [{ matter: "gone", text, words, stays: true, count: this.remember(text), since: performance.now() }]);
  }

  away(matter: string): void {
    this.watched.get(matter)?.end();
    this.watched.delete(matter);
    this.set((list) => list.filter((n) => n.matter !== matter));
  }

  told(told: readonly Told[], refused: readonly Reason[], step: Step | null): void {
    for (const t of told) {
      const name = typeof t === "string" ? t : Object.keys(t)[0]!;
      const undo = step && [...ofLinks, ...ofMuch, CAPTURED].includes(name) ? { step, button: { says: say("command.editor/undo"), does: () => this.takeBack(step) } } : step ? { step } : {};
      if (typeof t === "string") this.put(name, sentenceOf(t), undo);
      else if ("NoTemplate" in t) this.noTemplate(name, t.NoTemplate, sentenceOf(t));
      else if ("HadChanged" in t || "TwoWordings" in t) this.put(name, sentenceOf(t), { ...undo, kind: "ChangedElsewhere" });
      else if ("NoLog" in t) this.put(name, sentenceOf(t), { kind: "CannotLog" });
      else if ("NoBackup" in t) this.put(name, sentenceOf(t), { kind: "CannotBackUp" });
      else if ("StandsApart" in t) {
        const { page, block } = t.StandsApart;
        this.put(name, sentenceOf(t), { ...undo, button: { says: say("notice.goThere"), does: () => this.wants.goToPage(page, block) } });
      } else if ("Kept" in t) this.kept(t.Kept.page, sentenceOf(t));
      else if ("DeletedElsewhere" in t) this.kept(t.DeletedElsewhere.page, sentenceOf(t), "ChangedElsewhere");
      else if ("ReadAgain" in t && !t.ReadAgain.unread.length) this.put(name, sentenceOf(t), { passes: "withAPress" }); // he may be writing when it comes
      else if ("OnlyPagesBack" in t) this.onlyPages(t.OnlyPagesBack.backup, sentenceOf(t));
      else this.put(name, sentenceOf(t), ofMuch.includes(name) ? { ...undo, passes: step ? "whenOld" : "withAPress" } : "Captured" in t ? { ...undo, passes: "withAPress" } : "LinksWait" in t ? { passes: "atNext" } : undo);
    }
    for (const t of told) if (typeof t !== "string" && "LinksLeadNowhere" in t) this.lost(t.LinksLeadNowhere.ids);
    if (refused.length) this.asked.clear(); // it may have been that Undo, which can be pressed again then
    for (const r of refused)
      if (typeof r === "object" && "TitleIsTaken" in r) this.taken(r.TitleIsTaken);
      else if (typeof r === "object" && "TemplateIsTaken" in r) {
        const { page, block } = r.TemplateIsTaken;
        this.put("refused", reasonOf(r), { button: { says: say("notice.goThere"), does: () => (this.away("refused"), this.wants.goTo(page, block)) }, recent: reasonOf(r, true), kind: refusal(r) });
      } else this.put(typeof r === "object" && "PlaceIsGone" in r ? `gone ${r.PlaceIsGone.files.join("/")}` : "refused", reasonOf(r), PASSING.includes(r) ? { passes: "soon" } : { recent: reasonOf(r, true), kind: refusal(r) });
  }

  /** The template may come later, by a sync service on a new device: then the same notice offers it. */
  private noTemplate(matter: string, { name, day }: { readonly name: string; readonly day: PageName }, text: string): void {
    this.away(matter);
    this.put(matter, text, { recent: say("trouble.noTemplate"), kind: "MissingTemplate" });
    const button = { says: say("notice.insertNow"), does: () => this.wants.insertTemplate(day, name).then((done) => done && this.away(matter)) };
    this.watched.set(matter, this.wants.whenTemplate(name, () => this.set((list) => list.map((n) => (n.matter === matter ? { ...n, button } : n)))));
  }

  /** The notice goes as soon as it isn't true any more, whoever has seen to that. It is asked behind the change that it is about. */
  private lost(ids: readonly GivenId[]): void {
    const matter = "LinksLeadNowhere";
    this.watched.get(matter)?.end();
    this.watched.set(matter, this.wants.whenLinksLead(ids, () => this.away(matter)));
  }

  /** Links lead to a name without a page until that is settled (chapter 04): so it stays, one for each page. */
  private taken({ page, name, old }: { page: PageId; name: PageName; old: PageName }): void {
    const does = (): Promise<boolean> => this.wants.titleBack(page, old);
    const merge = (): Promise<boolean> => this.wants.mergeByTitle(page, old, name);
    this.put(`title ${page}`, reasonOf({ TitleIsTaken: { page, name, old } }), { button: { says: say("notice.titleBack"), does }, other: { says: say("around.merge"), does: merge } });
  }

  /** One who took a restore back has the pages; what else it brought goes back by the backup made before it. */
  private onlyPages(backup: string, text: string): void {
    const does = (): Answer => this.wants.restore({ of: null, name: backup }).then((done) => done && this.away("OnlyPagesBack"));
    this.put("OnlyPagesBack", text, { button: { says: say("notice.takeThemBack"), does } });
  }

  /** It stays until he says which way: nothing goes on by itself. */
  restoreCut(cut: RestoreCut | null): void {
    if (cut === null) return this.away("RestoreCut");
    // it goes when the core says that it is over
    const to = (backup: BackupId) => (): Answer => this.wants.restore(backup);
    this.put("RestoreCut", say("notice.restoreCut", { from: whenOf(cut.backup.name) }), {
      button: { says: say("notice.restoreAgain"), does: to(cut.backup) },
      ...(cut.before && { other: { says: say("notice.restoreBack"), does: to(cut.before) } }),
      closed: () => this.wants.leaveRestoreCut(),
    });
  }

  /** It goes when the core says so, in every window: once he has read where the copy is, or goes on without it. */
  firstCopy(stands: FirstCopy | null): void {
    if (stands === null) return this.away("FirstCopy");
    if ("Whole" in stands) {
      const { folder, missing, links } = stands.Whole;
      const all = [say("notice.copied", { folder })];
      if (missing.length) all.push(say("notice.copiedWithout", { files: few(missing) }));
      if (links.length) all.push(say("notice.copiedLinks", { links: few(links) }));
      this.put("FirstCopy", all.join(" "), { button: { says: say("notice.showCopy"), does: () => this.wants.showBackups() }, closed: () => this.wants.leaveFirstCopy() });
    } else {
      const { why, has_notes } = stands.Stuck;
      const button = { says: say("notice.withoutCopy"), does: () => this.wants.leaveFirstCopy() };
      this.put("FirstCopy", say(has_notes ? "notice.copyOfFilesWaits" : "notice.copyWaits", { why }), { button, ...(!has_notes && { stays: true as const }) });
    }
  }

  /** The second press of an impatient hand would be one too many. */
  private takeBack(step: Step): void {
    if (this.asked.has(step)) return;
    this.asked.add(step);
    this.wants.takeBack(step);
  }
  /** Taken back here or in another window, dropped or forgotten: their notices would offer what can't be done. */
  stepsGone(steps: readonly Step[]): void {
    for (const step of steps) this.asked.delete(step);
    for (const { matter } of this.list.filter((n) => n.step !== undefined && steps.includes(n.step))) this.away(matter);
  }

  private kept(page: PageId, text: string, kind: Activity = "Notice"): void {
    const matter = kind === "ChangedElsewhere" ? "DeletedElsewhere" : `Kept ${page}`;
    const previous = this.list.find((n) => n.matter === matter);
    // For several pages, choose what to put back in the list where each text has its page name.
    if (previous && previous.kept?.page !== page) {
      this.put(matter, text, { kind, button: { says: say("kept.look"), does: () => this.keptTexts.open(true) } });
    } else {
      this.put(matter, text, { kind, kept: { page, before: previous?.kept?.before ?? this.keptTexts.ids() } });
    }
  }

  /** Acts that wait, and change nothing until then (T17); one can call the newest off. Most files are there before
   *  anybody could read that they are on their way. */
  waiting(acts: readonly Waiting[]): void {
    const newest = (this.newest = acts.at(-1));
    if (!newest) this.asked.clear(); // also what was called off
    if (newest?.on === "File" && !this.list.some((n) => n.waits)) this.late ??= setTimeout(() => this.waitsNow(this.newest), READABLE);
    else this.waitsNow(newest);
  }

  private waitsNow(newest: Waiting | undefined): void {
    clearTimeout(this.late);
    this.late = undefined;
    if (!newest) return this.away("waiting");
    const button = newest.on === "Window" ? { says: say("waits.without"), does: this.wants.without } : { says: say("waits.off"), does: () => this.wants.callOff(newest.number) };
    const [on, page] = [kindOf(newest.on), newest.stopped_by ? said(newest.stopped_by) : ""];
    const pages = sayList(newest.pages.map(said));
    this.put("waiting", pages || on === "Window" || on === "Plugin" ? say(`waits.${on}`, { pages, page }) : say(`waits.${on}.byItself`, { page }), { waits: true, button });
  }

  /** Something of this window's own that is on its way; Escape in the text ends it too. */
  waitsFor(by: Waiter, on: OnItsWay | null, end: () => void): void {
    const known = this.waited.get(by) ?? ++this.waitedLast;
    this.waited.set(by, known);
    const text = on && (typeof on === "string" ? say(`comes.${on}`) : say("comes.page", { page: said(on.page) }));
    if (text) this.put(`comes ${known}`, text, { button: { says: say("comes.end"), does: end } });
    else this.away(`comes ${known}`);
  }

  unsaved(all: readonly Unsaved[]): void {
    const [deleted, pages] = [all.filter((p) => p.may_come_back), all.filter((p) => !p.may_come_back)];
    const matter = (page: PageId): string => `deleted ${page}`;
    for (const n of this.list) if (n.matter.startsWith("deleted ") && !deleted.some((p) => matter(p.page) === n.matter)) this.away(n.matter);
    for (const { page, name, why } of deleted) this.put(matter(page), say("notice.stillThere", { name: said(name), why }), { kind: null, button: { says: say("notice.undelete"), does: () => this.wants.undelete(page) } });
    if (pages.length) this.put("unsaved", say("notice.unsaved", { pages: sayList(pages.map((p) => say("notice.unsavedPage", { name: said(p.name), why: p.why }))) }), { kind: null });
    else this.away("unsaved");
  }
}

export interface Wants {
  notice(kind: Activity): void;
  /** The act that waits by this number is called off, and nothing else. */
  callOff(wish: number): void;
  /** What waits for another window is done without it. */
  without(): void;
  undelete(page: PageId): void;
  takeBack(step: Step): void;
  /** All of it, once he has said yes to what that would do. */
  restore(backup: BackupId): Promise<boolean>;
  leaveRestoreCut(): void;
  leaveFirstCopy(): void;
  showBackups(): void;
  /** `does`, when nothing refers any more to one of these ids that no block has. */
  whenLinksLead(ids: readonly GivenId[], does: () => void): Asking;
  /** `does`, when there is a template of this name. */
  whenTemplate(name: string, does: () => void): Asking;
  /** Below all that stands on that page. */
  insertTemplate(page: PageName, name: string): Promise<boolean>;
  titleBack(page: PageId, title: PageName): Promise<boolean>;
  /** It goes into the page that has the name, once he has said yes. */
  mergeByTitle(page: PageId, title: PageName, name: PageName): Promise<boolean>;
  goTo(page: PageName, block: BlockId): void;
  goToPage(page: PageId, block: BlockId): Promise<void>;
}

const kindOf = (on: WaitsFor): "Backup" | "File" | "Page" | "Plugin" | "Reading" | "Window" => (typeof on === "string" ? on : "Page");

function sentenceOf(told: Told): string {
  if (typeof told === "string") return say(`told.${told}`);
  if ("Captured" in told) return say("told.Captured", { page: said(told.Captured.name) });
  if ("Carried" in told) {
    const { tasks, to, none_on } = told.Carried;
    if (tasks) return sayCount("told.Carried", tasks, { to: said(to) });
    return none_on ? say("told.Carried.noneOn", { on: said(none_on) }) : say("told.Carried.none");
  }
  if ("TasksStayed" in told) return stayedOf(told.TasksStayed.days);
  if ("LinksTurn" in told) return sayCount("told.LinksTurn", told.LinksTurn.links, { name: said(told.LinksTurn.name), from: said(told.LinksTurn.from) });
  if ("LinksLeadTo" in told) return sayCount("told.LinksLeadTo", told.LinksLeadTo.links);
  if ("LinksDoNotFollow" in told) return sayCount("told.LinksDoNotFollow", told.LinksDoNotFollow.links);
  if ("LinksWait" in told) return sayCount("told.LinksWait", told.LinksWait.links);
  if ("LinksLeadNowhere" in told) return sayCount("told.LinksLeadNowhere", told.LinksLeadNowhere.links);
  if ("PageDeleted" in told) return say("told.PageDeleted", { page: said(told.PageDeleted.name) });
  if ("Replaced" in told) return say("told.Replaced", { n: String(told.Replaced.places) });
  if ("Went" in told) {
    const { cut, under, several } = told.Went;
    if (cut) return sayCount(several ? "told.cutUnderThem" : "told.cutUnder", under);
    return sayCount(several ? "told.deletedUnderThem" : "told.deletedUnder", under);
  }
  if ("Stayed" in told) return say("told.Stayed");
  if ("NoProperty" in told) return say(told.NoProperty.all ? "told.NoProperty.all" : "told.NoProperty");
  if ("IdTakenApart" in told) return say("told.IdTakenApart");
  if ("TwoWordings" in told) return say("told.TwoWordings");
  if ("DeletedElsewhere" in told) return say("told.DeletedElsewhere");
  if ("HadChanged" in told) return say("told.HadChanged");
  if ("NoBackup" in told) return say(told.NoBackup.of_act ? "told.NoBackupOfAct" : "told.NoBackup", { why: told.NoBackup.why });
  if ("NoLog" in told) return say("told.NoLog", { why: told.NoLog.why });
  if ("LogDamaged" in told) return say("told.LogDamaged", { folder: told.LogDamaged.folder });
  if ("NoHistory" in told) return say("told.NoHistory", { why: told.NoHistory.why });
  if ("NoTemplate" in told) return say("told.NoTemplate", { name: told.NoTemplate.name });
  if ("NotDeleted" in told) return say("told.NotDeleted", { why: told.NotDeleted.why });
  if ("NotReplaced" in told) return sayCount("told.NotReplaced", told.NotReplaced.places);
  if ("NotSet" in told) return say("told.NotSet");
  if ("OldNameStays" in told) return sayCount("told.OldNameStays", told.OldNameStays.places, { pages: some(told.OldNameStays.pages) });
  if ("KeepsItsName" in told) return say("told.KeepsItsName", { lines: told.KeepsItsName.left_out.join(", ") });
  if ("LeftOut" in told) return say("told.LeftOut", { pages: some(told.LeftOut.pages) });
  if ("NotTakenBack" in told) return say("told.NotTakenBack");
  if ("SettingsLate" in told) return say("told.SettingsLate", { why: told.SettingsLate.why });
  if ("OnlyPagesBack" in told) return say("told.OnlyPagesBack");
  if ("Restored" in told) {
    const { files, left_out } = told.Restored;
    return left_out.length === 0 ? sayCount("told.Restored", files) : sayCount("told.RestoredInPart", files, { files: few(left_out) });
  }
  if ("ReadAgain" in told) return told.ReadAgain.unread.length ? say("told.ReadAgain.but", { pages: few(told.ReadAgain.unread) }) : say("told.ReadAgain");
  if ("StandsApart" in told) return say("told.StandsApart");
  return say("PutBack" in told ? "told.PutBack" : "told.Kept");
}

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

function refusal(reason: Reason): Activity {
  if (reason === "ChangedByOthers") return "ChangedElsewhere";
  if (reason === "CannotLog") return "CannotLog";
  if (typeof reason === "object") {
    if ("ChangedSince" in reason || "PageChangedSince" in reason) return "ChangedElsewhere";
    if ("NoTemplate" in reason) return "MissingTemplate";
    if ("NoAnswer" in reason || "CannotReadBackup" in reason) return "CannotRead";
    if ("NoBackup" in reason) return "CannotBackUp";
    if ("ReadOnly" in reason) return "ReadOnly";
    if ("CannotWrite" in reason) return "Unsaved";
    if ("NotInCell" in reason && reason.NotInCell.why === "Changed") return "ChangedElsewhere";
  }
  return "Refusal";
}

export const whyNotInCell = (why: WhyNotInCell): string => (why === "NoDate" ? say("refused.NoDate") : say(`refused.Cell.${why}`));

export function reasonOf(reason: Reason, recent = false): string {
  if (typeof reason === "string") return say(`refused.${reason}`);
  if ("BreaksTine" in reason) return say("refused.BreaksTine", { version: reason.BreaksTine });
  if ("CannotJoin" in reason) {
    const clash = reason.CannotJoin;
    return typeof clash === "string" ? say(`refused.CannotJoin.${clash}`) : recent ? say("trouble.property") : say("refused.CannotJoin.Property", { property: clash.Property });
  }
  if ("CannotReadBackup" in reason) return say("refused.CannotReadBackup", { why: reason.CannotReadBackup });
  if ("CannotWrite" in reason) return say("refused.CannotWrite", { file: reason.CannotWrite[1] });
  if ("ChangedSince" in reason) return say("refused.ChangedSince");
  if ("NoColumnName" in reason) {
    const why = reason.NoColumnName;
    return typeof why === "string" ? say(`refused.Column.${why}`) : say("refused.Column.IsUsed", { page: said(why.IsUsed) });
  }
  if ("NotInCell" in reason) return whyNotInCell(reason.NotInCell.why);
  if ("NameIsAlias" in reason) return say("refused.NameIsAlias");
  if ("NameIsLinked" in reason) return sayCount("refused.NameIsLinked", reason.NameIsLinked.links);
  if ("SaysOtherwiseThere" in reason) return say("refused.SaysOtherwiseThere", { words: reason.SaysOtherwiseThere.words });
  if ("EmptyTemplate" in reason) return recent ? say("trouble.emptyTemplate") : say("refused.EmptyTemplate", { name: reason.EmptyTemplate });
  if ("IsReferredTo" in reason) return say("refused.IsReferredTo");
  if ("NameIsTaken" in reason) return say("refused.NameIsTaken");
  if ("TitleIsTaken" in reason) return say("refused.TitleIsTaken", { name: said(reason.TitleIsTaken.name), old: said(reason.TitleIsTaken.old) });
  if ("WouldMerge" in reason) return say("refused.NameIsTaken");
  if ("NewerStep" in reason) return say("refused.NewerStep", { page: said(reason.NewerStep.name) });
  if ("UndoneLater" in reason) return say("refused.UndoneLater", { page: said(reason.UndoneLater.name) });
  if ("NoAnswer" in reason) return say("refused.NoAnswer");
  if ("NoBackup" in reason) return say("refused.NoBackup", { why: reason.NoBackup });
  if ("NoFile" in reason) return say("refused.NoFile");
  if ("NoNextTime" in reason) return say("refused.NoNextTime");
  if ("NoTemplate" in reason) return recent ? say("trouble.noTemplate") : say("refused.NoTemplate", { name: reason.NoTemplate });
  if ("PlaceIsGone" in reason) return say("refused.PlaceIsGone", { files: sayList(reason.PlaceIsGone.files) });
  if ("OtherSyntax" in reason) return say("refused.OtherSyntax");
  if ("PageChangedSince" in reason) return say("refused.PageChangedSince");
  if ("TemplateIsTaken" in reason) return recent ? say("trouble.templateIsTaken") : say("refused.TemplateIsTaken", { name: reason.TemplateIsTaken.name, page: said(reason.TemplateIsTaken.page) });
  return whyReadOnly(reason.ReadOnly[1]);
}

/** Longer words are copied whole, but shown only in part. */
const LONG = 200;

function Words(props: { text: string }): JSX.Element {
  return (
    <>
      <q>{props.text.length > LONG ? `${props.text.slice(0, LONG)}…` : props.text}</q> <Action does={() => copyText(props.text)}>{say("notice.copy")}</Action>
    </>
  );
}

export function NoticeList(props: { of: Notices; kept: KeptTexts; acts: KeptActs }): JSX.Element {
  return (
    <aside class="notices" role="status">
      <For each={props.of.list}>
        {(n) => (
          <p data-goes-on={n.matter === "silent" ? "" : undefined}>
            <span>{n.text}</span> <Show when={n.count && n.count > 1}>×{n.count} </Show><Show when={n.words}>{(words) => <Words text={words()} />}</Show>
            <Show when={n.kept}>
              {(kept) => {
                const texts = () => props.kept.since(kept().before, kept().page);
                const putBack = (): void => {
                  props.acts.putBack(texts());
                  props.of.away(n.matter);
                };
                return (
                  <>
                    <Show when={texts().length}>
                      <button onClick={putBack}>{say("kept.putBack")}</button>
                    </Show>
                    <button onClick={() => props.kept.open(true)}>{say("kept.look")}</button>
                  </>
                );
              }}
            </Show>{" "}
            <Show when={n.button}>{(button) => <button onClick={() => props.of.press(n, button())}>{button().says}</button>}</Show>
            <Show when={n.other}>{(button) => <button onClick={() => props.of.press(n, button())}>{button().says}</button>}</Show>
            <Show when={!n.stays && !n.waits && n.passes !== "soon"}>
              <button
                onClick={() => {
                  props.of.away(n.matter);
                  n.closed?.();
                }}
              >
                {say("notice.close")}
              </button>
            </Show>
          </p>
        )}
      </For>
    </aside>
  );
}
