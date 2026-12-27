// Every box one types in says what becomes of its text, in `data-typed`:
//   "leave": it is written when the box is left (blocks, cells, titles, settings);
//   "none": there is nothing to keep (search, filter, number, name, password, a box that is only read);
//   {box.kept}: it waits for a button and is kept. Only src/keptText.ts makes that value, so a box that says
//   so has a kept text (`KeptBox.kept`); the compiler refuses the property on anything else.
//   "waits": it waits for a button and is not kept yet, so its text can be lost: a comment reply, a formula and
//   a query as text. No other file may say so (`NOT_KEPT_YET`).
// The boxes are found in the parsed source, so a new one that says nothing fails here by name.
import fs from "node:fs";
import path from "node:path";
import ts from "typescript";
import { expect, it } from "vitest";

const NOT_TYPED = /^(checkbox|radio|range|file|color|button|submit|reset|hidden|image)$/;

/** Where the boxes are that wait for a button and are not kept yet, and how many. It only gets shorter. */
const NOT_KEPT_YET: Record<string, number> = {
  "src/comments/view/CommentParts.tsx": 1,
  "src/query/QueryBuilderView.tsx": 1,
  "src/sheet/FormulaEditor.tsx": 5,
};

/** The boxes in `source` that do not say what becomes of their text, or say what cannot be. */
export function unsaidBoxes(file: string, source: string): string[] {
  const parsed = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const found: string[] = [];
  const say = (node: ts.Node, what: string) => found.push(`${file}:${parsed.getLineAndCharacterOfPosition(node.getStart()).line + 1} ${what}`);
  let waiting = 0;
  const visit = (node: ts.Node): void => {
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const attributes = new Map<string, ts.JsxAttribute>();
      for (const each of node.attributes.properties) if (ts.isJsxAttribute(each)) attributes.set(each.name.getText(), each);
      const literal = (name: string) => {
        const value = attributes.get(name)?.initializer;
        return value && ts.isStringLiteral(value) ? value.text : undefined;
      };
      const tag = node.tagName.getText(), type = literal("type") ?? "text";
      const box = tag === "textarea" || tag === "input" && !NOT_TYPED.test(type) || [...attributes.keys()].some((name) => /^contenteditable$/i.test(name));
      if (box) {
        const value = attributes.get("data-typed")?.initializer;
        const kept = !!value && ts.isJsxExpression(value) && !!value.expression && ts.isPropertyAccessExpression(value.expression) && value.expression.name.text === "kept";
        const said = literal("data-typed");
        if (said === "waits" && ++waiting > (NOT_KEPT_YET[file] ?? 0)) say(node, "a box that waits for a button is kept (keptBox)");
        else if (!kept && said !== "leave" && said !== "none" && said !== "waits") say(node, `<${tag}> does not say what becomes of its text`);
        else if (type === "password" && said !== "none") say(node, "a password is never kept");
      }
    }
    // A box made without JSX.
    if (ts.isCallExpression(node) && /createElement$/.test(node.expression.getText()) && node.arguments[0]
      && ts.isStringLiteralLike(node.arguments[0]) && /^(input|textarea)$/.test(node.arguments[0].text)) {
      say(node, "a box is made in JSX, where it says what becomes of its text");
    }
    ts.forEachChild(node, visit);
  };
  visit(parsed);
  if (waiting < (NOT_KEPT_YET[file] ?? 0)) say(parsed, "has fewer boxes that are not kept than NOT_KEPT_YET says");
  return found;
}

function sources(dir: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const at = path.join(dir, entry.name);
    if (entry.isDirectory()) return entry.name === "tests" ? [] : sources(at);
    return /\.tsx?$/.test(entry.name) && !/\.(test|bench)\.|\.test\.support|testSetup/.test(entry.name) ? [at] : [];
  });
}

it("every text box says what becomes of its text", () => {
  expect(sources("src").flatMap((file) => unsaidBoxes(file, fs.readFileSync(file, "utf8")))).toEqual([]);
});

it.each([
  ["a new input", `<input value={v()} />`],
  ["a new textarea", `<textarea value={v()} />`],
  ["an input of a computed type", `<input type={kind()} />`],
  ["an editable element", `<div contentEditable={true} />`],
  ["a word that means nothing", `<textarea data-typed="later" />`],
  ["the word for kept, without a kept text", `<textarea data-typed="kept" />`],
  ["a new box that waits and is not kept", `<textarea data-typed="waits" />`],
  ["a password that says it is written", `<input type="password" data-typed="leave" />`],
  ["a password that says it is kept", `<input type="password" data-typed={box.kept} />`],
  ["a box made by hand", `(() => { const box = document.createElement("textarea"); return box; })()`],
])("a planted box is named: %s", (_name, box) => {
  expect(unsaidBoxes("src/Planted.tsx", `export const Planted = () => ${box};`)).toHaveLength(1);
});

it.each([`<input data-typed="none" type="password" />`, `<textarea data-typed={box.kept} />`, `<input data-typed="leave" />`, `<input type="checkbox" />`])("a box that says it passes: %s", (box) => {
  expect(unsaidBoxes("src/Planted.tsx", `export const Planted = () => ${box};`)).toEqual([]);
});
