// A box to type in with a list under it, in a small window at the top: the list of all commands, a page by its name, search.
import { batch, createMemo, createSignal, For, type JSX, onCleanup, onMount, Show } from "solid-js";
import type { Answer, Asking, Core, Question } from "../../channel";
import { say, sayList } from "../../speech";
import { isLetter, said, wordsOf } from "../../surface";
import { TextField } from "./field";
import { open } from "./layers";
import { lineOf, List, type Part } from "./list";
import type { Box } from "./place";
import "./picker.css";

export interface Picking<T> {
  /** What the box is for, for who hears it read; stands in it while it is empty. */
  readonly hint: string;
  /** What it stands at, as small as a menu; without it, in the middle. */
  readonly at?: Box;
  /** What stands in it to begin with. */
  readonly typed?: string;
  /** He has just typed that himself, and goes on behind it; else what he types takes its place. */
  readonly goesOn?: boolean;
  /** What is offered for what was typed, and for the core's answers, if it `asks`. It may read signals: the list follows them. */
  readonly entries: (typed: string, answers: readonly (Answer | null | undefined)[]) => readonly T[];
  readonly asks?: Asks;
  /** Among what is looked: one of these ways is chosen always. */
  readonly among?: Among;
  /** What makes a line the same one: the mark stays on it when lines come or go above, and it is drawn anew only if it says something else. */
  readonly same?: (entry: T) => string;
  readonly draw: (entry: T) => JSX.Element;
  /** To which part of the list a line belongs. */
  readonly part?: (entry: T) => Part;
  /** `by` tells how: with which keys held, by which button. The box is closed already, unless `stays` says otherwise. */
  readonly pick: (entry: T, by: MouseEvent | KeyboardEvent, more: (question: number) => void, typed: string) => void;
  /** These were pressed after an Enter that had to wait for its answer: they are for what it led to. */
  readonly after?: (keys: readonly KeyboardEvent[]) => void;
  /** The box was closed while they waited so: what they would have written. */
  readonly homeless?: (words: string) => void;
  /** The menu of this line, for the other button; the box is closed then, as what one does there is done behind it. */
  readonly menu?: (entry: T, by: MouseEvent) => void;
  readonly stays?: true | ((by: MouseEvent | KeyboardEvent, entry: T) => boolean);
  /** What stands there instead of an empty list. */
  readonly none: (typed: string) => string;
  /** It is closed, whether something was picked or not; after `pick`, if so. */
  readonly closed?: () => void;
  /** What can be typed here, as long as it helps. */
  readonly foot?: (typed: string) => string | null;
  /** What keys do here, for who wonders: each and its word. */
  readonly keys?: readonly (readonly [string, string])[];
}

export interface Among {
  /** What the choice is about, for who hears it read. */
  readonly words: string;
  /** Each in a word, and what it is in full. */
  readonly ways: readonly { readonly sign: string; readonly words: string }[];
  readonly chosen: () => number;
  readonly choose: (way: number) => void;
}

/**
 * The core is asked at each letter. Until the answers it needs have come, the lines stand as they were: a letter is drawn
 * once, for each time the list is painted costs as much as the answer (chapter 20).
 */
export interface Asks {
  readonly core: Pick<Core, "ask">;
  readonly questions: (typed: string) => readonly { readonly asks: Question; readonly most: number }[];
  /** An Enter that comes too early waits for so many of them, the first ones. */
  readonly needs: number;
}

/** So long, in ms, one is not told that it is still looked for: that line would come and go with each letter. */
const LOOKS = 200;

/** Do these say the same, part by part? */
function isAlike<T>(a: T, b: T): boolean {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || !a || !b) return false;
  const parts = Object.keys(a) as (keyof T)[];
  return parts.length === Object.keys(b).length && parts.every((part) => part in b && isAlike(a[part], b[part]));
}

/** An answer, and which asking it was for. Undefined: none has come yet. */
interface Come {
  readonly to: number;
  readonly answer: Answer | null | undefined;
}

let count = 0;

export function openPicker<T>(what: Picking<T>): () => void {
  const close = open({ kind: "small", givesWay: true, ...(what.at ? { at: what.at } : {}), label: () => what.hint, view: () => <Picker what={what} close={() => close()} />, closed: () => queueMicrotask(() => what.closed?.()) });
  return close;
}

function Picker<T>(props: { readonly what: Picking<T>; readonly close: () => void }): JSX.Element {
  const id = `picker-${++count}`;
  const { what } = props;
  const [typed, setTyped] = createSignal(what.typed ?? "");
  /** The line the user has marked himself; before that it is the first. */
  const [moved, setMoved] = createSignal<{ readonly at: number; readonly same: string | undefined }>({ at: 0, same: undefined });
  const [come, setCome] = createSignal<readonly Come[]>([]);
  const lines = (): readonly T[] => what.entries(typed(), come().map((c) => c.answer));
  let asking = 0;
  const isThere = ({ to, answer }: Come): boolean => to === asking && answer !== undefined;
  const isNeeded = (_: Come, i: number): boolean => i < (what.asks?.needs ?? 0);
  /** Each answer brings all lines anew; those that say what they said stay the same ones, so that they are not drawn again. */
  const withThoseBefore = (now: readonly T[], before: readonly T[]): readonly T[] => {
    if (!what.same) return now;
    const there = new Map(before.map((entry) => [what.same!(entry), entry]));
    return now.map((entry) => {
      const old = there.get(what.same!(entry));
      return old !== undefined && isAlike(old, entry) ? old : entry;
    });
  };
  const entries = createMemo<readonly T[]>((before) => (come().filter(isNeeded).every(isThere) ? withThoseBefore(lines(), before) : before), []);
  const isLooking = (): boolean => come().some((c) => !isThere(c) || (c.answer && c.answer.whole !== "Yes"));
  const hasFailed = (): boolean => come().some((c) => c.answer === null);
  const notRead = (): readonly string[] => [...new Set(come().flatMap((c) => c.answer?.not_read.map((page) => said(page.name)) ?? []))];
  const [isLong, setLong] = createSignal(false);
  let long = 0;
  let asked: readonly Asking[] = [];
  let most: number[] = [];
  /** The questions asked last. */
  let last: string | undefined;
  /** Enter was pressed before the answers it needs had come; and what was pressed since. */
  let entered: KeyboardEvent | null = null;
  let since: KeyboardEvent[] = [];
  let isClosed = false;
  const ask = (): void => {
    if (!what.asks) return;
    end();
    const to = ++asking;
    const { core, questions } = what.asks;
    const all = questions(typed());
    most = all.map((q) => q.most);
    last = JSON.stringify(all);
    setCome((before) => all.map((_, i) => before[i] ?? { to, answer: undefined }));
    asked = all.map((question, i) =>
      core.ask(question.asks, question.most, (answer) => {
        setCome((before) => before.map((c, n) => (n === i ? { to, answer } : c)));
        if (!isLooking()) looksNoMore();
        if (!entered || !isReady()) return;
        const [by, keys] = [entered, since];
        [entered, since] = [null, []];
        enter(by);
        if (!isClosed) return void keys.forEach(again);
        end();
        what.after?.(keys);
      }),
    );
    if (!isLooking()) looksNoMore();
    else if (!long) long = window.setTimeout(setLong, LOOKS, true);
  };
  const end = (): void => {
    for (const a of asked) a.end();
  };
  const looksNoMore = (): void => {
    clearTimeout(long);
    long = 0;
    setLong(false);
  };
  let input!: HTMLInputElement;
  onMount(() => {
    if (what.typed && !what.goesOn) input.select();
    ask();
  });
  onCleanup(() => {
    isClosed = true;
    clearTimeout(long);
    const words = wordsOf(since);
    if (words) what.homeless?.(words);
    // where the box stays, what was chosen counts, also if one closes it at once
    if (!entered || what.stays !== true) end();
  });
  const more = (question: number): void => asked[question]?.most((most[question] = most[question]! * 5));
  const isReady = (): boolean => come().filter(isNeeded).every((c) => isThere(c) && c.answer?.whole !== "StillLooking");
  const enter = (e: KeyboardEvent): void => {
    const entry = isClosed ? lines()[0] : entries()[marked()];
    if (!moved().same && !isReady()) entered = e;
    else if (entry !== undefined) pick(entry, e);
  };
  const marked = createMemo((): number => {
    const { at, same } = moved();
    const now = same === undefined ? -1 : entries().findIndex((entry) => what.same!(entry) === same);
    return now >= 0 ? now : Math.min(at, entries().length - 1);
  });
  const mark = (at: number): void => {
    const entry = entries()[at];
    setMoved({ at, same: entry === undefined ? undefined : what.same?.(entry) });
  };
  const pick = (entry: T, by: MouseEvent | KeyboardEvent): void => {
    const stays = what.stays === true || what.stays?.(by, entry);
    if (!stays) props.close();
    what.pick(entry, by, more, typed());
    // what was picked may change the question itself
    if (stays && !isClosed && JSON.stringify(what.asks?.questions(typed())) !== last) ask();
  };
  const menu = (entry: T, by: MouseEvent): void => {
    if (!what.menu) return;
    props.close();
    what.menu(entry, by);
  };
  const type = (text: string): void =>
    batch(() => {
      setTyped(text);
      setMoved({ at: 0, same: undefined });
      ask();
    });
  const lookAmong = (way: number): void => {
    what.among!.choose(way);
    type(typed());
    input.focus();
  };
  const again = (e: KeyboardEvent): void => (isLetter(e) ? type(typed() + e.key) : key(e));
  const key = (e: KeyboardEvent): void => {
    if (entered) {
      e.preventDefault();
      since.push(e);
      return;
    }
    const length = entries().length;
    if (e.key === "ArrowDown") mark(length && (marked() + 1) % length);
    else if (e.key === "ArrowUp") mark(length && (marked() + length - 1) % length);
    else if (e.key === "PageDown") mark(Math.min(marked() + 10, length - 1));
    else if (e.key === "PageUp") mark(Math.max(marked() - 10, 0));
    else if (e.key === "Enter") enter(e);
    else return;
    e.preventDefault();
  };
  return (
    <div class="picker">
      <TextField
        ref={input}
        type="text"
        autofocus
        autocomplete="off"
        spellcheck={false}
        placeholder={what.hint}
        value={typed()}
        role="combobox"
        label={what.hint}
        aria-expanded="true"
        aria-controls={id}
        aria-activedescendant={entries().length ? lineOf(id, marked()) : undefined}
        onInput={(e) => type(e.currentTarget.value)}
        onKeyDown={key}
      />
      <Show when={entries().length} fallback={<Show when={!isLooking() && !hasFailed()}><p class="none">{what.none(typed())}</p></Show>}>
        <List id={id} label={what.hint} entries={entries()} marked={marked()} mark={mark} pick={pick} menu={menu} {...(what.part ? { part: what.part } : {})}>
          {what.draw}
        </List>
      </Show>
      <Show when={hasFailed()}>
        <p class="none">
          {say("list.failed")} <button onClick={() => { ask(); input.focus(); }}>{say("list.again")}</button>
        </p>
      </Show>
      <Show when={isLong()}>
        <p class="none">{say("list.looking")}</p>
      </Show>
      <Show when={notRead().length}>
        <p class="none">{say("list.notRead", { pages: sayList(notRead()) })}</p>
      </Show>
      <Show when={what.foot?.(typed())}>{(foot) => <p class="foot">{foot()}</p>}</Show>
      <Show when={what.among}>
        {(among) => (
          <footer>
            <For each={what.keys}>
              {([key, words]) => (
                <span>
                  <kbd>{key}</kbd> {words}
                </span>
              )}
            </For>
            <div class="among" role="radiogroup" aria-label={among().words}>
              <For each={among().ways}>
                {({ sign, words }, way) => (
                  <button role="radio" aria-checked={among().chosen() === way()} aria-label={words} title={words} onClick={() => lookAmong(way())}>
                    {sign}
                  </button>
                )}
              </For>
            </div>
          </footer>
        )}
      </Show>
    </div>
  );
}
