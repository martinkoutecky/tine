// The walls in the window: reads ui/src with TypeScript's own checker, so names are followed wherever they lead.
import { readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { SyntaxKind as K, type Node, type SourceFile } from "typescript/ast";
import * as is from "typescript/ast/is";
import { API, SignatureKind, SymbolFlags, TypeFlags, type Checker, type Symbol, type Type } from "typescript/sync";
import { readParts, sheetOf } from "../../ui/own-names.ts";
import { type Directions, type Refusal, type Rule, countLines, isBracket, isMarker, isSearched, moduleOf } from "./directions.ts";

export type WindowResult = { refusals: Refusal[]; publicText: string; lines: Map<string, number> };

/** What Solid runs again, or once, because data changed. */
const SOLID_RUNS = new Set(["createEffect", "createRenderEffect", "createComputed", "createMemo", "createReaction", "createResource", "createDeferred", "onMount", "onCleanup"]);
const SEARCH = /^(includes|indexOf|lastIndexOf|startsWith|endsWith|split|match|matchAll|replace|replaceAll|search|test|exec|has|RegExp)$/;
/** With these a text is compared by a rule of one's own. */
const FOLDS = /^(normalize|to(Locale)?LowerCase)$/;
const EQUALS = new Set([K.EqualsEqualsToken, K.EqualsEqualsEqualsToken, K.ExclamationEqualsToken, K.ExclamationEqualsEqualsToken]);
/** What a list, a set or a map looks for. */
const LOOKS = /^(includes|indexOf|lastIndexOf|has|get|set|add|delete)$/;
const LOOSE = new Map<number, string>([[K.AnyKeyword, "any"], [K.ObjectKeyword, "object"]]);

/** What opens the one menu. */
const MENU = "ui/src/shell/parts/menu";
/** What draws the one text field. */
const FIELD = "ui/src/shell/parts/field.tsx";
/** In these one types no text. */
const NO_TEXT = /^(checkbox|radio|file|range|color|button|submit)$/;
/** The one file that says who is on top. The reader of PDFs is a page of its own. */
const OVER = "ui/src/shell/parts/over.css";
const isPageOfPdf = (path: string): boolean => path.startsWith("ui/src/shell/pdf/");
/** A height among what lies over the window, with its line. */
function* heightsIn(css: string): Generator<{ readonly line: number; readonly what: string }> {
  const bare = css.replace(/\/\*[^]*?\*\//g, (left) => left.replace(/[^\n]/g, " "));
  for (const m of bare.matchAll(/z-index\s*:\s*(\d+)/g)) if (Number(m[1]) >= 9) yield { line: bare.slice(0, m.index).split("\n").length, what: m[0] };
}
/** Where the colours are: those of Tine, and those of its themes. */
const LOOK = ["ui/src/shell/look.css", "ui/src/shell/themes.css"];
const COLOUR = new RegExp(
  "#[0-9a-f]{3,8}\\b|(?<![\\w-])((rgb|hsl)a?|hwb|(ok)?(lab|lch)|color)\\(" +
    "|(?<![\\w.#-])(dark|light|medium|pale|deep|dim|hot|royal|sky|steel|slate)*(white|black|gr[ae]y|red|green|blue|yellow|orange|purple|pink|brown|violet|navy|teal|silver|gold|maroon|olive|lime|aqua|cyan|magenta|fuchsia|crimson|tomato|coral|salmon|beige|ivory|indigo|khaki|tan)(?![\\w-])",
  "i",
);
/** What is drawn in a picture is black, as only its shape is used. */
const INK = /%23(?!0{3,8}\b)[0-9a-f]{3,8}\b/i;
const SIZE = /\b(font|font-size|border-(?:[\w-]+-)?radius)\s*:[^;{}]*?(?<![\w.])(?!0[a-z]*(?![\w.]))[\d.]+(px|rem)\b[^;{}]*/g;
/** Letters of no size end the process of the page, where WebKit takes them from Droid Sans Fallback: any Chinese page on a
 *  Debian with no other font for it. What is not to be seen gets tiny letters and a clear colour. */
const NO_LETTERS = /(?<![\w-])font-size\s*:\s*0(?![\d.])[a-z%]*/g;
/** A size that has no name, or of nothing, with its line. */
function* sizesIn(css: string): Generator<{ readonly line: number; readonly what: string }> {
  const bare = css.replace(/\/\*[^]*?\*\//g, (left) => left.replace(/[^\n]/g, " "));
  for (const m of [...bare.matchAll(SIZE), ...bare.matchAll(NO_LETTERS)]) yield { line: bare.slice(0, m.index).split("\n").length, what: m[0].slice(0, 70) };
}
/** The first colour in the declarations of a text of styles, with its line. */
function* coloursIn(css: string): Generator<{ readonly line: number; readonly what: string }> {
  const bare = css.replace(/\/\*[^]*?\*\/|"[^"\n]*"|url\([^)]*\)/g, (left) => (INK.test(left) ? "#888" + " ".repeat(left.length - 4) : left.replace(/[^\n]/g, " ")));
  for (const m of bare.matchAll(/[\w-]+\s*:\s*([^;{}]*)/g)) {
    const found = COLOUR.exec(m[1]!);
    if (found) yield { line: bare.slice(0, m.index + m[0].length - m[1]!.length + found.index).split("\n").length, what: m[0].trim().slice(0, 70) };
  }
}

/** The names of look.css that a place may set for what is in it: it says so itself, `places set: --a --b`. */
function* valuesIn(css: string, look: string): Generator<{ readonly line: number; readonly what: string }> {
  const names = (text: string): Set<string> => new Set(text.match(/--[\w-]+/g));
  const its = names([...look.replace(/\/\*[^]*?\*\//g, "").matchAll(/--[\w-]+(?=\s*:)/g)].join(" ")), free = names(/places set:([^*]*)/.exec(look)?.[1] ?? "");
  const bare = css.replace(/\/\*[^]*?\*\//g, (left) => left.replace(/[^\n]/g, " "));
  for (const m of bare.matchAll(/(?<![\w-])(--[\w-]+)\s*:/g)) if (its.has(m[1]!) && !free.has(m[1]!)) yield { line: bare.slice(0, m.index).split("\n").length, what: m[1]! };
}

export const isMade = (path: string): boolean => /^ui\/src\/(channel\/generated|speech\/generated|surface\/near|channel\/live\/made)\//.test(path);

/** What `attr(…)` reads in a sheet and the list of its side does not name (glass.css says why), with its line. */
function* forgottenIn(root: string, path: string, css: string): Generator<{ readonly line: number; readonly what: string }> {
  const bare = css.replace(/\/\*[^]*?\*\//g, (left) => left.replace(/[^\n]/g, " "));
  const list = path.startsWith("ui/src/surface/") ? "ui/src/surface/glass/glass.css" : "ui/src/shell/common.css";
  for (const m of bare.matchAll(/\battr\(\s*([\w-]+)/g)) if (!readFileSync(join(root, list), "utf8").includes(`:host([${m[1]}])`)) yield { line: bare.slice(0, m.index).split("\n").length, what: m[0] + ")" };
}

export function checkWindow(root: string, paths: string[], directions: Directions): WindowResult {
  const result: WindowResult = { refusals: [], publicText: "", lines: new Map() };
  const mine = paths.filter((p) => p.startsWith("ui/src/") && !isMade(p));
  const parts = readParts(root), look = readFileSync(join(root, LOOK[0]!), "utf8");
  for (const p of mine.filter((one) => one.endsWith(".css") && !LOOK.includes(one))) {
    const css = readFileSync(join(root, p), "utf8");
    for (const { line, what } of sheetOf(root, join(root, p), css, parts).wrong) result.refusals.push({ file: p, line, rule: "own", what });
    for (const { line, what } of valuesIn(css, look)) result.refusals.push({ file: p, line, rule: "value", what });
    for (const { line, what } of forgottenIn(root, p, css)) result.refusals.push({ file: p, line, rule: "kept", what });
  }
  for (const p of mine) {
    if (/\.(ts|tsx|css)$/.test(p) && !/\.test\.tsx?$/.test(p)) result.lines.set(p, countLines(readFileSync(join(root, p), "utf8")));
    if (p.endsWith(".css") && !LOOK.includes(p)) for (const { line, what } of coloursIn(readFileSync(join(root, p), "utf8"))) result.refusals.push({ file: p, line, rule: "colour", what });
    if (p.endsWith(".css") && !LOOK.includes(p)) for (const { line, what } of sizesIn(readFileSync(join(root, p), "utf8"))) result.refusals.push({ file: p, line, rule: "size", what });
    if (p.endsWith(".css") && p !== OVER && !isPageOfPdf(p)) for (const { line, what } of heightsIn(readFileSync(join(root, p), "utf8"))) result.refusals.push({ file: p, line, rule: "over", what });
    if (/\.(js|jsx|mjs|cjs)$/.test(p)) result.refusals.push({ file: p, line: 1, rule: "hidden", what: "JavaScript without types" });
    if (moduleOf(p) === undefined) result.refusals.push({ file: p, line: 1, rule: "direction", what: "belongs to no module: use ui/src/channel, surface, shell or speech" });
  }
  const api = new API({ cwd: root });
  try {
    const config = api.parseConfigFile(join(root, "ui/tsconfig.json"));
    const program = api.createProgram(config.fileNames, config.options);
    const { checker } = program.getProject();
    for (const d of [...program.getSyntacticDiagnostics(), ...program.getSemanticDiagnostics()].slice(0, 20)) {
      const file = d.fileName ? relative(root, d.fileName) : "ui/tsconfig.json";
      const line = d.fileName ? readFileSync(d.fileName, "utf8").slice(0, d.pos).split("\n").length : 1;
      result.refusals.push({ file, line, rule: "unreadable", what: `TypeScript: ${d.text}` });
    }
    const files = mine.filter((p) => /\.tsx?$/.test(p) && !/\.test\.tsx?$/.test(p));
    const sources = files.map((p) => program.getSourceFile(join(root, p))).filter((s): s is SourceFile => s !== undefined);
    const walls = new Walls(root, checker, directions);
    for (const s of sources) walls.check(s);
    result.refusals.push(...walls.found);
    result.publicText = publicInterfaces(root, api, checker, sources);
  } finally {
    api.close();
  }
  return result;
}

const children = (n: Node): Node[] => {
  const found: Node[] = [];
  n.forEachChild((c) => void found.push(c));
  return found;
};
const isFunction = (n: Node): boolean => is.isArrowFunction(n) || is.isFunctionExpression(n) || is.isFunctionDeclaration(n) || is.isMethodDeclaration(n) || is.isGetAccessorDeclaration(n);
/** The last name of `a`, `a.b`, `a["b"]`. */
const nameNode = (n: Node): Node => (is.isPropertyAccessExpression(n) ? n.name : is.isElementAccessExpression(n) ? n.argumentExpression : n);
const literal = (n: Node): string | undefined => (is.isStringLiteral(n) || is.isNoSubstitutionTemplateLiteral(n) ? n.text : undefined);

class Walls {
  readonly found: Refusal[] = [];
  private readonly reached = new Map<number, string | undefined>();
  private file = "";
  private source!: SourceFile;
  private readonly root: string;
  private readonly checker: Checker;
  private readonly directions: Directions;

  constructor(root: string, checker: Checker, directions: Directions) {
    this.root = root;
    this.checker = checker;
    this.directions = directions;
  }

  private refuse(n: Node, rule: Rule, what?: string): void {
    const line = this.source.text.slice(0, n.getStart(this.source)).split("\n").length;
    if (this.found.some((r) => r.file === this.file && r.line === line && r.rule === rule)) return;
    this.found.push({ file: this.file, line, rule, what: what ?? n.getText(this.source).split("\n")[0]!.slice(0, 70) });
  }

  check(source: SourceFile): void {
    this.source = source;
    this.file = relative(this.root, source.fileName);
    source.text.split("\n").forEach((l, i) => {
      if (/@ts-(ignore|nocheck|expect-error)/.test(l)) this.found.push({ file: this.file, line: i + 1, rule: "hidden", what: l.trim() });
    });
    const typed: Node[] = [];
    const visit = (n: Node): void => {
      this.imports(n);
      this.fields(n);
      this.bags(n);
      this.syntax(n);
      this.colours(n);
      this.names(n);
      this.compared(n);
      this.reactions(n);
      this.once(n);
      this.press(n);
      if (is.isCallExpression(n) || is.isNewExpression(n) || is.isAwaitExpression(n) || is.isPropertyAccessExpression(n) || is.isElementAccessExpression(n)) typed.push(n);
      else if ((is.isVariableDeclaration(n) || is.isParameterDeclaration(n) || is.isBindingElement(n)) && n.name && is.isIdentifier(n.name)) typed.push(n.name);
      n.forEachChild(visit);
    };
    source.forEachChild(visit);
    // whatever a library hands out as `any` (JSON.parse, response.json()) is a bag as well
    this.checker.getTypeAtLocation(typed).forEach((t, i) => {
      if (t.flags & TypeFlags.Any) this.refuse(typed[i]!, "bag", `${typed[i]!.getText(source).split("\n")[0]!.slice(0, 60)} is \`any\``);
    });
  }

  private imports(n: Node): void {
    let from: Node | undefined;
    if (is.isImportDeclaration(n) || is.isExportDeclaration(n)) from = n.moduleSpecifier;
    else if (is.isImportTypeNode(n)) from = is.isLiteralTypeNode(n.argument) ? n.argument.literal : n.argument;
    else if (is.isCallExpression(n) && (n.expression.kind === K.ImportKeyword || n.expression.getText(this.source) === "require")) from = n.arguments[0];
    else if (is.isPropertyAccessExpression(n) && n.expression.kind === K.MetaProperty && n.name.text !== "url") return this.refuse(n, "hidden");
    if (!from) return;
    const name = literal(from);
    const here = moduleOf(this.file);
    if (name === undefined) return this.refuse(n, "hidden", "an import whose name is worked out while running");
    if (!here) return;
    if (!name.startsWith(".")) {
      const library = name.split("/").slice(0, name.startsWith("@") ? 2 : 1).join("/");
      if (!this.directions.mayUse(here, library)) this.refuse(n, "library", `${here} -> ${library}`);
      return;
    }
    const target = relative(this.root, resolve(this.root, dirname(this.file), name));
    if (target.replace(/\.[jt]sx?$/, "") === MENU && !this.directions.menus.includes(this.file)) this.refuse(n, "menu");
    const there = moduleOf(`${target}/`) ?? moduleOf(target);
    if (!there) return this.refuse(n, "direction", `${name} lies outside the modules of the window`);
    const [homeHere, homeThere] = [here.split("/")[0], there.split("/")[0]];
    if (homeHere === homeThere) return;
    if (!this.directions.mayImport(here, homeThere!)) return this.refuse(n, "direction", `${here} -> ${there}`);
    if (target.replace(/\/index(\.[jt]sx?)?$/, "") !== `ui/src/${homeThere}`) this.refuse(n, "direction", `${name}: only the index of ${homeThere} is for others`);
  }

  /** The page of a PDF has its own, in a web view that holds nothing of the notes. */
  private fields(n: Node): void {
    if (!is.isJsxSelfClosingElement(n) && !is.isJsxOpeningElement(n)) return;
    const name = n.tagName.getText(this.source);
    if (this.file === FIELD || (name !== "input" && name !== "textarea")) return;
    const type = n.attributes.properties.find((a) => is.isJsxAttribute(a) && a.name.getText(this.source) === "type");
    const text = type && is.isJsxAttribute(type) && type.initializer ? literal(type.initializer) : undefined;
    if (!NO_TEXT.test(text ?? "text")) this.refuse(n, "field");
  }

  private bags(n: Node): void {
    const loose = LOOSE.get(n.kind);
    if (loose) return this.refuse(n, "bag", `the type \`${loose}\``);
    if (n.kind === K.UnknownKeyword && !this.isGuarded(n)) this.refuse(n, "bag", "the type `unknown`, but for what a type guard (`x is T`) looks at");
    if (is.isTypeLiteralNode(n) && n.members.length === 0) this.refuse(n, "bag", "the type `{}`");
    if (is.isTypeReferenceNode(n) && /^(Object|Function)$/.test(n.typeName.getText(this.source))) this.refuse(n, "bag");
    if (is.isAsExpression(n) && n.type.kind === K.NeverKeyword) this.refuse(n, "bag", "`as never` fits everywhere");
  }

  /** `function isPage(x: unknown): x is Page`, and `catch (e: unknown)`. */
  private isGuarded(n: Node): boolean {
    const p = n.parent;
    if (is.isVariableDeclaration(p)) return is.isCatchClause(p.parent);
    return is.isParameterDeclaration(p) && "type" in p.parent && p.parent.type !== undefined && is.isTypePredicateNode(p.parent.type as Node);
  }

  private syntax(n: Node): void {
    if (n.kind === K.RegularExpressionLiteral) {
      if (isSearched(n.getText(this.source).replace(/^\/|\/\w*$/g, ""))) this.refuse(n, "syntax");
      return;
    }
    if (is.isArrayLiteralExpression(n) && n.elements.filter((e) => isMarker(literal(e) ?? "")).length > 1) return this.refuse(n, "syntax");
    const text = literal(n);
    if (text !== undefined) {
      if (isBracket(text) || (isSearched(text) && (this.isSearchedFor(n) || this.isSearchedForBy(n)))) this.refuse(n, "syntax");
    } else if (is.isIdentifier(n) && this.isSearchedFor(n)) {
      const type = this.checker.getTypeAtLocation(n); // a constant has its text for a type
      if (type.isStringLiteralType() && isSearched(type.value)) this.refuse(n, "syntax", `${n.text}, which is ${JSON.stringify(type.value)}`);
    }
  }

  /** A string that is a colour, or holds a declaration with one. */
  private colours(n: Node): void {
    if (!is.isStringLiteral(n) && !is.isNoSubstitutionTemplateLiteral(n) && ![K.TemplateHead, K.TemplateMiddle, K.TemplateTail].includes(n.kind)) return;
    const { text } = n as Node & { readonly text: string };
    if (/^(#[0-9a-f]{3,8}|(rgb|hsl)a?\(.*)$/i.test(text) || !coloursIn(text).next().done) this.refuse(n, "colour");
  }

  private names(n: Node): void {
    if (!this.file.startsWith("ui/src/shell/")) return;
    if ((is.isPropertyAccessExpression(n) || is.isElementAccessExpression(n)) && FOLDS.test(nameNode(n).getText(this.source).replace(/^["']|["']$/g, ""))) this.refuse(n, "name");
  }

  /** Two names are one in more ways than letter by letter; TypeScript itself would let them be compared. */
  private compared(n: Node): void {
    if (this.file.startsWith("ui/src/channel/")) return;
    const isName = (at: Node | undefined): boolean => at !== undefined && /\bPageName\b/.test(this.checker.typeToString(this.checker.getTypeAtLocation(at)).replace(/\W(null|undefined)\b/g, "")) && !/[[<({]/.test(this.checker.typeToString(this.checker.getTypeAtLocation(at)));
    if (is.isBinaryExpression(n) && EQUALS.has(n.operatorToken.kind) && isName(n.left) && isName(n.right)) this.refuse(n, "name");
    if (is.isCallExpression(n) && is.isPropertyAccessExpression(n.expression) && LOOKS.test(n.expression.name.text) && isName(n.arguments[0])) this.refuse(n, "name");
  }

  private isSearchedFor(n: Node): boolean {
    const p = n.parent;
    if (is.isCaseClause(p)) return p.expression === n;
    if (is.isBinaryExpression(p)) return [K.EqualsEqualsToken, K.EqualsEqualsEqualsToken, K.ExclamationEqualsToken, K.ExclamationEqualsEqualsToken].includes(p.operatorToken.kind);
    if (!is.isCallExpression(p) && !is.isNewExpression(p)) return false;
    return p.expression !== n && SEARCH.test(nameNode(p.expression).getText(this.source).replace(/^["']|["']$/g, ""));
  }

  /** `has(text, "TODO")`, where `has` is a function of ours that searches for what it is given there. */
  private isSearchedForBy(n: Node): boolean {
    const p = n.parent;
    if (!is.isCallExpression(p)) return false;
    const fn = this.functionOf(this.meaning(p.expression));
    const parameter = fn && children(fn).filter(is.isParameterDeclaration)[p.arguments.indexOf(n as (typeof p.arguments)[number])];
    const name = parameter?.name.getText();
    const searched = (c: Node): boolean => (is.isIdentifier(c) && c.text === name && this.isSearchedFor(c)) || children(c).some(searched);
    return fn !== undefined && name !== undefined && searched(fn);
  }

  /** The function that a name of ours stands for. */
  private functionOf(s: Symbol | undefined): Node | undefined {
    if (!s || !this.homeOf(s).startsWith(join(this.root, "ui/"))) return undefined;
    for (const d of s.declarations) {
      const node = d.resolve();
      const body = node && (is.isVariableDeclaration(node) || is.isPropertyAssignment(node) || is.isPropertyDeclaration(node) ? node.initializer : node);
      if (body && isFunction(body)) return body;
    }
    return undefined;
  }

  /** Solid allows an async function wherever it expects void. A plain click would lose its answer. */
  private press(n: Node): void {
    if (!this.file.startsWith("ui/src/shell/")) return;
    const click = is.isJsxAttribute(n) && n.name.getText() === "onClick";
    let handler: Node | undefined;
    if (is.isJsxAttribute(n) && n.initializer && is.isJsxExpression(n.initializer) && (click || n.name.getText() === "does")) {
      handler = n.initializer.expression;
    } else if (is.isPropertyAssignment(n) || is.isMethodDeclaration(n)) {
      if (!/^(does|run)$/.test(n.name.getText()) && !this.file.startsWith("ui/src/shell/commands/")) return;
      handler = is.isPropertyAssignment(n) ? n.initializer : n;
    }
    if (!handler) return;
    const pending = (t: Type): boolean => {
      const resolved = this.checker.getAwaitedType(t);
      return !!resolved && t.id !== resolved.id;
    };
    if (click) {
      const signatures = this.checker.getSignaturesOfType(this.checker.getTypeAtLocation(handler), SignatureKind.Call);
      if (signatures.some((s) => pending(this.checker.getReturnTypeOfSignature(s)))) this.refuse(handler, "press");
    }
    const dropped = (at: Node): void => {
      if (isFunction(at)) return;
      if ((is.isExpressionStatement(at) || is.isVoidExpression(at)) && pending(this.checker.getTypeAtLocation(at.expression))) this.refuse(at, "press");
      at.forEachChild(dropped);
    };
    if ((is.isArrowFunction(handler) || is.isFunctionExpression(handler) || is.isMethodDeclaration(handler)) && handler.body) dropped(handler.body);
  }

  private once(n: Node): void {
    if (!is.isIdentifier(n) || n.text !== "MessageChannel" || is.isTypeNode(n.parent)) return;
    let up: Node | undefined = n.parent;
    while (up && !isFunction(up) && !is.isClassDeclaration(up) && !is.isClassExpression(up) && !is.isConstructorDeclaration(up)) up = up.parent;
    if (up) this.refuse(n, "once");
  }

  // --- wishes that nobody asked for

  private reactions(n: Node): void {
    if (is.isCallExpression(n) && this.runsByItself(n.expression)) {
      for (const a of n.arguments) this.refuseWish(a, true);
    } else if (is.isJsxOpeningElement(n) || is.isJsxSelfClosingElement(n)) {
      // a component is made because data changed; what it does at once, not in a handler, is a reaction
      const symbol = is.isIdentifier(n.tagName) && /^[A-Z]/.test(n.tagName.text) ? this.meaning(n.tagName) : undefined;
      const through = symbol && this.reaches(symbol, false);
      if (through) this.refuse(n, "reaction", `<${n.tagName.getText(this.source)}> reaches \`${through}\` when it is made`);
    } else if (is.isJsxAttribute(n) && n.initializer && /^(ref|use:)/.test(n.name.getText())) {
      this.refuseWish(n.initializer, true); // called when it is made
    } else if (is.isJsxExpression(n) && n.expression && !isFunction(n.expression)) this.refuseWish(n.expression, false);
  }

  private runsByItself(called: Node): boolean {
    const s = this.meaning(called);
    if (!s) return false;
    const home = this.homeOf(s);
    return (SOLID_RUNS.has(s.name) && home.includes("/solid-js/")) || (this.directions.hearing.includes(s.name) && home.startsWith(join(this.root, "ui/")));
  }

  private refuseWish(n: Node, later: boolean): void {
    this.walk(n, later, (at, through) => this.refuse(at, "reaction", `${at.getText(this.source).split("\n")[0]!.slice(0, 50)} reaches \`${through}\``));
  }

  /** Calls `hit` for each name under `n` that leads to a wish. `later`: also in functions that are only made here (a timer, a promise). */
  private walk(n: Node, later: boolean, hit: (at: Node, through: string) => void): void {
    if (is.isTypeNode(n)) return;
    if (is.isJsxAttribute(n) && /^on[A-Z:]/.test(n.name.getText())) return; // the user's hand
    if (is.isCallExpression(n) && /^(addEventListener|over|opensHere)$/.test(nameNode(n.expression).getText())) return; // the same: what Escape closes
    if (is.isIdentifier(n) || is.isPropertyAccessExpression(n) || is.isElementAccessExpression(n)) {
      const called = is.isCallExpression(n.parent) && n.parent.expression === n;
      const s = later || called ? this.meaning(n) : undefined;
      const through = s && this.reaches(s, later);
      if (through) return hit(n, through);
      if (is.isIdentifier(n)) return;
      // `list[0]()`, `list.forEach(..)`: what stands in the list is what is called
      const list = later && is.isIdentifier(n.expression) ? this.meaning(n.expression)?.valueDeclaration?.resolve() : undefined;
      if (list && is.isVariableDeclaration(list) && list.initializer && is.isArrayLiteralExpression(list.initializer)) this.walk(list.initializer, true, (_, found) => hit(n, found));
      return is.isIdentifier(n.expression) ? undefined : this.walk(n.expression, later, hit);
    }
    for (const c of children(n)) if (later || !isFunction(c)) this.walk(c, later, hit);
  }

  /** The name of the wish that this function leads to, if any. */
  private reaches(s: Symbol, later: boolean): string | undefined {
    const key = s.id * 2 + Number(later);
    if (this.reached.has(key)) return this.reached.get(key);
    this.reached.set(key, undefined);
    if (!this.homeOf(s).startsWith(join(this.root, "ui/"))) return undefined;
    let found = this.directions.wishes.includes(s.name) ? s.name : undefined;
    const body = found ? undefined : this.functionOf(s);
    for (const c of body ? children(body) : []) this.walk(c, later, (_, through) => (found ??= through));
    // `const save = debounce(() => core.wish(..))`: a function that was made of another
    const made = found || body ? undefined : s.valueDeclaration?.resolve();
    if (made && is.isVariableDeclaration(made) && made.initializer && is.isCallExpression(made.initializer) && this.checker.getSignaturesOfType(this.checker.getTypeOfSymbol(s), SignatureKind.Call).length) {
      this.walk(made.initializer, true, (_, through) => (found ??= through));
    }
    this.reached.set(key, found);
    return found;
  }

  /** What a name stands for: through imports, `const send = core.wish` and `const { wish: send } = core`. */
  private meaning(n: Node, depth = 0): Symbol | undefined {
    let s = this.checker.getSymbolAtLocation(nameNode(n));
    if (s && s.flags & SymbolFlags.Alias) s = this.checker.getAliasedSymbol(s);
    const d = s?.valueDeclaration?.resolve();
    if (!s || !d || depth > 8) return s;
    if (is.isVariableDeclaration(d) && d.initializer && /^(Identifier|PropertyAccess|ElementAccess)/.test(K[d.initializer.kind]!)) return this.meaning(d.initializer, depth + 1);
    if (is.isBindingElement(d) && is.isObjectBindingPattern(d.parent)) {
      const type = this.checker.getTypeAtLocation(d.parent);
      const name = (d.propertyName ?? d.name)?.getText();
      return this.checker.getPropertiesOfType(type).find((p) => p.name === name) ?? s;
    }
    return s;
  }

  private homeOf(s: Symbol): string {
    return s.declarations[0]?.resolve()?.getSourceFile().fileName ?? "";
  }
}

/** For each module of the window what its index gives to others: the declarations TypeScript would write for it, and the types they show. */
function publicInterfaces(root: string, api: API, checker: Checker, sources: SourceFile[]): string {
  const declared = new Map<string, Map<string, string>>(); // file -> name -> text
  const declarations = (file: string): Map<string, string> => {
    let names = declared.get(file);
    if (names) return names;
    names = new Map();
    declared.set(file, names);
    const text = api.transpileDeclarationFromFile(file, { compilerOptions: { declaration: true, isolatedDeclarations: true, removeComments: true } }).outputText;
    const tree = api.createSourceFile("d.ts", text).sourceFile;
    for (const s of tree.statements) {
      const list = is.isVariableStatement(s) ? [...s.declarationList.declarations].map((d) => d.name) : "name" in s ? [s.name as Node | undefined] : [];
      for (const name of list) if (name) names.set(name.getText(tree), ((names.get(name.getText(tree)) ?? "") + "\n" + s.getText(tree)).trim());
    }
    return names;
  };
  const texts: string[] = [];
  for (const module of ["channel", "surface", "surface/glass", "shell", "speech"]) {
    const index = sources.find((s) => /\/index\.tsx?$/.test(s.fileName) && relative(root, dirname(s.fileName)) === `ui/src/${module}`);
    const symbol = index && checker.getSymbolOfSourceFile(index.fileName);
    const shown = new Map<string, string>();
    const show = (file: string, name: string): void => {
      if (isMade(relative(root, file))) return; // `near.d.ts` is a declaration already, and says it itself
      const key = `${name} ${file}`;
      const text = declarations(file).get(name);
      if (shown.has(key) || text === undefined) return;
      shown.set(key, text);
      for (const word of new Set(text.match(/\b[A-Za-z_]\w*/g))) if (word !== name) show(file, word);
    };
    for (const e of symbol ? checker.getExportsOfModule(symbol) : []) {
      const s = e.flags & SymbolFlags.Alias ? checker.getAliasedSymbol(e) : e;
      const file = s.declarations[0]?.resolve()?.getSourceFile().fileName;
      if (file) show(file, s.name);
    }
    if (shown.size) texts.push(`// ${module}\n${[...shown.keys()].sort().map((k) => shown.get(k)).join("\n")}\n`);
  }
  return texts.join("\n") || "// nothing yet\n";
}
