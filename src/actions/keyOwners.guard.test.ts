import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const sourceRoot = process.env.KEY_OWNERS_SOURCE_ROOT ?? "src";

type ModalRegistration<T extends Parameters<typeof import("./transientLayers").registerModalLayer>[0]> = T;
// @ts-expect-error Modal registration requires a root.
export type RootlessModalRegistration = ModalRegistration<{ id: string; dismiss: () => boolean }>;
// @ts-expect-error Ordinary registration has no modal option.
export type OrdinaryModalFlag = Parameters<typeof import("./transientLayers").registerTransientLayer>[0]["modal"];
// @ts-expect-error The dismissal stack does not expose modal ownership.
export type StackModalFlag = NonNullable<ReturnType<typeof import("./transientLayers").topTransientLayer>>["modal"];

const selectorCalls = new Set(["querySelector", "querySelectorAll", "closest", "matches", "queryAllWindows"]);
const otherControlQuestions = new Set([
  // Focus navigation.
  "components/focusableElements.ts", "mobileDrawers.ts", "actions/transientLayers.ts", "query/QueryBuilderView.tsx",
  // Whether a press hit an interactive control.
  "comments/view/CommentEntry.tsx",
]);

function literal(node: ts.Node | undefined): string {
  return node && ts.isStringLiteralLike(node) ? node.text : "";
}

function callName(node: ts.Expression): string {
  if (ts.isIdentifier(node)) return node.text;
  return ts.isPropertyAccessExpression(node) ? node.name.text : "";
}

const modalSelectors: string[] = [];
const unregisteredModals: string[] = [];
const fieldClassifiers: string[] = [];
const blockedCommandSets: string[] = [];
const bindingTableBreaches: string[] = [];

for (const path of readdirSync(sourceRoot, { recursive: true, encoding: "utf8" }).sort()) {
  const file = path.replaceAll("\\", "/");
  if (!/\.tsx?$/.test(file) || /\.(test|spec)\./.test(file) || file.startsWith("tests/")) continue;
  const source = ts.createSourceFile(file, readFileSync(join(sourceRoot, path), "utf8"), ts.ScriptTarget.Latest, true);
  const modalComponents = new Set<ts.Node>();
  const registeredComponents = new Set<ts.Node>();
  function visit(node: ts.Node, component: ts.Node) {
    if (ts.isFunctionDeclaration(node)
        || ((ts.isArrowFunction(node) || ts.isFunctionExpression(node)) && ts.isVariableDeclaration(node.parent))) {
      component = node;
    }
    if (ts.isIdentifier(node) && node.text === "selectAllDialogs") modalSelectors.push(file);
    if (ts.isCallExpression(node)) {
      const name = callName(node.expression);
      if (selectorCalls.has(name) && /\.modal-overlay\b/.test(literal(node.arguments[0]))) modalSelectors.push(file);
      if (name === "registerModalLayer") registeredComponents.add(component);
    }
    if (ts.isJsxAttribute(node) && node.name.getText(source) === "class"
        && literal(node.initializer).split(/\s+/).includes("modal-overlay")) modalComponents.add(component);
    if (file !== "actions/keys.ts" && !otherControlQuestions.has(file)) {
      const value = literal(node);
      const pointerControl = file === "actions/press.ts" && /\bbutton\b/.test(value);
      const findControl = file === "render/shown.ts" && value === "button,input,textarea,select";
      if (value === "isContentEditable" || (ts.isIdentifier(node) && node.text === "isContentEditable")
          || (!pointerControl && !findControl && /\btextarea\b/i.test(value) && /\binput\b/i.test(value) && /\b(contenteditable|select)\b/i.test(value))) {
        fieldClassifiers.push(file);
      }
    }
    if (file !== "actions/keys.ts" && ts.isCallExpression(node)) {
      const name = callName(node.expression);
      if (name === "chordEq" || name === "parseBinding") bindingTableBreaches.push(file);
    }
    if (file !== "sheet/gridEditMove.ts" && ts.isNewExpression(node) && callName(node.expression) === "Set") {
      const values = node.arguments?.[0];
      if (values && ts.isArrayLiteralExpression(values) && values.elements.some(value => literal(value) === "editor/indent")) {
        blockedCommandSets.push(file);
      }
    }
    ts.forEachChild(node, child => visit(child, component));
  }
  visit(source, source);
  for (const component of modalComponents) {
    if (registeredComponents.has(component)) continue;
    const { line } = source.getLineAndCharacterOfPosition(component.getStart(source));
    unregisteredModals.push(`${file}:${line + 1}`);
  }
}

it("takes modal ownership from the layer registry", () => expect([...new Set(modalSelectors)]).toEqual([]));
it("registers every modal overlay", () => expect(unregisteredModals).toEqual([]));
it("classifies text fields in actions/keys", () => expect([...new Set(fieldClassifiers)]).toEqual([]));
it("keeps the structural command set in gridEditMove", () => expect(blockedCommandSets).toEqual([]));
it("keeps chord comparison and binding parsing in actions/keys", () => expect([...new Set(bindingTableBreaches)]).toEqual([]));
