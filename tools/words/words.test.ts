import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, symlinkSync, writeFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { join, relative } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { SyntaxKind as K, type Node, type SourceFile } from "typescript/ast";
import * as is from "typescript/ast/is";
import { API } from "typescript/sync";
import { checkAll, generate, toTranslate } from "./words.ts";

// `ui/src/` uses bundler-style extensionless relative imports; resolve `.ts` for direct Node execution here.
registerHooks({
  resolve(specifier, context, nextResolve) {
    if (specifier.startsWith(".") && context.parentURL?.startsWith("file:") && !/\.[a-z]+$/i.test(specifier)) {
      const candidate = join(fileURLToPath(new URL(".", context.parentURL)), `${specifier}.ts`);
      if (existsSync(candidate)) return { shortCircuit: true, url: pathToFileURL(candidate).href };
    }
    return nextResolve(specifier, context);
  },
});

const { asciiDigits, compareWords, formatDate, inEnglish, langTag, say, sayCount, sayList, sayNumber, speakIn } = await import("../../ui/src/speech/index.ts");
type Language = "en" | "zh" | "fa";

const top = join(import.meta.dirname, "../..");

/** Copies `words/` into a scratch folder so each failure case can break one thing in isolation. */
function copyWords(): string {
  mkdirSync(join(top, "scratch/words"), { recursive: true });
  const dir = mkdtempSync(join(top, "scratch/words/test-"));
  after(() => rmSync(dir, { recursive: true }));
  cpSync(join(top, "words"), dir, { recursive: true });
  return dir;
}

/** One file of a copy of words/, changed. */
function change(dir: string, path: string, how: (text: string) => string): void {
  const file = join(dir, path);
  const before = readFileSync(file, "utf8");
  const now = how(before);
  assert.notEqual(now, before, `${path} is as it was`);
  writeFileSync(file, now);
}
const counts = (dir: string): [number, number] => {
  const { missing, stale } = checkAll(dir);
  return [missing.zh.length, stale.zh.size];
};

test("a sentence without a translation is said in English, in both generated files, and counted", () => {
  const dir = copyWords();
  const [missing, stale] = counts(dir);
  rmSync(join(dir, "zh/trash.txt")); // a whole file
  change(dir, "en/frame.txt", (t) => `${t}\nbox.brandNew = A new one\n`);
  change(dir, "en/dialogs.txt", (t) => `${t}\nclosing.brandNew = End {now}\n`);
  const trash = [...checkAll(dir).english.values()].filter((e) => e.file === "trash.txt").length;
  assert.deepEqual(counts(dir), [missing + trash + 2, stale]);
  generate(dir, join(dir, "made"), join(dir, "made/words.rs"));
  assert.match(readFileSync(join(dir, "made/zh.ts"), "utf8"), /"box\.brandNew": "A new one",\n/);
  assert.match(readFileSync(join(dir, "made/words.rs"), "utf8"), /InLanguage::Chinese => format!\("End \{now\}"\)/);
  assert.match(toTranslate(checkAll(dir)), /## words\/zh\/frame\.txt: add\n(.*\n)*?# en: A new one\nbox\.brandNew = \n/);
});

test("the signs that turn a line's direction stand in Rust as escapes, which rustc wants, and as they are in the window", () => {
  const dir = copyWords();
  const signs = [0x202a, 0x202b, 0x202c, 0x202d, 0x202e, 0x2066, 0x2067, 0x2068, 0x2069].map((n) => String.fromCodePoint(n)).join("");
  change(dir, "en/dialogs.txt", (t) => `${t}\nclosing.plain = a${signs}\nclosing.gapped = ${signs} {now}\n`);
  generate(dir, join(dir, "made"), join(dir, "made/words.rs"));
  const rust = readFileSync(join(dir, "made/words.rs"), "utf8");
  assert.doesNotMatch(rust, /[\u202A-\u202E\u2066-\u2069]/);
  const escaped = "\\u{202A}\\u{202B}\\u{202C}\\u{202D}\\u{202E}\\u{2066}\\u{2067}\\u{2068}\\u{2069}";
  assert.ok(rust.includes(`"a${escaped}"`) && rust.includes(`"${escaped} {now}"`));
  assert.ok(readFileSync(join(dir, "made/en.ts"), "utf8").includes(`a${signs}`));
});

test("a changed English sentence is to be looked at; with other gaps it is missing, and nothing is refused", () => {
  const dir = copyWords();
  const [missing, stale] = counts(dir);
  change(dir, "en/trash.txt", (t) => t.replace(/^trash\.close = .*$/m, "trash.close = Shut it"));
  assert.deepEqual(counts(dir), [missing, stale + 1]);
  assert.notEqual(checkAll(dir).words.zh.get("trash.close"), "Shut it", "the translation is still said");
  change(dir, "en/trash.txt", (t) => t.replace(/^trash\.close = .*$/m, "trash.close = Shut {name}"));
  assert.deepEqual(counts(dir), [missing + 1, stale]);
  assert.equal(checkAll(dir).words.zh.get("trash.close"), "Shut {name}");
  assert.match(toTranslate(checkAll(dir)), /in place of this one.*\n# en: Shut \{name\}\ntrash\.close = /);
});

test("refused: a key without an English sentence, gaps that are not the sentence's, a line that is none", () => {
  const refuses = (path: string, how: (text: string) => string, why: RegExp): void => {
    const dir = copyWords();
    change(dir, path, how);
    assert.throws(() => checkAll(dir), why);
  };
  const line = (with_: string) => (t: string) => t.replace(/^trash\.close = .*$/m, with_);
  refuses("en/trash.txt", line(""), /zh\/trash\.txt:\d+ \(trash\.close\): no English sentence has this key: delete this line/);
  refuses("fa/trash.txt", line("trash.close = {extra}"), /its gaps \[extra\] are not those of the English sentence \[\]/);
  refuses("zh/trash.txt", line("trash.close =  "), /empty sentence for trash\.close/);
  refuses("zh/trash.txt", line("trash.close"), /no "key = sentence"/);
  refuses("fa/trash.txt", line("trash.close = {"), /stray or invalid brace/);
  refuses("zh/trash.txt", (t) => t.replace(/^# en: .*\n(?=trash\.close )/m, ""), /the line above it must be "# en: "/);
  refuses("en/worked.txt", (t) => `${t}\ntrash.close = twice\n`, /already defined/);
});

test("a release is refused while anything is to be translated", () => {
  const dir = copyWords();
  const run = () => spawnSync(process.execPath, [join(import.meta.dirname, "words.ts"), "--release", dir], { encoding: "utf8" });
  change(dir, "en/frame.txt", (t) => `${t}\nbox.brandNew = A new one\n`);
  assert.equal(run().status, 1);
  assert.match(run().stdout, /not translated: zh \d+, fa \d+; to be looked at: zh \d+, fa \d+/);
  const all = copyWords();
  for (const lang of ["en", "zh", "fa"]) for (const file of readdirSync(join(all, lang))) rmSync(join(all, lang, file));
  writeFileSync(join(all, "en/a.txt"), "a.b = Yes\n");
  writeFileSync(join(all, "zh/a.txt"), "# en: Yes\na.b = 是\n");
  writeFileSync(join(all, "fa/a.txt"), "# en: Yes\na.b = بله\n");
  assert.equal(spawnSync(process.execPath, [join(import.meta.dirname, "words.ts"), "--release", all]).status, 0);
});

test("file syntax keys and autonyms are never translated", () => {
  const { words, stale } = checkAll(join(top, "words"));
  const mustKeep: readonly (readonly [string, readonly string[]])[] = [
    ["command.editor/state-todo", ["TODO"]],
    ["command.editor/state-doing", ["DOING"]],
    ["command.editor/state-done", ["DONE"]],
    ["command.editor/state-later", ["LATER"]],
    ["command.editor/state-now", ["NOW"]],
    ["command.editor/state-waiting", ["WAITING"]],
    ["command.editor/state-canceled", ["CANCELED"]],
    ["setting.workflow.now", ["LATER, NOW, DONE"]],
    ["setting.workflow.todo", ["TODO, DOING, DONE"]],
    ["setting.kind.Markdown", ["Markdown"]],
    ["setting.kind.Org", ["Org"]],
    ["setting.language.English", ["English"]],
    ["setting.language.Chinese", ["简体中文"]],
    ["setting.language.Persian", ["فارسی"]],
    ["settings.unknownSign", ["<name>", "<date>", "<time>"]],
    ["template.blanks", ["<% today %>", "<% tomorrow %>", "<% yesterday %>", "<% time %>", "<% current page %>"]],
    ["trash.text", ["logseq/.recycle"]],
    ["refused.SettingsBroken", ["logseq/config.edn"]],
    ["calculated.fixed", ["PI", "E"]],
    ["capture.key.command", ["tine-next capture"]],
  ];
  for (const [key, tokens] of mustKeep) {
    for (const lang of ["zh", "fa"] as const) {
      if (stale[lang].has(key)) continue; // counted, and for the next pass of translating
      const text = words[lang].get(key)!;
      for (const token of tokens) assert.ok(text.includes(token), `${lang}/${key} must keep ${token}: ${text}`);
    }
  }
});

/** Walks a TypeScript AST and reports any hardcoded English UI text or sentence left in code. */
function findEnglishInSource(sf: SourceFile, file: string): string[] {
  const found: string[] = [];
  const lineOf = (n: Node): number => sf.text.slice(0, n.getStart(sf)).split("\n").length;
  const UI_ATTR = /^(aria-label|placeholder|title|alt|abbr)$/;
  const DOM_TEXT = /^(textContent|innerText|title|ariaLabel|placeholder)$/;
  const CLASS_ATTR = /^(class|className)$/;
  const isCssClassContext = (n: Node): boolean => {
    const p = n.parent;
    if (!p) return false;
    if (is.isJsxAttribute(p) && CLASS_ATTR.test(p.name.getText(sf))) return true;
    if (is.isJsxExpression(p) && p.parent && is.isJsxAttribute(p.parent) && CLASS_ATTR.test(p.parent.name.getText(sf))) return true;
    if (is.isBinaryExpression(p) && is.isPropertyAccessExpression(p.left) && p.left.name.text === "className") return true;
    if (is.isPropertyAssignment(p) && is.isIdentifier(p.name) && CLASS_ATTR.test(p.name.text)) return true;
    if (is.isConditionalExpression(p)) return isCssClassContext(p);
    if (is.isCallExpression(p)) {
      const callee = p.expression.getText(sf);
      if (/\.(querySelector|querySelectorAll|closest|matches|add|remove|toggle|split)$/.test(callee)) return true;
      if (callee === "put" && p.arguments[1] === n) return true;
      if (callee === "names.push") return true;
    }
    if (is.isArrayLiteralExpression(p) && p.parent && is.isPropertyAccessExpression(p.parent) && p.parent.parent && is.isCallExpression(p.parent.parent)) {
      if (p.parent.parent.getText(sf).includes("Decoration.mark")) return true;
    }
    if (is.isVariableDeclaration(p) && is.isIdentifier(p.name) && p.name.text === "embed" && file.endsWith("glass/look.ts")) return true;
    return false;
  };
  const isIgnoredString = (n: Node, text: string): boolean => {
    if (text === "– Tine Next") return true;
    if (/^@(layer|scope) [^"]*\{$|^@scope /.test(text)) return true; // how a part of a style sheet begins
    if (text.startsWith("Guide/")) return true; // the name of a page of the Guide, which is in English
    if (/^<[a-z]+( (role|dir)="[a-z]*"?)+>?$/.test(text)) return true; // an opening tag, with nothing in it that is said
    if (/^(E+|do|d+|M+|y+)([ ,.-]+(E+|do|d+|M+|y+))+$/.test(text)) return true; // how a day is written, in a pattern
    if (/no-repeat;|margin-right:|display:inline-block/.test(text)) return true;
    let cur: Node | undefined = n.parent;
    while (cur) {
      if (is.isImportDeclaration(cur) || is.isExportDeclaration(cur) || is.isTypeNode(cur)) return true;
      cur = cur.parent;
    }
    if (isCssClassContext(n)) return true;
    if (file.endsWith("glass/code-language.ts")) return true; // names of programming languages, none is said
    // Technical token lists (HTML tag names, syntax language names)
    if (/^[A-Z]+( [A-Z]+)+$/.test(text) || /^bash c c\+\+/.test(text)) return true;
    return false;
  };

  const visit = (n: Node): void => {
    if (is.isJsxText(n)) {
      const t = n.text.trim();
      if (/[A-Za-z]{2,}/.test(t)) found.push(`${file}:${lineOf(n)} JsxText ${JSON.stringify(t)}`);
    } else if (is.isJsxAttribute(n) && UI_ATTR.test(n.name.getText(sf)) && n.initializer) {
      const val = is.isJsxExpression(n.initializer) ? n.initializer.expression : n.initializer;
      if (val && (is.isStringLiteral(val) || is.isNoSubstitutionTemplateLiteral(val)) && /[A-Za-z]{2,}/.test(val.text)) {
        found.push(`${file}:${lineOf(n)} ${n.name.getText(sf)}=${JSON.stringify(val.text)}`);
      }
    } else if (is.isBinaryExpression(n) && n.operatorToken.kind === K.EqualsToken && is.isPropertyAccessExpression(n.left)) {
      const prop = n.left.name.text;
      if (DOM_TEXT.test(prop) && (is.isStringLiteral(n.right) || is.isNoSubstitutionTemplateLiteral(n.right)) && /[A-Za-z]{2,}/.test(n.right.text)) {
        found.push(`${file}:${lineOf(n)} .${prop}=${JSON.stringify(n.right.text)}`);
      }
    } else if (is.isCallExpression(n) && is.isPropertyAccessExpression(n.expression) && n.expression.name.text === "setAttribute") {
      const [attr, val] = n.arguments;
      if (attr && val && is.isStringLiteral(attr) && UI_ATTR.test(attr.text) && (is.isStringLiteral(val) || is.isNoSubstitutionTemplateLiteral(val)) && /[A-Za-z]{2,}/.test(val.text)) {
        found.push(`${file}:${lineOf(n)} setAttribute(${JSON.stringify(attr.text)}, ${JSON.stringify(val.text)})`);
      }
    } else if (is.isStringLiteral(n) || is.isNoSubstitutionTemplateLiteral(n)) {
      const t = n.text.trim();
      if (/\b[A-Za-z]{2,}\s+[A-Za-z]{2,}\b/.test(t) && !isIgnoredString(n, t)) {
        found.push(`${file}:${lineOf(n)} string ${JSON.stringify(t)}`);
      }
    } else if (is.isTemplateHead(n) || is.isTemplateMiddle(n) || is.isTemplateTail(n)) {
      const t = n.text.trim();
      if (/\b[A-Za-z]{2,}\s+[A-Za-z]{2,}\b/.test(t) && !isIgnoredString(n, t) && !/;\s*--/.test(t)) {
        found.push(`${file}:${lineOf(n)} template ${JSON.stringify(t)}`);
      }
    }
    n.forEachChild(visit);
  };
  sf.forEachChild(visit);
  return found;
}

function walkTs(dir: string): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    if (entry === "generated" || entry === "near") continue;
    const full = join(dir, entry);
    if (statSync(full).isDirectory()) out.push(...walkTs(full));
    else if (/\.tsx?$/.test(entry) && !/\.test\.tsx?$/.test(entry)) out.push(full);
  }
  return out;
}

test("no English sentence is left in ui/src/shell or ui/src/surface", () => {
  const api = new API({ cwd: top });
  try {
    const config = api.parseConfigFile(join(top, "ui/tsconfig.json"));
    const program = api.createProgram(config.fileNames, config.options);
    const files = [...walkTs(join(top, "ui/src/shell")), ...walkTs(join(top, "ui/src/surface"))];
    const violations: string[] = [];
    for (const full of files) {
      const sf = program.getSourceFile(full);
      if (sf) violations.push(...findEnglishInSource(sf, relative(top, full)));
    }
    assert.deepEqual(violations, [], `English text left in UI code:\n${violations.join("\n")}`);
  } finally {
    api.close();
  }
});

test("English-in-code check refuses JSX text, UI attributes, DOM text, and prose strings", () => {
  mkdirSync(join(top, "scratch/words"), { recursive: true });
  const dir = mkdtempSync(join(top, "scratch/words/code-"));
  after(() => rmSync(dir, { recursive: true }));
  mkdirSync(join(dir, "ui/src/shell"), { recursive: true });
  copyFileSync(join(top, "ui/tsconfig.json"), join(dir, "ui/tsconfig.json"));
  symlinkSync(join(top, "node_modules"), join(dir, "node_modules"));
  const bad = join(dir, "ui/src/shell/bad.tsx");
  writeFileSync(
    bad,
    [
      "export function Bad(el: HTMLElement, n: number) {",
      '  el.textContent = "Loading";',
      '  el.setAttribute("aria-label", "Close");',
      '  const msg = "Nothing was changed.";',
      '  const tpl = `Saved ${n} pages now`;',
      '  return <button title="Save all">Save</button>;',
      "}",
    ].join("\n"),
  );
  const api = new API({ cwd: dir });
  try {
    const program = api.createProgram([bad], { jsx: 1 });
    const sf = program.getSourceFile(bad)!;
    const found = findEnglishInSource(sf, "bad.tsx");
    assert.ok(found.some((m) => m.includes('.textContent="Loading"')), `missed textContent: ${found}`);
    assert.ok(found.some((m) => m.includes('setAttribute("aria-label", "Close")')), `missed setAttribute: ${found}`);
    assert.ok(found.some((m) => m.includes('string "Nothing was changed."')), `missed prose string: ${found}`);
    assert.ok(found.some((m) => m.includes('template "pages now"')), `missed template prose: ${found}`);
    assert.ok(found.some((m) => m.includes('title="Save all"')), `missed title attr: ${found}`);
    assert.ok(found.some((m) => m.includes('JsxText "Save"')), `missed JsxText: ${found}`);
  } finally {
    api.close();
  }
});

test("GUI-facing Rust dialogs and notices use words:: rather than hardcoded English sentences", () => {
  const checked = [
    "crates/doors/src/bringing.rs",
    "crates/doors/src/windows.rs",
    "crates/doors/src/holder.rs",
    "app/src/main.rs",
  ];
  const violations: string[] = [];
  for (const rel of checked) {
    const lines = readFileSync(join(top, rel), "utf8").split("\n");
    lines.forEach((line, idx) => {
      if (line.trimStart().startsWith("//")) return;
      if (/(NotYet\s*\{|LastQuestion\s*\{|MessageDialog::new|add_button\()/.test(line) && /"[A-Za-z]{2,}[\s.,!?]/.test(line)) {
        violations.push(`${rel}:${idx + 1}: ${line.trim()}`);
      }
    });
  }
  assert.deepEqual(violations, []);
});

test("speech formats counts, numbers, dates, lists and sorting for en, zh and fa", () => {
  let lang: Language = "en";
  let chosen = true;
  speakIn(() => lang, () => chosen);

  // English
  assert.equal(langTag(), "en");
  assert.equal(sayCount("backups.files", 0), "0 files");
  assert.equal(sayCount("backups.files", 1), "1 file");
  assert.equal(sayCount("backups.files", 1234), "1,234 files");
  assert.equal(sayCount("query.count", 20003), "20,003 results");
  assert.equal(sayList(["A", "B", "C"]), "A, B, C");

  // Simplified Chinese
  lang = "zh";
  assert.equal(langTag(), "zh-CN");
  assert.equal(sayCount("backups.files", 0), "0 个文件");
  assert.equal(sayCount("backups.files", 1), "1 个文件");
  assert.equal(sayCount("backups.files", 1234), "1,234 个文件");
  assert.equal(sayList(["甲", "乙"]), "甲、乙");
  assert.equal(inEnglish("settings.name"), "Settings");

  // Persian (Gregorian calendar with Persian month names & digits, n=0 uses .other not .one!)
  lang = "fa";
  assert.equal(langTag(), "fa");
  // what is put into a Persian sentence stands by itself (FSI, PDI)
  assert.equal(sayCount("backups.files", 0), "\u2068۰\u2069 فایل");
  assert.equal(sayCount("backups.files", 1), "۱ فایل"); // written out in the sentence
  assert.equal(sayCount("backups.files", 1234), "\u2068۱٬۲۳۴\u2069 فایل");
  assert.equal(sayNumber(2026), "۲٬۰۲۶");
  assert.equal(asciiDigits("۱۴:۳۰"), "14:30");
  assert.equal(sayList(["الف", "ب"]), "الف، ب");
  const july = formatDate(new Date(2026, 6, 7), { month: "long", year: "numeric" });
  assert.match(july, /ژوئیه/);
  assert.match(july, /۲۰۲۶/);
  assert.equal(inEnglish("settings.name"), "Settings");
  assert.ok(compareWords("صفحه ۲", "صفحه ۱۰") < 0);
});

test("names are sorted by the system's language unless one is chosen for Tine", () => {
  let chosen = false;
  speakIn(() => "en", () => chosen);
  const system = Object.getOwnPropertyDescriptor(globalThis, "navigator")!;
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { language: "sv-SE" } });
  try {
    assert.ok(compareWords("z", "ö") < 0, "Swedish has ö behind z");
    assert.ok(compareWords("Page 2", "Page 10") < 0);
    chosen = true;
    assert.ok(compareWords("z", "ö") > 0, "English has it beside o");
  } finally {
    Object.defineProperty(globalThis, "navigator", system);
  }
});
