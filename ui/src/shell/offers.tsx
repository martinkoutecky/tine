// What the menu under the cursor offers for each kind of thing that can be begun (chapter 02, Completion menus). To add one: a
// case of `Opens` and of `Chosen` in crates/page, and an entry in `kinds`.
import type { JSX } from "solid-js";
import type { Begun, Chosen, Found, Hit, Name, Opens, PageName, Placeholder, Question, Used } from "../channel";
import { inEnglish, type Key, say } from "../speech";
import { begins, BOXES, fits, givenId, holds, nameKey, pageName, propertyName, said } from "../surface";
import type { AnyName } from "./commands";
import { Marked } from "./entries";
import { type Named, named, NameLine } from "./name-line";
import { isOnlyShown, isSamePage } from "./names";
import { slashLines } from "./slash";
import "./offers.css";

/** One line of the menu. */
export interface Offer {
  /** By this one it is told from the others. */
  readonly key: string;
  /** What is read aloud when it is marked. */
  readonly words: string;
  /** What is written in place of the words, or what is done. */
  readonly into: Chosen | { readonly command: AnyName };
  /** The words as they are typed. */
  readonly isOwn: boolean;
  readonly line: () => JSX.Element;
}

/** What is known when a list is made. */
export interface Known {
  /** The last answer; it may be for fewer letters. */
  readonly found: Found | null;
  /** It is for these letters. The core has decided what fits, and nobody does it again. */
  readonly isForThis: boolean;
  /** And it is all there is. */
  readonly isWhole: boolean;
  readonly recent: readonly PageName[];
  /** Enter takes a half-typed name as it is typed (a setting). */
  readonly ownFirst: boolean;
  /** All words this opening has had. */
  readonly had: ReadonlySet<string>;
}

interface Kind {
  readonly label: Key;
  question(begun: Begun): Question | null;
  offers(begun: Begun, known: Known): readonly Offer[];
  /** Which one Enter takes if the user marks none; -1: it is an ordinary Enter. */
  first(begun: Begun, offers: readonly Offer[], known: Known): number;
}

/** Letters without a number mean no day, however many days hold them (chapter 06). */
const meansDay = (typed: string): boolean => /\p{Nd}/u.test(typed);
/** So many days are still offered then, behind the pages. */
const DAYS_BESIDE = 5;

/** The first that begins as it was typed and is there, or the words themselves (chapter 02). */
const bestOrOwn = (offers: readonly Offer[], isThere: (at: number) => boolean, begins: (at: number) => boolean): number => {
  const best = offers.findIndex((_, at) => at > 0 && begins(at) && isThere(at));
  return isThere(0) || best < 0 ? 0 : best;
};

function names(label: Key, into: (name: PageName) => Chosen, whenEmpty: 0 | -1): Kind {
  const offer = (of: Named, isOwn = false): Offer => ({ key: said(of.name), words: said(of.name), into: into(of.name), isOwn, line: () => <NameLine of={of} /> });
  const namesOf = (found: Found | null): readonly Name[] => (found && "Names" in found ? found.Names : []);
  // what is half typed may stand in the core as a name that is linked to, and is none (chapter 04)
  const isHalf = (n: Name, had: Known["had"]): boolean => n.page === null && n.links <= 1 && had.has(nameKey(n.name));
  return {
    label,
    question: ({ typed }) => (typed.trim() ? { Names: { typed } } : null),
    offers({ typed, words }, { found, isForThis, isWhole, recent, had }) {
      const own = words.trim();
      if (!own) return recent.filter((name) => !isOnlyShown(name)).map((name) => offer({ name, alias_of: null, is_day: false, is_missing: false }));
      const all = namesOf(found).filter((n) => !isHalf(n, had) && !isOnlyShown(n.name) && (isForThis || n.by_sound !== null || fits(said(n.name), typed))).map(named);
      const exact = all.find((n) => isSamePage(n.name, pageName(own)));
      const rest = all.filter((n) => n !== exact);
      // whoever wants exactly his words gets them also where the page is spelled otherwise
      const isSpelledSo = !exact || said(exact.name) === own;
      const days = meansDay(typed) || (!exact && rest.every((n) => n.is_day)) ? [] : rest.filter((n) => n.is_day).slice(DAYS_BESIDE);
      const others = rest.filter((n) => !days.includes(n));
      return [
        offer(exact ? { ...exact, name: pageName(own) } : { name: pageName(own), alias_of: null, is_day: false, is_missing: isWhole }, true),
        ...(isSpelledSo ? [] : [offer(exact!)]),
        ...others.map((n) => offer(n)),
      ];
    },
    first(begun, offers, { found, had, ownFirst }) {
      if (!begun.typed.trim()) return offers.length ? whenEmpty : -1;
      const mayBe = (n: Name, at: number): boolean => !isHalf(n, had) && (at === 0 || !n.is_day || meansDay(begun.typed));
      const nameAt = (at: number): Name | undefined => namesOf(found).find((n) => isSamePage(n.name, pageName(offers[at]!.words)));
      const isThere = (at: number): boolean => nameAt(at) !== undefined && mayBe(nameAt(at)!, at);
      if (ownFirst) return 0;
      // the page of these words, in its own spelling
      if (isThere(0) && offers[1] && isSamePage(pageName(offers[0]!.words), pageName(offers[1].words))) return 1;
      return bestOrOwn(offers, isThere, (at) => nameAt(at)?.begins === true);
    },
  };
}

const blocks: Kind = {
  label: "completing.blocks",
  question: ({ typed, from }) => (typed.trim() ? { ToLink: { typed, but: from.block } } : null),
  offers(_, { found }) {
    const sections = found && "Blocks" in found ? found.Blocks : [];
    const offer = (hit: Hit, page: (typeof sections)[number]): Offer => ({
      key: String(hit.block),
      words: hit.words,
      into: { Block: hit.id === null ? { id: givenId(crypto.randomUUID()), without: [page.page, hit.block] } : { id: hit.id, without: null } },
      isOwn: false,
      line: () => (
        <>
          <span class="says">
            <Marked hit={hit} />
          </span>
          <span class="note">{said(page.name)}</span>
        </>
      ),
    });
    return sections.flatMap((page) => page.blocks.filter((hit) => hit.words.trim()).map((hit) => offer(hit, page)));
  },
  first: (_, offers) => (offers.length ? 0 : -1),
};

/** As they are written behind a fence; any other word can be typed. */
const LANGUAGES =
  "bash c c++ calc clojure cpp cs css dart diff dockerfile elixir elm erlang go graphql haskell html ini java javascript js json julia kotlin latex lisp lua makefile markdown mermaid nix ocaml perl php powershell python py r ruby rust scala scheme scss sh sql swift toml ts tsx typescript vim xml yaml zig".split(" ");

/** Those that fit what is typed, the ones that begin so first. */
export function languagesFor(typed: string): readonly string[] {
  const fits = LANGUAGES.filter((name) => holds(name, typed));
  return [...fits.filter((name) => begins(name, typed)), ...fits.filter((name) => !begins(name, typed))];
}
export const wordsOfLanguage = (name: string): string => name || say("completing.plainCode");

const languages: Kind = {
  label: "completing.languages",
  question: () => null,
  offers({ typed, words }) {
    const offer = (name: string, isOwn = false): Offer => ({ key: name, words: wordsOfLanguage(name), into: { Language: name }, isOwn, line: () => <span>{wordsOfLanguage(name)}</span> });
    return [offer(words, true), ...languagesFor(typed).filter((name) => name !== words).map((name) => offer(name))];
  },
  first: (begun, offers) => (begun.typed ? bestOrOwn(offers, (at) => LANGUAGES.includes(offers[at]!.words), (at) => begins(offers[at]!.words, begun.typed)) : 0),
};

/** A fixed list, found by its words here and by the English ones, which are its names in the file. */
function fixed<T extends string>(label: Key, all: Readonly<Record<T, Key>>, into: (name: T) => Chosen): Kind {
  return {
    label,
    question: () => null,
    offers({ typed }) {
      const lines = (Object.keys(all) as T[]).map((name) => ({ name, words: say(all[name] as "completing.pages"), english: inEnglish(all[name]) }));
      const how = ({ name, words, english }: (typeof lines)[number]): number =>
        [words, name, english].some((w) => begins(w, typed)) ? 0 : holds(`${words} ${name} ${english}`, typed) ? 1 : 2;
      const offer = ({ name, words }: (typeof lines)[number]): Offer => ({ key: name, words, into: into(name), isOwn: false, line: () => <span>{words}</span> });
      return [0, 1].flatMap((n) => lines.filter((l) => how(l) === n).map(offer));
    },
    first: ({ typed }, offers) => (typed.trim() && offers.length ? 0 : -1),
  };
}

const isSameProperty = (a: string, b: string): boolean => propertyName(a) === propertyName(b);
/** Two values are one, as the core counts them. */
const same = (a: string, b: string): boolean => isSamePage(pageName(a), pageName(b));
const usedIn = ({ found, isForThis }: Known, typed: string): readonly Used[] => (found && "Used" in found ? found.Used.filter((u) => isForThis || fits(u.words, typed)) : []);
const ofUsed = (words: string, into: Chosen, isOwn = false): Offer => ({ key: words, words, into, isOwn, line: () => <span>{words}</span> });

const properties: Kind = {
  label: "completing.properties",
  question: ({ typed }) => ({ Properties: { typed } }),
  offers({ typed, words }, known) {
    const used = usedIn(known, typed);
    const own = used.find((u) => isSameProperty(u.words, words))?.words ?? words.trim();
    const offer = (name: string, isOwn = false): Offer => ofUsed(name, { Property: name }, isOwn);
    return [...(own ? [offer(own, true)] : []), ...used.filter((u) => u.words !== own).map((u) => offer(u.words))];
  },
  first: (begun, offers, known) => {
    const usedAt = (at: number): Used | undefined => usedIn(known, begun.typed).find((u) => isSameProperty(u.words, offers[at]!.words));
    return begun.typed.trim() ? bestOrOwn(offers, (at) => usedAt(at) !== undefined, (at) => usedAt(at)?.begins === true) : -1;
  },
};

/** Nothing is marked by itself: Enter behind a value is an ordinary Enter, also if others have more to say. */
const values: Kind = {
  label: "completing.values",
  question: ({ of, typed }) => ({ Values: { of: of!, typed } }),
  offers({ typed, words }, known) {
    const used = usedIn(known, typed);
    if (used.some((u) => same(u.words, words) && u.blocks > 1)) return []; // it stands there
    return used.filter((u) => !same(u.words, words)).map((u) => ofUsed(u.words, { Value: u.words }));
  },
  first: () => -1,
};

const toDo: Kind = {
  label: "completing.commands",
  question: () => null,
  offers: ({ typed }) => slashLines(typed).map(({ name, words }) => ({ key: name, words, into: { command: name }, isOwn: false, line: () => <span>{words}</span> })),
  first: ({ typed }, offers) => (typed && offers.length ? 0 : -1),
};

const placeholders: Readonly<Record<Placeholder, Key>> = {
  Today: "placeholder.today",
  Tomorrow: "placeholder.tomorrow",
  Yesterday: "placeholder.yesterday",
  Time: "placeholder.time",
  CurrentPage: "placeholder.currentPage",
};

export const kinds: Readonly<Record<Opens, Kind>> = {
  Page: names("completing.pages", (name) => ({ Page: name }), 0),
  Tag: names("completing.tags", (name) => ({ Tag: name }), -1), // a `#` may become a heading
  Block: blocks,
  Language: languages,
  Box: fixed("completing.boxes", BOXES, (name) => ({ Box: name })),
  Placeholder: fixed("completing.placeholders", placeholders, (name) => ({ Placeholder: name })),
  Property: properties,
  Value: values,
  Command: toDo,
};
