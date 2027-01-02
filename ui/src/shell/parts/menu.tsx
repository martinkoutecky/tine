// The one menu. Two open it: `Do.menu` on a thing, by names of commands, and `openChoices` for a value (22, O3). `bin/walls` refuses it to all others.
import { createSignal, type JSX, Show } from "solid-js";
import { begins, isLetter } from "../../surface";
import { closeMenus, insteadOfMenus, open } from "./layers";
import { presses } from "./press";
import type { Choice, Entry } from "./entry";
import type { Box } from "./place";
import "./menu.css";

/** `closed`: it is gone, by whatever way; without `by` because something was chosen, or by the program. */
export function openMenu(at: Box, label: string, entries: readonly Entry[], closed?: (by?: "escape" | "beside") => void, typed = ""): () => void {
  return open({ kind: "menu", label, at, view: () => <Entries entries={entries} typed={typed} />, ...(closed ? { closed } : {}) });
}

const press = presses<Choice>();

function Entries(props: { entries: readonly Entry[]; typed: string }): JSX.Element {
  let list!: HTMLDivElement;
  // Letters typed on a cell before this menu opened belong to the same word.
  let prefix = props.typed;
  const choices = props.entries.filter((entry): entry is Choice => entry !== "line" && !("strip" in entry));
  const matching = (word: string): Choice | undefined =>
    choices.find((c) => begins(c.words, word) && begins(word, c.words)) ?? choices.find((c) => begins(c.words, word));
  // a letter that fits nothing chooses nothing: the focus stays on what is there already
  const first = prefix ? (matching(prefix) ?? choices.find((c) => c.on) ?? choices[0]) : choices[0];
  const items = (): HTMLElement[] => [...list.querySelectorAll<HTMLElement>("[role^=menuitem]")];
  const go = (to: number): void => items().at(to % items().length)?.focus();
  const stripOf = (item: HTMLElement | undefined): Element | null => item?.closest(".strip") ?? null;
  /** Up and down a strip is one line; within it one goes to the sides. */
  const step = (at: number, by: 1 | -1): void => {
    const all = items();
    const next = (i: number): number => (i + by + all.length) % all.length;
    let to = at < 0 ? (by > 0 ? 0 : all.length - 1) : next(at);
    for (let n = 0; at >= 0 && n < all.length && stripOf(all[at]) && stripOf(all[to]) === stripOf(all[at]); n++) to = next(to);
    const strip = stripOf(all[to]);
    (all.find((item) => strip && stripOf(item) === strip) ?? all[to])?.focus();
  };
  const aside = (at: number, by: 1 | -1): void => {
    const all = items();
    const isRight = getComputedStyle(list).direction === "rtl";
    const to = all[at + (isRight ? -by : by)];
    if (to && stripOf(to) && stripOf(to) === stripOf(all[at])) to.focus();
  };

  /** One that can't be chosen was, and this is why not: a finger and the keys have no pointer that rests on it. */
  const [why, setWhy] = createSignal<string>();
  const choose = (entry: Choice): void => {
    if (entry.not !== undefined) return void setWhy(entry.not);
    if (entry.leads) return insteadOfMenus(entry.does);
    closeMenus();
    press(entry, undefined, entry.does);
  };
  const over = (item: HTMLElement): void => {
    if (document.activeElement !== item) {
      prefix = "";
      item.focus({ preventScroll: true });
    }
  };
  const key = (e: KeyboardEvent): void => {
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === "ArrowDown") step(at, 1);
    else if (e.key === "ArrowUp") step(at, -1);
    else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && stripOf(all[at])) aside(at, e.key === "ArrowRight" ? 1 : -1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
    else if (isLetter(e) && e.key !== " ") {
      const longer = prefix && matching(prefix + e.key);
      if (longer) {
        prefix += e.key;
        all.filter((item) => !stripOf(item))[choices.indexOf(longer)]?.focus();
      } else {
        prefix = e.key;
        const starts = (i: HTMLElement): boolean => !stripOf(i) && begins(i.textContent, prefix);
        [...all.slice(at + 1), ...all.slice(0, at + 1)].find(starts)?.focus();
      }
      return e.preventDefault();
    } else return;
    prefix = "";
    e.preventDefault();
  };

  return (
    <div ref={list} class="entries" onKeyDown={key}>
      {props.entries.map((entry) =>
        entry === "line" ? (
          <hr />
        ) : "strip" in entry ? (
          <div class="strip" classList={{ colour: entry.strip === "colour", heading: entry.strip === "heading" }} role="group" aria-label={entry.words}>
            {entry.choices.map(({ choice, sign }) => (
              <button role="menuitem" tabindex={-1} data-sign={sign} aria-label={choice.words} title={choice.words} onClick={() => choose(choice)} onMouseMove={(e) => over(e.currentTarget)}>
                {entry.strip === "heading" ? sign : ""}
              </button>
            ))}
          </div>
        ) : (
          <button
            data-begins={entry === first ? "" : undefined}
            classList={{ harm: entry.harms === true }}
            role={"on" in entry ? "menuitemcheckbox" : "menuitem"}
            tabindex={-1}
            aria-checked={"on" in entry ? entry.on : undefined}
            aria-disabled={entry.not !== undefined}
            title={entry.not}
            onClick={() => choose(entry)}
            onMouseMove={(e) => over(e.currentTarget)}
          >
            <span>{entry.words}</span>
            <Show when={entry.keys?.()}>{(keys) => <kbd>{keys()}</kbd>}</Show>
          </button>
        ),
      )}
      <Show when={why()}>
        <p role="alert">{why()}</p>
      </Show>
    </div>
  );
}
