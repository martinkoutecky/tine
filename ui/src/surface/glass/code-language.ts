// Which language is meant by the word behind a fence (chapter 03). The languages and their names are those of CodeMirror; the
// list of them, and each of them, is loaded when it is first asked for.
import type { Language, LanguageDescription } from "@codemirror/language";

/** Names that the list lacks, as people write them. */
const ALSO: ReadonlyMap<string, string> = new Map([["python3", "python"], ["golang", "go"], ["console", "shell"], ["jsonc", "json"], ["postgres", "postgresql"], ["elisp", "common lisp"]]);
/** For words that are no code. */
const NONE: ReadonlySet<string> = new Set(["", "text", "txt", "plain", "plaintext", "calc"]);

/** The word itself, of all that stands behind the fence. */
const wordOf = (info: string): string => (/^[^\s,{]*/.exec(info.trim())?.[0] ?? "").toLowerCase();

/** null: it is none, or nobody knows it. */
export async function describe(info: string): Promise<LanguageDescription | null> {
  const word = wordOf(info);
  if (NONE.has(word)) return null;
  const { languages } = await import("@codemirror/language-data");
  const named = (name: string): LanguageDescription | undefined => languages.find((l) => l.name.toLowerCase() === name || l.alias.includes(name));
  const other = ALSO.get(word);
  return named(word) ?? (other === undefined ? undefined : named(other)) ?? languages.find((l) => l.extensions.includes(word)) ?? null;
}

/** If it can't be loaded, that is an error, and the next one who asks tries again. */
export async function languageOf(info: string): Promise<Language | null> {
  const found = await describe(info);
  return found && (await found.load()).language;
}
