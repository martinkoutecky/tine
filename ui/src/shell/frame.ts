// How the window is arranged: tabs with their past, splits, the side bars (H5). Commands change it here and nowhere else;
// the components only draw it. What a column shows is told to it at the change, not by watching.
import { batch, createSignal, type Accessor } from "solid-js";
import { createStore, produce, unwrap } from "solid-js/store";
import { alone, each, isPublished } from "../channel";
import type { About, Arrangement, BlockId, Core, Device, DeviceSetting, GivenId, Holding, Letters, Line, OpenHow, PageId, PageName, Parked, PdfFile, ReferencesOf, Section, Setting, Settings, Show, Split, Tab, Visit, Waypoint, Woken, Workspaces, WorkspaceWish, Zoomed } from "../channel";
import { isMirrored, say } from "../speech";
import { type Column, type Goal, nameKey, type Window } from "../surface";
import { type Line as Edge, type Place, type Way, withLineAt, withOne, withoutOne } from "./areas";
import type { Favourites } from "./arranged";
import type { CommandName } from "./commands";
import type { Target } from "./do";
import type { Drafts } from "./drafts";
import type { Menus } from "./menus";
import { isSame, isSamePage, keptRenamed, nameOfShow, pageOfShow, renamedIn, viewOf } from "./names";
import { ask } from "./parts";
import { Journal } from "./journal";
import type { ShownQuery } from "./look";
import type { Box } from "./parts";
import { focusNotes, isSamePdf } from "./pdf-host";
import { Grids } from "./grid";
import { Queries } from "./queries";
import { Feet } from "./under";
import { view } from "./views";
import { isClosed } from "./went";
import "./frame.css";

/** Where something is opened: here; behind, in a tab; in a new tab that comes to the front; in the right side bar; in the other split; in a new split there. */
export type How = "here" | "tab" | "front" | "panel" | "split" | Place;
export type Side = "left" | "right";
/** Where what comes second stands. */
const onward = (): Side => (isMirrored() ? "left" : "right");

/** A tab remembers so many places. */
const PAST = 50;
/** So many tabs that were closed can be had back. */
const CLOSED = 50;
/** The window remembers so many lists of references. */
const LISTS = 200;
/** So long, in ms, after the last change the core is told. */
const PAUSE = 300;
/** A window narrower than this shows one split, and the side bars lie over it. */
const NARROW = "(max-width: 720px)";

/** Where one goes on what is opened: to a block of a page, or to a page of a PDF. */
type Aim = Goal | { readonly page: number };
/** What is opened bears it until it is drawn first, which for a tab behind may be later, wherever that is carried to; the core doesn't keep it. */
type Aimed = { aim?: Aim | null };
const aimed = <T extends Visit | Parked>(at: T, aim: Aim | null): T => Object.assign(at, { aim } satisfies Aimed);

/** How the lists under a page were left that are shut for whoever comes to it. It goes with the visit, also into another split,
 *  until one goes elsewhere from there; the core doesn't keep it. */
export interface LeftOpen {
  unlinked?: { readonly whole: boolean; readonly words: string };
}
type Left = { left?: LeftOpen };
const leavesLists = (at: Visit): void => void delete (unwrap(at) as Visit & Left).left;
/** What the user has opened in the boxes of a tab or of a parked page, each by its place there (`InSlot.place`). It goes where the tab is
 *  carried to, and holds until Tine is closed: the core doesn't keep it. */
type Opened = { opened?: readonly string[] };
/** How he has left one of them. */
export interface LeftBox {
  readonly isOpen: boolean;
  keep(isOpen: boolean): void;
}

const visit = (show: Show, aim: Aim | null = null): Visit => aimed({ show, place: null, kept: null }, aim);
const tabOn = (show: Show, aim: Aim | null = null): Tab => ({ pinned: false, level: 0, folded: false, visits: [visit(show, aim)], at: 0 });
const splitWith = (tab: Tab): Split => ({ tabs: [tab], front: 0 });
const visitOf = (tab: Tab): Visit => tab.visits[tab.at]!;
export const shownIn = (tab: Tab): Show => visitOf(tab).show;
/** What is shown there, and how it was left. */
export const placeIn = (holder: Holder): Visit | Parked => ("tabs" in holder ? visitOf(holder.tabs[holder.front]!) : holder);

/** The first behind a tab that does not stand under it in the column of tabs. */
export function behindGroup(tabs: readonly Tab[], at: number): number {
  const end = tabs.findIndex((t, i) => i > at && t.level <= tabs[at]!.level);
  return end < 0 ? tabs.length : end;
}
/** Takes a tab out; those under it stay, one level higher. */
function takeOut(tabs: Tab[], at: number): Tab {
  for (let i = at + 1, end = behindGroup(tabs, at); i < end; i++) tabs[i]!.level--;
  return tabs.splice(at, 1)[0]!;
}
/** Pinned tabs stand first, and nothing under them; no tab stands under a gap. */
function putIn(tabs: Tab[], tab: Tab, at: number): number {
  const pinned = tabs.filter((t) => t.pinned).length;
  const to = tab.pinned ? Math.min(at, pinned) : Math.max(at, pinned);
  tabs.splice(to, 0, tab);
  let above = -1;
  for (const t of tabs) above = t.level = t.pinned ? 0 : Math.min(t.level, tabs[0] === t ? 0 : above + 1);
  return to;
}

/** Where one was in the journals is not remembered from one start to the next: there today is what one comes for. */
const withToday = (all: Arrangement): Arrangement => {
  const anew = (v: Visit): Visit => (v.show === "Journal" ? visit("Journal") : v);
  return { ...all, splits: all.splits.map((s) => ({ ...s, tabs: s.tabs.map((t) => ({ ...t, visits: t.visits.map(anew) })) })) };
};
const atFirst = (show: Show): Arrangement => ({
  left: { open: true, width: 245, folded: ["tabs"] },
  right: { open: false, width: 359, folded: [] },
  parked: [],
  splits: [splitWith(tabOn(show))],
  areas: [{ share: 1, areas: [] }],
  here: 0,
  filled: false,
  references: [],
  pdfs: [],
  today: [],
  drafts: [],
});

/** One that has just been begun, in a window whose side bars stand as in this one. */
const empty = ({ left, right }: Arrangement): Arrangement => ({ ...atFirst("Journal"), left: structuredClone(unwrap(left)), right: { ...structuredClone(unwrap(right)), open: false } });

type Renamed = readonly (readonly [PageName, PageName])[];
/** What is called by a name follows when it changes: `batches`, one after the other, and in each all at once. */
class Followed {
  private readonly batches: readonly Renamed[];
  private readonly names: readonly ReadonlyMap<string, PageName>[];
  private readonly window: Window;
  constructor(window: Window, batches: readonly Renamed[]) {
    [this.window, this.batches] = [window, batches];
    this.names = batches.map((pages) => new Map(pages.map(([old, name]) => [nameKey(old), name])));
  }
  private readonly newName = (page: PageName): PageName | undefined => {
    let name: PageName | undefined;
    for (const names of this.names) name = names.get(nameKey(name ?? page)) ?? name;
    return name;
  };
  private name(page: PageName): PageName {
    return this.newName(page) ?? page;
  }
  private show(one: { show: Show; kept: string | null }): void {
    if (one.kept !== null) one.kept = keptRenamed(one.kept, this.newName);
    one.show = renamedIn(one.show, this.newName, (search) => this.batches.flat().reduce((now, [old, name]) => this.window.near.search_renamed(now, old, name), search));
  }
  private line(line: Line): Line {
    return { ...line, page: this.name(line.page), from: line.from && this.name(line.from) };
  }
  tab(tab: Tab): void {
    for (const visit of tab.visits) {
      this.show(visit);
      const { place } = visit;
      if (place) visit.place = { ...place, top: this.line(place.top), cursor: place.cursor && [this.line(place.cursor[0]), place.cursor[1]] };
    }
  }
  arrangement(now: Arrangement): void {
    for (const split of now.splits) split.tabs.forEach((tab) => this.tab(tab));
    now.parked.forEach((parked) => this.show(parked));
    for (const list of now.references) {
      list.page = this.name(list.page);
      list.pages = list.pages.map((page) => this.name(page));
      if (list.filters) list.filters = { with: list.filters.with.map((page) => this.name(page)), without: list.filters.without.map((page) => this.name(page)) };
    }
  }
}

/** The blocks over one, from the outermost, each with its words. */
type WayIn = readonly { readonly at: Holding; readonly words: string }[];

/** A split or a parked page, and what draws it. */
type Holder = Split | Parked;

/** Where the user is: the column his keys go to, or went to last, in a split or in the side bar, and what it shows. */
export interface Here {
  readonly column: Column;
  readonly show: Show;
  /** The one in front in the split he is in, or was in before he went to the side bar. */
  readonly tab: OfTab;
  /** He is in the side bar, at this. */
  readonly parked: Parked | null;
  /** He has pressed a key for it: those for larger and smaller are a PDF's, where one is open. */
  readonly byKey?: true;
}

/** A tab in its split, itself and not its place in the row. */
export interface OfTab {
  readonly split: Split;
  readonly tab: Tab;
}
/**
 * Tells it. Only what hears the user has this (`main.tsx`, `do.ts`). A command is given a `Here`, and has no other way to a
 * column: the frame doesn't tell one.
 */
export interface Hand {
  here(): Here;
  of(column: Column): Here;
}

export class Frame {
  readonly now: Arrangement;
  /** The pages visited last in this graph, in whatever window. */
  readonly recent: Accessor<readonly PageName[]>;
  readonly favourites: Accessor<Favourites>;
  /** The page a favourite or the home page leads to, by its own name. */
  readonly leads: (name: PageName) => PageName;
  /** The graph's settings, as they are now; whoever reads one hears of that one (`settings/in-force.ts`). */
  readonly settings: Settings;
  /** The settings of this device. */
  readonly device: Device;
  readonly narrow: Accessor<boolean>;
  /** He is choosing among the splits, and sees them all. */
  readonly chooses: Accessor<boolean>;
  readonly setChooses: (now: boolean) => void;
  /** The side bar that lies over a narrow window. */
  readonly over: Accessor<Side | null>;
  readonly window: Window;
  readonly core: Core;
  /** The window is the box for captures: whatever is opened from there is opened in another one. */
  readonly isBox: boolean;
  /** What is written in cells and nowhere else yet. */
  readonly drafts: Drafts;
  /** The menu of whatever names a page, a view or the journal, where it was pressed: `Do` gives it, which has the commands. */
  menuOf!: (show: Show, e: MouseEvent) => void;
  /** The same of any other thing: a name in `menus.ts`, and what it is opened on. */
  menu!: (which: keyof Menus, label: string, target: Target, at: Box) => void;
  choose!: (name: CommandName, target: Target) => void;
  buildQuery!: (query: ShownQuery) => void;
  /** Shows a short notice in the window. */
  tell!: (what: string, passes: "soon" | "withAPress" | "atNext") => void;
  private readonly change: (how: (now: Arrangement) => void) => void;
  /** All of it, also what only a later Tine knows. */
  private readonly replace: (next: Arrangement) => void;
  private readonly setOver: (side: Side | null) => void;
  private readonly columns = new Map<Holder, { readonly element: HTMLElement; readonly column: Column; readonly feet: Feet; readonly queries: Queries; readonly grids: Grids; readonly way: Accessor<WayIn>; journal: Journal | null }>();
  /** Where one was in what is out of sight now. */
  private readonly places = new WeakMap<Parked, Visit["place"]>();
  /** How the view that stands there takes the keys. */
  private readonly takes = new Map<Holder, () => void>();
  /** How the view that stands there goes back and forward in itself. */
  private readonly steps = new Map<Holder, (by: 1 | -1) => boolean>();
  /** How a view goes to a page of what it shows; by the visit it is drawn for. */
  private readonly turns = new WeakMap<Visit | Parked, (page: number) => void>();
  /** Where one has just gone; what the page is called there is not known yet. */
  private readonly came = new Map<Holder, (show: Show) => void>();
  /** Tabs that were closed, the last one last. */
  private closed: Tab[] = [];
  /** The same of the arrangements that this window had before, by their keys. */
  private readonly closedIn = new Map<number, Tab[]>();
  /** What stands there has come back with an arrangement: nobody has gone to it. */
  private readonly cameBack = new Set<Holder>();
  readonly workspaces: Accessor<Workspaces>;
  readonly takeWorkspaces: (all: Workspaces) => void;
  /** The last change of names (`News::Renamed`) that `now` has followed. */
  private renames: number;
  /** The tab opened behind last, and the one in front from which that was done; each by its visits. */
  private behind: { readonly from: readonly Visit[]; readonly last: readonly Visit[] } | null = null;
  private timer = 0;
  /** The page in the side bar in which the user is; null: he is in the split. */
  private parked: Parked | null = null;
  private readonly boxes = new WeakMap<Holder, HTMLElement>();
  /** Ends that what was parked last is brought to the upper end of the side bar. */
  private comesUp = new AbortController();
  /** The split in which he was before this one. */
  private last: Split | null = null;

  static begin(...from: ConstructorParameters<typeof Frame>): readonly [Frame, Hand] {
    const frame = new Frame(...from);
    return [frame, { here: () => frame.here(), of: (column) => frame.hereIn(frame.holderOf(column) ?? frame.split) }];
  }

  /** For `begin` alone. */
  constructor(core: Core, window: Window, recent: Accessor<readonly PageName[]>, settings: Settings, device: Device, favourites: Accessor<Favourites>, leads: (name: PageName) => PageName, drafts: Drafts) {
    this.core = core;
    this.drafts = drafts;
    this.window = window;
    this.isBox = core.opening.is_box;
    this.recent = recent;
    this.settings = settings;
    this.device = device;
    this.favourites = favourites;
    this.leads = leads;
    const { arrangement, show } = core.opening;
    this.renames = core.opening.hello.renames;
    const [workspaces, takeWorkspaces] = createSignal(core.opening.workspaces);
    [this.workspaces, this.takeWorkspaces] = [workspaces, (all) => void takeWorkspaces(all)];
    const [now, set] = createStore<Arrangement>(arrangement ? withToday(arrangement) : atFirst(show));
    this.now = now;
    this.change = (how) => {
      this.arranges(() => set(produce(how)));
      each(this.columns.values(), (its) => its.queries.elsewhere()); // another page may be in view
      this.changed();
    };
    this.replace = (next) =>
      set(
        produce((now) => {
          for (const name of Object.keys(now)) if (!(name in next)) delete (now as Partial<Arrangement>)[name as keyof Arrangement];
          Object.assign(now, next);
        }),
      );
    const query = matchMedia(NARROW);
    const [narrow, setNarrow] = createSignal(query.matches);
    query.addEventListener("change", () => this.arranges(() => setNarrow(query.matches)));
    const [chooses, setChooses] = createSignal(false);
    this.chooses = chooses;
    this.setChooses = (is) => this.arranges(() => setChooses(is));
    const [over, setOver] = createSignal<Side | null>(null);
    [this.narrow, this.over] = [narrow, over];
    this.setOver = (side) => this.arranges(() => setOver(side));
    document.addEventListener("selectionchange", () => this.changed()); // `page current` tells where the cursor is
    for (const split of now.splits) this.make(split);
    for (const split of now.splits) this.draw(split, split === this.split);
    this.arranges(() => undefined);
  }

  /** One entry of the graph's settings; what then stands there comes by `settings`, or a refusal is told. */
  set(setting: Setting): Promise<boolean> {
    return this.window.accept({ OfCore: { Set: { setting } } });
  }

  /** One setting of this device; what then holds comes by `device`, or it is told that it could not be saved. */
  setDevice(setting: DeviceSetting): void {
    this.core.tell({ SetDevice: setting });
  }

  /** Everything so many steps larger, or smaller; 0: as large as at first. */
  resize(steps: number): void {
    this.core.tell({ Resize: steps });
  }

  // --- columns

  /** A split or a parked page is new, or seen again: it gets a column. */
  private make(holder: Holder): void {
    const element = document.createElement("div");
    element.className = "column";
    element.addEventListener("scroll", () => this.changed(), true);
    const [way, setWay] = createSignal<WayIn>([], { equals: (a, b) => JSON.stringify(a) === JSON.stringify(b) });
    const head = { isOfOne: () => "show" in holder && holder.show !== "Journal", leads: (way: readonly Waypoint[], section: number) => void setWay(way.map(({ block, words }) => ({ at: { section, block }, words }))) };
    const column = this.window.column(element, "tabs" in holder ? null : head);
    const queries = new Queries(this, this.core, column);
    this.columns.set(unwrap(holder), { element, column, feet: new Feet(this, this.core, column, queries), queries, grids: new Grids(this, column), way, journal: null });
  }
  /** What is parked has a column only while it is seen: folded, or with the side bar shut, it asks for nothing and nothing is drawn (W7). */
  isSeen(parked: Parked): boolean {
    return !parked.folded && this.isOpen("right");
  }
  /**
   * Every change of what stands where, or of what is seen of it. First the state, whole, and the window with it. Then the columns draw, each by
   * itself and in the room that it has now: nothing that one of them does can stop the change halfway (16, W17). Within the batch a fault would: Solid
   * throws away all that it was to draw, and never comes back to it.
   */
  private arranges(change: () => void, goesTo: (made: Split) => boolean = () => false): void {
    const before = new Set(this.now.splits.map((split) => unwrap(split)));
    const made: Holder[] = [];
    const makes = (holder: Holder): void => {
      made.push(holder);
      this.make(holder); // the window asks for its element at once
    };
    batch(() => {
      change();
      each(this.now.splits, (split) => before.has(unwrap(split)) || makes(split));
      each(this.now.parked, (parked) => {
        const column = this.columnOf(parked);
        if (this.isSeen(parked) === (column !== undefined)) return;
        if (!column) return makes(parked);
        alone(() => column.settle());
        this.places.set(unwrap(parked), alone(() => column.place()));
        this.close(parked);
      });
    });
    each(made, (holder) => {
      if ("tabs" in holder) this.draw(holder, goesTo(holder));
      else this.fill(holder, holder.show, this.places.get(unwrap(holder)) ?? null, false);
    });
    // a split out of sight keeps its column, which draws nothing until it is seen
    each(this.now.splits, (split) => this.columnOf(split)?.goesAway(this.isAlone && !this.opensIn(split)));
  }

  /** What the column of it is drawn in, to be put in its place in the window. */
  element(holder: Holder): HTMLElement {
    return this.columns.get(unwrap(holder))!.element;
  }

  /** What the block stands under that this parked item shows: for its head. */
  wayIn(parked: Parked): WayIn {
    return typeof parked.show !== "string" && "Block" in parked.show && this.isSeen(parked) ? (this.columns.get(unwrap(parked))?.way() ?? []) : [];
  }

  /** From the parked block to one above it. */
  up(parked: Parked, at: Holding, how: How): void {
    const column = this.columnOf(parked);
    if (column) this.zoom(column, at, how);
  }

  /** The keys go to where the user is, or to this column: the one place that gives the focus (H11). */
  focus(column: Column = this.columnHere()): void {
    const holder = this.holderOf(column);
    if (holder && viewOf(placeIn(holder).show)) return this.takes.get(unwrap(holder))?.();
    focusNotes();
    column.focus();
  }
  /** That of the cell, if he is in one. */
  private columnHere(): Column {
    const inCell = (column: Column): Column => {
      const its = [...this.columns.values(), ...this.cells].find((one) => one.column === column)?.grids.here();
      return its ? inCell(its) : column;
    };
    return inCell(this.here().column);
  }
  goesOn(column: Column): void {
    const holder = this.holderOf(column);
    if (!holder || column === this.here().column) return;
    this.enter(holder);
    this.focus(column);
  }
  /** Whether this split or parked item owns `column`. */
  isOf(holder: Holder, column: Column): boolean {
    return this.columnOf(holder) === column;
  }
  /** The query he is in there; null: he is in none. */
  queryIn(column: Column): ShownQuery | null {
    return [...this.columns.values()].find((its) => its.column === column)?.queries.here() ?? null;
  }
  private columnOf(holder: Holder): Column | undefined {
    return this.columns.get(unwrap(holder))?.column;
  }
  private holderOf(column: Column): Holder | undefined {
    return [...this.now.splits, ...this.now.parked].find((h) => this.columnOf(h) === column);
  }
  /** As long as he stays where he is: for what a command asks before its box opens, or before it goes elsewhere. */
  get signal(): AbortSignal {
    return this.here().column.signal;
  }

  private here(): Here {
    const parked = this.now.parked.find((p) => unwrap(p) === this.parked);
    return this.hereIn(parked && this.isSeen(parked) ? parked : this.split);
  }
  private hereIn(holder: Holder): Here {
    const split = "tabs" in holder ? holder : this.split;
    return { column: this.columnOf(holder)!, show: placeIn(holder).show, tab: { split, tab: split.tabs[split.front]! }, parked: "tabs" in holder ? null : holder };
  }
  /** The split in which the user is, or was before he went to the side bar: here a page is opened. */
  private get split(): Split {
    return this.now.splits[this.now.here]!;
  }
  private get tab(): Tab {
    return this.split.tabs[this.split.front]!;
  }
  /** One split has the window for itself: the others keep their places and are not seen. */
  get isAlone(): boolean {
    return this.narrow() || (this.now.filled && !this.chooses());
  }
  /** For the marks on a split, on a row of the left side bar, and the window's title: not what a command is about, that is its `Here`. */
  opensIn(split: Split): boolean {
    return this.split === split;
  }
  get main(): Show {
    return shownIn(this.tab);
  }

  /** The view that stands there takes the keys in this way; null: it is there no more. */
  takesKeys(holder: Holder, take: (() => void) | null): void {
    if (take) this.takes.set(unwrap(holder), take);
    else this.takes.delete(unwrap(holder));
  }
  /** It has ways of its own, as from a link in a PDF; false: there it has been nowhere. */
  stepsItself(holder: Holder, step: ((by: 1 | -1) => boolean) | null): void {
    if (step) this.steps.set(unwrap(holder), step);
    else this.steps.delete(unwrap(holder));
  }
  stepIn(holder: Holder, by: 1 | -1): boolean {
    return this.steps.get(unwrap(holder))?.(by) ?? false;
  }
  /** So the view that is drawn for this visit goes to a page of what it shows: at once to the one it was opened at, and to each that is asked for later; null: it is there no more. */
  turnsPages(at: Visit | Parked, turn: ((page: number) => void) | null): void {
    if (!turn) return void this.turns.delete(unwrap(at));
    this.turns.set(unwrap(at), turn);
    this.turnsPage(at);
  }
  private turnsPage(at: Visit | Parked): void {
    const turn = this.turns.get(unwrap(at));
    const aim = turn ? this.takeAim(at) : null;
    if (aim && "page" in aim) turn!(aim.page);
  }
  private takeAim(at: Visit | Parked): Aim | null {
    const { aim } = unwrap(at) as Visit & Aimed;
    aimed(unwrap(at), null);
    return aim ?? null;
  }
  /** A view that is shown there is to be drawn like this again. One that has gone meanwhile says nothing more. */
  keep(at: Visit | Parked, kept: string): void {
    if (at.kept !== kept) this.atPlace(at, (now) => void (now.kept = kept));
  }
  /** What a view that is shown there is about stands elsewhere now, or reads otherwise. */
  isAbout(at: Visit | Parked, about: About): void {
    const now = viewOf(at.show);
    if (now && JSON.stringify(now.about) !== JSON.stringify(about)) this.atPlace(at, (one) => void (one.show = { View: { name: now.name, about } }));
  }
  private atPlace(at: Visit | Parked, how: (now: Visit | Parked) => void): void {
    this.change((now) => {
      const found = [...now.splits, ...now.parked].map(placeIn).find((one) => unwrap(one) === unwrap(at));
      if (found) how(found);
    });
  }

  private draw(split: Split, focus = true): void {
    const tab = split.tabs[split.front]!;
    const { show, place } = visitOf(tab);
    this.fill(split, show, place, focus);
    if (focus && viewOf(show)) this.takes.get(unwrap(split))?.();
  }
  private fill(holder: Holder, show: Show, place: Visit["place"], focus: boolean): void {
    if (focus) this.enter(holder);
    this.cameBack.delete(unwrap(holder));
    const its = this.columns.get(unwrap(holder));
    if (!its) return;
    if (viewOf(show)) this.turnsPage(placeIn(holder));
    const aim = viewOf(show) ? null : this.takeAim(placeIn(holder));
    const goal = aim && "block" in aim ? aim : null;
    its.journal?.end();
    const journal = show === "Journal" ? new Journal(this.core, its.column, its.element, place, () => this.toToday(holder), this.settings.day_template !== null) : null;
    its.journal = journal;
    const page = pageOfShow(show);
    const zoomed = typeof show !== "string" && "Block" in show ? show.Block : null;
    const pages = journal ? journal.first : page === null ? [] : [page];
    void its.column.show(pages, { place, goal, zoomed, focus: focus && !viewOf(show), writes: journal !== null || this.isBox }).then(() => its.journal === journal && journal?.begin());
  }

  /** The user has left what was shown: where he was there is kept. */
  private leave(split: Split): void {
    const column = this.columnOf(split);
    column?.settle();
    const place = column?.place() ?? null;
    const at = this.now.splits.indexOf(split);
    this.change((now) => {
      const s = now.splits[at];
      const tab = s?.tabs[s.front];
      if (tab) tab.visits[tab.at]!.place = place;
    });
  }

  /**
   * The user is in this split or parked page when he presses something in it (in the side bar: in its text), or a key, or it
   * gets the focus. Whoever draws it says here what it is drawn in.
   */
  hears(holder: Holder, element: HTMLElement): void {
    this.boxes.set(unwrap(holder), element);
    const enter = (): void => this.enter(holder);
    element.addEventListener("focusin", enter);
    element.addEventListener("keydown", enter, true);
    // first of all, as the press may lead somewhere from here at once; but the scrollbar's is no going there
    element.addEventListener("mousedown", (e) => {
      if (e.target instanceof Element && e.target.matches(".cm-scroller")) return;
      if ("tabs" in holder || (e.target instanceof Element && e.target.closest(".column"))) enter();
    }, true);
  }
  enter(holder: Holder): void {
    this.parked = "tabs" in holder ? null : unwrap(holder);
    const at = "tabs" in holder ? this.now.splits.indexOf(holder) : -1;
    if (at < 0 || at === this.now.here) return;
    this.last = unwrap(this.split);
    this.change((now) => void (now.here = at));
  }

  /** The page has this name: as its file or its title writes it, or a new one; or the block now stands there and reads so. */
  titled(column: Column, names: readonly PageName[], zoomed: Zoomed | null): void {
    const name = zoomed ? zoomed.page : names.length === 1 ? names[0] : undefined;
    if (!name) return;
    const show: Show = zoomed ? { Block: zoomed } : { Page: name };
    this.showsNow(column, show);
    for (const [holder, goBack] of this.came) {
      if (this.columnOf(holder) !== column) continue;
      this.came.delete(holder);
      queueMicrotask(() => goBack(show)); // not while the column is being drawn
    }
    const isTab = [...this.columns].some(([holder, its]) => its.column === column && !this.cameBack.has(holder) && "tabs" in holder && holder.tabs.length && pageOfShow(placeIn(holder).show) !== null);
    const last = this.recent()[0];
    if (isTab && !this.isBox && !(last && isSamePage(last, name))) this.core.tell({ Visited: { of: this.workspaces().here, page: name } });
  }

  /** What a link calls otherwise (an alias, a day written in another way) was open already: that one it is, not a second. */
  private toOpened(split: Split, now: Visit, before: Pick<Tab, "visits" | "at">, show: Show, aim: Aim | null): void {
    const { front, tabs } = split;
    const open = tabs.findIndex((t, at) => at !== front && isSame(shownIn(t), show));
    if (open < 0 || unwrap(tabs[front]!.visits[tabs[front]!.at]) !== now) return;
    this.leave(split);
    this.inSplit(split, (s) => {
      Object.assign(s.tabs[front]!, before);
      s.front = open;
    });
    if (aim) aimed(unwrap(visitOf(split.tabs[open]!)), aim);
    this.draw(split, this.split === split && !this.parked);
  }
  private toParked(parked: Parked, show: Show, aim: Aim | null): void {
    const { parked: all } = this.now;
    const [at, open] = [all.findIndex((p) => unwrap(p) === parked), all.findIndex((p) => unwrap(p) !== parked && isSame(p.show, show))];
    if (at < 0 || open < 0) return;
    const other = all[open]!;
    this.closeParked(all[at]!);
    this.showParked(other, aim);
  }

  /** The same place, called otherwise: no step. */
  private showsNow(column: Column, show: Show): void {
    for (const [holder, its] of this.columns) {
      if (its.column !== column) continue;
      this.change((now) => {
        const all: Holder[] = [...now.splits, ...now.parked];
        const found = all.find((h) => unwrap(h) === holder);
        const shown = found && placeIn(found);
        if (shown && pageOfShow(shown.show) !== null) shown.show = show;
      });
    }
  }

  /** The block that this column was to show is not on its page any more: the page is shown. Answers with what the block was. */
  lost(column: Column): Zoomed | null {
    const holder = this.holderOf(column);
    const show = holder && placeIn(holder).show;
    if (!show || typeof show === "string" || !("Block" in show)) return null;
    this.showsNow(column, { Page: show.Block.page });
    this.fill(holder, { Page: show.Block.page }, null, column === this.here().column);
    return show.Block;
  }

  /** All that is called by a name follows: tabs with their past, those closed, what is parked, how lists were left. */
  renamed(number: number, pages: Renamed): void {
    const followed = new Followed(this.window, [pages]);
    for (const tabs of [this.closed, ...this.closedIn.values()]) tabs.forEach((tab) => followed.tab(tab));
    if (number <= this.renames) return; // it came with the arrangement that was woken
    this.renames = number;
    this.change((now) => followed.arrangement(now));
    const names = pages.map(([, name]) => name);
    for (const holder of [...this.now.splits, ...this.now.parked]) void this.toWhereItWent(holder, names);
  }

  /** Where a page went into another, the name leads there by now: that one is shown. */
  private async toWhereItWent(holder: Holder, names: readonly PageName[]): Promise<void> {
    const its = this.columns.get(unwrap(holder));
    const { show } = placeIn(holder);
    if (!its || typeof show === "string" || !("Page" in show) || !names.some((one) => isSamePage(one, show.Page))) return;
    const [name, was] = [show.Page, its.column.pageHere()?.page];
    if (was === undefined) return;
    const is = await this.window.page(name, its.column.signal);
    const here = its.column.pageHere();
    if (is === was || here?.page !== was || !isSame(placeIn(holder).show, show)) return;
    if (!isSamePage(here.name, name)) return; // a title that is being typed is another one by now, and this name nobody's
    this.fill(holder, show, null, its.column === this.here().column);
  }

  // --- going

  /** The box stays with its page; everything else opens in a window with notes. */
  private goesFromBox(to: Show): void {
    const [page, own] = [pageOfShow(to), pageOfShow(this.main)];
    const isHere = isSame(to, this.main) || (page !== null && own !== null && isSamePage(page, own));
    if (!isHere) this.core.tell({ ShowInFront: to });
  }
  /** `aim`: there on it. */
  go(to: Show, how: How = "here", aim: Aim | null = null): void {
    if (this.isBox) return this.goesFromBox(to);
    const page = isPublished && typeof to === "object" && "Page" in to ? to.Page : null;
    if (page === null) this.goes(to, how, aim);
    else void this.isThere(page).then((is) => is && this.goes(to, how, aim));
  }
  /** In a published site a name without a page leads nowhere, as on the plain pages. */
  private isThere(name: PageName): Promise<boolean> {
    return new Promise((is) => {
      const asking = this.core.ask({ Named: { names: [name] } }, 1, (answer) => {
        if (answer?.whole === "StillLooking") return;
        is(answer !== null && "Names" in answer.rows && answer.rows.Names.some((one) => one.page !== null));
        queueMicrotask(() => asking.end());
      });
    });
  }
  private goes(to: Show, how: How, aim: Aim | null): void {
    this.setOver(null);
    if (how === "tab") this.openTab(tabOn(to, aim), false);
    else if (how === "front") this.openTab(tabOn(to, aim), true);
    else if (how === "panel") this.park(to, aim);
    else if (how === "split") this.beside(to, aim);
    else if (typeof how === "object") this.goInto(this.openSplit(tabOn(to, aim), how));
    else this.goHere(this.split, to, true, aim);
  }

  /** The box of a task that is shown where nobody writes. */
  tick(page: PageId, block: BlockId): void {
    this.window.wish({ Tick: { page, block } }, "Nothing", null, null);
  }

  /** To a block of this page. */
  goToBlock(page: PageName, block: BlockId, how: How): void {
    this.go({ Page: page }, how, { block, place: null });
  }

  /** To these letters of this page: they are selected there. */
  goToLetters(page: PageName, letters: Letters, how: How): void {
    this.go({ Page: page }, how, { block: letters.block, place: null, letters });
  }

  /** One block with what is under it, and the path above; the cursor stays where it is, if it stands there. */
  zoom(column: Column, at: Holding, how: How = "here"): void {
    const to = column.stands.zoomed(at);
    if (to) this.go({ Block: to }, how, column.cursor(at));
  }

  /** Into the block one is on. */
  zoomIn({ column }: Here): void {
    const at = column.here();
    if (at) this.zoom(column, at);
  }
  /** Out again, to the block over it or to the whole page. */
  zoomOut({ column, show }: Here): void {
    if (typeof show === "string" || !("Block" in show)) return;
    const { page, block } = show.Block;
    const over = column.stands.overZoomed();
    this.go(over ? { Block: over } : { Page: page }, "here", column.cursor() ?? (block === null ? null : { block, place: null }));
  }

  /** From the block that this column shows to its page. */
  outOf(column: Column, page: PageName, how: How): void {
    this.go({ Page: page }, how, column.cursor());
  }

  /** Where `((id))` leads. False: nobody has this `id::`. */
  async goToId(id: GivenId, how: How): Promise<boolean> {
    let isFound = true;
    await this.here().column.keysWaitFor("block", async (isOver) => {
      const page = await this.blockOf(id);
      if (isOver()) return;
      isFound = page !== undefined;
      const hit = page?.blocks[0];
      if (!page || !hit) return;
      const alone: Show = { Block: { page: page.name, nth: 0, print: 0, id: null, words: hit.words, block: hit.block } }; // what else is known of it the column says
      if (how === "here" && this.device.reference_zooms) this.go(alone, how);
      else this.goToBlock(page.name, hit.block, how);
    });
    return isFound;
  }
  private blockOf(id: GivenId): Promise<Section | undefined> {
    return new Promise((come) => {
      const asked = this.core.ask({ BlocksOf: { ids: [id] } }, 1, (answer) => {
        const page = answer && "Blocks" in answer.rows ? answer.rows.Blocks[0] : undefined;
        if (!page && answer && answer.whole !== "Yes") return; // some pages are still unread
        come(page);
        asked.end();
      });
    });
  }

  /** Does it show the days one under the other? */
  isJournal(column: Column): boolean {
    return [...this.columns.values()].some((its) => its.column === column && its.journal !== null);
  }

  /** What is shown in this column; the same as long as one doesn't go elsewhere there. */
  leftIn(column: Column): LeftOpen {
    const holder = this.holderOf(column);
    return holder ? ((unwrap(placeIn(holder)) as (Visit | Parked) & Left).left ??= {}) : {};
  }
  /** How many places that only say its name a page had when they were counted last. */
  readonly mentionsBefore: Map<string, number> = new Map();
  /** The keys go to the list of such places. False: this column shows no page by itself. */
  toUnlinked(column: Column): boolean {
    return [...this.columns.values()].some((its) => its.column === column && its.feet.toUnlinked());
  }

  /** From the journal's own notice that a day has begun. */
  private toToday(holder: Holder): void {
    if (!("tabs" in holder)) return this.fill(holder, "Journal", null, false);
    this.enter(holder);
    this.go("Journal");
  }

  /** In this split: in the tab where it is open, else in the one in front; a pinned one keeps its page, and another opens. */
  private goHere(split: Split, to: Show, focus: boolean, aim: Aim | null): void {
    const open = split.tabs.findIndex((t) => isSame(shownIn(t), to));
    const isInFront = open === split.front;
    // whoever goes to the journal wants to see today, wherever he was in it; Back leads there
    const isThere = isInFront && (to !== "Journal" || this.columns.get(unwrap(split))?.journal?.isAtToday() !== false);
    if (isThere && to === "Journal") this.inTab(split, (tab) => void (tab.visits[tab.at] = visit(to)));
    if (aim && open >= 0) aimed(unwrap(visitOf(split.tabs[open]!)), aim);
    if (isThere) return this.draw(split, focus);
    if (open >= 0 && to !== "Journal") return this.toFront(split, open, focus);
    if (open < 0 && split.tabs[split.front]!.pinned) return this.openTab(tabOn(to, aim), true, split, focus);
    this.leave(split);
    if (open >= 0 && !isInFront) this.inSplit(split, (s) => void (s.front = open));
    leavesLists(visitOf(split.tabs[split.front]!));
    const { visits, at } = structuredClone(unwrap(split.tabs[split.front]!));
    this.inTab(split, (tab) => {
      tab.visits = [...tab.visits.slice(0, tab.at + 1), visit(to, aim)].slice(-PAST);
      tab.at = tab.visits.length - 1;
    });
    const now = split.tabs[split.front]!;
    const made = unwrap(now.visits[now.at]!);
    if (pageOfShow(to) !== null) this.came.set(unwrap(split), (show) => this.toOpened(split, made, { visits, at }, show, aim));
    this.draw(split, focus);
  }

  /** Back or forward in what is shown there, or in the tab's own past. */
  step(split: Split, by: 1 | -1): void {
    if (this.stepIn(split, by) || !this.canStep(split, by)) return;
    this.leave(split);
    leavesLists(visitOf(split.tabs[split.front]!));
    this.inTab(split, (tab) => void (tab.at += by));
    this.draw(split);
  }
  canStep(split: Split, by: 1 | -1): boolean {
    const tab = split.tabs[split.front]!;
    return tab.visits[tab.at + by] !== undefined;
  }

  private inTab(split: Split, how: (tab: Tab) => void): void {
    this.inSplit(split, (s) => how(s.tabs[s.front]!));
  }
  private inSplit(split: Split, how: (split: Split) => void): void {
    const at = this.now.splits.indexOf(split);
    this.change((now) => how(now.splits[at]!));
  }

  // --- tabs

  /** Several opened behind one after the other stand in that order. */
  openTab(tab: Tab, inFront: boolean, split: Split = this.split, focus = true): void {
    let at = 0;
    const { level, visits } = split.tabs[split.front]!;
    const from = unwrap(visits);
    this.inTabs(split, (tabs, front) => {
      const last = this.behind?.from === from ? tabs.findIndex((t) => unwrap(t.visits) === this.behind!.last) : -1;
      at = putIn(tabs, { ...tab, level }, behindGroup(tabs, inFront || last < 0 ? front : last));
    });
    if (inFront) this.toFront(split, at, focus);
    else this.behind = { from, last: unwrap(split.tabs[at]!.visits) };
  }

  newTab(split: Split): void {
    this.openTab(tabOn("Journal"), true, split);
  }

  pick(split: Split, at: number): void {
    if (split.tabs[at]) this.toFront(split, at, true);
  }
  /** Without `focus` he stays in the split where he is. */
  private toFront(split: Split, at: number, focus: boolean): void {
    if (focus) this.enter(split);
    if (at !== split.front) {
      this.leave(split);
      this.inSplit(split, (s) => void (s.front = at));
    }
    this.draw(split, focus);
  }

  /** By a click or a key: the one in front stays as it is, and he is in it. */
  toTab(split: Split, at: number): void {
    if (at !== split.front) return this.pick(split, at);
    this.enter(split);
    this.focus();
  }

  nextTab(by: 1 | -1): void {
    const { tabs, front } = this.split;
    this.toTab(this.split, (front + by + tabs.length) % tabs.length);
  }
  /** By its place in the row; -1 is the last. */
  nthTab(at: number): void {
    this.toTab(this.split, at < 0 ? this.split.tabs.length - 1 : at);
  }

  /** Is it still there? */
  has({ split, tab }: OfTab): boolean {
    return this.now.splits.includes(split) && split.tabs.includes(tab);
  }

  closeTab({ split, tab }: OfTab): boolean | Promise<boolean> {
    const close = (): boolean => {
      if (!this.has({ split, tab })) return false;
      this.closeAt(split, split.tabs.indexOf(tab));
      return true;
    };
    if (!tab.pinned) return close();
    return ask({ title: say("tab.pinned"), text: say("tab.closePinned", { page: nameOfShow(shownIn(tab)) }), yes: say("command.tab/close") }).then((yes) => yes && close());
  }

  private closeAt(split: Split, at: number): void {
    this.leave(split);
    this.closed.push(structuredClone(unwrap(split.tabs[at]!)));
    if (this.closed.length > CLOSED) this.closed.shift();
    if (split.tabs.length === 1 && this.now.splits.length > 1) return this.removeSplit(split);
    const front = at === split.front;
    this.inTabs(split, (tabs) => {
      takeOut(tabs, at);
      if (!tabs.length) tabs.push(tabOn("Journal"));
    });
    if (front) this.draw(split);
  }

  /** All but this one and the pinned ones. */
  closeOthers({ split, tab: stays }: OfTab): void {
    this.pick(split, split.tabs.indexOf(stays));
    for (const tab of [...split.tabs]) if (tab !== stays && !tab.pinned) this.closeAt(split, split.tabs.indexOf(tab));
  }

  reopenTab(): void {
    const tab = this.closed.pop();
    if (tab) this.openTab({ ...tab, pinned: false }, true);
  }

  pin({ split, tab: { pinned }, tab }: OfTab): void {
    const at = split.tabs.indexOf(tab);
    this.inTabs(split, (tabs) => {
      const it = takeOut(tabs, at);
      it.pinned = !pinned;
      putIn(tabs, it, tabs.filter((t) => t.pinned).length);
    });
  }

  /** To the place before the one that is `to` there now; into another split too. */
  moveTab(from: Split, at: number, split: Split, to: number): void {
    if (from === split) return this.inTabs(from, (tabs) => void putIn(tabs, takeOut(tabs, at), to > at ? to - 1 : to));
    this.leave(from);
    const tab = structuredClone(unwrap(from.tabs[at]!));
    this.gives(from, at);
    let there = 0;
    this.inTabs(split, (tabs) => void (there = putIn(tabs, { ...tab, level: 0 }, to)));
    this.pick(split, there);
  }
  /** Into a new split there. The only tab of a split can't leave it for a place in it: then both show the same. */
  carryTab({ split: from, tab }: OfTab, to: Place): void {
    const isIn = "beside" in to ? this.now.splits[to.beside] === from : this.now.splits.length === 1;
    if (isIn && from.tabs.length === 1) return this.divide(from, to);
    this.leave(from);
    const made = this.openSplit({ ...structuredClone(unwrap(tab)), level: 0 }, to);
    this.gives(from, from.tabs.indexOf(tab));
    this.goInto(made);
  }
  /** Behind those of the next split. */
  carryTabOn({ split, tab }: OfTab): void {
    const { splits } = this.now;
    const next = splits[(splits.indexOf(split) + 1) % splits.length]!;
    if (next !== split) this.moveTab(split, split.tabs.indexOf(tab), next, next.tabs.length);
  }
  /** This tab stands in another split now. */
  private gives(from: Split, at: number): void {
    if (from.tabs.length === 1) return this.removeSplit(from);
    const isFront = from.front === at;
    this.inTabs(from, (tabs) => void takeOut(tabs, at));
    if (isFront) this.draw(from, false);
  }
  shiftTab(by: 1 | -1): void {
    const { tabs, front } = this.split;
    const to = by > 0 ? front + 2 : front - 1;
    if (to >= 0 && to <= tabs.length) this.moveTab(this.split, front, this.split, to);
  }

  /** In the column of tabs: under the one above, or out again, with those under it. */
  levelTab({ split, tab }: OfTab, by: 1 | -1): void {
    const at = split.tabs.indexOf(tab);
    this.inTabs(split, (tabs) => {
      for (let i = behindGroup(tabs, at) - 1; i >= at; i--) tabs[i]!.level += by;
    });
  }
  canLevel({ split, tab }: OfTab, by: 1 | -1): boolean {
    const above = split.tabs[split.tabs.indexOf(tab) - 1];
    return by < 0 ? tab.level > 0 : above !== undefined && !above.pinned && !tab.pinned && tab.level <= above.level;
  }
  foldTab(split: Split, at: number): void {
    this.inTabs(split, (tabs) => void (tabs[at]!.folded = !tabs[at]!.folded));
  }

  /** Whatever happens to the row of tabs, the same one stays in front, or the one that takes its place. */
  private inTabs(split: Split, how: (tabs: Tab[], front: number) => void): void {
    this.inSplit(split, (s) => {
      const [front, old] = [s.tabs[s.front]!, s.front];
      const { visits } = front;
      how(s.tabs, old);
      const now = s.tabs.findIndex((t) => t.visits === visits);
      s.front = now < 0 ? Math.min(old, s.tabs.length - 1) : now;
    });
  }

  // --- splits

  /** The one he was in before this one, or else the next; null: there is none. */
  private get other(): Split | null {
    const { splits, here } = this.now;
    if (splits.length === 1) return null;
    return splits.find((split) => unwrap(split) === this.last && split !== this.split) ?? splits[(here + 1) % splits.length]!;
  }
  /**
   * Opens it in the other split, and stays in this one; but if one alone is seen, there he goes, or he would see nothing. Who
   * pressed a link in a split he does not write in has his keys in that other one, and they go along to what it shows then.
   */
  private beside(to: Show, aim: Aim | null): void {
    const isFollowed = this.narrow();
    const other = this.other;
    if (!other) {
      const made = this.openSplit(tabOn(to, aim), { beside: 0, side: onward() });
      return isFollowed ? this.goInto(made) : undefined;
    }
    if (this.now.filled) this.change((now) => void (now.filled = false));
    this.goHere(other, to, isFollowed || this.columnOf(other)!.hasKeys, aim);
  }
  /** The keys go there, where nobody has been yet. */
  goInto(split: Split): void {
    this.leave(this.split);
    this.enter(split);
    this.columnOf(split)?.cursorAgain();
    this.focus();
  }

  private openSplit(tab: Tab, place: Place): Split {
    const { areas, at } = withOne(unwrap(this.now.areas), place);
    this.change((now) => {
      now.splits.splice(at, 0, splitWith(tab));
      now.areas = areas;
      now.filled = false; // or one wouldn't see it
      if (at <= now.here) now.here++;
    });
    return this.now.splits[at]!;
  }

  /** A new split there with what this one shows, as he sees it; he goes on in the new one. */
  divide(split: Split, place: Place | Way): void {
    this.columnOf(split)?.cursorAgain();
    this.leave(split);
    const seen = structuredClone(unwrap(visitOf(split.tabs[split.front]!)));
    const to = typeof place === "string" ? { beside: this.now.splits.indexOf(split), side: place } : place;
    const { opened = [] } = unwrap(split.tabs[split.front]!) as Tab & Opened;
    const made = this.openSplit(Object.assign(tabOn(seen.show), { visits: [seen], opened }), to);
    this.columnOf(made)!.asIn(this.columnOf(split)!);
    this.goInto(made);
  }

  /** To the next one, or the one before, and from the side bar to the one where he was; if there is one alone, a second comes
   *  beside it. False: the window has no room for that. */
  otherSplit(by: 1 | -1 = 1): boolean {
    const { splits, here } = this.now;
    if (this.here().parked) (this.enter(this.split), this.focus());
    else if (splits.length > 1) this.goInto(splits[(here + by + splits.length) % splits.length]!);
    else if (this.narrow()) return false;
    else this.divide(this.split, onward());
    return true;
  }

  /** Its tabs go to the one beside it, which gets its room. */
  closeSplit(split: Split): void {
    if (this.now.splits.length === 1) return;
    this.leave(split);
    this.removeSplit(split, structuredClone(unwrap(split.tabs)));
  }

  /** He goes to the one he was in before, if he was in this one. */
  private removeSplit(split: Split, come: readonly Tab[] = []): void {
    const at = this.now.splits.indexOf(split);
    const { areas, to } = withoutOne(unwrap(this.now.areas), at);
    const heir = this.now.splits[to < at ? to : to + 1]!;
    const goesTo = this.split === split ? (this.now.splits.find((one) => unwrap(one) === this.last && one !== split) ?? heir) : this.split;
    this.close(split);
    this.change((now) => {
      now.splits.splice(at, 1);
      now.areas = areas;
      now.here = now.splits.findIndex((one) => unwrap(one) === unwrap(goesTo));
      now.filled &&= now.splits.length > 1;
    });
    // one that says nothing more than another that is there goes; its past, or that it is pinned, is something
    const isThere = (tabs: readonly Tab[], tab: Tab): boolean => !tab.pinned && tab.visits.length === 1 && tabs.some((t) => isSame(shownIn(t), shownIn(tab)) && visitOf(t).kept === visitOf(tab).kept);
    this.inTabs(heir, (tabs) => {
      const left = [...come];
      while (left.length) {
        // what stood under one that goes moves up, as when it is closed
        if (isThere(tabs, left[0]!)) takeOut(left, 0);
        else putIn(tabs, left.shift()!, tabs.length);
      }
    });
    this.focus();
  }

  moveLine(line: Edge, to: number): void {
    this.change((now) => void (now.areas = withLineAt(unwrap(now.areas), line, to)));
  }

  /** This one has the window for itself, until this is asked for again. */
  fillWindow(split: Split): void {
    const is = this.now.filled && this.opensIn(split);
    this.keepsKeys(() => {
      if (!this.opensIn(split)) this.enter(split);
      this.change((now) => void (now.filled = !is && now.splits.length > 1));
    });
  }

  private close(holder: Holder): void {
    const raw = unwrap(holder);
    const its = this.columns.get(raw);
    if (!its) return;
    this.columns.delete(raw); // first: as its foot ends it is drawn once more, and says what it shows, which must find nobody here
    its.feet.end();
    its.journal?.end();
    its.queries.end();
    its.grids.end();
    its.column.close();
    isClosed(its.column);
  }

  // --- the side bars

  isOpen(side: Side): boolean {
    return this.narrow() ? this.over() === side : this.now[side].open;
  }
  open(side: Side, open: boolean): void {
    this.keepsKeys(() => {
      if (this.narrow()) this.setOver(open ? side : null);
      else this.change((now) => void (now[side].open = open));
    });
  }
  /** If the column in which the user is goes out of sight, his keys go to the one where he is then. */
  private keepsKeys(how: () => void): void {
    const { column } = this.here();
    how();
    if (this.here().column !== column) this.focus();
  }
  /** The side bar that lies over the page goes; false: there is none, or the user is writing in it, in this column. */
  closeOver(column?: Column): boolean {
    if (!this.over() || this.now.parked.some((p) => this.columnOf(p) === column && column !== undefined)) return false;
    const isInside = document.activeElement?.closest(".side") != null;
    this.setOver(null);
    if (isInside) this.focus();
    return true;
  }
  width(side: Side, width: number): void {
    this.change((now) => void (now[side].width = Math.min(Math.max(width, 160), innerWidth * 0.4)));
  }
  fold(side: Side, section: string): void {
    this.change((now) => {
      const { folded } = now[side];
      now[side].folded = folded.includes(section) ? folded.filter((f) => f !== section) : [...folded, section];
    });
  }

  private park(show: Show, aim: Aim | null): void {
    const there = this.now.parked.find((p) => isSame(p.show, show));
    if (there) this.showParked(there, aim);
    else {
      this.change((now) => void now.parked.unshift(aimed({ show, kept: null, folded: false }, aim)));
      const parked = this.now.parked[0]!;
      if (isSame(parked.show, show)) this.came.set(unwrap(parked), (now) => this.toParked(unwrap(parked), now, aim));
      else this.toParked(unwrap(parked), parked.show, aim); // it was known at once
    }
    this.open("right", true);
    this.bringUp(this.boxes.get(unwrap(there ?? this.now.parked[0]!)));
  }
  /** Also as its rows come, until he does something in the side bar himself. */
  private bringUp(box: HTMLElement | undefined): void {
    this.comesUp.abort();
    const side = box?.closest(".side");
    if (!side) return;
    const { signal } = (this.comesUp = new AbortController());
    const grows = new ResizeObserver(() => {
      if (box!.isConnected) side.scrollTop += box!.getBoundingClientRect().top - side.getBoundingClientRect().top;
    });
    grows.observe(box!);
    signal.addEventListener("abort", () => grows.disconnect());
    for (const type of ["wheel", "pointerdown", "keydown"]) side.addEventListener(type, () => this.comesUp.abort(), { signal, capture: true, passive: true });
  }
  /** One that stands there already; where it is seen now it is drawn there, else as soon as it is. */
  private showParked(parked: Parked, aim: Aim | null): void {
    const column = this.columnOf(parked);
    if (aim) aimed(unwrap(parked), aim);
    this.change((now) => void (now.parked[this.now.parked.indexOf(parked)]!.folded = false));
    if (aim && column) this.fill(parked, parked.show, null, column.hasKeys);
  }
  foldParked(parked: Parked): void {
    const at = this.now.parked.indexOf(parked);
    this.keepsKeys(() => this.change((now) => void (now.parked[at]!.folded = !now.parked[at]!.folded)));
  }
  closeParked(parked: Parked): void {
    const at = this.now.parked.indexOf(parked);
    this.keepsKeys(() => {
      this.close(parked);
      this.change((now) => void now.parked.splice(at, 1));
    });
  }

  /** The box at this place in the column, in the tab that is in front there now: another tab, or the side bar, has its own. */
  boxIn(column: Column, place: string): LeftBox {
    const holder = this.holderOf(column);
    if (!holder) return { isOpen: false, keep: () => {} }; // it is being closed
    const its = unwrap("tabs" in holder ? holder.tabs[holder.front]! : holder) as (Tab | Parked) & Opened;
    const others = (): readonly string[] => (its.opened ?? []).filter((one) => one !== place);
    return { isOpen: its.opened?.includes(place) === true, keep: (isOpen) => void (its.opened = isOpen ? [...others(), place] : others()) };
  }

  // --- lists of references

  /** The column has other pages now, or one is called otherwise. */
  given(column: Column): void {
    for (const its of this.columns.values())
      if (its.column === column) {
        its.feet.given();
        its.journal?.look();
      }
  }

  /** Other queries stand on the screen of this column, or one is written otherwise. */
  queries(column: Column): void {
    for (const its of [...this.columns.values(), ...this.cells]) if (its.column === column) its.queries.given();
  }
  /** Other grids do, or one has other rows or cells. */
  grids(column: Column): void {
    for (const its of [...this.columns.values(), ...this.cells]) if (its.column === column) its.grids.given();
  }
  /** An arrow pressed in this column may lead into a grid. */
  entersGrid(name: string, column: Column): boolean {
    return [...this.columns.values(), ...this.cells].some((its) => its.column === column && its.grids.enters(name));
  }
  private readonly cells = new Set<{ readonly column: Column; readonly queries: Queries; readonly grids: Grids }>();
  /** A column in a cell of a grid, with the answers and the grids in it; `keys` it is asked first. */
  cell(parent: HTMLElement, keys: (name: string) => boolean): { readonly its: Column; close(): void } {
    const column = this.window.cell(parent, keys);
    const its = { column, queries: new Queries(this, this.core, column), grids: new Grids(this, column) };
    this.cells.add(its);
    const close = (): void => {
      if (!this.cells.delete(its)) return;
      its.queries.end();
      its.grids.end();
      column.close();
    };
    return { its: column, close };
  }
  /** What `<% current page %>` stands for, in the side bar too: the page of the split where the user is; null: it is not one page. */
  get pageInView(): PageName | null {
    return pageOfShow(this.main);
  }

  /** How the user has left the list of what links to this page; undefined: as at first. */
  listOf(page: PageName): ReferencesOf | undefined {
    return this.now.references.find((list) => isSamePage(list.page, page));
  }
  keepList(page: PageName, how: (list: ReferencesOf) => void): void {
    const list = structuredClone(unwrap(this.listOf(page))) ?? { page, folded: null, pages: [], filters: null };
    how(list);
    this.change((now) => {
      const others = now.references.filter((l) => !isSamePage(l.page, page));
      now.references = [...others, list].slice(-LISTS);
    });
    each(this.columns.values(), (its) => its.feet.kept(page)); // the page may stand in several
  }

  /** Last remembered reading place for a PDF in this graph's drawer (never in the graph folder). */
  pdfPlace(file: PdfFile): string | null {
    return this.now.pdfs.find((one) => isSamePdf(one.file, file))?.kept ?? null;
  }
  keepPdfPlace(file: PdfFile, kept: string): void {
    const current = this.now.pdfs.find((one) => isSamePdf(one.file, file));
    if (current?.kept === kept) return;
    this.change((now) => {
      const others = now.pdfs.filter((one) => !isSamePdf(one.file, file));
      now.pdfs = [...others, { file, kept }].slice(-LISTS);
    });
  }

  /** Opens a PDF link: beside the page on wide screens, in place on narrow ones, or as requested (spec/11). */
  openPdf(file: PdfFile, page: number | null, how: OpenHow): void {
    const target: How =
      how === "Tab" ? "tab" : how === "Front" ? "front" : how === "Panel" ? "panel" : how === "Split" ? "split" : this.narrow() ? "here" : "split";
    const show = view("pdf", { File: file });
    this.go(show, target, page === null ? null : { page });
  }

  /** Opens a second independent view of the same PDF (spec/11), without deduplicating against the first.
   *  When a note already stands in the other split, opens in the right sidebar so the note stays visible to write in. */
  openSecondPdfView(file: PdfFile, kept: string | null): void {
    const tab: Tab = { pinned: false, level: 0, folded: false, visits: [{ show: view("pdf", { File: file }), place: null, kept }], at: 0 };
    if (this.narrow()) {
      this.openTab(tab, true, this.split);
      return;
    }
    const showingThis = (split: Split): boolean => {
      const shown = viewOf(placeIn(split).show);
      return shown?.name === "pdf" && Boolean(shown.about && "File" in shown.about && isSamePdf(shown.about.File, file));
    };
    const other = this.now.splits.find((s) => !showingThis(s)) ?? this.now.splits.find((s) => s !== this.split);
    if (other) {
      if (viewOf(placeIn(other).show)?.name !== "pdf") {
        this.change((now) => void now.parked.unshift({ show: view("pdf", { File: file }), kept, folded: false }));
        this.open("right", true);
        return;
      }
      this.openTab(tab, true, other);
    } else this.goInto(this.openSplit(tab, { beside: this.now.here, side: onward() }));
  }

  /** How a section that shows with today was left, by what it asks. */
  keepToday(section: string, folded: boolean): void {
    this.change((now) => void (now.today = [...now.today.filter((one) => one.section !== section), { section, folded }].slice(-LISTS)));
    this.sectionsOfToday();
  }
  /** They are folded otherwise now, or the settings name others. */
  sectionsOfToday(): void {
    each(this.columns.values(), (its) => its.feet.sectionsOfToday());
  }

  // --- windows

  newWindow(show: Show): void {
    this.core.tell({ OpenWindow: show });
  }

  /** In the browser or the mail program, or as a local PDF; for any other one is asked first, and then `isSure`. */
  openAddress(address: string, isSure = false, how: How | OpenHow = "Here", fromPdf = false): void {
    const wireHow: OpenHow =
      how === "here" || how === "Here"
        ? "Here"
        : how === "tab" || how === "Tab"
          ? "Tab"
          : how === "front" || how === "Front"
            ? "Front"
            : how === "panel" || how === "Panel"
              ? "Panel"
              : "Split";
    this.core.tell({ OpenAddress: { address, is_sure: isSure, how: wireHow, from_pdf: fromPdf } });
  }
  /** The file of a page: `shown` in its folder, or opened in another program. */
  pageFile(page: PageName, shown: boolean): void {
    this.core.tell({ PageFile: { page, shown } });
  }
  quit(): void {
    this.core.tell("Quit");
  }

  /** Sends the current tabs, splits, and scroll places to the core at once (used before switching graphs). */
  flushArrangement(): void {
    clearTimeout(this.timer);
    const now = this.asLeft();
    this.core.tell({ Arranged: { of: this.workspaces().here, renames: this.renames, arrangement: { ...now, drafts: [...this.drafts.left()] } } });
    const { column, show } = this.here();
    this.core.tell({ IsAt: { show: structuredClone(unwrap(show)), page: column.pageSeen(), block: column.selected[0] ?? null } });
  }

  /** All as it is, with the place where he is in each split. */
  private asLeft(): Arrangement {
    const now = structuredClone(unwrap(this.now));
    now.splits.forEach((split, i) => {
      const tab = split.tabs[split.front]!;
      const place = this.columnOf(this.now.splits[i]!)?.place();
      if (place) tab.visits[tab.at]!.place = place;
    });
    return now;
  }

  // --- arrangements with names

  /** What the core puts away is what it was told last. */
  wishWorkspace(wish: WorkspaceWish): void {
    each(this.columns.values(), (its) => its.column.settle());
    this.flushArrangement();
    this.core.tell({ Workspace: wish });
  }

  /**
   * This window has another one now. He may have gone on in the old one until this moment: its last places are told under its own key,
   * and what waited there for a page goes there, out of sight, as when a split is closed (`Column.close`).
   */
  woken({ key, left, arrangement, is_from_before, renamed, renames }: Woken): void {
    each(this.columns.values(), (its) => its.column.settle());
    // what is written in cells only goes along with the window
    if (left !== null) this.core.tell({ Arranged: { of: left, renames: this.renames, arrangement: { ...this.asLeft(), drafts: [] } } });
    const next = arrangement ? (is_from_before ? withToday(arrangement) : arrangement) : empty(this.now);
    new Followed(this.window, renamed).arrangement(next);
    const { drafts } = next;
    next.drafts = [];
    this.renames = renames;
    this.takeWorkspaces({ here: key, all: this.workspaces().all });
    if (left !== null) this.closedIn.set(left, this.closed);
    this.closed = this.closedIn.get(key) ?? [];
    each([...this.columns.keys()], (holder) => this.close(holder));
    this.came.clear();
    this.cameBack.clear();
    [this.behind, this.parked, this.last] = [null, null, null];
    this.arranges(
      () => {
        this.setOver(null);
        this.replace(next);
      },
      (split) => this.split === split,
    );
    for (const split of this.now.splits) this.cameBack.add(unwrap(split));
    this.focus();
    this.drafts.comeBack(drafts);
    this.flushArrangement();
  }

  /** Something has changed that is to be there again: the core is told at the next pause. */
  changed(): void {
    if (this.isBox) return;
    clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.flushArrangement(), PAUSE);
  }
}
