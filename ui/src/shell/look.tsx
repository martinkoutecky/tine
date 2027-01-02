// What the user says of how the answer of a query looks (chapter 08): each small window ends in one change of its block, one step
// to undo.
import { type Accessor, createSignal, For, type JSX, Show as When } from "solid-js";
import type { Arranged, AskedQuery, Core, Field, LookChange, PagesBy, PropertyName, Search, SortBy, Total, TotalOf } from "../channel";
import { asciiDigits, inEnglish, type Key, say } from "../speech";
import { fits, propertyName, said } from "../surface";
import type { Frame } from "./frame";
import { boxOf, Buttons, IconButton, openChoices, openDialog, openPicker, submission, TextField } from "./parts";
import "./query-look.css";

/** A query on the screen, for the commands on it. */
export interface ShownQuery {
  readonly build?: () => void;
  readonly core: Core;
  /** Null: it was not run, or isn't answered yet. */
  readonly arranged: Accessor<Arranged | null>;
  /** The results stand there as blocks to write in, not in a table. */
  readonly showsBlocks: () => boolean;
  /** Pages are found, not blocks. */
  readonly ofPages: () => boolean;
  readonly change: (change: LookChange) => true | Promise<boolean>;
  readonly drawAgain: () => void;
  /** So many levels of each result are open; until Tine is closed. */
  readonly openLevels: (levels: number | "all") => void;
  readonly copy: () => Promise<void>;
  /** Nothing can be said of how it looks: no block of the user's has it. */
  readonly isRead?: boolean;
  /** The exact query as currently asked (for export). */
  readonly asked: () => AskedQuery;
  /** It stands in a search tab, which has the choice of pages above it. */
  readonly isSearch: boolean;
  /** It is what stands under a block, which is no query that somebody has written (09). */
  readonly isUnder: boolean;
  /** What it asks, and how it looks, to be asked elsewhere too. */
  readonly search: () => Search;
}

export const OWN = ["Title", "State", "Priority", "Scheduled", "Deadline", "Due", "Tags", "Page"] as const;
/** Pages have only these, and properties. */
const OF_PAGES: readonly Field[] = ["Page", "Tags"];
const TOTALS = ["Sum", "Average", "Median", "Min", "Max", "Range", "Stddev", "Earliest", "Latest", "Filled", "Empty", "Unique", "Checked", "Unchecked"] as const satisfies readonly Total[];
/** So many names of properties are offered. */
const MOST = 200;

export const isSameField = (a: Field, b: Field): boolean => JSON.stringify(a) === JSON.stringify(b);

export function nameOfField(field: Field): string {
  if (typeof field === "string") return say(`field.${field}`);
  return said("Property" in field ? field.Property : field.Formula);
}

/** Whoever sorts by this wants to see the last of them first: A is the highest priority. */
export const downFirst = (field: Field): boolean => field === "Priority";
export function wayOf({ field, descending }: SortBy): string {
  if (field === "Priority") return say(descending ? "look.highestFirst" : "look.lowestFirst");
  return say(descending ? "look.descending" : "look.ascending");
}

const property = (name: PropertyName): Field => ({ Property: name });

/** One of the fields that there are, or a property by its name, also one that nothing has yet. */
function pickField(query: ShownQuery, hint: string, picked: (field: Field | null) => void, more: { readonly without?: readonly Field[]; readonly none?: string } = {}): void {
  type Line = { readonly field: Field | null; readonly words: string };
  const line = (field: Field): Line => ({ field, words: nameOfField(field) });
  const isFree = ({ field }: Line): boolean => field === null || !more.without?.some((one) => isSameField(one, field));
  openPicker<Line>({
    hint,
    asks: { core: query.core, needs: 1, questions: (typed) => [{ asks: { Properties: { typed } }, most: MOST }] },
    entries: (typed, [answer]) => {
      const fitsField = (one: Line): boolean => fits(one.words, typed) || (typeof one.field === "string" && fits(inEnglish(`field.${one.field}`), typed));
      const formulas = query.asked().looks.expressions.flatMap(({ name }): Field[] => name === null ? [] : [{ Formula: name }]);
      const own = [...(query.ofPages() ? OF_PAGES : OWN), ...formulas].map(line).filter(fitsField);
      const used = answer && "Used" in answer.rows ? answer.rows.Used.map((one) => line(property(propertyName(one.words)))) : [];
      const typedOne = line(property(propertyName(typed)));
      const isNew = typed.trim() !== "" && ![...own, ...used].some((one) => isSameField(one.field!, typedOne.field!));
      const none = more.none !== undefined && fits(more.none, typed) ? [{ field: null, words: more.none }] : [];
      return [...none, ...own, ...used, ...(isNew ? [typedOne] : [])].filter(isFree);
    },
    same: ({ field }) => JSON.stringify(field),
    draw: ({ words }) => <span>{words}</span>,
    pick: ({ field }) => picked(field),
    none: () => say("look.noField"),
  });
}

/** One that there is not yet among these. */
export const chooseField = (query: ShownQuery, hint: string, picked: (field: Field) => void, without: readonly Field[]): void => pickField(query, hint, (field) => field && picked(field), { without });

/** Some of something in an order that he makes. */
interface Row<T> {
  readonly of: T;
  readonly words: string;
  /** What else can be said of it, and what he then has. */
  readonly how?: { readonly words: string; readonly others: readonly { readonly words: string; readonly of: T }[] };
}

function openRows<T>(what: {
  readonly title: string;
  readonly yes: string;
  readonly none: string;
  readonly begin: readonly T[];
  readonly row: (of: T) => Row<T>;
  /** Asks which one more. */
  readonly add: (now: readonly T[], add: (one: T) => void) => void;
  readonly gives: (all: readonly T[]) => true | Promise<boolean>;
  /** Beside "Add". */
  readonly more?: (now: Accessor<readonly T[]>, add: (one: T) => void, submit: ReturnType<typeof submission>) => JSX.Element;
}): void {
  openDialog(what.title, (close) => {
    const [all, setAll] = createSignal(what.begin);
    const add = (one: T): void => void setAll([...all(), one]);
    const put = (at: number, ...these: readonly T[]): void => void setAll([...all().slice(0, at), ...these, ...all().slice(at + 1)]);
    const swap = (at: number, by: 1 | -1): void => {
      const now = [...all()];
      [now[at], now[at + by]] = [now[at + by]!, now[at]!];
      setAll(now);
    };
    const choose = (at: number, how: NonNullable<Row<T>["how"]>, e: MouseEvent & { currentTarget: Element }): void => {
      if (how.others.length === 1) return put(at, how.others[0]!.of);
      void openChoices(boxOf(e.currentTarget), how.words, how.others.map((other) => ({ words: other.words, on: other.words === how.words, is: other.of }))).then((of) => of !== undefined && put(at, of));
    };
    return (
      <>
        <ol class="chosen-rows">
          <For each={all()} fallback={<li class="none">{what.none}</li>}>
            {(one, at) => {
              const { words, how } = what.row(one);
              return (
                <li>
                  <span class="name">{words}</span>
                  <When when={how}>
                    {(how) => (
                      <button type="button" class="how" onClick={(e) => choose(at(), how(), e)}>
                        {how().words}
                      </button>
                    )}
                  </When>
                  <IconButton of="up" words={say("look.up")} not={at() === 0} does={() => swap(at(), -1)} />
                  <IconButton of="down" words={say("look.down")} not={at() === all().length - 1} does={() => swap(at(), 1)} />
                  <IconButton of="close" words={say("look.remove")} does={() => put(at())} />
                </li>
              );
            }}
          </For>
        </ol>
        <p class="more-rows">
          <button type="button" class="quiet" onClick={() => what.add(all(), add)}>
            {say("look.add")}
          </button>
          <When when={all().length > 1}>
            <button type="button" class="quiet" onClick={() => setAll([])}>
              {say("look.removeAll")}
            </button>
          </When>
          {what.more?.(all, add, submission(close))}
        </p>
        <Buttons
          yes={what.yes}
          close={close}
          does={() => what.gives(all())}
        />
      </>
    );
  });
}

export function chooseOrder(_: Frame, query: ShownQuery): boolean {
  const now = query.arranged();
  if (!now) return false;
  openRows<SortBy>({
    title: say("look.sort"),
    yes: say("look.sortYes"),
    none: say("look.sortNone"),
    begin: now.order,
    row: (by) => {
      const other = { ...by, descending: !by.descending };
      return { of: by, words: nameOfField(by.field), how: { words: wayOf(by), others: [{ words: wayOf(other), of: other }] } };
    },
    add: (all, add) => pickField(query, say("look.field"), (field) => field && add({ field, descending: downFirst(field) }), { without: all.map((by) => by.field) }),
    gives: (all) => query.change({ Sort: [...all] }),
  });
  return true;
}

export function chooseColumns(_: Frame, query: ShownQuery): boolean {
  const now = query.arranged();
  if (!now) return false;
  const change = (these: readonly Field[] | null): true | Promise<boolean> => query.change({ Columns: { these: these && [...these], as_logseq: now.plain.view === "Table" } });
  openRows<Field>({
    title: say("look.columns"),
    yes: say("look.columnsYes"),
    none: say("look.columnsNone"),
    begin: now.chosen ?? now.columns,
    row: (field) => ({ of: field, words: nameOfField(field) }),
    add: (all, add) => pickField(query, say("look.field"), (field) => field && add(field), { without: all }),
    gives: change,
    more: (_all, _add, submit) => (
      <When when={now.chosen}>
        <button
          type="button"
          class="quiet"
          onClick={() => submit(() => change(null))}
        >
          {say("look.allColumns")}
        </button>
      </When>
    ),
  });
  return true;
}

export function chooseTotals(_: Frame, query: ShownQuery): boolean {
  const now = query.arranged();
  if (!now) return false;
  openRows<TotalOf>({
    title: say("look.totals"),
    yes: say("look.totalsYes"),
    none: say("look.totalsNone"),
    begin: now.totals.map((total) => total.of),
    row: (of) => {
      if (of === "Count") return { of, words: say("look.count") };
      const [field, how] = of.Field;
      return { of, words: nameOfField(field), how: { words: say(`total.${how}`), others: TOTALS.map((other) => ({ words: say(`total.${other}`), of: { Field: [field, other] } })) } };
    },
    add: (_all, add) => pickField(query, say("look.field"), (field) => field && add({ Field: [field, typeof field === "string" ? "Filled" : "Sum"] })),
    gives: (all) => query.change({ Totals: [...all] }),
    more: (all, add) => (
      <When when={!all().includes("Count")}>
        <button type="button" class="quiet" onClick={() => add("Count")}>
          {say("look.count")}
        </button>
      </When>
    ),
  });
  return true;
}

export function chooseGroup(_: Frame, query: ShownQuery): boolean {
  const now = query.arranged();
  if (!now) return false;
  pickField(query, say("look.group"), (field) => query.change({ Group: field === null ? "Nothing" : { Field: field } }), { none: say("look.noGroups"), without: now.group ? [now.group] : [] });
  return true;
}

const PAGES = [
  [null, "look.onlyBlocks"],
  ["Name", "look.pagesByName"],
  ["Text", "look.pagesByText"],
  ["Either", "look.pagesByEither"],
] as const satisfies readonly (readonly [PagesBy | null, Key])[];

/** Whether pages are found beside the blocks, and which (07). */
export function choosePages(_: Frame, query: ShownQuery): boolean {
  openPicker<(typeof PAGES)[number]>({
    hint: say("look.pages"),
    entries: (typed) => PAGES.filter(([, name]) => fits(say(name), typed) || fits(inEnglish(name), typed)),
    draw: ([, name]) => <span>{say(name)}</span>,
    pick: ([by]) => query.change({ PagesToo: by }),
    none: () => say("search.none"),
  });
  return true;
}

export function chooseSample(_: Frame, query: ShownQuery): boolean {
  const now = query.arranged();
  if (!now) return false;
  openDialog(say("look.sample"), (close) => {
    const [size, setSize] = createSignal(String(now.sample ?? ""));
    const isNumber = (): boolean => /^\s*\d{0,9}\s*$/.test(asciiDigits(size()));
    return (
      <>
        <p>{say("look.sampleText")}</p>
        <TextField type="text" inputmode="numeric" class="wide" autofocus autocomplete="off" label={say("look.sampleSize")} value={size()} onInput={(e) => setSize(e.currentTarget.value)} />
        <Buttons
          yes={say("look.sampleYes")}
          close={close}
          not={!isNumber()}
          does={() => query.change({ Sample: Number(asciiDigits(size())) })}
        />
      </>
    );
  });
  return true;
}
