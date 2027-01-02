// All sentences of the interface, by key (17, H10). They stand in the folder `words`; `bin/make words` makes `generated` of them.
import { en } from "./generated/en";
import { fa } from "./generated/fa";
import { zh } from "./generated/zh";

export type Language = "en" | "zh" | "fa";
/** As the core names them. */
export const codeOf = (language: "English" | "Chinese" | "Persian"): Language => (language === "Chinese" ? "zh" : language === "Persian" ? "fa" : "en");
type Words = typeof en;
export type Key = keyof Words;
type GapsOf<S extends string> = S extends `${string}{${infer G}}${infer Rest}` ? G | GapsOf<Rest> : never;
type Gaps<K extends Key> = [GapsOf<Words[K]>] extends [never] ? [] : [gaps: Readonly<Record<GapsOf<Words[K]>, string | number>>];
/** The keys whose sentence has no gaps. */
export type Plain = { [K in Key]: [GapsOf<Words[K]>] extends [never] ? K : never }[Key];
/** The keys that have a sentence for one and one for more. */
type Counted = Key extends infer K ? (K extends `${infer Base}.other` ? Base : never) : never;
/** What is to be filled beside the number. */
type GapsBeside<K extends Counted> = Exclude<GapsOf<Words[`${K}.one` | `${K}.other`]>, "n">;
type GapsOfCount<K extends Counted> = [GapsBeside<K>] extends [never] ? [] : [gaps: Readonly<Record<GapsBeside<K>, string | number>>];

/** Each has every sentence: where no translation is, the English one is written into it (tools/words). */
type Table = Readonly<Record<Key, string>>;
const ALL: Readonly<Record<Language, Table>> = { en, zh, fa };
const LOCALES: Readonly<Record<Language, string>> = { en: "en", zh: "zh-CN", fa: "fa-u-ca-gregory" };
const LANG_ATTR: Readonly<Record<Language, string>> = { en: "en", zh: "zh-CN", fa: "fa" };
const LIST_SEP: Readonly<Record<Language, string>> = { en: ", ", zh: "、", fa: "، " };

let current: () => Language = () => "en";

let isChosen: () => boolean = () => false;

/** Connects `speech` to whoever holds the active language (e.g. a reactive signal in `shell`), and whether the user chose it. */
export function speakIn(language: () => Language, chosen: () => boolean = () => false): void {
  current = language;
  isChosen = chosen;
}

export function languageNow(): Language {
  return current();
}
/** The window of a language read from the right is mirrored: what comes first stands at the right. */
export const isMirrored = (): boolean => current() === "fa";


/** The BCP 47 tag for `document.documentElement.lang`. */
export const langTag = (language: Language = current()): string => LANG_ATTR[language];

const numbers = new Map<Language, Intl.NumberFormat>();
const numberFormat = (language: Language): Intl.NumberFormat => {
  let fmt = numbers.get(language);
  if (!fmt) numbers.set(language, (fmt = new Intl.NumberFormat(LOCALES[language])));
  return fmt;
};

export function sayNumber(n: number): string {
  return numberFormat(current()).format(n);
}

/** Converts Persian digits `۰-۹` to ASCII `0-9` for numeric and time inputs. */
export const asciiDigits = (text: string): string => text.replace(/[۰-۹]/g, (d) => String(d.charCodeAt(0) - 0x06f0));

/** Joins names or clauses with the active language's separator (`, `, `、`, `، `). */
export function sayList(items: readonly string[]): string {
  return items.join(LIST_SEP[current()]);
}

/** Under the plain "C" locale the default order would put every capital first. */
function systemLocale(): string {
  const language = navigator.language.replace(/(-u-va)?-posix$/i, "");
  if (/^c$/i.test(language)) return "en";
  try {
    Intl.getCanonicalLocales(language);
    return language;
  } catch {
    return "en"; // no language that it knows
  }
}

const collators = new Map<string, Intl.Collator>();
/**
 * How names are sorted: as the user's language does it, numbers by value, "Page 2" before "Page 10" (chapter 07). That is the
 * language chosen for Tine; with "as the system" the system's, which may be any.
 */
export function compareWords(a: string, b: string): number {
  const locale = isChosen() ? LOCALES[current()] : systemLocale();
  let collator = collators.get(locale);
  if (!collator) collators.set(locale, (collator = new Intl.Collator(locale, { numeric: true })));
  return collator.compare(a, b);
}

/** Formats a Date or timestamp with `Intl.DateTimeFormat` in the active language (Gregorian calendar for Persian). */
export function formatDate(date: Date | number, options: Intl.DateTimeFormatOptions): string {
  return new Intl.DateTimeFormat(LOCALES[current()], options).format(date);
}

/** The sentence with its gaps filled: `say("readOnly.FileOf", { page })`. Numbers are formatted for the active language. */
export function say<K extends Key>(key: K, ...[gaps]: Gaps<K>): string {
  return fill(ALL[current()][key], gaps ?? {});
}

/** For whoever looks for something by its English name, whatever language the window speaks. */
export const inEnglish = (key: Key): string => en[key];

/** As it is said now and in English, if there is such a sentence; else nothing. */
export const sayIfAny = (key: string): string => (Object.hasOwn(en, key) ? `${say(key as Plain)} ${en[key as Key]}` : "");

/** The sentence for this number of things, `n` in it: `sayCount("kept.count", 3)`. */
export function sayCount<K extends Counted>(key: K, n: number, ...[gaps]: GapsOfCount<K>): string {
  const form = n === 1 ? "one" : "other";
  return fill(ALL[current()][`${key}.${form}`], { ...gaps, n });
}

const fill = (sentence: string, gaps: Readonly<Record<string, string | number>>): string =>
  sentence.replace(/\{(\w+)\}/g, (gap, name: string) => {
    const value = gaps[name];
    if (value === undefined) return gap;
    const text = typeof value === "number" ? sayNumber(value) : value;
    // in a Persian sentence a number or a Latin name stands by itself (FSI, PDI), else it takes the signs beside it along
    return languageNow() === "fa" ? `\u2068${text}\u2069` : text;
  });
