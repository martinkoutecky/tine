// The list of all pages (chapter 07): filtered by any part of a name, as the search finds names; sorted by name, by the last
// change or by the links to it; with or without days, flat or as the tree of the names with slashes. Names stand as the language sorts them, numbers by value.
import { batch, createEffect, createMemo, createSelector, createSignal, createUniqueId, For, type JSX, on, onCleanup, onMount, Show as When, untrack } from "solid-js";
import type { Asking, Name, PageId, PageName } from "../../channel";
import { compareWords, say, sayCount, sayNumber } from "../../speech";
import { nameKey, pageName, said } from "../../surface";
import { howOf, type Pressed } from "../how";
import { answerTo } from "../leading";
import { TextField } from "../parts";
import { isSamePage, OF_PAGE } from "../names";
import { type Node, treeOf } from "../tree";
import type { On, View } from "./view";
import "../rows.css";
import "../place.css";
import "./all-pages.css";

/** More pages than any graph has, so that every one of them has its count of links. */
const ALL = 1_000_000;

/** `2026-12-31 21:53`; a page without a file has never been changed. */
function dayAndTime(at: number | undefined): string {
  if (!at) return "—";
  const date = new Date(at);
  const two = (n: number): string => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())} ${two(date.getHours())}:${two(date.getMinutes())}`;
}

const byName = (a: Name, b: Name): number => compareWords(said(a.name), said(b.name));

/** What stands in the same place and says the same is what it was: only the rows of the others are made anew. */
function kept<T>(before: readonly T[], now: readonly T[], keyOf: (one: T) => string, isSame: (a: T, b: T) => boolean): readonly T[] {
  const known = new Map(before.map((one) => [keyOf(one), one]));
  const all = now.map((one) => {
    const old = known.get(keyOf(one));
    return old !== undefined && isSame(old, one) ? old : one;
  });
  return all.length === before.length && all.every((one, i) => one === before[i]) ? before : all;
}
/** The sign a page gives itself; a picture shows where the page is named alone. */
const iconOf = ({ name }: Line): string | null => (name?.icon && "Words" in name.icon ? name.icon.Words : null);
/** Of two with the same full name. */
const isSameLine = (a: Line, b: Line): boolean =>
  a.depth === b.depth && a.words === b.words && a.count === b.count && (a.name === null) === (b.name === null) && a.name?.links === b.name?.links && iconOf(a) === iconOf(b);

interface Line {
  readonly depth: number;
  readonly full: PageName;
  readonly words: string;
  readonly name: Name | null;
  readonly count: number;
}

type Order = "byName" | "byChange" | "byLinks";
const ORDERS: readonly Order[] = ["byName", "byChange", "byLinks"];

/** The pages that fit what was typed, by name, and how well: the best is 0. */
interface Fitting {
  readonly best: ReadonlyMap<string, number>;
}

/** The line at the upper edge, the how-manieth it was, in case it is gone, and the pixels of it that are above the edge. */
interface Top {
  readonly line: PageName;
  readonly nth: number;
  readonly above: number;
}

export const allPages: View = { draw: (given) => <AllPages {...given} /> };

function AllPages(props: On): JSX.Element {
  const { frame } = props;
  const id = createUniqueId();
  const left = new URLSearchParams(untrack(() => props.kept) ?? "");
  const nameIn = (from: URLSearchParams, key: string): PageName | null => (from.has(OF_PAGE + key) ? pageName(from.get(OF_PAGE + key)!) : null);
  const topIn = (from: URLSearchParams): Top | null => {
    const line = nameIn(from, "top");
    return line && { line, nth: Number(from.get("nth")), above: Number(from.get("above")) };
  };
  const foldedIn = (from: URLSearchParams): ReadonlySet<string> => new Set(from.getAll(`${OF_PAGE}folded`).map((name) => nameKey(pageName(name))));
  let wasTop = topIn(left);
  const [typed, setTyped] = createSignal(left.get("typed") ?? "");
  const [fitting, setFitting] = createSignal<Fitting | null>(null);
  /** The line the user has marked himself. */
  const [own, setOwn] = createSignal(nameIn(left, "own"));
  const [order, setOrder] = createSignal<Order>(ORDERS.find((one) => one === left.get("order")) ?? "byChange");
  const [changed, setChanged] = createSignal<ReadonlyMap<PageId, number>>(new Map(), { equals: false });
  const [days, setDays] = createSignal(left.has("days"));
  const [asTree, setTree] = createSignal(left.has("tree"));
  const [folded, setFolded] = createSignal(foldedIn(left));
  /** While something is typed, what fits is in sight wherever it lies; folded then is only what he folds then. */
  const [foldedSince, setFoldedSince] = createSignal<ReadonlySet<string>>(new Set());
  const folds = (): ReadonlySet<string> => (typed().trim() ? foldedSince() : folded());
  const setFolds = (all: ReadonlySet<string>): void => void (typed().trim() ? setFoldedSince(all) : setFolded(all));
  const [top, setTop] = createSignal(wasTop);
  const now = (): string => {
    const all: [string, string][] = [["typed", typed()], ["order", order()], ...[...folded()].map((name): [string, string] => [`${OF_PAGE}folded`, name])];
    if (days()) all.push(["days", ""]);
    if (asTree()) all.push(["tree", ""]);
    const [mine, at] = [own(), top()];
    if (mine !== null) all.push([`${OF_PAGE}own`, said(mine)]);
    if (at) all.push([`${OF_PAGE}top`, said(at.line)], ["nth", String(at.nth)], ["above", String(at.above)]);
    return String(new URLSearchParams(all));
  };
  createEffect(on(now, props.keep, { defer: true }));
  /** A page is called otherwise now: it is the same line, and as folded as it was. */
  const follow = (kept: string | null): void => {
    if (kept === null || kept === now()) return;
    const from = new URLSearchParams(kept);
    wasTop = topIn(from);
    batch(() => (setOwn(nameIn(from, "own")), setFolded(foldedIn(from)), setTop(wasTop)));
  };
  createEffect(on(() => props.kept, follow, { defer: true }));
  const answer = answerTo(frame.core, () => ({ asks: { Pages: { under: null } }, most: ALL }));

  const names = createMemo((): readonly Name[] => {
    const rows = answer()?.rows;
    if (!rows || !("Names" in rows)) return [];
    const best = fitting()?.best;
    return rows.Names.filter((n) => (days() || !n.is_day) && (!best || best.has(nameKey(n.name))));
  });

  // days are first and the newest first, as they come
  const inOrder = (): readonly Name[] => {
    const all = [...names()];
    const at = (n: Name): number => (n.page === null ? 0 : (changed().get(n.page) ?? 0));
    if (order() === "byChange") return all.sort((a, b) => at(b) - at(a) || byName(a, b));
    if (order() === "byLinks") return all.sort((a, b) => b.links - a.links || byName(a, b));
    return [...all.filter((n) => n.is_day), ...all.filter((n) => !n.is_day).sort((a, b) => byName(a, b))];
  };
  const sorted = createMemo((before: readonly Name[]) => kept(before, inOrder(), (n) => said(n.name), Object.is), []);

  const tree = createMemo(() => treeOf(sorted()));
  const allLines = (): readonly Line[] => {
    if (!asTree()) return sorted().map((name) => ({ depth: 0, full: name.name, words: said(name.name), name, count: 0 }));
    const out: Line[] = [];
    const walk = (level: Map<string, Node>, depth: number): void => {
      const nodes = [...level.values()];
      if (order() === "byName") nodes.sort((a, b) => Number(!!b.self?.is_day) - Number(!!a.self?.is_day) || (a.self?.is_day ? 0 : compareWords(a.last, b.last)));
      for (const node of nodes) {
        out.push({ depth, full: node.full, words: node.last, name: node.self, count: node.count });
        if (node.under.size && !folds().has(nameKey(node.full))) walk(node.under, depth + 1);
      }
    };
    walk(tree(), 0);
    return out;
  };
  const lines = createMemo((before: readonly Line[]) => kept(before, allLines(), (line) => said(line.full), isSameLine), []);

  const parents = (level: Map<string, Node>): string[] => [...level.values()].flatMap((n) => (n.under.size ? [nameKey(n.full), ...parents(n.under)] : []));
  const twist = (full: string): void => {
    const now = new Set(folds());
    if (!now.delete(full)) now.add(full);
    setFolds(now);
  };

  onCleanup(frame.window.lastChanges(setChanged));

  let input!: HTMLInputElement;
  let list!: HTMLDivElement;
  let asking: Asking | null = null;
  let isKnown = false;

  const isMeant = (line: Line, name: PageName | null): boolean => name !== null && isSamePage(line.full, name);
  /** Which line Enter opens: the one he has marked, else, once something was typed, the one that fits best. */
  const marked = createMemo((): PageName | null => {
    const mine = own();
    if (mine !== null && lines().some((line) => isMeant(line, mine))) return mine;
    const best = fitting()?.best;
    if (!best) return null;
    const rank = (line: Line): number => (line.name && best.get(nameKey(line.name.name))) ?? Infinity;
    const first = lines().reduce<Line | null>((a, b) => (a && rank(a) <= rank(b) ? a : b), null);
    return first && rank(first) < Infinity ? first.full : null;
  });
  const isMarked = createSelector(() => (marked() === null ? null : nameKey(marked()!)));
  const show = (): void => list.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
  const mark = (to: number): void => {
    const all = lines();
    setOwn(all[Math.max(0, Math.min(to, all.length - 1))]?.full ?? null);
    show();
  };
  const enter = (by: Pressed): void => {
    const page = marked();
    if (page !== null) frame.go({ Page: page }, howOf(by));
  };

  /** He comes back to it: the line that was at the top is there again, whatever still comes, until he does something himself. */
  let returns = wasTop !== null;
  const scrolled = (): void => {
    const rows = list.children;
    if (returns || !lines().length) return;
    let [from, to] = [0, rows.length - 1];
    while (from < to) {
      const middle = (from + to) >> 1;
      if (bottomOf(rows[middle]!) > 1) to = middle;
      else from = middle + 1;
    }
    const line = lines()[from]!;
    setTop(list.scrollTop ? { line: line.full, nth: from, above: Math.round(rows[from]!.getBoundingClientRect().height - bottomOf(rows[from]!)) } : null);
  };
  /** How far a row reaches below the upper edge. */
  const bottomOf = (row: Element): number => row.getBoundingClientRect().bottom - list.getBoundingClientRect().top;
  createEffect(() => {
    const all = lines();
    const was = wasTop;
    if (!returns || !all.length || !was) return;
    const at = all.findIndex((one) => isMeant(one, was.line));
    list.children[at < 0 ? Math.min(was.nth, all.length - 1) : at]!.scrollIntoView({ block: "start" });
    list.scrollTop += at < 0 ? 0 : was.above;
  });
  const acts = (): void => void (returns = false);

  const type = (words: string): void => {
    acts();
    setTyped(words);
    setFoldedSince(new Set<string>());
    setOwn(null);
    seek(words);
  };
  /** `then` once it is known what fits, if nothing else was typed meanwhile. */
  const seek = (words: string, then?: () => void): void => {
    asking?.end();
    asking = null;
    isKnown = false;
    if (!words.trim()) return void setFitting(null);
    asking = frame.core.ask({ Names: { typed: words } }, ALL, (answer) => {
      if (!answer || !("Names" in answer.rows)) return;
      const best = new Map<string, number>();
      answer.rows.Names.forEach((n, i) => best.has(nameKey(n.alias_of ?? n.name)) || best.set(nameKey(n.alias_of ?? n.name), i));
      setFitting({ best });
      if (!returns) show();
      if (answer.whole === "StillLooking") return; // of a part nobody knows the best yet
      isKnown = true;
      const does = then;
      then = undefined;
      does?.();
    });
  };

  const key = (e: KeyboardEvent): void => {
    acts();
    const at = lines().findIndex((line) => isMeant(line, marked()));
    const does: Readonly<Record<string, () => void>> = {
      ArrowDown: () => mark(at + 1),
      ArrowUp: () => mark(at - 1),
      PageDown: () => mark(at + 10),
      PageUp: () => mark(at - 10),
      Enter: () => (typed().trim() && !isKnown ? seek(typed(), () => enter(e)) : enter(e)),
    };
    // with Ctrl they are the window's, the next tab for one; Ctrl and Enter opens in another way
    const own = e.altKey || ((e.ctrlKey || e.metaKey) && e.key !== "Enter") ? undefined : does[e.key];
    if (own) own();
    else if (e.key === "Escape" && typed()) type("");
    else return; // what the window does by a key it does from here too
    e.preventDefault();
    e.stopPropagation();
  };

  onMount(() => {
    props.focus(() => input.focus());
    if (typed()) seek(typed());
  });
  onCleanup(() => asking?.end());

  return (
    <div class="all-pages" onPointerDown={acts}>
      <h1>{say("view.all-pages")}</h1>
      <header>
        <TextField
          ref={input}
          type="search"
          autocomplete="off"
          spellcheck={false}
          placeholder={say("all.filter")}
          label={say("all.filter")}
          role="combobox"
          aria-expanded="true"
          aria-controls={id}
          aria-activedescendant={marked() === null ? undefined : `${id}-marked`}
          value={typed()}
          onInput={(e) => type(e.currentTarget.value)}
          onKeyDown={key}
        />
        <button class="toggle" aria-pressed={days()} onClick={() => setDays(!days())}>
          {say("all.days")}
        </button>
        <button class="toggle" aria-pressed={asTree()} onClick={() => setTree(!asTree())}>
          {say("all.tree")}
        </button>
        <When when={asTree()}>
          <button onClick={() => setFolds(new Set(parents(tree())))}>{say("all.foldAll")}</button>
          <button onClick={() => setFolds(new Set<string>())}>{say("all.unfoldAll")}</button>
        </When>
        <When when={answer()}>
          <span class="number">{sayCount("all.number", names().length)}</span>
        </When>
      </header>
      <div class="orders" role="radiogroup" aria-label={say("all.order")}>
        <For each={ORDERS}>
          {(one) => (
            <button role="radio" aria-checked={order() === one} onClick={() => setOrder(one)}>
              {say(`all.${one}`)}
            </button>
          )}
        </For>
      </div>
      <div class="rows" ref={list} id={id} role="listbox" aria-label={say("view.all-pages")} onWheel={acts} onScroll={scrolled}>
        <When when={answer() && !lines().length}>
          <p>{say("all.none")}</p>
        </When>
        <For each={lines()}>
          {(line) => (
            <div class="entry" role="option" id={isMarked(nameKey(line.full)) ? `${id}-marked` : undefined} aria-selected={isMarked(nameKey(line.full))} style={{ "--depth": line.depth }}>
              <span class="words">
                <When when={asTree()}>
                  <button class="twist" aria-expanded={!folds().has(nameKey(line.full))} disabled={!line.count} onClick={() => twist(nameKey(line.full))}>
                    {line.count ? (folds().has(nameKey(line.full)) ? "▸" : "▾") : ""}
                  </button>
                </When>
                <button
                  class="place"
                  title={said(line.full)}
                  onClick={(e) => frame.go({ Page: line.full }, howOf(e))}
                  onContextMenu={(e) => frame.menuOf({ Page: line.full }, e)}
                  onAuxClick={(e) => e.button === 1 && frame.go({ Page: line.full }, "tab")}
                >
                  <When when={iconOf(line)}>{(icon) => <span class="own-sign" aria-hidden="true">{icon()}</span>}</When>
                  <span dir="auto">{line.words}</span>
                </button>
                <When when={line.count}>
                  <span class="count" title={say("all.under")}>{`/ ${sayNumber(line.count)}`}</span>
                </When>
              </span>
              <When when={line.name}>
                {(name) => (
                  <>
                    <span class="changed"><bdi dir="ltr">{dayAndTime(name().page === null ? undefined : changed().get(name().page!))}</bdi></span>
                    <span class="links">{sayNumber(name().links)}</span>
                  </>
                )}
              </When>
            </div>
          )}
        </For>
      </div>
    </div>
  );
}
