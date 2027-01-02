// A search that is kept (chapter 07): what was in the search box, in a tab that stays, to refine it and to work through what it
// finds. It writes nothing into the notes until it is given a name; then a page holds it as a query.
import { batch, createEffect, createMemo, createSignal, createUniqueId, For, type JSX, on, onMount, Show as When } from "solid-js";
import type { About, Half, LookChange, PageName, PagesBy, Refined, Search, SearchFor } from "../../channel";
import { type Key, say } from "../../speech";
import { looksWith, pageName, said, searchFor, searchText } from "../../surface";
import { type Found, found, FoundView, type Goal, howFrom, openGoal } from "../found";
import type { Frame } from "../frame";
import type { Pressed } from "../how";
import { readable } from "../keys";
import { once } from "../leading";
import { Action, Buttons, checkedAction, openDialog, TextField } from "../parts";
import { isSameReason } from "../queries";
import type { On, View } from "./view";
import "../rows.css";
import "../choices.css";
import "./search.css";

/** Behind so many pages the blocks are still in sight. */
const SHORT = 10;
const NOTHING: Refined = { all: "", any: "", phrase: "", none: "" };

/** For these words, as the search box looks for them: pages by their names, blocks by their text; or blocks alone. */
export const forWords = (all: string, pages = true): Search => {
  const none = { view: null, sort: null, group: null, largest_first: null, sample: null, columns: null, fields: null, totals: null, ways: null, by_page: null };
  return { asks: { Words: { ...NOTHING, all } }, looks: { expressions: [], declared: [], blocks: none, pages: none, logseq: none, pages_too: pages ? "Name" : null }, here: null };
};

const searchIn = (about: About | null): Search | null => (about && "Search" in about ? about.Search : null);

function nameOf(asks: SearchFor): string {
  if ("Query" in asks) return asks.Query.text.trim();
  const { all, any, phrase, none } = asks.Words;
  return [all, any, phrase && `"${phrase}"`, none && `-${none}`].filter((words) => words.trim()).join(" ");
}

export const search: View = {
  title: (about) => {
    const now = searchIn(about);
    const words = now && nameOf(now.asks);
    return words ? say("seek.title", { words }) : say("view.search");
  },
  draw: (on) => <KeptSearch {...on} />,
};

/** No query is that, neither ours nor Logseq's: he has begun anew. */
const ARE_WORDS = /^[\p{L}\p{N}\s]*$/u;
const FIELDS = ["any", "phrase", "none"] as const satisfies readonly (keyof Refined)[];
const PAGES = [
  ["Name", "seek.byName"],
  ["Text", "seek.byText"],
  ["Either", "seek.byEither"],
  [null, "seek.noPages"],
] as const satisfies readonly (readonly [PagesBy | null, Key])[];

function KeptSearch(props: On): JSX.Element {
  const { frame } = props;
  const id = createUniqueId();
  const left = new URLSearchParams(props.kept ?? "");
  const [now, setNow] = createSignal<Search>(searchIn(props.about) ?? forWords(""));
  const change = (next: Partial<Search>): void => {
    setNow({ ...now(), ...next });
    props.isAbout({ Search: now() });
  };
  // a page of which it speaks may get another name
  createEffect(on(() => searchIn(props.about), (about) => about && JSON.stringify(about) !== JSON.stringify(now()) && setNow(about), { defer: true }));

  const words = (): Refined | null => {
    const { asks } = now();
    return "Words" in asks ? asks.Words : null;
  };
  const [isOpen, setOpen] = createSignal(left.has("open") || FIELDS.some((field) => words()?.[field].trim()));

  // --- what is found

  const look = (how: LookChange, ofPages: boolean): void => change({ looks: looksWith(now().looks, ofPages, how) });
  const half = (of: Half | null): Found => found(frame, now, of, Number(left.get(`most ${of}`)), look);
  const isApart = createMemo(() => now().looks.pages_too !== null);
  const all = createMemo((): readonly Found[] => (isApart() ? [half("Pages"), half("Blocks")] : [half(null)]));
  /** What is wrong with the query is said once, not for the pages and again for the blocks. */
  const seen = (): readonly Found[] => all().filter((of) => of === all()[0] || !isSameReason(all()[0]!.notRun(), of.notRun()));
  const asksNothing = (): boolean => !nameOf(now().asks);

  // --- walking through it

  /** What he has marked. `key`: null as long as only its place is known, from when this was left. */
  const [own, setOwn] = createSignal<{ readonly key: string | null; readonly place: string } | null>(left.has("at") ? { key: null, place: left.get("at")! } : null);
  const goals = createMemo(() => all().flatMap((of) => of.goals().map((goal, at) => ({ of, at, goal }))));
  /** The one he has marked, else the first; it stays the same one when others come before it. */
  const marked = createMemo((): number => {
    const mine = own();
    return Math.max(0, mine === null ? 0 : goals().findIndex(({ goal }) => (mine.key === null ? goal.place === mine.place : goal.key === mine.key)));
  });
  createEffect(() => {
    const mine = own();
    if (mine?.key !== null) return;
    const goal = goals().find(({ goal }) => goal.place === mine.place)?.goal;
    // after a start its page may not be read yet
    if (goal || all().every((of) => of.isThere() && of.answer()?.whole !== "StillReading")) setOwn(goal ?? null);
  });
  const markedIn = (of: Found): number | null => {
    const one = goals()[marked()];
    return one?.of === of ? one.at : null;
  };
  const idOf = (of: Found): string => `${id}-${of.half ?? "all"}`;
  const markedId = (): string | undefined => {
    const one = goals()[marked()];
    return one && `${idOf(one.of)}-${one.at}`;
  };
  const mark = (to: number): void => {
    const last = goals().length - 1;
    const one = goals()[Math.max(0, Math.min(to, last))];
    // further than what is shown: more of these
    if (to > last && one?.of.more()) one.of.showMore();
    if (!one) return;
    setOwn(one.goal);
    document.getElementById(markedId() ?? "")?.scrollIntoView({ block: "nearest" });
  };
  /** Many pages may stand before the first block. */
  const goTo = (of: Found): void => {
    const first = of.goals()[0];
    if (first) setOwn(first);
    document.getElementById(`${idOf(of)}-part`)?.scrollIntoView({ block: "start" });
  };
  /** So many keys and presses there were: an Enter that waits for the answer is over with the next. */
  let count = 0;
  /** An Enter waits until it is known what is first. */
  let come: (() => void) | null = null;
  const isKnown = (): boolean => own() ? own()!.key !== null : all().every((of) => of.isThere());
  createEffect(() => {
    if (!isKnown()) return;
    come?.();
    come = null;
  });
  const enter = async (by: Pressed & { readonly altKey: boolean }): Promise<void> => {
    const mine = count;
    if (!isKnown()) await new Promise<void>((is) => (come = is));
    const one = goals()[marked()];
    if (one && mine === count) open(one.goal, by);
  };
  const open = (goal: Goal, by: Pressed & { readonly altKey: boolean }): void => {
    setOwn(goal);
    openGoal(frame, goal, howFrom(by));
  };

  /** He does something himself. */
  const did = (): void => {
    returns = false;
    count++;
  };
  /** A press on a button leaves him where he types, so that the arrows go on through the results. */
  const stay = (e: MouseEvent): void => {
    if ((e.target as Element).closest("button")) e.preventDefault();
  };
  const key = (e: KeyboardEvent): void => {
    did();
    if (!(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) return;
    if (e.key === "Escape") e.preventDefault(); // else the browser empties the field, and nothing brings the words back
    const does: Readonly<Record<string, () => void>> = {
      ArrowDown: () => mark(marked() + 1),
      ArrowUp: () => mark(marked() - 1),
      PageDown: () => mark(marked() + 10),
      PageUp: () => mark(marked() - 10),
      Enter: () => void enter(e),
    };
    // with Ctrl or Alt they are the window's, but Enter opens in another way then
    const own = e.key !== "Enter" && (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) ? undefined : does[e.key];
    if (!own) return;
    own();
    e.preventDefault();
    e.stopPropagation();
  };

  // --- how it was left

  let list!: HTMLDivElement;
  let input!: HTMLInputElement | HTMLTextAreaElement;
  const [top, setTop] = createSignal(Number(left.get("top")));
  /** He comes back to it: it stands where it stood, whatever still comes, until he does something himself. */
  let returns = top() > 0;
  createEffect(() => {
    if (goals().length && returns) queueMicrotask(() => void (list.scrollTop = top()));
  });
  createEffect(
    on(
      () => {
        const kept: [string, string][] = [["top", String(top())], ...all().map((of): [string, string] => [`most ${of.half}`, String(of.most())])];
        if (isOpen()) kept.push(["open", ""]);
        const mine = own();
        // others may have come before it on its page since he marked it
        if (mine) kept.push(["at", goals().find(({ goal }) => goal.key === mine.key)?.goal.place ?? mine.place]);
        return String(new URLSearchParams(kept));
      },
      props.keep,
      { defer: true },
    ),
  );
  onMount(() => props.focus(() => input.focus()));

  // --- what is asked

  const asks = (asks: SearchFor): void =>
    batch(() => {
      did();
      setOwn(null);
      change({ asks });
    });
  const type = (typed: string): void => {
    const { asks: before } = now();
    if ("Words" in before) return asks({ Words: { ...before.Words, all: typed } });
    if (!ARE_WORDS.test(typed)) return asks({ Query: { ...before.Query, text: typed } });
    asks({ Words: { ...NOTHING, all: typed } });
    input.focus(); // it is another field now
    input.setSelectionRange(typed.length, typed.length);
  };
  /** All of a long query is seen. */
  const grow = (field: HTMLTextAreaElement): void => {
    field.style.height = "auto";
    field.style.height = `${field.scrollHeight + 2}px`;
  };
  const asQuery = (): void => {
    asks({ Query: searchText(now().asks) });
    input.focus();
  };
  /** The words again, if the query says nothing else. */
  const asWords = createMemo((): SearchFor | null => {
    const { asks } = now();
    if (!("Query" in asks)) return null;
    const plain = searchFor(asks.Query.text, asks.Query.language);
    return "Words" in plain ? plain : null;
  });

  return (
    <div class="kept-search" onKeyDown={key} onPointerDown={did} onMouseDown={stay}>
      <header>
        <When
          when={words()}
          fallback={
            <>
              <span class="note">{say("seek.query")}</span>
              <TextField lines
                ref={(field) => {
                  input = field;
                  createEffect(() => {
                    now();
                    queueMicrotask(() => grow(field)); // it stands there by then, with the text of now
                  });
                }}
                rows="1"
                class="code"
                autocomplete="off"
                spellcheck={false}
                label={say("seek.query")}
                role="combobox"
                aria-expanded="true"
                aria-controls={all().map(idOf).join(" ")}
                aria-activedescendant={markedId()}
                value={searchText(now().asks).text}
                onInput={(e) => type(e.currentTarget.value)}
              />
            </>
          }
        >
          <TextField
            ref={(field) => (input = field)}
            type="search"
            autocomplete="off"
            spellcheck={false}
            placeholder={say("seek.all")}
            label={say("seek.all")}
            role="combobox"
            aria-expanded="true"
            aria-controls={all().map(idOf).join(" ")}
            aria-activedescendant={markedId()}
            value={words()?.all ?? ""}
            onInput={(e) => type(e.currentTarget.value)}
          />
        </When>
        <When
          when={words()}
          fallback={
            <When when={asWords()}>
              <button onClick={() => (asks(asWords()!), setOpen(FIELDS.some((field) => words()?.[field])), input.focus())}>{say("seek.asWords")}</button>
            </When>
          }
        >
          <button aria-expanded={isOpen()} onClick={() => setOpen(!isOpen())}>
            {say("seek.refine")}
          </button>
          <button disabled={asksNothing()} onClick={asQuery}>
            {say("seek.asQuery")}
          </button>
        </When>
        <Action disabled={asksNothing()} does={() => giveName(frame, now())}>
          {say("seek.save")}
        </Action>
      </header>
      <When when={words() && isOpen()}>
        <div class="refined">
          <For each={FIELDS}>
            {(field) => (
              <label>
                <span>{say(`seek.${field}`)}</span>
                <TextField label={say(`seek.${field}`)} type="text" autocomplete="off" spellcheck={false} value={words()?.[field] ?? ""} onInput={(e) => asks({ Words: { ...words()!, [field]: e.currentTarget.value } })} />
              </label>
            )}
          </For>
        </div>
      </When>
      <div class="counts">
        <span id={`${id}-pages`}>{say("seek.pagesBy")}</span>
        <div class="choices" role="radiogroup" aria-labelledby={`${id}-pages`}>
          <For each={PAGES}>
            {([by, name]) => (
              <button role="radio" aria-checked={now().looks.pages_too === by} onClick={() => look({ PagesToo: by }, false)}>
                {say(name)}
              </button>
            )}
          </For>
        </div>
        <When when={isApart() && all()[0]!.goals().length > SHORT}>
          <For each={seen()}>
            {(of) => (
              <button class="quiet to" onClick={() => goTo(of)}>
                {of.words()}
              </button>
            )}
          </For>
        </When>
      </div>
      <div class="rows" ref={list} onScroll={() => returns || setTop(list.scrollTop)} onWheel={() => (returns = false)}>
        <When when={!asksNothing()} fallback={<p class="none">{say("search.forms")}</p>}>
          <For each={seen()}>
            {(of) => <FoundView frame={frame} of={of} id={idOf(of)} marked={markedIn(of)} pick={(at, by) => open(of.goals()[at]!, by)} />}
          </For>
          <When when={goals().length}>
            <p class="none">{say("seek.keys", { here: readable("alt+enter"), behind: readable("mod+enter") })}</p>
          </When>
        </When>
      </div>
    </div>
  );
}

/** Why no page of this name can be made; null: it can, as the core sees it too (`KeepSearch`). */
async function whyTaken(frame: Frame, name: PageName, signal: AbortSignal): Promise<string | null> {
  const answer = await once(frame.core, { Named: { names: [name] } }, 1, signal);
  if (!answer) return say("dialog.checkFailed");
  const it = "Names" in answer.rows ? answer.rows.Names[0] : undefined;
  if (!it || it.page === null || it.is_empty) return null;
  return it.alias_of !== null && !it.is_day ? say("seek.takenAlias", { name: said(name), page: said(it.alias_of) }) : say("seek.taken", { page: said(name) });
}

/** It becomes a page with a query on it, which stays up to date. A page that is there already stays as it is. */
export function giveName(frame: Frame, search: Search): Promise<boolean> {
  return new Promise((answer) =>
    openDialog(
      say("seek.saveAsk"),
      (close) => {
        const [typed, setTyped] = createSignal("");
        const action = checkedAction(() => {
          const name = pageName(typed());
          return said(name) ? name : null;
        });
        const does = (place: AbortSignal): Promise<boolean> => {
          return action.run((name, signal) => whyTaken(frame, name, signal), async (why, name) => {
            if (why) return why;
            const page = await frame.window.page(name, place);
            const problem = await frame.drafts.hear({ KeepSearch: { page, search } });
            if (problem) return problem;
            if (!place.aborted) frame.go({ Page: name });
            return null;
          });
        };
        return (
          <>
            <TextField type="text" class="wide" autofocus autocomplete="off" spellcheck={false} label={say("seek.name")} value={typed()} onInput={(e) => setTyped(e.currentTarget.value)} />
            <p class="note">{action.problem() ?? say("seek.saveText")}</p>
            <Buttons yes={say("seek.saveYes")} does={does} accepted={() => answer(true)} close={close} not={!typed().trim() || action.busy()} />
          </>
        );
      },
      () => answer(false),
    ),
  );
}
