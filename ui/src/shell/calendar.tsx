// The small calendar in which a block gets its date (chapter 06). A day is one move: a click, or Enter on the marked one.
// Escape changes nothing; a click beside it keeps what was chosen.
import { createMemo, createSignal, For, type JSX, onMount, Show } from "solid-js";
import type { Core, CountedFrom, DateKind, Day, NewDate, Repeat, Unit, When } from "../channel";
import { type Aim, begins, type Column, nameKey, pageName } from "../surface";
import { asciiDigits, isMirrored, say, sayNumber } from "../speech";
import { isoOf, isSameDay, monthOf, plusDays, plusMonths, readTime, said, saidTime, today, weekdayHeader, weekOf } from "./days";
import { answerTo } from "./leading";
import { type Box, boxOf, IconButton, open, openChoices, TextField } from "./parts";
import "./calendar.css";

let core: Core | undefined;
/** Whom calendars ask which days have notes. */
export const daysFrom = (all: Core): void => void (core = all);

let first = 6;
/** By the graph's settings: 0 for Monday to 6 for Sunday. */
export const firstWeekday = (weekday: number): void => void (first = weekday);

/** From a key or a menu. False: there is no block. */
export function openCalendarFor(column: Column, aim: Aim, which: DateKind): false | Promise<boolean> {
  return aim.on?.blocks.length ? openCalendar(column, aim, which, column.aims.boxOf(aim)) : false;
}

/**
 * One can turn from scheduled to deadline and back in it; what was chosen by then goes along. For several blocks only the day
 * is chosen: each keeps its own time and repetition.
 */
export function openCalendar(column: Column, aim: Aim, which: DateKind, at: Box | null): false | Promise<boolean> {
  const { on } = aim;
  if (!on?.blocks.length) return false;
  const { page, section, blocks } = on;
  const here = column.aims.dayOf(aim);
  const [now, setNow] = createSignal(which);
  const kind = (chosen: When | null): Kind => {
    const old = blocks.map((block) => column.inRow.dateOf({ section, block }, now()));
    const other = now() === "Scheduled" ? "Deadline" : "Scheduled";
    const turn = { words: say(`date.turnTo.${other}`), key: other[0]!, does: () => void setNow(other) };
    const start = chosen ?? old[0] ?? null;
    const differ = !chosen && old.some((date) => (date && isoOf(date.day)) !== (old[0] && isoOf(old[0].day)));
    return { title: say(`date.${now()}`), start: differ ? null : start, here, differ, isDate: blocks.length === 1, isThere: old.some((date) => date !== null), turn };
  };
  const to = (when: When | null): NewDate => (when === null ? "Off" : blocks.length === 1 ? { When: when } : { Day: when.day });
  return openDays(at, kind, (when) => column.act({ what: () => ({ SetDate: { page, blocks: [...blocks], which: now(), to: to(when) } }) }, aim));
}

/** A link to the day that is chosen goes where the cursor was when it was opened. */
export function openDayToLink(column: Column, aim: Aim): false | Promise<boolean> {
  const spot = aim.on?.at?.spot;
  if (!spot) return false;
  return openDays(column.aims.boxOf(aim), () => aDay(say("date.link"), column.aims.dayOf(aim)), (when) => when !== null && column.act({ what: () => ({ LinkToDay: { spot, day: when.day } }) }, aim));
}

/** For a cell of a table, which says `now`: the day; a time and a repetition stay. */
export function openDayOf(at: Box, which: DateKind, now: string, sets: (to: NewDate) => void): Promise<boolean> {
  const [, year, month, day] = (/^(\d{4})-(\d\d)-(\d\d)/.exec(now) ?? []).map(Number);
  const start = year && month && day ? { year, month, day } : null;
  return openDays(at, () => ({ ...aDay(say(`date.${which}`), start), isThere: now !== "" }), (when) => {
    sets(when === null ? "Off" : { Day: when.day });
    return true;
  });
}

/** To choose the day to go to. */
export function openDayToGoTo(from: Day | null, goes: (day: Day) => void): Promise<boolean> {
  return openDays(null, () => aDay(say("date.goTo"), from), (when) => {
    if (when) goes(when.day);
    return when !== null;
  });
}

/** Nothing but a day is chosen. */
const aDay = (title: string, day: Day | null): Kind => ({ title, start: day && { day, time: null, repeat: null }, differ: false, isDate: false, isThere: false, turn: null });

interface Kind {
  readonly title: string;
  readonly start: When | null;
  /** Without that: the day in whose journal one is. */
  readonly here?: Day | null;
  /** The blocks have different days, so none is marked at first. */
  readonly differ: boolean;
  /** With a time and a repetition. */
  readonly isDate: boolean;
  /** One can take it off. */
  readonly isThere: boolean;
  /** To another kind of date, by a button or this letter. */
  readonly turn: { readonly words: string; readonly key: string; readonly does: () => void } | null;
}

/** Answers when it is closed: what `takes` says, or false if nothing was chosen. */
function openDays(at: Box | null, kind: (chosen: When | null) => Kind, takes: (when: When | null) => boolean): Promise<boolean> {
  /** What he has chosen until now; undefined: nothing yet. */
  let chosen: When | null | undefined;
  return new Promise((answer) => {
    const close = open({
      kind: "small",
      label: say("date.calendar"),
      ...(at ? { at } : {}),
      view: () => (
        <Show when={kind(chosen ?? null)} keyed>
          {(now) => <Calendar {...now} chooses={(when) => void (chosen = when)} done={() => close()} />}
        </Show>
      ),
      closed: (by) => answer(by !== "escape" && chosen !== undefined && takes(chosen)),
    });
  });
}

function Calendar(props: Kind & { readonly chooses: (when: When | null) => void; readonly done: () => void }): JSX.Element {
  const { start: old } = props;
  const [marked, setMarked] = createSignal<Day>(old?.day ?? props.here ?? today());
  const [isMarked, setIsMarked] = createSignal(!props.differ);
  /** The month on the screen; the marked day may be in another one. */
  const [month, setMonth] = createSignal<Day>(marked(), { equals: (a, b) => a.year === b.year && a.month === b.month });
  const [time, setTime] = createSignal(old?.time ? saidTime(old.time) : "");
  const weeks = createMemo(() => monthOf(month(), first));
  /** The day that has the focus: the marked one, or the first of a month in which it is not to be seen. */
  const inFocus = (): Day => (weeks().some((week) => week.some((d) => isSameDay(d, marked()))) ? marked() : { ...month(), day: 1 });
  let table!: HTMLTableElement;

  // a day is read by this name whatever the graph calls its days
  const asked = core && answerTo(core, () => ({ asks: { Named: { names: weeks().flat().map((day) => pageName(isoOf(day))) } }, most: 42 }));
  const names = createMemo(() => {
    const rows = asked?.()?.rows;
    return new Map(rows && "Names" in rows ? rows.Names.map((n) => [nameKey(n.name), n]) : []);
  });
  /** Has the day notes of its own, or do only others link to it? */
  const standing = (day: Day): "noted" | "mentioned" | null => {
    const name = names().get(nameKey(pageName(isoOf(day))));
    if (!name) return null;
    if (name.page !== null && !name.is_empty) return "noted";
    return name.links ? "mentioned" : null;
  };
  const inWords = (day: Day): string | undefined => {
    const now = standing(day);
    return now === null ? undefined : say(now === "noted" ? "date.hasNotes" : "date.mentioned");
  };


  const [repeat, setRepeat] = createSignal<Repeat | null>(old?.repeat ?? null);

  const trouble = (): string | undefined => {
    const read = readTime(time());
    if (read === undefined) return say("date.noTime");
    return read === null && repeat()?.unit === "Hour" ? say("date.hoursNeedTime") : undefined;
  };
  /** While the time is none that can stand, the old one does. */
  const choose = (): void => {
    setIsMarked(true);
    const at = (trouble() === undefined ? readTime(time()) : old?.time) ?? null;
    props.chooses({ day: marked(), time: at, repeat: at || repeat()?.unit !== "Hour" ? repeat() : null });
  };
  const repeats = (now: Repeat | null): void => {
    setRepeat(now);
    choose();
  };
  const finish = (): void => {
    if (trouble() !== undefined) return void table.parentElement!.querySelector("input")!.focus();
    choose();
    props.done();
  };
  const pick = (day: Day): void => {
    setMarked(day);
    choose();
    finish();
  };
  const focusMarked = (): void => table.querySelector<HTMLElement>("[tabindex='0']")?.focus({ preventScroll: true });
  const go = (day: Day): void => {
    if (day.year < 1 || day.year > 9999) return;
    setMarked(day);
    setMonth(day);
    choose();
    focusMarked();
  };
  const key = (e: KeyboardEvent): void => {
    const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
    if (props.turn && plain && begins(e.key, props.turn.key)) {
      e.preventDefault();
      return props.turn.does();
    }
    if (plain && begins(e.key, TODAY_KEY)) {
      e.preventDefault();
      return go(today());
    }
    const day = inFocus();
    const start = weekOf(day, first);
    const to: Record<string, () => Day> = {
      ArrowLeft: () => plusDays(day, isMirrored() ? 1 : -1),
      ArrowRight: () => plusDays(day, isMirrored() ? -1 : 1),
      ArrowUp: () => plusDays(day, -7),
      ArrowDown: () => plusDays(day, 7),
      Home: () => start,
      End: () => plusDays(start, 6),
      PageUp: () => plusMonths(day, e.shiftKey ? -12 : -1),
      PageDown: () => plusMonths(day, e.shiftKey ? 12 : 1),
    };
    const move = to[e.key];
    if (!move || e.ctrlKey || e.metaKey || e.altKey) return;
    e.preventDefault();
    go(move());
  };
  onMount(focusMarked);

  return (
    <div class="calendar">
      <header>
        <h2 aria-live="polite">
          {say("text.labelled", { label: props.title, value: said(month(), { month: "long", year: "numeric" }) })}
        </h2>
        <IconButton of="back" words={say("date.previous")} does={() => void setMonth((m) => plusMonths({ ...m, day: 1 }, -1))} />
        <IconButton of="forward" words={say("date.next")} does={() => void setMonth((m) => plusMonths({ ...m, day: 1 }, 1))} />
      </header>
      <table ref={table} onKeyDown={key}>
        <thead>
          <tr>
            <For each={monthOf(today(), first)[0]}>{(day) => <th abbr={said(day, { weekday: "long" })}>{weekdayHeader(day)}</th>}</For>
          </tr>
        </thead>
        <tbody>
          <For each={weeks()}>
            {(week) => (
              <tr>
                <For each={week}>
                  {(day) => (
                    <td>
                      <button
                        type="button"
                        tabindex={isSameDay(day, inFocus()) ? 0 : -1}
                        classList={{ other: day.month !== month().month, today: isSameDay(day, today()), noted: standing(day) === "noted", mentioned: standing(day) === "mentioned" }}
                        aria-pressed={isMarked() && isSameDay(day, marked())}
                        aria-current={isSameDay(day, today()) ? "date" : undefined}
                        aria-label={said(day, { dateStyle: "full" }) + (inWords(day) ? `, ${inWords(day)}` : "")}
                        title={inWords(day)}
                        onClick={() => pick(day)}
                      >
                        {sayNumber(day.day)}
                      </button>
                    </td>
                  )}
                </For>
              </tr>
            )}
          </For>
        </tbody>
      </table>
      <Show when={props.isDate}>
        <label class="below">
          {say("date.time")}
          <TextField label={say("date.time")}
            type="text"
            autocomplete="off"
            value={time()}
            placeholder={say("date.timeHint")}
            aria-invalid={trouble() !== undefined}
            title={trouble()}
            onInput={(e) => {
              setTime(e.currentTarget.value);
              choose();
            }}
            onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), finish())}
          />
        </label>
        <Repetition repeat={repeat()} hasTime={!!readTime(time())} becomes={repeats} />
        <Show when={trouble()}>{(why) => <p class="none">{why()}</p>}</Show>
      </Show>
      <div class="ways">
        <button type="button" class="now" aria-keyshortcuts={TODAY_KEY} onClick={() => go(today())}>
          {say("date.today")} <kbd>{TODAY_KEY.toUpperCase()}</kbd>
        </button>
        <Show when={props.turn}>
          {(turn) => (
            <button type="button" class="turn" aria-keyshortcuts={turn().key} onClick={() => turn().does()}>
              {turn().words} <kbd>{turn().key.toUpperCase()}</kbd>
            </button>
          )}
        </Show>
      </div>
      <div class="buttons">
        {props.isThere && (
          <button
            type="button"
            onClick={() => {
              props.chooses(null);
              props.done();
            }}
          >
            {say("date.none")}
          </button>
        )}
        <button type="button" class="yes" onClick={finish}>
          {say("date.set")}
        </button>
      </div>
    </div>
  );
}

/** To mark today, from wherever one has got to. */
const TODAY_KEY = "t";
const UNITS: readonly Unit[] = ["Hour", "Day", "Week", "Month", "Year"];
const FROM: readonly CountedFrom[] = ["Planned", "NextToCome", "Finished"];

function Repetition(props: { readonly repeat: Repeat | null; readonly hasTime: boolean; readonly becomes: (repeat: Repeat | null) => void }): JSX.Element {
  const units = (): void => {
    const other = (unit: Unit): Repeat => ({ from: "Planned", every: 1, ...props.repeat, unit });
    const units = UNITS.filter((u) => u !== "Hour" || props.hasTime).map((u) => ({ words: say(`date.unit.${u}`), on: props.repeat?.unit === u, is: u }));
    void openChoices<Unit | null>(boxOf(unit), say("date.repeat"), [{ words: say("date.never"), on: !props.repeat, is: null }, ...units]).then((unit) => unit !== undefined && props.becomes(unit && other(unit)));
  };
  const froms = (repeat: Repeat): void =>
    void openChoices(
      boxOf(from),
      say("date.countedFrom"),
      FROM.map((f) => ({ words: say(`date.from.${f}`), on: repeat.from === f, is: f })),
    ).then((from) => from && props.becomes({ ...repeat, from }));
  const every = (repeat: Repeat, text: string): void => {
    const n = Number(asciiDigits(text));
    if (Number.isInteger(n) && n > 0 && n < 1000) props.becomes({ ...repeat, every: n });
  };
  let unit!: HTMLButtonElement;
  let from!: HTMLButtonElement;
  return (
    <div class="below">
      {say("date.repeat")}
      <Show when={props.repeat !== null}>
        <TextField
          type="text"
          inputmode="numeric"
          class="every"
          label={say("date.every")}
          value={props.repeat!.every}
          onInput={(e) => every(props.repeat!, e.currentTarget.value)}
          onBlur={(e) => props.repeat && (e.currentTarget.value = String(props.repeat.every))}
        />
      </Show>
      <button ref={unit} type="button" class="chosen" aria-haspopup="menu" onClick={units}>
        {props.repeat ? say(`date.unit.${props.repeat.unit}`) : say("date.never")}
      </button>
      <Show when={props.repeat !== null}>
        <button ref={from} type="button" class="chosen" aria-haspopup="menu" onClick={() => froms(props.repeat!)}>
          {say(`date.from.${props.repeat!.from}`)}
        </button>
      </Show>
    </div>
  );
}
