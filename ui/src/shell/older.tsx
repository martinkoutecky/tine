// The texts a page had (chapter 12): one looks at them beside today's, copies a part, puts one back, or empties them. The core says
// which there are, whatever they are kept in, and backs up what stands now before it changes the page.
import { createEffect, createMemo, createSignal, For, type JSX, Show } from "solid-js";
import { copyText, type LinePart, type OldText, type OldTextSeen, type PageId, type PageName, type Compared } from "../channel";
import { formatDate, say, sayCount } from "../speech";
import { said } from "../surface";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { Action, Buttons, openDialog } from "./parts";
import "./older.css";

/** The one that was chosen beside the page as it is now: said anew when the page changes. */
type Answer = { Ok: readonly Compared[] } | { Err: string };
interface All {
  readonly texts: readonly OldTextSeen[];
  readonly failed: string | null;
}
/** What is open, if anything is: an answer for another page comes too late. */
const [of, setOf] = createSignal<PageId | null>(null);
const [all, setAll] = createSignal<All | null>(null);
/** The one in the list, and not its text: the page may have had the same text twice. */
const [chosen, choose] = createSignal<OldTextSeen | null>(null);
const [answer, setAnswer] = createSignal<Answer | null>(null);
const [emptying, setEmptying] = createSignal<((ok: boolean) => void) | null>(null);
/** Nobody has chosen one yet: the one with the words that went is shown, else the newest that isn't today's text. */
let isFirst = false;
const isSame = <T,>(a: T, b: T): boolean => JSON.stringify(a) === JSON.stringify(b);

export function hearOldTexts({ page, texts, failed }: { page: PageId; texts: OldTextSeen[]; failed: string | null }): void {
  if (page === of()) setAll({ texts, failed });
}
export function hearOldText({ page, from, beside }: { page: PageId; from: OldText; beside: Answer }): void {
  if (page === of() && isSame(from, chosen()?.from)) setAnswer(beside);
}
export function hearEmptied(frame: Frame, { failed }: { failed: string | null }, tell: (what: string) => void): void {
  emptying()?.(failed === null);
  setEmptying(null);
  tell(failed === null ? say("older.emptied") : say("older.notEmptied", { why: failed }));
  const page = of();
  if (page !== null) ask(frame, page);
}

/** Long texts, which nobody looks at any more. */
function forgets(): void {
  setOf(null);
  setAll(null);
  choose(null);
  setAnswer(null);
}

function ask(frame: Frame, page: PageId): void {
  forgets();
  setOf(page);
  isFirst = true;
  frame.core.tell({ OldTexts: page });
}

export async function openOlder(frame: Frame, name: PageName, does: Do): Promise<boolean> {
  const standing = await frame.window.standing(name, frame.signal);
  if (!standing) return false;
  const { page, name: title } = standing;
  ask(frame, page);
  frame.core.tell({ LookedBack: page });
  const looks = (one: OldTextSeen): void => {
    choose(one);
    setAnswer(null);
    frame.core.tell({ OldText: [page, one.from] });
  };
  const puts = (from: OldText): Promise<boolean> => frame.window.accept({ OfCore: { Restore: { Page: { page, from } } } });
  const empties = (): void => askToEmpty(frame, page, title, does);
  openDialog(say("older.name", { page: said(title) }), (close) => <Texts looks={looks} puts={puts} empties={() => (close(), empties())} close={close} />, () => {
    forgets();
    frame.core.tell("LooksNoMore");
  });
  return true;
}

/** Emptying has no way back, and doesn't reach everything: the question says so, and leads there. */
function askToEmpty(frame: Frame, page: PageId, title: PageName, does: Do): void {
  const [isAll, setIsAll] = createSignal(false);
  openDialog(say("older.emptyAsk"), (close) => {
    const leads = (how: () => void): (() => void) => () => {
      close();
      how();
    };
    const empties = (): Promise<boolean> => new Promise((answer) => {
      setEmptying(() => answer);
      frame.core.tell({ Empty: isAll() ? null : page });
    });
    return (
      <>
        <p>
          <label>
            <input type="radio" name="which" checked={!isAll()} onChange={() => setIsAll(false)} /> {say("older.ofThis", { page: said(title) })}
          </label>
          <br />
          <label>
            <input type="radio" name="which" checked={isAll()} onChange={() => setIsAll(true)} /> {say("older.ofAll")}
          </label>
        </p>
        <p>{say("older.emptyText")}</p>
        <p>{say(isAll() ? "older.staysAll" : "older.stays")}</p>
        <p class="leads">
          <button type="button" onClick={leads(() => does.choose("graph/backups"))}>
            {say("command.graph/backups")}
          </button>
          <button type="button" onClick={leads(() => does.choose("page/trash"))}>
            {say("command.page/trash")}
          </button>
          <Show when={!isAll() && does.kept.all().length}>
            <button type="button" onClick={leads(() => does.kept.open(true))}>
              {sayCount("kept.count", does.kept.all().length)}
            </button>
          </Show>
        </p>
        <Buttons yes={say("older.emptyYes")} does={empties} close={close} harms />
      </>
    );
  });
}

const DAYS: Intl.DateTimeFormatOptions = { weekday: "long", year: "numeric", month: "long", day: "numeric" };
const SHORT: Intl.DateTimeFormatOptions = { weekday: "short", year: "numeric", month: "short", day: "numeric" };
const TIMES: Intl.DateTimeFormatOptions = { hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23" };
const formatDay = (ms: number): string => formatDate(ms, DAYS);
const formatShort = (ms: number): string => formatDate(ms, SHORT);
const formatTime = (ms: number): string => formatDate(ms, TIMES);
const sameLocalDay = (a: number, b: number): boolean => {
  const [da, db] = [new Date(a), new Date(b)];
  return da.getFullYear() === db.getFullYear() && da.getMonth() === db.getMonth() && da.getDate() === db.getDate();
};
/** So many are listed at first, and so many more each time one asks. */
const MANY = 200;
/** While one types, a save follows the other: those that come so soon, and all of so long, stand as one until that is opened. In milliseconds. */
const [SOON, LONG] = [60_000, 600_000];

/** The newest of a row of saves, and those before it. */
interface Saves {
  readonly newest: OldTextSeen;
  readonly before: OldTextSeen[];
}
const timeOf = (line: OldTextSeen | Saves): number => ("newest" in line ? line.newest : line).at;
function inRows(texts: readonly OldTextSeen[]): Saves[] {
  const all: Saves[] = [];
  const isSave = (one: OldTextSeen): boolean => one.ours && "Version" in one.from;
  for (const [i, one] of texts.entries()) {
    const [row, last] = [all.at(-1), texts[i - 1]];
    const follows = row && last && isSave(one) && isSave(last) && last.at - one.at <= SOON && row.newest.at - one.at <= LONG && sameLocalDay(row.newest.at, one.at);
    if (follows) row.before.push(one);
    else all.push({ newest: one, before: [] });
  }
  return all;
}

interface OfTexts {
  readonly looks: (one: OldTextSeen) => void;
  readonly puts: (from: OldText) => Promise<boolean>;
  readonly empties: () => void;
  readonly close: () => void;
}

function Texts(props: OfTexts): JSX.Element {
  const [most, setMost] = createSignal(MANY);
  const list = (): readonly OldTextSeen[] => all()?.texts ?? [];
  const [opened, open] = createSignal<ReadonlySet<Saves>>(new Set());
  const rows = createMemo(() => inRows(list()));
  const isShut = (row: Saves): boolean => row.before.length > 1 && !opened().has(row);
  /** The buttons of the list: a text, or those of a row that is shut. */
  const shown = createMemo(() => rows().flatMap((row): (OldTextSeen | Saves)[] => [row.newest, ...(isShut(row) ? [row] : row.before)]));
  const beside = (): readonly Compared[] | null => {
    const it = answer();
    return it && "Ok" in it ? it.Ok : null;
  };
  const isNow = (): boolean => beside()?.every((stretch) => "Same" in stretch) ?? false;
  createEffect(() => {
    if (!isFirst || !list().length) return;
    if (chosen() === null) {
      const most = Math.max(...list().map((one) => one.had));
      const first = list().find((one) => one.had === most)!;
      const row = rows().find(({ before }) => before.includes(first));
      if (row) open(new Set([row]));
      setMost(Math.max(MANY, shown().indexOf(first) + 1));
      return props.looks(first);
    }
    if (answer() === null) return;
    isFirst = false;
    const behind = shown().slice(shown().indexOf(chosen()!) + 1);
    const next = behind.find((line) => "from" in line);
    if (isNow() && next) props.looks(next);
  });

  const words = (): string => {
    const it = all();
    if (emptying()) return say("older.emptying");
    if (!it) return say("older.looking");
    // of what Tine wrote on a page the oldest goes first, so behind that nothing of it is missing
    const versions = it.texts.filter((one) => "Version" in one.from);
    const oldest = versions.filter((one) => one.ours).at(-1) ?? versions.at(-1);
    if (oldest) return say("older.since", { day: formatDay(oldest.at) });
    return it.texts.length ? say("older.onlyBackups") : it.failed === null ? say("older.none") : "";
  };
  const failed = (): string | null => {
    const why = all()?.failed ?? null;
    return why === null ? null : say(list().length ? "older.notAll" : "older.failed", { why });
  };
  const why = (): string | null => {
    const it = answer();
    return it && "Err" in it ? say("older.failed", { why: it.Err }) : null;
  };
  const looks = (one: OldTextSeen): void => {
    isFirst = false;
    props.looks(one);
  };
  /** The list is one stop of the Tab key; these keys go through it, and what is a text is shown at once. */
  const key = (e: KeyboardEvent & { readonly currentTarget: HTMLElement }): void => {
    const all = (): HTMLElement[] => [...e.currentTarget.querySelectorAll("button")];
    const texts = (): HTMLElement[] => all().filter((button) => button.ariaPressed !== null);
    const at = all().findIndex((button) => button === document.activeElement);
    if (e.key === "End") setMost(Math.max(most(), shown().length));
    const to = { ArrowDown: all()[at + 1], ArrowUp: all()[at - 1], Home: texts()[0], End: texts().at(-1) }[e.key];
    if (!to) return;
    e.preventDefault();
    to.focus();
    if (to.ariaPressed !== null) to.click();
  };
  /** The first of those that come out has the focus: the button is gone. */
  const opens = (row: Saves, button: HTMLElement): void => {
    const line = button.closest("li")!;
    const before = line.previousElementSibling;
    open(new Set([...opened(), row]));
    before?.nextElementSibling?.querySelector<HTMLElement>("button")?.focus();
  };
  const puts = (): Promise<boolean> => props.puts(chosen()!.from);
  const isStop = (one: OldTextSeen, at: number): boolean => (chosen() === null ? at === 0 : one === chosen());
  return (
    <div class="of-older">
      <p aria-live="polite">{words()}</p>
      <Show when={failed()}>{(words) => <p role="alert">{words()}</p>}</Show>
      <Show when={list().length}>
        <div class="older-beside">
          <ul class="older" onKeyDown={key}>
            <For each={shown().slice(0, most())}>
              {(one, at) => "newest" in one ? (
                <li>
                  <button type="button" class="saves" tabindex={-1} onClick={(e) => opens(one, e.currentTarget)}>
                    {sayCount("older.saves", one.before.length)}
                  </button>
                </li>
              ) : (
                <>
                  <Show when={at() === 0 || !sameLocalDay(one.at, timeOf(shown()[at() - 1]!))}>
                    <li class="day">{formatShort(one.at)}</li>
                  </Show>
                  <li>
                    <button type="button" tabindex={isStop(one, at()) ? 0 : -1} aria-pressed={one === chosen()} onClick={() => looks(one)}>
                      <span>
                        {formatTime(one.at)}
                        <Show when={"Version" in one.from && !one.ours}>
                          <small>{say("older.theirs")}</small>
                        </Show>
                      </span>
                      <small>{"Backup" in one.from ? say("older.inBackup") : one.changed ? say("older.changed", { came: one.changed[0], went: one.changed[1] }) : say("older.first")}</small>
                    </button>
                  </li>
                </>
              )}
            </For>
            <Show when={shown().length > most()}>
              <li>
                <button type="button" onClick={() => setMost(most() + MANY)}>
                  {say("older.more")}
                </button>
              </li>
            </Show>
          </ul>
          <div class="older-text">
            <Show when={why()}>{(words) => <p role="alert">{words()}</p>}</Show>
            <Show when={isNow()}>
              <p>{say("older.isNow")}</p>
            </Show>
            <Show when={beside()} keyed>
              {(all) => <Beside all={all} />}
            </Show>
          </div>
        </div>
      </Show>
      <p class="note">{say("older.about")}</p>
      <div class="buttons">
        <button type="button" class="aside" disabled={!!emptying()} onClick={() => props.empties()}>
          {say("older.empty")}
        </button>
        <button type="button" autofocus onClick={() => props.close()}>
          {say("older.close")}
        </button>
        <Action type="button" class="yes" disabled={beside() === null || isNow()} does={puts} accepted={props.close}>
          {say("older.restore")}
        </Action>
      </div>
    </div>
  );
}

/** So many lines round a change are shown of those that are the same. */
const ROUND = 3;
type Line = readonly LinePart[];

/** Each text is a column of its own also for who selects in it: so what is copied is of one of them alone. */
function Beside(props: { readonly all: readonly Compared[] }): JSX.Element {
  const whole = (lines: readonly string[]): Line[] => lines.map((text) => [{ text, other: false }]);
  const all = props.all.map((of) => {
    if ("Other" in of) return { isSame: false, ...of.Other };
    const lines = whole(of.Same);
    return { isSame: true, then: lines, now: lines };
  });
  type Both = (typeof all)[number];
  const [opened, open] = createSignal<ReadonlySet<Both>>(new Set());
  const [copied, setCopied] = createSignal<Both | null>(null);
  /** What of a stretch is shown, and in which row of the table it begins. */
  const parts = createMemo(() => {
    let row = 2;
    return all.flatMap((of, i) => {
      const length = Math.max(of.then.length, of.now.length);
      const [before, behind] = [i === 0 ? 0 : ROUND, i === all.length - 1 ? 0 : ROUND];
      const isShut = of.isSame && all.length > 1 && length > before + behind + 1 && !opened().has(of);
      const begins = row;
      row += isShut ? before + 1 + behind : length;
      if (!isShut) return [{ of, from: 0, to: length, row: begins, hidden: 0 }];
      return [
        { of, from: 0, to: before, row: begins, hidden: length - before - behind },
        { of, from: length - behind, to: length, row: begins + before + 1, hidden: 0 },
      ];
    });
  });
  const column = (which: "then" | "now"): JSX.Element => (
    <div classList={{ then: which === "then", now: which === "now" }}>
      <h3 style={{ "grid-row": 1 }}>{say(`older.${which}`)}</h3>
      <For each={parts()}>
        {({ of, from, to, row }) => (
          <For each={of[which].slice(from, to)}>
            {(line, at) => (
              <div class="line" classList={{ other: !of.isSame }} style={{ "grid-row": row + at() }}>
                <For each={line}>{(part) => (part.other ? <mark>{part.text}</mark> : part.text)}</For>
                <Show when={!line.some((part) => part.text)}>
                  <br />
                </Show>
              </div>
            )}
          </For>
        )}
      </For>
    </div>
  );
  const copy = (of: Both): Promise<boolean> => copyText(of.then.map((line) => line.map((part) => part.text).join("")).join("\n"));
  return (
    <div class="compared" tabindex="0" role="group" aria-label={say("older.beside")}>
      {column("then")}
      <div class="between">
        <For each={parts()}>
          {({ of, to, row, hidden }) => (
            <>
              <Show when={hidden}>
                <button type="button" class="same" style={{ "grid-row": row + to }} onClick={() => open(new Set([...opened(), of]))}>
                  {sayCount("older.same", hidden)}
                </button>
              </Show>
              <Show when={!of.isSame && of.then.length}>
                <Action type="button" class="copy" style={{ "grid-row": row }} title={say("older.copyText")} does={() => copy(of)} accepted={() => setCopied(of)}>
                  {say(copied() === of ? "older.copied" : "older.copy")}
                </Action>
              </Show>
            </>
          )}
        </For>
      </div>
      {column("now")}
    </div>
  );
}
