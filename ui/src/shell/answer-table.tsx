// The answer of a query as a table (chapters 08 and 09): to look at, to write in (`cells.tsx`), to follow its links, and to go to where a result stands. What stands in
// each cell the core has said.
import { reasonFor } from "./computed-error";
import { type Accessor, createMemo, createSignal, For, Index, type JSX, onCleanup, Show as When } from "solid-js";
import type { Answer, Arranged, BlockId, Field, FieldRow, Group, PageId, Piece, PageName as Name, Reason, Totalled } from "../channel";
import { say, sayCount, sayNumber } from "../speech";
import { type CellRow, Cells, NEW } from "./cells";
import { addColumn, type TableQuery } from "./columns";
import type { Cell } from "./drafts";
import { PageName, sectionsOf } from "./entries";
import type { Frame, How } from "./frame";
import { howOf } from "./how";
import { isSameField, nameOfField } from "./look";
import { nameOfBlock } from "./names";
import { type Box, boxOf, Icon, IconButton, pointOf } from "./parts";
import "./answer-table.css";

export function CellOf(props: { readonly frame: Frame; readonly cell: readonly Piece[]; readonly how?: ((e: MouseEvent) => How) | undefined }): JSX.Element {
  return <For each={props.cell}>{(piece) => (piece.wrong ? <span class="problem">⚠ {reasonFor(piece.wrong)}</span> : piece.covered ? <span class="mark Cloze">{piece.words}</span> : piece.page === null ? piece.words : <PageName frame={props.frame} name={piece.page} words={piece.words} how={props.how} />)}</For>;
}

const valueOf = (total: Totalled): string => (total.value === "" ? say("total.none") : total.value) + (total.left_out ? ` (${sayCount("total.leftOut", total.left_out)})` : "");

const wordsOf = (total: Totalled, isUnderIts: boolean): string => {
  if (total.of === "Count") return say("total.count", { n: /^\d+$/.test(total.value) ? sayNumber(Number(total.value)) : total.value });
  const [field, how] = total.of.Field;
  return isUnderIts ? say("text.labelled", { label: say(`total.${how}`), value: valueOf(total) }) : say("total.of", { how: say(`total.${how}`), field: nameOfField(field), value: valueOf(total) });
};

export function TotalsOf(props: { readonly totals: readonly Totalled[]; readonly under?: boolean }): JSX.Element {
  return (
    <span class="totals">
      <For each={props.totals}>{(total) => <span>{wordsOf(total, props.under ?? false)}</span>}</For>
    </span>
  );
}

/** A row of the table: a result, or what stands above those of a group. */
type Line = { readonly key: string; readonly group: Group } | Result;
interface Result {
  /** With its group in it: a block may stand in several. */
  readonly key: string;
  /** Null: nothing is written of it yet. */
  readonly of: FieldRow | null;
  /** The how-manieth. */
  readonly at: number;
  readonly cells: readonly (readonly Piece[])[];
  /** Null: it is a page. */
  readonly written: readonly (Cell | null)[];
  readonly goal: Goal | null;
}
/** The block that a row stands for. */
export interface Goal {
  readonly page: Name;
  readonly on: PageId;
  readonly block: BlockId;
  readonly inside: number;
  readonly ticked: boolean | null;
}

/** The row that is to come. One in which nothing is written yet has no block either: none is left behind by who only looks. */
interface New {
  readonly block: BlockId | null;
  /** The answer may not know of it yet. */
  readonly isAwaited: boolean;
}

function linesOf(answer: Answer | null): readonly Line[] {
  const arranged = answer?.arranged;
  if (!answer || !arranged) return [];
  const goals = sectionsOf(answer).flatMap((s) => s.blocks.map((hit) => ({ page: s.name, on: s.page, block: hit.block, inside: hit.inside.length })));
  const names = "Names" in answer.rows ? answer.rows.Names : [];
  const title = arranged.columns.findIndex((field) => field === "Title");
  /** `within`: a block may stand in several groups. */
  const row = (at: number, within: string): Line => {
    const cells = arranged.cells[at]!;
    const goal = goals[at] ? { ...goals[at], ticked: arranged.ticked[at] ?? null } : null;
    const page = goal?.on ?? names[at]?.page ?? null;
    const pageName = goal?.page ?? names[at]?.name;
    const called = (cells[title] ?? cells[0] ?? []).map((piece) => piece.words).join("");
    const cell = (field: Field, i: number): Cell | null => {
      const is = arranged.written[at]?.[i];
      return is && page !== null && pageName !== undefined ? { page, pageName, block: goal?.block ?? null, field, was: is.was, text: is.text, row: called } : null;
    };
    return { key: `${within}${page ?? names[at]?.name} ${goal?.block ?? ""}`, at, of: page === null ? null : { page, block: goal?.block ?? null }, cells, goal, written: arranged.columns.map(cell) };
  };
  const rows = (from: number, to: number, within: string): readonly Line[] => arranged.cells.slice(from, to).map((_, i) => row(from + i, within));
  if (!arranged.groups.length) return rows(0, arranged.cells.length, "");
  let from = 0;
  return arranged.groups.filter((group) => group.shown).flatMap((group) => [{ key: `group ${group.key}`, group }, ...rows(from, (from += group.shown), `${group.key} `)]);
}

interface Making {
  readonly block: BlockId | null;
  /** Why it could not be made; null: it is. */
  readonly done: Promise<Reason | null>;
}

/** Of two with one key: the row that is to come gets its block, and then there is another. */
const isSameRow = (a: Line, b: Line): boolean => "group" in a || "group" in b || a.of === null || (a.of?.page === b.of?.page && a.of?.block === b.of?.block);
const nameOfRow = (line: Line): string => ("at" in line && line.of ? `${line.of.page} ${line.of.block}` : "");

/** In the order of before (TB3). What is new comes behind that which it follows, and what is gone goes, but for the row of which the
    cell is open. A row that belongs under another group now stands on where it stood, and the heading there as long as it does. */
function heldAs(before: readonly Line[], now: readonly Line[], open: string | null): readonly Line[] {
  const byKey = new Map(now.map((line) => [line.key, line]));
  const here = before.map((line) => {
    const its = byKey.get(line.key);
    return its && isSameRow(line, its) ? its : null;
  });
  const placed = new Set(here);
  /** Those whose place is another one than before, by what they are. */
  const elsewhere = new Map<string, Line[]>();
  for (const line of now) if ("at" in line && line.of && !placed.has(line)) elsewhere.set(nameOfRow(line), [...(elsewhere.get(nameOfRow(line)) ?? []), line]);
  const moved = new Set<Line>();
  const all: Line[] = before.flatMap((line, i): Line[] => {
    if (here[i]) return [here[i]];
    if ("group" in line) return [line];
    const its = elsewhere.get(nameOfRow(line))?.shift();
    if (!its) return line.key === open ? [line] : [];
    moved.add(its);
    return [byKey.has(line.key) ? its : { ...its, key: line.key }]; // the row that is to come has one key all the time
  });
  let after: Line | null = null;
  for (const line of now) {
    if (moved.has(line)) continue;
    if (!placed.has(line)) {
      let at = line.key === NEW ? all.length : after ? all.indexOf(after) + 1 : 0;
      if ("group" in line) while (at < all.length && !("group" in all[at]!)) at++;
      all.splice(at, 0, line);
    }
    after = line;
  }
  return all.filter((line, i) => "at" in line || "at" in (all[i + 1] ?? line)); // a heading of which the only row still stands elsewhere
}

/** The lines of every table of this window, and those from before its last answer. */
const drawn = new Set<{ readonly isSeen: () => boolean; readonly stood: Accessor<{ readonly lines: readonly Line[]; readonly had: readonly Line[] }> }>();
/** One sees this row, or has just seen it go. `null`: a page that is a row. */
export const isInTable = (page: PageId, block: BlockId | null): boolean =>
  [...drawn].some(({ isSeen, stood }) => isSeen() && [...stood().lines, ...stood().had].some((line) => "at" in line && line.of?.page === page && line.of.block === block));

/** The rows that stay while he writes in the table (TB3), kept by who asks. */
export interface Staying {
  /** He writes in these. */
  readonly writes: (rows: readonly FieldRow[]) => void;
  /** The one with the focus. */
  readonly hand: (row: FieldRow | null) => void;
  /** He has left the table. */
  readonly left: () => void;
  /** Another number: what stands there is the answer to another question, in an order of its own. */
  readonly question: Accessor<number>;
}

/** One walks through its rows with the arrows, while the focus is elsewhere. */
interface Walked {
  /** Begins the names of the rows. */
  readonly id: string;
  readonly marked: () => number | null;
  /** How what is pressed is opened. */
  readonly how: (e: MouseEvent) => How;
}

export function AnswerTable(props: { readonly frame: Frame; readonly answer: Accessor<Answer | null>; readonly sort: (by: Field) => void; readonly more?: () => void; readonly walked?: Walked;
  /** One writes in it. */
  readonly stays?: Staying;
  /** Its columns can be changed. */
  readonly query?: TableQuery;
  /** Rows come under this block, which stands on the page of this name; `all`: no row is left out. */
  readonly adds?: { readonly on: readonly [PageId, BlockId]; readonly page: Name; readonly all: () => void } }): JSX.Element {
  const how = props.walked?.how ?? howOf;
  const arranged = (): Arranged => props.answer()!.arranged!;
  /** The row of which the cell is open. */
  const [open, setOpen] = createSignal<string | null>(null);
  const [isIn, setIn] = createSignal(false);
  const [fresh, setFresh] = createSignal<New | null>(null);
  const withNew = (all: readonly Line[]): readonly Line[] => {
    const one = fresh();
    if (!one) return all;
    const at = one.block === null ? -1 : all.findIndex((line) => "at" in line && line.goal?.block === one.block);
    if (at >= 0) return all.map((line, i) => (i === at ? { ...line, key: NEW } : line)); // one row all the time, wherever it goes
    return one.isAwaited ? [...all, { key: NEW, at: -1, of: one.block === null ? null : { page: props.adds!.on[0], block: one.block }, cells: arranged().columns.map(() => []), written: [], goal: null }] : all;
  };
  const stood = createMemo<{ readonly question: number | undefined; readonly lines: readonly Line[]; readonly had: readonly Line[] }>(
    (before) => {
      const [now, question] = [withNew(linesOf(props.answer())), props.stays?.question()];
      return { question, had: before.lines, lines: isIn() && before.question === question ? heldAs(before.lines, now, open()) : now };
    },
    { question: undefined, lines: [], had: [] },
  );
  const mine = { stood, isSeen: () => table.getClientRects().length > 0 }; // a page that lies behind another keeps its tables
  drawn.add(mine);
  onCleanup(() => drawn.delete(mine));
  const lines = (): readonly Line[] => stood().lines;
  const hand = (row: string): void => {
    const line = lines().find((line) => line.key === row);
    setIn(true);
    props.stays?.hand(line && "at" in line ? line.of : null);
  };
  const left = (): void => {
    setIn(false);
    props.stays?.left();
  };
  const rows = createMemo((): readonly CellRow[] => lines().flatMap((line) => ("at" in line ? [{ key: line.key, cells: line.written, says: line.cells.map((cell) => cell.map((piece) => piece.words).join("")), isNew: line.at < 0 }] : [])));
  const places = createMemo(() => new Map(rows().map((row, at) => [row.key, at])));
  const { drafts } = props.frame;
  /** Of the new row, once something is written in it. */
  let making: Making | null = null;
  const begins = (): Making => {
    const { on: [page, block] } = props.adds!;
    let made: BlockId | null = null;
    const done = props.frame.window.wishToHear({ NewBlock: { page, blocks: [block], at: "AsRow" } }, (block) => (made = block));
    setFresh(made === null ? null : { block: made, isAwaited: true });
    if (made !== null) props.stays?.writes([{ page, block: made }]);
    return { block: made, done };
  };
  const adds = props.adds && {
    shows(): void {
      if (props.answer()?.more) props.adds!.all();
      setFresh({ block: null, isAwaited: true });
    },
    hides: () => fresh()?.block === null && setFresh(null),
    makes(came: () => void): Cell | null {
      const { on: [page], page: pageName } = props.adds!;
      // he may come to its next cell before the answer knows it
      if (!making?.block || making.block !== fresh()?.block) making = begins();
      const { block: made, done } = making;
      const settles = (): void => {
        setFresh((now) => (now && now.block === made ? { ...now, isAwaited: false } : now));
        came();
      };
      void done.then((why) => {
        if (why === null) return props.frame.core.answersStand(settles);
        drafts.tell(drafts.why(why));
        settles();
      });
      return made === null ? null : { page, pageName, block: made, field: "Title", was: 0, text: "", row: "" };
    },
  };
  let toNew = (): void => {};
  const menuOfHead = (query: TableQuery, field: Field, at: Box): void => {
    props.frame.menu("field", say("column.menu", { field: nameOfField(field) }), { field: { query, field } }, at);
  };
  const menuOfRow = (line: Result, e: MouseEvent): void => {
    e.preventDefault();
    props.frame.menu("row", say("row.menu"), { row: { goal: line.goal, toNew: adds ? () => toNew() : null } }, pointOf(e));
  };
  let table!: HTMLTableElement;
  /** The columns keep their widths while one writes in one. */
  const [widths, setWidths] = createSignal<readonly number[]>([]);
  const opens = (row: string | null): void => {
    setWidths(row === null ? [] : [...table.querySelectorAll("thead th")].map((th) => th.getBoundingClientRect().width));
    setOpen(row);
  };
  // the same ones stay, with their buttons: a new answer takes neither the focus nor a press
  const columns = createMemo(() => arranged().columns, [], { equals: (a, b) => a.length === b.length && a.every((field, at) => isSameField(field, b[at]!)) });
  const under = (field: Field | null, at: number): readonly Totalled[] =>
    arranged().totals.filter(({ of }) => (of === "Count" ? at === 0 : isSameField(of.Field[0], field!)));
  /** Of a field that is no column. */
  const others = (): readonly Totalled[] => arranged().totals.filter(({ of }) => of !== "Count" && !columns().some((field) => isSameField(field, of.Field[0])));
  const order = (field: Field): "ascending" | "descending" | undefined => {
    const [by] = arranged().order;
    return by && isSameField(by.field, field) ? (by.descending ? "descending" : "ascending") : undefined;
  };
  const cell = (line: Result, field: Field, at: number): JSX.Element => {
    const { goal } = line;
    const its = line.written[at] ?? null;
    if (field !== "Title" || !goal) {
      const draft = its && drafts.of(its);
      const newer = its && (draft?.text ?? drafts.newer(its));
      return (
        <When when={newer !== null} fallback={<CellOf frame={props.frame} cell={line.cells[at] ?? []} how={props.walked?.how} />}>
          {newer}
          <When when={draft?.why}>
            <p class="problem">{draft!.why}</p>
          </When>
        </When>
      );
    }
    const { ticked } = goal;
    const words = (): string => nameOfBlock(line.cells[at]?.map((piece) => piece.words).join("") ?? "");
    return (
      <>
        <When when={ticked !== null}>
          {/* a double click means it once */}
          <button class="tick" classList={{ done: ticked === true }} role="checkbox" aria-checked={ticked!} aria-label={say("reference.tick")} onClick={(e) => e.detail < 2 && props.frame.tick(goal.on, goal.block)}>
            {ticked ? "\u2611" : "\u2610"}
          </button>
        </When>
        <When when={!props.walked}>{words()}</When>
        <button class="goes" title={say("query.show")} aria-label={say("query.show")} onClick={(e) => props.frame.goToBlock(goal.page, goal.block, how(e))} onAuxClick={(e) => e.button === 1 && props.frame.goToBlock(goal.page, goal.block, "tab")}>
          {props.walked ? words() : <Icon of="open" />}
        </button>
        {goal.inside > 0 && <span class="none">{sayCount("query.inside", goal.inside)}</span>}
      </>
    );
  };
  const rowOf = (line: Line): JSX.HTMLAttributes<HTMLTableRowElement> => {
    const { walked } = props;
    if (!walked) return "at" in line ? ({ "data-row": places().get(line.key), ...(line.at < 0 ? {} : { onContextMenu: (e: MouseEvent) => menuOfRow(line, e) }) } as JSX.HTMLAttributes<HTMLTableRowElement>) : {};
    return "at" in line ? { id: `${walked.id}-${line.at}`, "aria-selected": walked.marked() === line.at } : {};
  };
  return (
    <div class="answer-table sideways">
      <When when={!props.walked}>
        <Cells frame={props.frame} rows={rows} columns={columns} atTheEnd={() => props.more?.()} opens={opens} hand={hand} left={left} writes={(cells) => props.stays?.writes(cells)} table={() => table} {...(adds ? { adds: { ...adds, isLast: () => !props.answer()?.more } } : {})} gives={(goes) => (toNew = goes)} />
      </When>
      {/* the other button, or one in the head, opens a menu: the keys stay where he writes, and are there again when that has closed */}
      <table ref={table} onMouseDown={(e) => (e.button === 2 || (e.target as Element).closest("thead")) && e.preventDefault()} style={widths().length ? { "table-layout": "fixed", width: `${widths().reduce((a, b) => a + b, 0)}px` } : {}}>
        <When when={widths().length}>
          <colgroup>
            <For each={widths()}>{(width) => <col style={{ width: `${width}px` }} />}</For>
          </colgroup>
        </When>
        <thead>
          <tr>
            <For each={columns()}>
              {(field) => (
                <th scope="col" aria-sort={order(field)} onContextMenu={(e) => props.query && (e.preventDefault(), e.stopPropagation(), menuOfHead(props.query, field, pointOf(e)))}>
                  <button title={say("query.sortHere", { field: nameOfField(field) })} onClick={() => props.sort(field)}>
                    {nameOfField(field)}
                  </button>
                  <When when={props.query}>{(query) => <IconButton of="down" words={say("column.menu", { field: nameOfField(field) })} does={(e) => menuOfHead(query(), field, boxOf(e.currentTarget))} />}</When>
                </th>
              )}
            </For>
          </tr>
        </thead>
        <tbody>
          <Index each={lines()}>
            {(line) => (
              <tr {...rowOf(line())}>
                {(() => {
                  const now = line();
                  if (!("group" in now)) return <For each={columns()}>{(field, at) => <td dir={/\p{L}/u.test(now.cells[at()]?.map((piece) => piece.words).join("") ?? "") ? "auto" : undefined}>{cell(now, field, at())}</td>}</For>;
                  const { of, results, totals } = now.group;
                  return (
                    <th scope="rowgroup" colspan={columns().length}>
                      {of.length ? <CellOf frame={props.frame} cell={of} /> : say("query.nothing", { field: nameOfField(arranged().group!) })}
                      <span class="none">{say("query.results", { n: results })}</span>
                      <TotalsOf totals={totals.filter((total) => total.of !== "Count")} />
                    </th>
                  );
                })()}
              </tr>
            )}
          </Index>
        </tbody>
        <When when={arranged().totals.length > others().length}>
          <tfoot>
            <tr>
              <For each={columns()}>
                {(field, at) => (
                  <td>
                    <TotalsOf totals={under(field, at())} under />
                  </td>
                )}
              </For>
            </tr>
          </tfoot>
        </When>
      </table>
      <When when={others().length}>
        <TotalsOf totals={others()} />
      </When>
      <When when={adds && props.query}>
        {(query) => (
          <p class="more-rows">
            <button class="quiet" onClick={() => toNew()}>
              + {say("command.row/new")}
            </button>
            <button class="quiet" onClick={() => addColumn(query())}>
              + {say("command.field/new")}
            </button>
          </p>
        )}
      </When>
    </div>
  );
}
