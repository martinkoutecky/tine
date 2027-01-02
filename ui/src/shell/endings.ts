// How little of a nested name a link shows, if the user wants that (chapter 04). Which ending is enough only the core knows, as it
// knows all names; until it has said so, and where one writes, the name is whole.
import { type Accessor, createEffect, createSignal, on } from "solid-js";
import type { Asking, Core } from "../channel";
import { pageName } from "../surface";
import { namesDrawn, whenDrawn } from "./drawn";

type Endings = ReadonlyMap<string, string>;

/** By the name; null: the user wants to see them whole. Another map whenever one of them has changed. */
export function endingsDrawn(core: Core, isWanted: Accessor<boolean>): Accessor<Endings | null> {
  const [endings, setEndings] = createSignal<Endings | null>(isWanted() ? new Map() : null);
  let asked: Asking | null = null;
  let last = "";
  const look = (): void => {
    const names = isWanted() ? namesDrawn("[data-name]", ({ dataset }) => dataset["name"]) : [];
    if (names.join("\n") === last) return;
    last = names.join("\n");
    asked?.end();
    asked = !names.length
      ? null
      : core.ask({ Endings: { names: names.map(pageName) } }, names.length, (answer) => {
          if (answer?.whole !== "Yes" || !("Endings" in answer.rows)) return;
          const found = answer.rows.Endings;
          // those that are not on the screen now are kept: scrolled back, they need not be drawn twice
          const before = endings();
          if (before && names.some((name, i) => before.get(name) !== found[i])) setEndings(new Map([...before, ...names.map((name, i) => [name, found[i]!] as const)]));
        });
  };
  createEffect(on(isWanted, (is) => setEndings(is ? new Map() : null), { defer: true }));
  whenDrawn(look);
  return endings;
}
