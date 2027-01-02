// words.ts WORDS_DIR TS_DIR FILE.rs: makes of the sentences of the interface what the window and the core read (17, H10).
// words.ts --missing WORDS_DIR prints what is to be translated; --release WORDS_DIR fails unless everything is.
// words/en holds every sentence: lines `key = sentence with {gaps}`; `#` begins a comment. words/zh and words/fa hold what
// is translated, by key (in which file of theirs does not matter), each under the English sentence it was made from:
//     # en: Move the block up
//     command.editor/move-block-up = 上移块
// Whoever writes an English sentence writes nothing else: without a translation the English one is written into the other
// languages' generated files and counted as missing, as is a translation whose gaps are not the English sentence's any more.
// A translation whose English has changed otherwise is still said, and counted as "to be looked at". Refused: broken lines,
// a key that no English sentence has, gaps that are not those of its `# en:` line.
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

export const LANGUAGES = ["en", "zh", "fa"] as const;
export type Language = (typeof LANGUAGES)[number];
type Translated = Exclude<Language, "en">;
const TRANSLATED: readonly Translated[] = ["zh", "fa"];

/** What the app itself says in the active language. */
const OF_APP = /^(closing|adding|cannot|device|diagnostic|graph|link|plainStart|publish\.why|tray\.menu)\.|^capture\.name$/;
/** What the command line says (English). */
const OF_CLI = /^(refused|readOnly|queries|publish\.cli)\./;
/** What stands in a website beside the notes, in the active language, found by its key. */
const OF_SITE = /^(site\.|box\.|field\.[A-Z]|worked\.(hours|minutes)|take\.label|queries\.(NotRun|LeftOut)|query\.(title|empty|sampled|count)|seek\.of|print\.label|reference\.isGone|block\.empty$|computed\.off$)/;

const VARIANT: Readonly<Record<Language, string>> = {
  en: "InLanguage::English",
  zh: "InLanguage::Chinese",
  fa: "InLanguage::Persian",
};

/** Sorted unique `{gap}` names; throws on empty `{}` or unmatched braces. */
export function gapsOf(sentence: string, where: string): string[] {
  const withoutValid = sentence.replace(/\{(\w+)\}/g, "");
  if (/[{}]/.test(withoutValid)) throw new Error(`${where}: stray or invalid brace in ${JSON.stringify(sentence)}`);
  return [...new Set([...sentence.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!))].sort();
}

export interface Entry {
  readonly sentence: string;
  /** What its `# en:` line says, if the line above it is one. */
  readonly from: string | null;
  readonly file: string;
  readonly line: number;
}

/** The sentences of one folder by their keys; what is wrong with a line goes into `errors`. */
export function readLanguage(folder: string, errors: string[]): Map<string, Entry> {
  const entries = new Map<string, Entry>();
  for (const file of readdirSync(folder).filter((f) => f.endsWith(".txt")).sort()) {
    const raw = readFileSync(join(folder, file), "utf8").split("\n").map((l) => l.replace(/\r$/, ""));
    for (const [i, line] of raw.entries()) {
      if (!line || line.startsWith("#")) continue;
      const where = `${folder}/${file}:${i + 1}`;
      const match = /^(\S+)\s*=(.*)$/.exec(line);
      if (!match) {
        errors.push(`${where}: no "key = sentence": ${line}`);
        continue;
      }
      const [key, sentence] = [match[1]!, match[2]!.trim()];
      const before = entries.get(key);
      if (!sentence) errors.push(`${where}: empty sentence for ${key}`);
      else if (before) errors.push(`${where}: ${key} already defined in ${before.file}:${before.line}`);
      else entries.set(key, { sentence, from: /^# en:(.*)$/.exec(raw[i - 1] ?? "")?.[1]!.trim() ?? null, file, line: i + 1 });
    }
  }
  return entries;
}

export interface Checked {
  /** Every sentence in every language: the English one where there is no translation to say. */
  readonly words: Readonly<Record<Language, ReadonlyMap<string, string>>>;
  readonly english: ReadonlyMap<string, Entry>;
  /** No translation, or one whose gaps don't fit the sentence that stands now: that one stands in `outdated`, too. */
  readonly missing: Readonly<Record<Translated, readonly string[]>>;
  readonly outdated: Readonly<Record<Translated, ReadonlyMap<string, Entry>>>;
  /** Still said, but made from another English sentence than the one that stands now. */
  readonly stale: Readonly<Record<Translated, ReadonlyMap<string, Entry>>>;
}

export function checkAll(wordsRoot: string): Checked {
  const errors: string[] = [];
  const gaps = (sentence: string, where: string): string | null => {
    try {
      return gapsOf(sentence, where).join(", ");
    } catch (e) {
      errors.push((e as Error).message);
      return null;
    }
  };
  const english = readLanguage(join(wordsRoot, "en"), errors);
  const inEnglish = new Map([...english].map(([key, e]) => [key, e.sentence]));
  for (const [key, e] of english) gaps(e.sentence, `${wordsRoot}/en/${e.file}:${e.line} (${key})`);
  const words = { en: inEnglish, zh: new Map(inEnglish), fa: new Map(inEnglish) };
  const missing: Record<Translated, string[]> = { zh: [], fa: [] };
  const outdated = { zh: new Map<string, Entry>(), fa: new Map<string, Entry>() };
  const stale = { zh: new Map<string, Entry>(), fa: new Map<string, Entry>() };
  for (const lang of TRANSLATED) {
    const theirs = readLanguage(join(wordsRoot, lang), errors);
    for (const [key, e] of theirs) {
      const where = `${wordsRoot}/${lang}/${e.file}:${e.line} (${key})`;
      const now = english.get(key);
      if (!now) errors.push(`${where}: no English sentence has this key: delete this line and the "# en:" line above it`);
      else if (e.from === null) errors.push(`${where}: the line above it must be "# en: " and the English sentence it was made from`);
      else {
        const [had, has, wanted] = [gaps(e.from, where), gaps(e.sentence, where), gaps(now.sentence, where)];
        if (had !== null && has !== null && had !== has) errors.push(`${where}: its gaps [${has}] are not those of the English sentence [${had}]`);
        if (has !== wanted) outdated[lang].set(key, e);
        else {
          words[lang].set(key, e.sentence);
          if (e.from !== now.sentence) stale[lang].set(key, e);
        }
      }
    }
    missing[lang] = [...english.keys()].filter((key) => !theirs.has(key) || outdated[lang].has(key));
  }
  if (errors.length) throw new Error(`words check failed (${errors.length}):\n${errors.slice(0, 40).join("\n")}`);
  return { words, english, missing, outdated, stale };
}

/** How much is left to translate, in one line. */
export function leftOf({ missing, stale }: Checked): string {
  const each = (count: (lang: Translated) => number): string => TRANSLATED.map((lang) => `${lang} ${count(lang)}`).join(", ");
  return `words: not translated: ${each((l) => missing[l].length)}; to be looked at: ${each((l) => stale[l].size)}`;
}

export const isAllTranslated = ({ missing, stale }: Checked): boolean => TRANSLATED.every((l) => !missing[l].length && !stale[l].size);

/** What is to be translated, ready to be filled in and put into the files. */
export function toTranslate({ english, missing, outdated, stale }: Checked): string {
  const out: string[] = [];
  for (const lang of TRANSLATED) {
    let file = "";
    for (const key of missing[lang].filter((key) => !outdated[lang].has(key))) {
      const e = english.get(key)!;
      if (e.file !== file) out.push("", `## words/${lang}/${(file = e.file)}: add`);
      out.push(`# en: ${e.sentence}`, `${key} = `);
    }
    for (const [key, old] of [...outdated[lang], ...stale[lang]]) {
      out.push("", `## words/${lang}/${old.file}, line ${old.line}: in place of this one, made from: ${old.from}`);
      out.push(`# en: ${english.get(key)!.sentence}`, `${key} = ${old.sentence}`);
    }
  }
  return out.join("\n");
}

const MADE = "// Made from words/ by `bin/make words`. Don't edit.";
/** So long may a line of Rust be (ignoring zero-width marks like ZWNJ, matching rustfmt). */
const LINE = 120;
const width = (line: string): number => [...line.replace(/[\u200B-\u200F\u202A-\u202E\u2060-\u2069\uFEFF]/g, "")].length;
/** `refused.NoAnswer` is `refused_no_answer`. */
const snake = (key: string): string => key.replace(/\.?([A-Z])/g, "_$1").replaceAll(".", "_").toLowerCase();

/** A sentence as a Rust literal. rustc refuses the signs that turn a line's direction when they stand in it as they are. */
const rustText = (sentence: string): string =>
  JSON.stringify(sentence).replace(/[\u202A-\u202E\u2066-\u2069]/g, (sign) => `\\u{${sign.codePointAt(0)!.toString(16).toUpperCase()}}`);

function rustExpr(sentence: string, hasGaps: boolean, indent: number): string {
  const text = rustText(sentence);
  const inOne = hasGaps ? `format!(${text})` : `${text}.into()`;
  const pad = " ".repeat(indent);
  const inner = " ".repeat(indent + 4);
  return hasGaps && width(inOne) + indent > LINE ? `format!(\n${inner}${text}\n${pad})` : inOne;
}

function rustCli([key, sentence]: [string, string]): string {
  const gaps = [...new Set([...sentence.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!))];
  const body = rustExpr(sentence, gaps.length > 0, 4);
  return `pub(crate) fn ${snake(key)}(${gaps.map((g) => `${g}: &str`).join(", ")}) -> String {\n    ${body}\n}`;
}

function rustApp(key: string, all: Checked["words"]): string {
  const gaps = [...new Set([...all.en.get(key)!.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!))];
  const params = ["language: InLanguage", ...gaps.map((g) => `${g}: &str`)].join(", ");
  const arms = LANGUAGES.map((lang) => {
    const sentence = all[lang].get(key)!;
    const text = rustText(sentence);
    if (!gaps.length) {
      const single = `        ${VARIANT[lang]} => ${text},`;
      return width(single) <= LINE ? single : `        ${VARIANT[lang]} => {\n            ${text}\n        }`;
    }
    const single = `        ${VARIANT[lang]} => format!(${text}),`;
    return width(single) <= LINE ? single : `        ${VARIANT[lang]} => format!(\n            ${text}\n        ),`;
  });
  const end = gaps.length ? "    }" : "    }\n    .into()";
  return `pub(crate) fn ${snake(key)}(${params}) -> String {\n    match language {\n${arms.join("\n")}\n${end}\n}`;
}

function rustSite(keys: readonly string[], all: Checked["words"]): string {
  const arm = (key: string): string => {
    const words = LANGUAGES.map((lang) => rustText(all[lang].get(key)!));
    return `        ${JSON.stringify(key)} => [${words.join(", ")}],`;
  };
  const arms = keys.filter((key) => OF_SITE.test(key)).map(arm);
  const head = `#[rustfmt::skip]\npub(crate) fn of_site(language: InLanguage, key: &str) -> &'static str {`;
  return `${head}\n    let words = match key {\n${arms.join("\n")}\n        _ => unreachable!("no such words: {key}"),\n    };\n    words[language as usize]\n}`;
}

function write(file: string, lines: readonly string[]): void {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${[MADE, ...lines].join("\n")}\n`);
}

export function generate(wordsRoot: string, tsDir: string, rsFile: string): Checked {
  const checked = checkAll(wordsRoot);
  const all = checked.words;
  const keys = [...all.en.keys()].sort((a, b) => (a < b ? -1 : 1));
  for (const lang of LANGUAGES) {
    const entries = keys.map((key) => `  ${JSON.stringify(key)}: ${JSON.stringify(all[lang].get(key)!)},`);
    write(join(tsDir, `${lang}.ts`), [`export const ${lang} = {`, ...entries, "} as const;"]);
  }
  const rsLines: string[] = ["use crate::device::InLanguage;"];
  for (const key of keys) {
    if (OF_APP.test(key)) rsLines.push(rustApp(key, all));
    else if (OF_CLI.test(key)) rsLines.push(rustCli([key, all.en.get(key)!]));
  }
  rsLines.push(rustSite(keys, all));
  write(rsFile, rsLines);
  return checked;
}

if (import.meta.main) {
  const args = process.argv.slice(2);
  const [first, from] = args;
  if (first === "--missing" && from) console.log(toTranslate(checkAll(from)));
  else if (first === "--release" && from) {
    const checked = checkAll(from);
    console.log(leftOf(checked));
    if (!isAllTranslated(checked)) {
      console.error(`words: a release needs every sentence translated: node tools/words/words.ts --missing ${from}`);
      process.exitCode = 1;
    }
  } else {
    const [wordsRoot, tsDir, rs] = args;
    if (!wordsRoot || !tsDir || !rs) throw new Error("words.ts WORDS_DIR TS_DIR FILE.rs");
    const checked = generate(wordsRoot, tsDir, rs);
    console.log(leftOf(checked) + (isAllTranslated(checked) ? "" : " (said in English till then; bin/make words --missing lists them)"));
  }
}
