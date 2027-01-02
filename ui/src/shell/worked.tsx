// How long a task has taken (chapter 06): behind its first line, and the single spans in a small window, where a wrong time is
// put right. What is written there is written in the file at once, and one Undo takes it back.
import { createEffect, createRoot, createSignal, For, type JSX, onCleanup, onMount } from "solid-js";
import type { Moment, Span, Worked } from "../channel";
import { asciiDigits, say } from "../speech";
import { type Aim, type Column, now } from "../surface";
import { isoOf, plusDays, readTime } from "./days";
import { open, TextField } from "./parts";
import "./worked.css";

const two = (n: number): string => String(n).padStart(2, "0");
/** In seconds, by the browser's counting, in which no day is longer than another. */
const counted = ({ day, hour, minute, second }: Moment): number => {
  const date = new Date(Date.UTC(2000, day.month - 1, day.day, hour, minute, second));
  return date.setUTCFullYear(day.year, day.month - 1, day.day) / 1000;
};
/** One that was left open doesn't count: nobody knows how long it was. */
const lasted = ({ from, to, runs }: Worked): number => Math.max(0, counted(to ?? (runs ? now() : from)) - counted(from));

/** `45 min`, `3 h`, `26 h 5 min` */
function inWords(seconds: number): string {
  const [hours, minutes] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60];
  return [...(hours ? [say("worked.hours", { n: hours })] : []), ...(minutes || !hours ? [say("worked.minutes", { n: minutes })] : [])].join(" ");
}
const inAll = (spans: readonly Worked[]): string => inWords(spans.reduce((sum, span) => sum + lasted(span), 0));

/** How often it is counted anew, in ms, while the task runs. */
const ANEW = 10_000;
function counting(tell: () => void): () => void {
  const timer = setInterval(tell, ANEW);
  return () => clearInterval(timer);
}

export function drawWorked(spans: readonly Worked[], box: HTMLElement, isHigh: (pixels: number) => void): () => void {
  const words = document.createElement("span");
  const runs = spans.some((s) => s.runs);
  words.className = runs ? "worked runs" : "worked";
  const tell = (): void => {
    words.title = say(runs ? "worked.runs" : "worked.spans");
    words.textContent = inAll(spans);
  };
  const stop = createRoot((end) => {
    createEffect(tell);
    return end;
  });
  box.append(words);
  const seen = new ResizeObserver(() => words.offsetHeight && isHigh(words.offsetHeight));
  seen.observe(words);
  const end = runs ? counting(tell) : (): void => {};
  return () => (stop(), end(), seen.disconnect());
}

/** `2026-07-07 14:30:05` */
const written = ({ day, hour, minute, second }: Moment): string => `${isoOf(day)} ${two(hour)}:${two(minute)}:${two(second)}`;

/** null: that is no time. */
function read(text: string): Moment | null {
  const found = /^(\d{4})-(\d{1,2})-(\d{1,2})\s+(.+)$/.exec(asciiDigits(text).trim());
  if (!found) return null;
  const [year, month, day] = [Number(found[1]), Number(found[2]), Number(found[3])];
  const [, minutes, seconds] = /^(\d{1,2}:\d{2}):(\d{2})$/.exec(found[4]!) ?? [];
  const [time, second] = [readTime(minutes ?? found[4]!), Number(seconds ?? 0)];
  const isDay = month >= 1 && month <= 12 && day >= 1 && isoOf(plusDays({ year, month, day }, 0)) === isoOf({ year, month, day });
  return isDay && time && second < 60 ? { day: { year, month, day }, ...time, second } : null;
}

/** False: there is no block, or none that has been worked on. */
export function openWorked(column: Column, { instead, ...aim }: Aim): boolean {
  const { on } = aim;
  const block = on?.blocks[0];
  if (!on || block === undefined || on.blocks.length !== 1) return false;
  const { page } = on;
  const first = column.inRow.spansOf({ section: on.section, block });
  if (!first.length) return false;
  const at = column.aims.boxOf(aim);
  if (instead) column.act({ what: () => ({ Erase: { letters: instead } }) }, aim); // it shows something, so the command has done its work
  const corrects: Corrects = (before, old, to) => void column.act({ what: () => ({ Correct: { page, block, old: span(old), before, new: span(to) } }) }, aim);
  open({ kind: "small", label: say("worked.title"), ...(at ? { at } : {}), view: () => <Spans first={first} corrects={corrects} /> });
  return true;
}

/** `before`: so many of those above it say the same. */
type Corrects = (before: number, old: Worked, to: Worked) => void;
const span = ({ from, to }: Worked): Span => ({ from, to });
const isSame = (a: Worked, b: Worked): boolean => counted(a.from) === counted(b.from) && (a.to && counted(a.to)) === (b.to && counted(b.to));

function Spans(props: { readonly first: readonly Worked[]; readonly corrects: Corrects }): JSX.Element {
  const [spans, setSpans] = createSignal(props.first);
  const [anew, setAnew] = createSignal(0);
  onCleanup(counting(() => setAnew((n) => n + 1)));
  const all = (): string => (anew(), inAll(spans()));
  const becomes = (i: number, to: Worked): void => {
    const old = spans()[i]!;
    props.corrects(spans().slice(0, i).filter((other) => isSame(other, old)).length, old, to);
    setSpans((old) => old.map((span, n) => (n === i ? to : span)));
  };
  return (
    <div class="spans">
      <h2>
        {say("text.labelled", { label: say("worked.title"), value: all() })}
      </h2>
      <For each={spans()}>
        {(span, i) => (
          <div>
            <Time label={say("worked.from")} is={span.from} fits={(from) => !span.to || counted(from) <= counted(span.to)} becomes={(from) => becomes(i(), { ...span, from })} first={i() === 0} />
            {!span.runs ? <Time label={say("worked.to")} is={span.to} fits={(to) => counted(span.from) <= counted(to)} becomes={(to) => becomes(i(), { ...span, to })} first={false} /> : <span class="still">{say("worked.still")}</span>}
            <span class="lasted">{(anew(), inWords(lasted(span)))}</span>
          </div>
        )}
      </For>
    </div>
  );
}

/** One end of a span, null: nobody has written it; what is no time, or would end it before it begins, is not taken, and that is seen. */
function Time(props: { readonly label: string; readonly is: Moment | null; readonly fits: (to: Moment) => boolean; readonly becomes: (to: Moment) => void; readonly first: boolean }): JSX.Element {
  const [text, setText] = createSignal(props.is ? written(props.is) : "");
  let input!: HTMLInputElement;
  const good = (): Moment | null => [read(text())].find((m) => m && props.fits(m)) ?? null;
  onMount(() => props.first && input.focus());
  const take = (): void => {
    const to = good();
    if (to && !(props.is && written(to) === written(props.is))) props.becomes(to);
  };
  return (
    <TextField
      ref={input}
      type="text"
      autocomplete="off"
      label={props.label}
      value={text()}
      aria-invalid={!good()}
      title={good() ? props.label : say(text().trim() ? "worked.noTime" : "worked.noEnd")}
      onInput={(e) => setText(e.currentTarget.value)}
      onChange={take}
    />
  );
}
