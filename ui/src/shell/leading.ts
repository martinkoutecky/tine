// Where names and ids lead that the frame shows outside the text: favourites, the home page, the pages visited last.
import { type Accessor, batch, createEffect, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import type { Answer, Asking, BlockId, Core, GivenId, Hit, Name, PageId, PageName, Question } from "../channel";
import { isSamePage } from "./names";

interface Request {
  readonly asks: Question;
  most: number;
}

export interface Live extends Accessor<Answer | null> {
  /** It answers what is asked now. */
  readonly current: Accessor<boolean>;
  /** Tine broke down over what is asked now. */
  readonly failed: Accessor<boolean>;
  /** What is shown is not whole yet, whichever question it answers; more comes by itself. */
  readonly reading: Accessor<boolean>;
  replace(asks: Question, most: number): void;
  most(rows: number): void;
  retry(): void;
  end(): void;
}

/** Keep the last answer on screen. Only a successful reply to the standing request is current.
 * Give a reactive question inside a view. An explicit owner calls replace and end itself. */
export function answerTo(core: Core, owner: Accessor<Request | null> | {
  readonly changed: () => void;
  readonly accepts?: (answer: Answer) => boolean;
}): Live {
  const [answer, setAnswer] = createSignal<Answer | null>(null);
  const [state, setState] = createSignal<"idle" | "waiting" | "failed" | "current">("idle");
  const current = (): boolean => state() === "current";
  let request: Request | null = null;
  let asking: Asking | null = null;
  let ended = false;
  const replace = (next: Request | null, retry = false): void => {
    if (ended) return;
    const before = asking;
    const reuse = before && next && !retry && next.most === request?.most;
    request = next;
    asking = null;
    if (!reuse) before?.end();
    setState(next ? "waiting" : "idle");
    if (!next) return;
    const take = (a: Answer | null): void => {
      if (request !== next || (a && typeof owner !== "function" && owner.accepts?.(a) === false)) return;
      batch(() => {
        if (a) setAnswer(a);
        setState(a ? "current" : "failed");
      });
      if (typeof owner !== "function") owner.changed();
    };
    const now = reuse ? before.instead(next.asks, take) : core.ask(next.asks, next.most, take);
    if (request === next) asking = now;
    else now.end(); // even a synchronous answer may have ended it
  };
  const end = (): void => {
    replace(null);
    ended = true;
  };
  if (typeof owner === "function") {
    createEffect(() => {
      const now = owner();
      untrack(() => replace(now && { ...now }));
    });
    onCleanup(end);
  }
  return Object.assign(answer, {
    current,
    failed: () => state() === "failed",
    reading: () => (state() === "waiting" || state() === "current") && answer()?.whole !== "Yes",
    replace: (asks: Question, most: number) => replace({ asks, most }),
    most(rows: number) {
      if (request) asking?.most((request.most = rows));
    },
    retry() {
      if (request) replace({ ...request }, true);
    },
    end,
  });
}

/** Whether this block is still on its page. */
export function standsIn(core: Core, page: PageId, block: BlockId | null): Accessor<boolean> {
  const answer = answerTo(core, () => (block === null ? null : { asks: { Outline: { Page: page } }, most: 0 }));
  return () => {
    const rows = answer()?.rows;
    return !rows || !("Outline" in rows) || rows.Outline.rows.some((row) => row.block === block);
  };
}

/** The whole answer to a question that is asked once. Null: Tine broke down over it. In a place that is gone by then it never comes,
 * so what was to be done with it isn't. */
export const once = (core: Core, asks: Question, most: number, place: AbortSignal): Promise<Answer | null> =>
  new Promise((come) => {
    const asked = core.ask(asks, most, (answer) => {
      if (answer && answer.whole !== "Yes") return;
      queueMicrotask(() => asked.end()); // the answer may come before `ask` is back
      if (!place.aborted) come(answer);
    });
    place.addEventListener("abort", () => asked.end(), { once: true });
  });

/** Each of these names with the page it leads to; none while that is not known. */
export function pagesOf(core: Core, names: Accessor<readonly PageName[]>): (name: PageName) => Name | undefined {
  const answer = answerTo(core, () => (names().length ? { asks: { Named: { names: [...names()] } }, most: names().length } : null));
  return (name) => {
    const now = answer();
    return now?.whole === "Yes" && "Names" in now.rows ? now.rows.Names.find((n) => isSamePage(n.name, name)) : undefined;
  };
}

/** Does it still stand for something, by what `Named` says of it: a page, or a link somewhere (07)? So while nobody knows yet. */
export const livesOn = (name: Name | undefined): boolean => !name || name.page !== null || name.links > 0;

/** The block each of these ids leads to; null: nobody has it, which is known only when every page could be read (F5). */
export function blocksOf(core: Core, ids: Accessor<readonly GivenId[]>): (id: GivenId) => Hit | null | undefined {
  const those = createMemo(ids, undefined, { equals: (a, b) => a.length === b.length && a.every((id, i) => id === b[i]) });
  const answer = answerTo(core, () => (those().length ? { asks: { BlocksOf: { ids: [...those()] } }, most: those().length } : null));
  return (id) => {
    const now = answer();
    if (now?.whole !== "Yes" || !("Blocks" in now.rows)) return undefined;
    const hit = now.rows.Blocks.flatMap((page) => page.blocks).find((hit) => hit.id === id);
    return hit ?? (now.not_read.length || !answer.current() ? undefined : null); // the answer before didn't look for a new one
  };
}
