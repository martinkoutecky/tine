// Grids (chapter 09): what is under a block laid out as rows and cells. Each cell is a block with all under it. At rest it is a picture that
// reacts to nothing; who goes in, or has the pointer over it, finds a column there, and the very press that led in is for that.
import { createMemo, createSignal, For, type JSX, onCleanup, onMount, type Setter, Show as When } from "solid-js";
import type { BlockId, Grid } from "../channel";
import { say } from "../speech";
import type { Column, Picture, WaitingKey, Way } from "../surface";
import { boxed } from "./entries";
import type { Frame } from "./frame";
import { layers } from "./parts";
import "./grid.css";

const keyOf = ({ section, block }: { readonly section: number; readonly block: BlockId }): string => `${section} ${block}`;
/** So near the edge of the window cells are drawn already. */
const NEAR = "600px 0px";
/** So long the pointer rests on a cell before there is a column: who only passes over opens none. */
const RESTS = 80;

/** The grids of one column. */
export class Grids {
  private readonly frame: Frame;
  private readonly column: Column;
  private readonly shown = new Map<string, { readonly grid: Grid; readonly set: Setter<Grid>; hands: Hands | null }>();
  constructor(frame: Frame, column: Column) {
    [this.frame, this.column] = [frame, column];
  }

  /** Others stand there, or one has other rows or cells. */
  given(): void {
    const now = new Map(this.column.told.grids.filter((grid) => !grid.folded).map((grid) => [keyOf(grid), grid]));
    for (const [key, { grid }] of this.shown) if (!now.has(key)) this.leaves(key, grid);
    for (const [key, grid] of now) {
      const old = this.shown.get(key);
      if (old) old.set(grid);
      else this.comes(key, grid);
    }
  }

  private comes(key: string, first: Grid): void {
    const [grid, set] = createSignal(first);
    const its = { grid: first, set, hands: null as Hands | null };
    this.shown.set(key, its);
    const view = (): JSX.Element => {
      const hands = (its.hands = new Hands(this.frame, this.column, grid));
      return <GridOf grid={grid()} hands={hands} />;
    };
    this.column.foot(first, [{ key: "grid", box: boxed(30 * first.rows.length, view), shows: null, levels: null }]);
  }

  private leaves(key: string, grid: Grid): void {
    this.shown.delete(key);
    if (!this.column.told.queries.some((query) => keyOf(query) === key)) this.column.foot(grid, []);
  }

  /** An arrow in the text may lead into one. */
  enters(name: string): boolean {
    const way = wayOf(name);
    const { edges } = this.column;
    const { caret } = edges;
    if (!way || !caret || !this.shown.size || edges.leads(way) === null) return false;
    const isOn = way === "down" || way === "right";
    const row = isOn ? caret : edges.beside(caret.section, caret.block, false);
    return (row && this.shown.get(keyOf(row))?.hands?.enter(isOn)) ?? false;
  }

  /** The column of the cell in which he is. */
  here(): Column | null {
    for (const { hands } of this.shown.values()) if (hands?.here?.column) return hands.here.column.its;
    return null;
  }

  end(): void {
    for (const [key, { grid }] of this.shown) this.leaves(key, grid);
  }
}

const wayOf = (name: string): Way | null => (name === "up" || name === "down" || name === "left" || name === "right" ? name : null);

/** One that is drawn: the words of a row's own block, or a cell. */
class Place {
  readonly box: HTMLElement;
  readonly block: BlockId;
  readonly isWords: boolean;
  picture: Picture | null = null;
  column: { readonly its: Column; close(): void } | null = null;
  /** What is in it can't be seen at rest: an answer, or a grid. */
  isAwake = false;
  constructor(box: HTMLElement, block: BlockId, isWords: boolean) {
    [this.box, this.block, this.isWords] = [box, block, isWords];
  }
}

/** What is done in a grid. At most one of its cells has the keys. */
class Hands {
  private readonly frame: Frame;
  private readonly column: Column;
  private readonly grid: () => Grid;
  private readonly places = new Map<Element, Place>();
  private readonly near = new IntersectionObserver((seen) => seen.forEach((one) => this.comesNear(this.places.get(one.target), one.isIntersecting)), { rootMargin: NEAR });
  /** Where he writes. */
  here: Place | null = null;
  private timer = 0;
  /** The cell where he is has been chosen, and he writes in it only when he goes on. */
  readonly chosen: () => BlockId | null;
  private readonly setChosen: Setter<BlockId | null>;

  constructor(frame: Frame, column: Column, grid: () => Grid) {
    [this.frame, this.column, this.grid] = [frame, column, grid];
    const [chosen, setChosen] = createSignal<BlockId | null>(null);
    [this.chosen, this.setChosen] = [chosen, setChosen as Setter<BlockId | null>];
    onCleanup(() => this.near.disconnect());
  }

  /** Before the editor round it, for which all of this is one box. */
  listens(box: HTMLElement): void {
    box.addEventListener("mousedown", (e) => this.presses(e), { capture: true });
    box.addEventListener("pointerover", (e) => this.isOver(e));
    box.addEventListener("pointerout", (e) => this.isLeft(e));
    box.addEventListener("focusin", (e) => this.comes(e));
    box.addEventListener("focusout", (e) => this.goesAway(e));
    box.addEventListener("beforeinput", () => this.setChosen(null));
  }

  stands(box: HTMLElement, block: BlockId, isWords: boolean): void {
    const place = new Place(box, block, isWords);
    this.places.set(box, place);
    this.near.observe(box);
    onCleanup(() => {
      this.near.unobserve(box);
      this.places.delete(box);
      if (this.here === place) {
        this.here = null;
        queueMicrotask(() => this.out(false, true)); // what he was in is gone, or is no cell any more
      }
      place.column?.close();
      place.picture?.end();
    });
  }

  private comesNear(place: Place | undefined, isNear: boolean): void {
    if (!place || this.here === place) return;
    if (isNear) return this.rests(place);
    place.box.style.minHeight = `${place.box.offsetHeight}px`; // what stands below it stays where it is
    this.sleeps(place);
    place.picture?.end();
    place.picture = null;
  }

  /** Nobody is in it. */
  private rests(place: Place): void {
    if (place.picture || place.column) return;
    const page = this.column.pageOf(this.grid().section);
    if (page === undefined) return;
    place.box.style.minHeight = "";
    place.picture = this.frame.window.picture(place.box, page, place.block, place.isWords);
    place.isAwake = place.picture.isAlive;
    if (place.isAwake) this.wakes(place, false);
  }
  private sleeps(place: Place): void {
    place.column?.close();
    place.column = null;
  }

  /** A column takes the place of the picture. */
  private wakes(place: Place, isMeant: boolean): Column | null {
    const { section } = this.grid();
    const [page, name] = [this.column.pageOf(section), this.column.nameAt(section)];
    if (place.column || page === undefined || name === null) return place.column?.its ?? null;
    place.column = this.frame.cell(place.box, (key) => this.key(place, key));
    place.column.its.showCell(name, page, place.block, { isWords: place.isWords, isMeant });
    place.picture?.end();
    place.picture = null;
    return place.column.its;
  }

  /** In the order in which one reads. */
  private order(): readonly Place[] {
    return [...this.places.values()].sort((a, b) => (a.box.compareDocumentPosition(b.box) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
  }

  /** From the text before or after it. */
  enter(isOn: boolean): boolean {
    const to = this.order().at(isOn ? 0 : -1);
    if (!to) return false;
    this.goes(to, isOn ? "begin" : "end");
    return true;
  }

  private goes(to: Place, how: "begin" | "end" | "choose", later: readonly WaitingKey[] = []): void {
    const column = this.wakes(to, false);
    if (!column) return;
    to.box.scrollIntoView({ block: "nearest", inline: "nearest" });
    if (how === "choose") this.choose(to);
    else {
      this.setChosen(null);
      column.edges.goesInto(how === "end");
    }
    if (later.length) column.presses(later);
  }
  private choose(place: Place): void {
    if (place.column?.its.edges.selectsFirst()) this.setChosen(place.block);
  }

  /** A key in the column of this cell, before anybody else. */
  private key(place: Place, name: string): boolean {
    const column = place.column!.its;
    const isChosen = this.chosen() === place.block;
    if (name === "escape") {
      if (isChosen) this.out(false, true);
      else this.choose(place);
      return true;
    }
    if (isChosen && (name === "enter" || name === "f2")) {
      this.setChosen(null);
      column.edges.goesTo(this.column.pageOf(this.grid().section)!, place.block, true);
      return true;
    }
    const isBack = name === "shift+tab";
    if (isBack || name === "tab") {
      if (!isChosen && column.edges.caret?.block !== place.block) return false; // in the lines under it they move these
      return this.beside(place, isBack ? "left" : "right", isChosen ? "choose" : "end") || true;
    }
    const way = wayOf(name);
    if (isChosen && way) return this.beside(place, way, "choose") || true;
    if (!way || column.edges.leads(way) !== "nowhere") return false;
    return this.beside(place, way, way === "up" || way === "left" ? "end" : "begin") || this.out(way === "down" || way === "right", false);
  }

  /** To the next cell that way; up and down stay in their column, as far as rows have one. */
  private beside(place: Place, way: Way, how: "begin" | "end" | "choose"): boolean {
    const isOver = way === "up" || way === "down";
    const isOn = isOver ? way === "down" : (way === "right") === (getComputedStyle(place.box).direction === "ltr");
    const all = this.order();
    let to = all[all.indexOf(place) + (isOn ? 1 : -1)];
    if (isOver) {
      const rows = [...new Set(all.map((one) => one.box.parentElement!))];
      const [line, at] = [rows[rows.indexOf(place.box.parentElement!) + (isOn ? 1 : -1)], Number(place.box.ariaColIndex)];
      to = line && all.filter((one) => one.box.parentElement === line && Number(one.box.ariaColIndex) <= at).at(-1);
    }
    if (!to) return false;
    const later = place.column?.its.waiting() ?? [];
    this.goes(to, how, later);
    return true;
  }

  /** Out of the grid: to the text behind it, or to the block that shows it. */
  private out(isBehind: boolean, isUp: boolean): boolean {
    const { section, block } = this.grid();
    const next = isBehind && !isUp ? this.column.edges.beside(section, block, true) : null;
    if (isBehind && !isUp && !next) return false;
    this.setChosen(null);
    const row = next ?? { section, block };
    return this.column.edges.goesTo(this.column.pageOf(row.section)!, row.block, !isBehind);
  }

  // --- the mouse

  private at(target: EventTarget | null): Place | undefined {
    let box = target instanceof Element ? target.closest("[role=gridcell]") : null;
    while (box && !this.places.has(box)) box = box.parentElement?.closest("[role=gridcell]") ?? null; // of a grid in a cell
    return box ? this.places.get(box) : undefined;
  }

  /** What is pressed in a picture is pressed in what comes in its place. */
  private presses(e: MouseEvent): void {
    const place = this.at(e.target);
    if (!place || place.column) return;
    e.preventDefault();
    e.stopPropagation();
    this.wakes(place, false);
    const again = (type: "mousedown" | "click" | "contextmenu", from: MouseEvent): void => {
      const { clientX, clientY, button, buttons, detail, ctrlKey, shiftKey, altKey, metaKey } = from;
      document.elementFromPoint(clientX, clientY)?.dispatchEvent(new MouseEvent(type, { clientX, clientY, button, buttons, detail, ctrlKey, shiftKey, altKey, metaKey, bubbles: true, cancelable: true, view: window }));
    };
    again("mousedown", e);
    // the browser makes no click of a press on what is gone
    window.addEventListener("mouseup", (up) => place.box.contains(up.target as Node) && setTimeout(() => again(e.button === 2 ? "contextmenu" : "click", up)), { once: true, capture: true });
  }

  private isOver(e: PointerEvent): void {
    clearTimeout(this.timer);
    const place = this.at(e.target);
    if (!place || place.column || e.pointerType !== "mouse" || e.buttons) return;
    this.timer = window.setTimeout(() => place.box.matches(":hover") && this.places.has(place.box) && this.wakes(place, false), RESTS);
  }
  private isLeft(e: PointerEvent): void {
    const place = this.at(e.target);
    if (place && !(e.relatedTarget instanceof Node && place.box.contains(e.relatedTarget))) this.lets(place);
  }

  // --- the focus

  private comes(e: FocusEvent): void {
    const place = this.at(e.target);
    if (!place || this.here === place) return;
    const was = this.here;
    this.here = place;
    if (was) this.lets(was);
  }
  private goesAway(e: FocusEvent): void {
    const place = this.at(e.target);
    if (!place || (e.relatedTarget instanceof Node && place.box.contains(e.relatedTarget))) return;
    if (!document.hasFocus() || layers().length) return;
    if (this.here === place) this.here = null;
    if (this.chosen() === place.block) this.setChosen(null);
    queueMicrotask(() => this.lets(place));
  }
  /** Nobody is there any more: a picture is enough. */
  private lets(place: Place): void {
    if (this.here === place || place.isAwake || !place.column || !this.places.has(place.box) || place.box.contains(document.activeElement)) return;
    const { column } = place;
    place.column = null;
    this.rests(place);
    column.close();
  }
}

function GridOf(props: { readonly grid: Grid; readonly hands: Hands }): JSX.Element {
  const rows = createMemo(() => new Map(props.grid.rows.map((row) => [row.block, row])));
  const hasWords = (): boolean => props.grid.rows.some((row) => row.says);
  const wide = (): number => Math.max(1, ...props.grid.rows.map((row) => row.cells.length));
  return (
    <div
      class="grid sideways"
      classList={{ worded: hasWords() }}
      role="grid"
      aria-label={say("grid.label")}
      style={{ "--wide": wide() }}
      ref={(box) => props.hands.listens(box)}
    >
      <For each={[...rows().keys()]}>
        {(row) => (
          <div class="grid-row" role="row">
            <When when={hasWords()}>
              <Cell block={row} at={0} isWords hands={props.hands} />
            </When>
            <For each={rows().get(row)?.cells ?? []}>{(cell, at) => <Cell block={cell} at={at() + 1} hands={props.hands} />}</For>
          </div>
        )}
      </For>
    </div>
  );
}

function Cell(props: { readonly block: BlockId; readonly at: number; readonly isWords?: boolean; readonly hands: Hands }): JSX.Element {
  let box!: HTMLDivElement;
  onMount(() => props.hands.stands(box, props.block, props.isWords === true));
  return <div class="grid-cell column" classList={{ "of-row": props.isWords === true, chosen: props.hands.chosen() === props.block }} role="gridcell" aria-colindex={props.at} ref={box} />;
}
