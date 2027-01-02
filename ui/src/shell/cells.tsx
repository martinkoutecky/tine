// The cells of a table to write in: which are selected, the field that lies over the one with the focus, and its keys (chapter
// 09; design/24, TB3 and TB4). In that field a value is written; while nothing is, it only takes the keys.
import { type Accessor, createEffect, createSignal, type JSX, on, onCleanup, onMount } from "solid-js";
import type { Field, Priority, State } from "../channel";
import { isMirrored, say } from "../speech";
import { type Column, isLetter, nameOf, type WaitingKey, wordsOf } from "../surface";
import { openDayOf } from "./calendar";
import { type Cell, inNew } from "./drafts";
import type { Frame } from "./frame";
import { standsIn } from "./leading";
import { nameOfField } from "./look";
import { begins, boxOf, layers, goesOn, openChoices, pressedInto, TextField } from "./parts";
import "./cells.css";

/** A result as it stands in the table. Its key: a block that stands in two groups is two rows. */
export interface CellRow {
  readonly key: string;
  /** null: nobody can write there. */
  readonly cells: readonly (Cell | null)[];
  /** As one reads them. */
  readonly says: readonly string[];
  /** The answer doesn't know it yet: only its words can be written. */
  readonly isNew: boolean;
}
interface At {
  readonly row: string;
  readonly column: string;
}
interface Marked {
  readonly from: At;
  readonly to: At;
  /** All between them as they were marked: if one comes, goes or moves, he has marked something else. */
  readonly rows: string;
  readonly columns: string;
}
interface Places {
  readonly top: number;
  readonly bottom: number;
  readonly left: number;
  readonly right: number;
}
type Way = "up" | "down" | "left" | "right";

const STATES: Readonly<Record<State, string>> = { Todo: "TODO", Doing: "DOING", Now: "NOW", Later: "LATER", Waiting: "WAITING", Wait: "WAIT", Started: "STARTED", InProgress: "IN-PROGRESS", Done: "DONE", Canceled: "CANCELED", Cancelled: "CANCELLED" };
const PRIORITIES: Readonly<Record<Priority, string>> = { A: "A", B: "B", C: "C" };
/** The key of a row that is to come. */
export const NEW = "new";
const keyOf = (field: Field): string => JSON.stringify(field);
const TITLE = keyOf("Title");
const between = (all: readonly string[], a: number, b: number): string => all.slice(Math.min(a, b), Math.max(a, b) + 1).join("\n");

/** Cells as spreadsheets put them on the clipboard: one with a line end, a tab or a quote in it may stand in quotes. */
export function cellsIn(text: string): readonly (readonly string[])[] {
  const all = text.replace(/\r\n?/g, "\n").replace(/\n$/, "");
  const lines: string[][] = [[]];
  for (let at = 0; ; at++) {
    const from = at;
    const goesTo = (end: number): string => all.slice(from, (at = end));
    const ends = (): number => all.length - all.slice(from).replace(/^[^\t\n]*/, "").length;
    const quoted = all[from] === '"' ? closed(all, from + 1) : null;
    const [words, isIt] = quoted === null ? ["", false] : [all.slice(from + 1, quoted), /[\t\n]|""/.test(all.slice(from + 1, quoted))];
    // else the quotes are his own
    lines.at(-1)!.push(isIt ? (goesTo(quoted! + 1), words.replaceAll('""', '"')) : goesTo(ends()));
    if (at >= all.length) return lines;
    if (all[at] === "\n") lines.push([]);
  }
}
/** Where the quotes of this cell close, if it ends there. */
function closed(all: string, from: number): number | null {
  for (let at = all.indexOf('"', from); at >= 0; at = all.indexOf('"', at + 2)) {
    if (all[at + 1] !== '"') return "\t\n".includes(all[at + 1] ?? "\n") ? at : null;
  }
  return null;
}
const asCell = (words: string): string => (/[\t\n]|^"/.test(words) ? `"${words.replace(/"/g, '""')}"` : words);

export interface CellsOf {
  readonly frame: Frame;
  readonly rows: Accessor<readonly CellRow[]>;
  readonly columns: Accessor<readonly Field[]>;
  /** He has come to the last row that stands: if there are more, they are fetched. */
  readonly atTheEnd: () => void;
  /** A cell of this row is open; null: none is. */
  readonly opens: (row: string | null) => void;
  /** This row has the focus, and till he has left the table no row moves. */
  readonly hand: (row: string) => void;
  readonly left: () => void;
  /** Before something is written in these. */
  readonly writes: (cells: readonly Cell[]) => void;
  /** How a new row comes behind the last one. */
  readonly adds?: {
    /** All rows stand there. */
    readonly isLast: () => boolean;
    /** An empty one, the last; no block yet. */
    readonly shows: () => void;
    readonly hides: () => void;
    /** Its block, and the cell of its words; null: it can't be. `came`: its other cells are there, or never will be. */
    readonly makes: (came: () => void) => Cell | null;
  };
  /** Hands on what goes to a new row. */
  readonly gives?: (goes: () => void) => void;
  /** The table on the screen; its lines with a `data-row` are the rows. */
  readonly table: () => HTMLElement;
}

export function Cells(props: CellsOf): JSX.Element {
  const { frame } = props;
  const { drafts } = frame;
  let field!: HTMLInputElement;
  let all!: HTMLDivElement;
  let words!: HTMLDivElement;
  /** The words of a block are written there, letter by letter. */
  let column: Column | null = null;
  /** The table is gone, and he writes on in the window's box. */
  let inBox: ((name: string) => boolean) | null = null;
  /** He was to go on from it, and there was no next: what he types now is put behind what stands there, not over it. */
  let isLast = false;
  /** What he had written in it. */
  let wrote = "";
  /** The block of the new row is made, and its cell is still to come: till then the letters stand in the field. */
  let awaits = false;
  /** And these were pressed after that: they are for the cells behind it. */
  let behind: WaitingKey[] = [];
  /** The cell with the focus as it stood last. */
  let last: Cell | null = null;
  const [marked, setMarked] = createSignal<Marked | null>(null);
  const [open, setOpen] = createSignal<Cell | null>(null);
  const rows = (): readonly string[] => props.rows().map((row) => row.key);
  const columns = (): readonly string[] => props.columns().map(keyOf);

  const places = (): Places | null => {
    const now = marked();
    if (!now) return null;
    const [r, c] = [rows(), columns()];
    const [a, b, x, y] = [r.indexOf(now.from.row), r.indexOf(now.to.row), c.indexOf(now.from.column), c.indexOf(now.to.column)];
    if (a < 0 || b < 0 || x < 0 || y < 0 || between(r, a, b) !== now.rows || between(c, x, y) !== now.columns) return null;
    return { top: Math.min(a, b), bottom: Math.max(a, b), left: Math.min(x, y), right: Math.max(x, y) };
  };
  const select = (from: At, to: At = from): void => {
    isLast = false;
    if (from.row !== NEW || to.row !== NEW) props.adds?.hides();
    if (to.row === rows().at(-1)) props.atTheEnd();
    const [r, c] = [rows(), columns()];
    props.hand(from.row);
    last = cellAt(from);
    setMarked({ from, to, rows: between(r, r.indexOf(from.row), r.indexOf(to.row)), columns: between(c, c.indexOf(from.column), c.indexOf(to.column)) });
  };
  const beside = (all: readonly string[], one: string, by: number): string => all[Math.max(0, Math.min(all.length - 1, all.indexOf(one) + by))]!;
  const next = ({ row, column }: At, way: Way): At =>
    way === "up" || way === "down" ? { row: beside(rows(), row, way === "up" ? -1 : 1), column } : { row, column: beside(columns(), column, way === "left" ? -1 : 1) };
  /** The first cell of the next row behind the last of this one. */
  const tabbed = (at: At, by: 1 | -1): At => {
    const now = next(at, by > 0 ? "right" : "left");
    const row = beside(rows(), at.row, by);
    return now.column !== at.column || row === at.row ? now : { row, column: columns().at(by > 0 ? 0 : -1)! };
  };
  /** Null: nothing is behind it. */
  const beyond = (at: At, way: Way): At | null => {
    const to = way === "right" || way === "left" ? tabbed(at, way === "right" ? 1 : -1) : next(at, way);
    return to.row === at.row && to.column === at.column ? null : to;
  };
  /** Behind the last one comes a new row; but not behind one in which nothing was written. */
  const orNew = (at: At, way: Way, isBlank: boolean): At => {
    if (way === "left" || way === "up" || isBlank || !props.adds?.isLast()) return at;
    props.adds.shows();
    return { row: NEW, column: way === "down" ? at.column : columns()[0]! };
  };
  const toNew = (): void => {
    if (!props.adds || !columns().length) return;
    if (open()) shut("written");
    props.adds.shows();
    select({ row: NEW, column: columns().includes(TITLE) ? TITLE : columns()[0]! });
    field.focus();
  };
  props.gives?.(toNew);
  /** By Tab, or as a dialog of the table has closed: then no cell is marked yet. */
  const enters = (): void => {
    const [row, column] = [rows()[0], columns()[0]];
    if (marked() === null && row !== undefined && column !== undefined) select({ row, column });
  };
  /** The one with the focus. */
  const focused = (): At | null => (places() ? marked()!.from : null);
  const cellAt = ({ row, column }: At): Cell | null => props.rows().find((r) => r.key === row)?.cells[columns().indexOf(column)] ?? null;
  const cells = (): readonly (Cell | null)[] => {
    const now = places();
    return now ? props.rows().slice(now.top, now.bottom + 1).flatMap((row) => row.cells.slice(now.left, now.right + 1)) : [];
  };

  const element = (row: number, column: number): HTMLElement | null => props.table().querySelector<HTMLElement>(`tr[data-row="${row}"]`)?.children.item(column) as HTMLElement | null;
  /** Where these cells are, in the box that is moved sideways with the table. */
  const over = ({ top, bottom, left, right }: Places): { left: string; top: string; width: string; height: string } | null => {
    const [a, b] = [element(top, left)?.getBoundingClientRect(), element(bottom, right)?.getBoundingClientRect()];
    if (!a || !b) return null;
    const from = all.getBoundingClientRect();
    return { left: `${Math.min(a.left, b.left) - from.left}px`, top: `${a.top - from.top}px`, width: `${Math.max(a.right, b.right) - Math.min(a.left, b.left)}px`, height: `${b.bottom - a.top}px` };
  };
  let range!: HTMLDivElement;
  const draw = (): void => {
    const [now, at] = [places(), focused()];
    field.classList.toggle("gone", marked() !== null && !at);
    const [whole, one] = [now && over(now), at && over({ top: rows().indexOf(at.row), bottom: rows().indexOf(at.row), left: columns().indexOf(at.column), right: columns().indexOf(at.column) })];
    range.hidden = !whole;
    if (whole) Object.assign(range.style, whole);
    if (one) for (const its of [field, words]) Object.assign(its.style, one, { minHeight: one.height });
    field.classList.toggle("open", open() !== null || field.value !== "");
    words.hidden = column === null;
  };

  // --- writing

  const takes = (text: string): void => {
    field.value = text;
    field.setSelectionRange(text.length, text.length);
    if (!open()) begins(field, text); // the next cell has nothing of this one's to take back
  };
  const tell = (cell: Cell | null): void => {
    if (!cell) drafts.tell(say("cell.onlyShown"));
  };
  
  /** State, priority and dates are chosen. False: here one writes. */
  const picks = (cell: Cell, at: At, typed: string | null): boolean => {
    const { page, block, field: of } = cell;
    const its = element(rows().indexOf(at.row), columns().indexOf(at.column));
    if (block === null || !its) return false;
    const says = drafts.newer(cell) ?? cell.text;
    const among = (words: readonly string[], none: string): void => {
      const values = [...words.map((word) => ({ words: word, on: word === says, is: word })), { words: none, on: says === "", is: "" }];
      void openChoices(boxOf(its), nameOfField(of), values, typed ?? "").then((to) => to !== undefined && several([{ cell, to }]));
    };
    if (of === "State") among(Object.values(STATES), say("cell.noState"));
    else if (of === "Priority") among(Object.values(PRIORITIES), say("priority.none"));
    else if (of === "Scheduled" || of === "Deadline")
      void openDayOf(boxOf(its), of, says, (to) => (props.writes([cell]), drafts.ask({ SetDate: { page, blocks: [block], which: of, to } }))), pressedInto(typed ?? "");
    else return false;
    return true;
  };

  /** His row is no more (deleted by another window or program, or by an Undo). What he types is told and offered to him, and goes into
      no other row. */
  const gone = (): void => {
    const was = marked()?.from;
    if (last && was && !rows().includes(was.row)) drafts.gone(last, (isLast ? wrote : "") + field.value);
    else takes("");
  };
  /** `text`: this was typed over what stands there. */
  const begin = (text: string | null): void => {
    const at = focused();
    if (!at) return gone();
    const line = props.rows().find((row) => row.key === at.row);
    if (line?.isNew) {
      if (at.column === TITLE) {
        const cell = props.adds!.makes(came);
        return cell ? write(cell, text, false) : takes("");
      }
      if (awaits || props.adds!.makes(came)) awaits = true; // what stands in the field is written once its cell is there
      else takes("");
      return draw();
    }
    const cell = cellAt(at);
    const isBehind = isLast && text !== null;
    select(at);
    if (!cell) return void (takes(""), tell(cell));
    if (cell.field === "Title") return write(cell, text, isBehind);
    if (picks(cell, at, text)) return takes("");
    const stands = drafts.newer(cell) ?? cell.text;
    const draft = drafts.open(cell, isBehind ? null : text);
    props.writes([cell]);
    props.opens(at.row);
    setOpen(cell);
    if (isBehind) takes(draft.text + text), drafts.write(cell, field.value);
    else if (text === null) takes(draft.text);
    begins(field, isBehind || text === null ? draft.text : stands);
  };
  const write = (cell: Cell, text: string | null, isBehind: boolean): void => {
    takes("");
    if (cell.block === null) return tell(null);
    props.writes([cell]);
    props.opens(focused()!.row);
    setOpen(cell);
    column = frame.window.cell(words, (name) => (inBox ?? key)(name));
    words.hidden = false;
    column.showCell(cell.pageName, cell.page, cell.block, { isWords: true, isMeant: true });
    if (isBehind) column.presses([text!]);
    else if (text !== null) column.replaces(text);
  };
  /** `how`: null: the change is dropped. */
  const shut = (how: "written" | null, way: Way | null = null): void => {
    const cell = open();
    const at = focused();
    const to = at && way ? beyond(at, way) : at; // as the rows stand, before anything moves
    const isBlank = at?.row === NEW && !(column ? words.textContent : field.value)?.trim() && !props.rows().find((row) => row.key === NEW)?.says.some((word) => word);
    let later: readonly WaitingKey[] = [];
    wrote = cell && !column && how ? field.value : "";
    if (cell && column) {
      const its = column;
      column = null;
      if (way) later = its.waiting(); // else they are offered back as it closes
      setOpen(null);
      if (document.hasFocus() && words.contains(document.activeElement)) field.focus({ preventScroll: true });
      its.close();
      props.opens(null);
    } else if (cell) {
      setOpen(null);
      if (how) drafts.leave(cell);
      else drafts.drop(cell);
      takes("");
      props.opens(null);
    }
    const goes = to ?? (at && way && orNew(at, way, isBlank));
    if (goes) select(goes);
    isLast = way !== null && at !== null && goes === at;
    last ??= cell; // its row may have gone with that
    if (way) plays(later);
  };
  /** In the field stand the letters for the last of these places. */
  const waits = (one: WaitingKey): void => {
    if (typeof one === "string") takes(field.value + one);
    else if (one instanceof KeyboardEvent && isLetter(one)) takes(field.value + one.key);
    else behind.push(field.value, one), takes("");
  };
  /** Keys that were pressed before this cell had the focus. */
  const plays = (keys: readonly WaitingKey[]): void => {
    for (const one of keys) {
      if (awaits) waits(one);
      else if (column) column.presses([one]);
      else if (typeof one !== "string" && !(one instanceof KeyboardEvent)) wordsOf([one]) && paste(wordsOf([one])); // only what was pasted can wait here
      else if (typeof one === "string" || isLetter(one)) {
        const letters = typeof one === "string" ? one : one.key;
        const cell = open();
        if (cell) takes(field.value + letters), drafts.write(cell, field.value);
        else takes(letters), begin(letters);
      } else key(nameOf(one));
    }
  };

  const several = (all: readonly { readonly cell: Cell | null; readonly to: string }[]): void => {
    const changed = all.filter(({ cell, to }) => cell === null || to !== (drafts.newer(cell) ?? cell.text));
    const cells = changed.flatMap(({ cell, to }) => (cell ? [{ cell, to }] : []));
    if (cells.length < changed.length) return tell(null);
    if (!cells.length) return;
    props.writes(cells.map(({ cell }) => cell));
    drafts.set(cells);
  };
  const paste = (text: string): void => {
    const now = places();
    if (!now) return;
    const lines = cellsIn(text);
    const isOne = lines.length === 1 && lines[0]!.length === 1;
    const [high, wide] = [isOne ? now.bottom - now.top + 1 : lines.length, isOne ? now.right - now.left + 1 : Math.max(...lines.map((line) => line.length))];
    const its = props.rows().slice(now.top, now.top + high);
    if (isOne && its[0]?.isNew) return begin(lines[0]![0]!);
    if (its.length < high || its.some((row) => row.isNew) || now.left + wide > columns().length) return drafts.tell(say("cell.tooMany"));
    several(its.flatMap((row, i) => Array.from({ length: isOne ? wide : lines[i]!.length }, (_, j) => ({ cell: row.cells[now.left + j] ?? null, to: isOne ? lines[0]![0]! : lines[i]![j]! }))));
  };
  const copy = (e: ClipboardEvent): void => {
    const now = places();
    if (open() || !now) return;
    e.preventDefault();
    const words = ({ cells, says }: CellRow): readonly string[] => cells.map((cell, at) => (cell ? drafts.newer(cell) ?? cell.text : says[at]!)).slice(now.left, now.right + 1);
    const lines = props.rows().slice(now.top, now.bottom + 1).map(words);
    const table = document.createElement("table");
    for (const line of lines) {
      const row = table.insertRow();
      for (const one of line) row.insertCell().textContent = one;
    }
    e.clipboardData?.setData("text/plain", lines.map((line) => line.map(asCell).join("\t")).join("\n"));
    e.clipboardData?.setData("text/html", table.outerHTML);
  };
  const clear = (): void => several(cells().map((cell) => ({ cell, to: "" })));

  // --- keys

  const ways = (): Readonly<Record<string, Way>> => ({ up: "up", down: "down", left: isMirrored() ? "right" : "left", right: isMirrored() ? "left" : "right" });
  /** False: it is the field's, or the window's. */
  const key = (name: string): boolean => {
    if (open()) {
      if (name === "tab") shut("written", "right");
      else if (name === "shift+tab") shut("written", "left");
      else if (name === "enter") shut("written", "down");
      else if (name === "escape") shut(null);
      else return false;
      return true;
    }
    if (name === "mod+z" || name === "mod+shift+z" || name === "mod+y") {
      const isBack = name === "mod+z";
      const page = props.rows().find((row) => row.key === focused()?.row)?.cells.find((cell) => cell)?.page ?? null;
      if (frame.device.undoes_here && page === null) drafts.tell(say(isBack ? "command.noPageToUndo" : "command.noPageToRedo"));
      else {
        const which = { page: frame.device.undoes_here ? page : null, step: null };
        drafts.ask({ OfCore: isBack ? { Undo: which } : { Redo: which } });
      }
      return true;
    }
    if (awaits && name === "escape") return takes(""), (behind = []), (awaits = false), draw(), true;
    if (awaits) return false; // the letters stand in the field, and are put right there
    const at = focused();
    const way = ways()[name.replace("shift+", "")];
    if (!at && marked() && name === "escape") return takes(""), setMarked(null), frame.focus(), true;
    if (!at) return false;
    if (way && name.startsWith("shift+")) select(at, next(marked()!.to, way));
    else if (way) select(next(at, way));
    else if (name === "tab") select(beyond(at, "right") ?? orNew(at, "right", at.row === NEW));
    else if (name === "shift+tab") select(tabbed(at, -1));
    else if (name === "enter" || name === "f2") begin(null);
    else if (name === "delete" || name === "backspace") clear();
    else if (name === "escape") {
      const cell = cellAt(at);
      if (cell && drafts.of(cell)?.is === "refused") drafts.drop(cell);
      else setMarked(null), frame.focus();
    } else return false;
    return true;
  };

  /** The cell under the mouse. */
  const under = (target: EventTarget | null): At | null => {
    const its = target instanceof Element ? target.closest<HTMLElement>("td") : null;
    const line = its?.closest<HTMLElement>("tr[data-row]");
    const row = line && props.rows()[Number(line.dataset["row"])];
    const column = its && columns()[(its as HTMLTableCellElement).cellIndex];
    return row && column ? { row: row.key, column } : null;
  };
  const press = (e: MouseEvent): void => {
    if (e.button !== 0 || (e.target as Element).closest("button, a")) return;
    const at = under(e.target);
    if (!at) return;
    e.preventDefault();
    if (awaits) return; // a moment, and what he typed has its cell
    if (open()) shut("written");
    const was = focused();
    if (!was) takes("");
    if (e.shiftKey && was) select(was, at);
    else select(at);
    field.focus({ preventScroll: true });
    if (!e.shiftKey && (e.detail > 1 || matchMedia("(pointer: coarse)").matches)) begin(null);
  };
  const drag = (e: MouseEvent): void => {
    const [at, from] = [e.buttons === 1 && !open() ? under(e.target) : null, focused()];
    if (at && from && document.activeElement === field && (at.row !== marked()!.to.row || at.column !== marked()!.to.column)) select(from, at);
  };

  const isOfWords = (): boolean => props.columns()[columns().indexOf(focused()?.column ?? "")] === "Title";
  const leaves = (to: EventTarget | null): void => {
    if (inBox) return;
    if (!document.hasFocus() || layers().length || (to instanceof Node && all.contains(to))) return;
    if (awaits) return; // it goes on when its cell is there
    shut("written");
    if (!focused()) takes("");
    setMarked(null);
    props.adds?.hides();
    // what he presses must not move away under it: a row may go now
    if (isDown) for (const type of ["pointerup", "pointercancel"]) window.addEventListener(type, () => setTimeout(left), { once: true, signal: ends.signal });
    else left();
  };
  const left = (): void => {
    if (marked() === null) props.left(); // else he has come back by what he pressed
  };
  let isDown = false;
  const ends = new AbortController();
  /** The answer knows the new row. */
  const came = (): void => {
    if (!awaits) return;
    const keys = [...behind, field.value].filter((one) => one !== "");
    [awaits, behind] = [false, []];
    takes("");
    const at = focused();
    if (at?.row !== NEW || !cellAt(at)) return homeless(keys);
    if (typeof keys[0] === "string") plays(keys);
    else begin(null), plays(keys);
    if (!all.contains(document.activeElement)) leaves(null);
  };
  /** They are offered to him. */
  const homeless = (keys: readonly WaitingKey[]): void => {
    const words = keys.filter((one) => typeof one === "string").join(" ");
    if (words) drafts.homeless(words);
  };

  /** A cell that he writes in goes along with its column, and so does what is marked. */
  onCleanup(
    drafts.onRenamed((renamed) => {
      const cell = open();
      if (cell) setOpen(inNew(cell, renamed));
      const [old, name] = [keyOf({ Property: renamed.old }), keyOf({ Property: renamed.new })];
      const isMarked = (line: string): string => (line === old ? name : line);
      setMarked((now) => now && { rows: now.rows, from: { ...now.from, column: isMarked(now.from.column) }, to: { ...now.to, column: isMarked(now.to.column) }, columns: now.columns.split("\n").map(isMarked).join("\n") });
    }),
  );
  onMount(() => {
    const table = props.table();
    for (const type of ["pointerdown", "pointerup", "pointercancel"]) window.addEventListener(type, () => (isDown = type === "pointerdown"), { capture: true, signal: ends.signal });
    table.addEventListener("mousedown", press);
    table.addEventListener("mousemove", drag);
    const sized = new ResizeObserver(draw);
    sized.observe(table);
    onCleanup(() => {
      sized.disconnect();
      if (awaits) homeless(behind);
      if (column) inBox = goesOn(words, say("cell.field"), column);
      ends.abort();
      props.left();
    });
  });
  createEffect(on([marked, open, props.rows, props.columns], () => queueMicrotask(() => all.isConnected && draw())));

  return (
    <div class="cells" ref={all}>
      <div class="marked" ref={range} hidden />
      <TextField
        ref={field}
        spellcheck={false}
        label={say("cell.field")}
        gone={() => {
          const cell = open();
          return cell && { ...drafts.ownerOf(cell), stands: () => standsIn(frame.core, cell.page, cell.block) };
        }}
        onKeyDown={(e) => {
          if (awaits && /^(shift\+)?(tab|up|down|left|right)$|^(enter|f2|delete)$/.test(nameOf(e))) return e.preventDefault(), e.stopPropagation(), waits(e);
          if (key(nameOf(e))) e.preventDefault(), e.stopPropagation();
        }}
        onInput={(e) => {
          const cell = open();
          if (cell) drafts.write(cell, field.value);
          else if (e.isComposing && isOfWords()) draw(); // it goes there as a whole
          else begin(field.value);
        }}
        onCompositionEnd={() => !open() && field.value && begin(field.value)}
        onCopy={copy}
        onCut={(e) => (copy(e), open() || clear())}
        onPaste={(e) => {
          if (open()) return;
          e.preventDefault();
          paste(e.clipboardData?.getData("text/plain") ?? "");
        }}
        onFocus={enters}
        onBlur={(e) => leaves(e.relatedTarget)}
      />
      <div class="words" ref={words} hidden onFocusOut={(e) => leaves(e.relatedTarget)} />
    </div>
  );
}
