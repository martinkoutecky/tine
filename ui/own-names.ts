// Each part of the shell has names of its own. The sheet that `x.tsx` takes in (`import "./x.css"`) speaks of what is made there, and
// no other sheet reaches the same words there: whoever writes a new part takes the name that lies nearest, and needs to know none of the
// others (design/26-look.md). The build does it, and the page's own classes stay as they are written: each element says in `data-made`
// which file made it, and `.head` in `x.css` becomes `.head:where([data-made="x"])`, which is as strong as before. A class that `x.tsx`
// gives to an element of another part is followed by a second one, `head·x`. What all have is in `common.css`: those names are nobody's
// own. A sheet that says something of another part names it: `.picture:of(parts/icon)`, and of the text, `.row:of(text)`.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { parseAst, type Plugin } from "vite";

const SHELL = "ui/src/shell";
/** The sheets of what all have; who lies over whom is told by a mark, not by a name. */
const COMMON = ["common", "parts/over"];
const TEXT = "ui/src/surface/glass/glass.css";
/** It is a page of its own, with a sheet of its own. */
const isOtherPage = (name: string): boolean => name.startsWith("pdf/");

export interface Wrong { readonly file: string; readonly line: number; readonly what: string }
interface Node { readonly type: string; readonly start: number; readonly end: number; readonly [key: string]: unknown }
/** What a file makes: where its elements begin, and the words it writes as their classes. */
interface Made {
  /** Behind the name of each element. */
  readonly elements: number[];
  readonly created: Node[];
  /** Elements, whoever made them, to which it gives a class while it runs. */
  readonly touched: Node[];
  /** Words given to elements made here. */
  readonly names: Set<string>;
  /** Texts whose words are given to an element that another file makes. */
  readonly handed: Node[];
  /** The sheets it takes in, as it writes them. */
  readonly takes: string[];
  /** What it gives as a class that only shows while it runs. */
  readonly unread: string[];
  /** It writes elements as a text (`innerHTML`): those have no mark, and its sheets hold for what has none. */
  isLoose: boolean;
}
interface Part extends Made { readonly name: string; readonly source: string; readonly handedNames: Set<string>; readonly sheets: string[]; /** Words that a sheet of its own says something of. */ readonly own: Set<string> }
export interface Parts {
  readonly all: Map<string, Part>;
  /** The files that take a sheet in, by the sheet's name: its names are theirs. */
  readonly of: Map<string, Part[]>;
  readonly owners: Map<string, Part[]>;
  readonly common: Set<string>;
  /** What the text has (glass.css). */
  readonly inText: Set<string>;
  /** Words of a part that a sheet of another one names. */
  readonly asked: Set<string>;
}

const isNode = (it: unknown): it is Node => typeof it === "object" && it !== null && typeof (it as Node).type === "string";
function walk(node: Node, visit: (node: Node) => void): void {
  visit(node);
  for (const value of Object.values(node)) for (const child of Array.isArray(value) ? value : [value]) if (isNode(child)) walk(child, visit);
}
/** The texts that an expression can come to; what can't be known here stands for itself. */
function textsOf(node: Node | null | undefined): Node[] {
  switch (node?.type) {
    case "Literal": return typeof node.value === "string" ? [node] : [];
    case "TemplateLiteral": return [...(node.quasis as Node[]), ...(node.expressions as Node[]).flatMap(textsOf)];
    case "ConditionalExpression": return [...textsOf(node.consequent as Node), ...textsOf(node.alternate as Node)];
    case "LogicalExpression": return [...(node.operator === "&&" ? [] : textsOf(node.left as Node)), ...textsOf(node.right as Node)];
    case "BinaryExpression": return [...textsOf(node.left as Node), ...textsOf(node.right as Node)];
    case "ArrayExpression": return (node.elements as Node[]).flatMap(textsOf);
    case "SpreadElement": return textsOf(node.argument as Node);
    case "JSXExpressionContainer":
    case "ParenthesizedExpression":
    case "TSAsExpression":
    case "TSNonNullExpression": return textsOf(node.expression as Node);
    case "ObjectExpression": return (node.properties as Node[]).flatMap((one) => (!isNode(one.key) ? [one] : one.computed ? textsOf(one.key) : [{ ...one.key, isKey: true, isShort: one.shorthand }]));
    case undefined: return [];
    default: return [node!];
  }
}
const textOf = (node: Node): string => String(node.type === "Identifier" ? node.name : node.type === "TemplateElement" ? (node.value as { cooked: string }).cooked : node.value);
const isText = (node: Node): boolean => node.isKey === true || node.type === "TemplateElement" || (node.type === "Literal" && typeof node.value === "string");
const wordsOf = (node: Node): string[] => textOf(node).split(/\s+/).filter(Boolean);

function madeIn(source: string, isJsx: boolean): Made {
  const made: Made = { elements: [], created: [], touched: [], names: new Set(), handed: [], takes: [], unread: [], isLoose: false };
  const name = (node: Node): void => (isText(node) ? wordsOf(node).forEach((word) => made.names.add(word)) : void made.unread.push(source.slice(node.start, node.end)));
  const nameOf = (node: unknown): string => (isNode(node) ? String((node as Node).name ?? "") : "");
  walk(parseAst(source, { lang: isJsx ? "tsx" : "ts" }) as unknown as Node, (node) => {
    if (node.type === "ImportDeclaration" && /^\..*\.css$/.test(textOf(node.source as Node))) made.takes.push(textOf(node.source as Node));
    if (node.type === "JSXOpeningElement") {
      const tag = node.name as Node;
      const isMine = /^[a-z]/.test(nameOf(tag)) || nameOf(tag) === "Dynamic";
      if (isMine) made.elements.push(((node.typeArguments as Node | null) ?? tag).end);
      for (const one of node.attributes as Node[]) {
        if (one.type !== "JSXAttribute" || !/^class(List)?$/.test(nameOf(one.name))) continue;
        for (const text of textsOf(one.value as Node)) isMine ? name(text) : isText(text) && made.handed.push(text);
      }
    } else if (node.type === "AssignmentExpression") {
      const left = node.left as Node;
      if (left.type !== "MemberExpression") return;
      if (/^(inner|outer)HTML$/.test(nameOf(left.property))) made.isLoose = true;
      if (nameOf(left.property) !== "className") return;
      made.touched.push(left.object as Node);
      textsOf(node.right as Node).forEach(name);
    } else if (node.type === "CallExpression") {
      const callee = node.callee as Node, given = node.arguments as Node[];
      if (callee.type !== "MemberExpression") return;
      if (nameOf(callee.property) === "createElement" && nameOf(callee.object) === "document") made.created.push(node);
      if (/^(add|toggle|replace)$/.test(nameOf(callee.property)) && isNode(callee.object) && nameOf((callee.object as Node).property) === "classList") {
        made.touched.push((callee.object as Node).object as Node);
        (nameOf(callee.property) === "toggle" ? given.slice(0, 1) : given).flatMap(textsOf).forEach(name);
      }
      if (nameOf(callee.property) === "insertAdjacentHTML") made.isLoose = true;
      if (nameOf(callee.property) === "setAttribute" && given[0] && textsOf(given[0]).some((text) => isText(text) && textOf(text) === "class")) {
        made.touched.push(callee.object as Node);
        textsOf(given[1]).forEach(name);
      }
      if (nameOf(callee.property) === "assign" && nameOf(callee.object) === "Object") {
        for (const one of given.slice(1)) if (one.type === "ObjectExpression") for (const set of one.properties as Node[]) if (nameOf(set.key) === "className") textsOf(set.value as Node).forEach(name);
      }
    }
  });
  return made;
}

interface Selector { readonly start: number; readonly end: number; /** Inside another rule. */ readonly isInner: boolean }
/** What stands before each `{`, but for the rules with `@` and the steps of a movement. */
function selectorsIn(css: string): Selector[] {
  const found: Selector[] = [], open: string[] = [];
  let start = 0;
  for (const { 0: sign, index } of css.matchAll(/\/\*[^]*?\*\/|"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|url\([^)]*\)|[{};]/g)) {
    if (sign === "{") {
      const words = css.slice(start, index).replace(/\/\*[^]*?\*\//g, "").trim();
      if (!words.startsWith("@") && !open.some((rule) => rule.startsWith("@keyframes"))) found.push({ start, end: index, isInner: open.some((rule) => !rule.startsWith("@")) });
      open.push(words);
    } else if (sign === "}") open.pop();
    if (/^[{};]$/.test(sign)) start = index + 1;
  }
  return found;
}
const NAMES = /\/\*[^]*?\*\/|\[[^\]]*\]|"[^"]*"|\.(-?[A-Za-z_][\w-]*)(?::of\(([\w/, -]+)\))?/g;
const namesIn = (css: string): { name: string; of: string | undefined }[] =>
  selectorsIn(css).flatMap(({ start, end }) => [...css.slice(start, end).matchAll(NAMES)].flatMap(([, name, of]) => (name ? [{ name, of }] : [])));

const filesIn = (folder: string): string[] => readdirSync(folder, { recursive: true, encoding: "utf8" }).map((file) => join(folder, file));
const nameOfPart = (root: string, file: string): string | null => {
  const at = relative(join(root, SHELL), file).replaceAll("\\", "/");
  return at.startsWith("..") ? null : at.replace(/\.(tsx?|css)$/, "");
};

/** The files that are called so, or that take in the sheet called so. */
const ofWhom = ({ all, of }: Pick<Parts, "all" | "of">, name: string): Part[] => of.get(name) ?? (all.has(name) ? [all.get(name)!] : []);

export function readParts(root: string): Parts {
  const files = filesIn(join(root, SHELL));
  const all = new Map<string, Part>(), of = new Map<string, Part[]>(), owners = new Map<string, Part[]>(), asked = new Set<string>();
  for (const file of files.filter((one) => /\.tsx?$/.test(one) && !/\.(test|d)\.tsx?$/.test(one))) {
    const source = readFileSync(file, "utf8"), made = madeIn(source, file.endsWith("x")), name = nameOfPart(root, file)!;
    if (isOtherPage(name)) continue;
    const sheets = made.takes.map((to) => nameOfPart(root, resolve(dirname(file), to))!).filter((sheet) => !COMMON.includes(sheet));
    const part: Part = { ...made, name, source, sheets, handedNames: new Set(made.handed.flatMap(wordsOf)), own: new Set() };
    all.set(name, part);
    for (const sheet of sheets) of.set(sheet, [...(of.get(sheet) ?? []), part]);
  }
  const namesOf = (sheet: string): { name: string; of: string | undefined }[] => (existsSync(sheet) ? namesIn(readFileSync(sheet, "utf8")) : []);
  const common = new Set(COMMON.flatMap((sheet) => namesOf(join(root, SHELL, `${sheet}.css`))).flatMap((one) => (one.of ? [] : [one.name])));
  for (const file of files.filter((one) => one.endsWith(".css"))) {
    for (const { name, of: whose } of namesOf(file)) {
      if (whose) for (const one of whose.split(/,\s*/)) for (const part of ofWhom({ all, of }, one)) asked.add(`${name} ${part.name}`);
      else if (!common.has(name)) {
        for (const part of of.get(nameOfPart(root, file)!) ?? []) {
          if (part.own.has(name) || !(part.names.has(name) || part.handedNames.has(name))) continue;
          part.own.add(name);
          owners.set(name, [...(owners.get(name) ?? []), part]);
        }
      }
    }
  }
  return { all, of, owners, common, inText: new Set(namesOf(join(root, TEXT)).map(({ name }) => name)), asked };
}

/** The sheet as the page gets it, and what in it reaches nothing or too much. */
export function sheetOf(root: string, file: string, css: string, parts: Parts): { css: string; wrong: Wrong[] } {
  const sheet = nameOfPart(root, file), wrong: Wrong[] = [];
  if (sheet !== null && isOtherPage(sheet)) return { css, wrong };
  const mine = sheet === null ? undefined : parts.of.get(sheet);
  const says = (at: number, what: string): void => void wrong.push({ file: relative(root, file), line: css.slice(0, at).split("\n").length, what });
  const madeBy = (by: readonly Part[], word: string): string =>
    by.flatMap(({ name, names, handedNames, isLoose }) => [...(names.has(word) || isLoose ? [`[data-made~="${name}"]`] : []), ...(handedNames.has(word) ? [`.${word}·${name.replaceAll("/", "-")}`] : [])]).join();
  const ownedBy = (by: readonly Part[], word: string, orText = false): string => `.${word}:where(${[madeBy(by, word), ...(orText || by.some((part) => part.isLoose) ? [":not([data-made])"] : [])].filter(Boolean).join()})`;
  const ofNone = (word: string): string => (parts.owners.has(word) ? `.${word}:where(:not(${madeBy(parts.owners.get(word)!, word)}))` : `.${word}`);
  const written = selectorsIn(css).reverse().reduce((text, { start, end, isInner }) => {
    const given = css.slice(start, end);
    const selector = given.replace(NAMES, (all, word: string | undefined, whose: string | undefined, at: number) => {
      if (!word) return all;
      if (whose === "text") return ofNone(word);
      if (whose) {
        const others = whose.split(/,\s*/).filter((one) => one !== "text").flatMap((one) => {
          const makes = ofWhom(parts, one).filter((part) => part.names.has(word) || part.handedNames.has(word) || part.isLoose);
          if (!makes.length) says(start + at, `.${word}:of(${one}): that one gives this name to nothing`);
          return makes;
        });
        return ownedBy(others, word, /\btext\b/.test(whose));
      }
      if (parts.common.has(word)) return `.${word}`;
      if (!mine) {
        if (sheet !== null && parts.owners.has(word) && !parts.inText.has(word)) says(start + at, `.${word}: say whose, .${word}:of(${parts.owners.get(word)![0]!.name})`);
        return ofNone(word);
      }
      if (parts.inText.has(word) && !parts.owners.has(word)) return `.${word}`;
      const owners = mine.filter((part) => part.own.has(word) || part.isLoose);
      if (!owners.length) says(start + at, `.${word}: nothing that ${mine.map(({ name }) => name).join(" or ")} makes has this name. If another file makes it, say which: .${word}:of(its name); of the text: .${word}:of(text)${mine.flatMap(({ unread }) => unread).map((it) => `; or write out the words of ${it.slice(0, 40)}`).join("")}`);
      return ownedBy(owners, word);
    });
    if (mine && !isInner) {
      for (const one of given.replace(/\/\*[^]*?\*\//g, "").split(/,(?![^(]*\))/)) {
        if (![...one.matchAll(NAMES)].some(([, word, whose]) => word && (whose || !parts.common.has(word)))) says(end, `${one.trim().slice(0, 60)}: that is everybody's. Begin with a name of your own, then it holds in there alone`);
      }
    }
    return text.slice(0, start) + selector + text.slice(end);
  }, css);
  return { css: written, wrong: wrong.reverse() };
}

/** The file as it is built: each element says who made it. */
export function marked({ name, source, elements, created, touched, handed, own }: Part, { asked }: Parts): string {
  const puts: { at: number; to: number; text: string }[] = elements.map((at) => ({ at, to: at, text: ` data-made="${name}"` }));
  const isInside = (one: Node): boolean => created.some(({ start, end }) => start <= one.start && one.end <= end);
  for (const { start, end } of [...created, ...touched.filter((one) => !isInside(one))]) puts.push({ at: start, to: start, text: "__of(" }, { at: end, to: end, text: ")" });
  for (const text of handed) {
    const words = source.slice(text.start, text.end);
    const both = words.replace(/[\w-]+/g, (word) => (own.has(word) || asked.has(`${word} ${name}`) ? `${word} ${word}·${name.replaceAll("/", "-")}` : word));
    if (both !== words) puts.push({ at: text.start, to: text.end, text: text.type !== "Identifier" ? both : text.isShort ? `"${both}": ${words}` : `"${both}"` });
  }
  const out = puts.sort((a, b) => b.at - a.at || b.to - a.to).reduce((code, { at, to, text }) => code.slice(0, at) + text + code.slice(to), source);
  return out === source || !(created.length + touched.length) ? out : `const __of = (it) => (it?.matches('[data-made~="${name}"]') || it?.setAttribute("data-made", \`${name} \${it.dataset.made ?? ""}\`.trim()), it); ${out}`;
}

export function ownNames(root: string): Plugin {
  let parts: Parts;
  return {
    name: "own-names",
    enforce: "pre",
    buildStart() {
      parts = readParts(root);
    },
    transform(code, id) {
      const file = id.replace(/\?.*$/, "");
      // Vite writes `/` on Windows too
      if (!file.startsWith(join(root, "ui/src").replaceAll("\\", "/"))) return null;
      if (file.endsWith(".css")) {
        const { css, wrong } = sheetOf(root, file, code, parts);
        if (wrong.length) throw new Error(wrong.map((one) => `${one.file}:${one.line}: ${one.what}`).join("\n"));
        return { code: css, map: null };
      }
      const part = parts.all.get(nameOfPart(root, file) ?? "");
      return part && /\.tsx?$/.test(file) ? { code: marked(part, parts), map: null } : null;
    },
  };
}
