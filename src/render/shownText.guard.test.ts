import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { expect, it } from "vitest";

// One inline and one block choice of visible output, owned by render/renderedText.ts: the screen
// (inline.tsx, body.tsx) and the text reduction (loaded Find, Replace proofs, rendered export) are
// its two treatments. These checks fail a second selector, a dispatch table or style choice outside
// the owner, and a forwarder or second policy on the loaded Find path.

const INLINE = ["plain", "code", "verbatim", "link", "tag", "emphasis", "macro", "entity", "latex", "timestamp",
  "fnref", "email", "hiccup", "inline_html", "target", "nested_link", "subscript", "superscript", "break", "hardbreak"];
const BLOCK = ["paragraph", "heading", "bullet", "src", "example", "quote", "custom", "list", "table", "properties",
  "hr", "displayed_math", "raw_html", "latex_env", "footnote_def", "hiccup", "drawer", "directive", "comment"];

/** Switches over an inline `k` or block `kind` that name most visible arms: a whole output selector. */
function selectors(source: string): ("inline" | "block")[] {
  const found: ("inline" | "block")[] = [];
  for (const m of source.matchAll(/switch \([\w.!]+\.(k|kind)\) \{/g)) {
    let depth = 1, i = m.index! + m[0].length;
    for (; depth && i < source.length; i++) depth += source[i] === "{" ? 1 : source[i] === "}" ? -1 : 0;
    const labels = new Set([...source.slice(m.index!, i).matchAll(/case "(\w+)"/g)].map(c => c[1]));
    const arms = m[1] === "k" ? INLINE : BLOCK;
    if (arms.filter(a => labels.has(a)).length >= 15) found.push(m[1] === "k" ? "inline" : "block");
  }
  return found;
}

/** An emphasis kind mapped to its element anywhere but the owner's style table. */
const styleChoice = (source: string) => /case\s+"Highlight"|Highlight["']?\s*:\s*["']mark["']|["']Highlight["']\s*\?/.test(source);

function windowSources(dir = "src"): [string, string][] {
  return readdirSync(dir).flatMap((name): [string, string][] => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return windowSources(path);
    return /\.tsx?$/.test(name) && !/\.test\./.test(name) ? [[path.slice(4).replace(/\\/g, "/"), readFileSync(path, "utf8")]] : [];
  });
}

it("keeps one inline and one block selector of visible output, in the owner", () => {
  const owners: string[] = [];
  for (const [file, source] of windowSources()) {
    for (const kind of selectors(source)) owners.push(`${file} ${kind}`);
    // HTML export spells markup elements for its own output (exportMarkup's element table).
    if (!["render/renderedText.ts", "render/export/exportMarkup.ts"].includes(file)) expect(styleChoice(source), file).toBe(false);
    if (!["render/inline.tsx", "render/renderedText.ts"].includes(file)) expect(/\bPaint</.test(source), file).toBe(false);
    if (!["render/body.tsx", "render/renderedText.ts"].includes(file)) expect(/\bBlocks</.test(source), file).toBe(false);
  }
  expect(owners.sort()).toEqual(["render/renderedText.ts block", "render/renderedText.ts inline"]);
  for (const file of ["render/inline.tsx", "render/body.tsx"]) {
    const source = readFileSync(join("src", file), "utf8");
    expect(/export (const|let|function) paint\b|export \{[^}]*\bpaint\b/.test(source), file).toBe(false);
  }
});

it("rejects planted second selectors, style choices and tables", () => {
  const inlineSwitch = "function draw(s) {\n  switch (s.k) {\n" + INLINE.map(k => `    case "${k}": return x;`).join("\n") + "\n  }\n}";
  const blockSwitch = "function lines(b) {\n  switch (b.kind) {\n" + BLOCK.map(k => `    case "${k}": return [];`).join("\n") + "\n  }\n}";
  expect(selectors(inlineSwitch)).toEqual(["inline"]);
  expect(selectors(blockSwitch.replace("function lines", "function renamedBlockSwitch"))).toEqual(["block"]);
  const body = readFileSync("src/render/body.tsx", "utf8");
  expect(selectors(body + blockSwitch)).toEqual(["block"]);
  expect(styleChoice('case "Highlight": return <mark {...attrs}>{inner}</mark>;')).toBe(true);
  expect(styleChoice('const tags = { Bold: "strong", Highlight: "mark" };')).toBe(true);
  expect(styleChoice('s.emph === "Highlight" ? "mark" : "em"')).toBe(true);
  expect(styleChoice(readFileSync("src/render/inline.tsx", "utf8"))).toBe(false);
  expect(styleChoice(readFileSync("src/render/renderedText.ts", "utf8"))).toBe(true);
});

it("reads loaded Find text through the one reduction, with no forwarder or second policy", () => {
  const owner = readFileSync("src/render/renderedText.ts", "utf8");
  const shown = readFileSync("src/render/shown.ts", "utf8");
  const find = readFileSync("src/inpageFind.ts", "utf8");
  const replace = readFileSync("src/inpageReplace.ts", "utf8");
  const forwards = (s: string) => /export\s*\{[^}]*\b(findParts|buildBlockFindModel|findBlockOccurrences|findRootRanges)\b[^}]*\}\s*from/.test(s);
  const textOwner = (s: string) => /from "solid-js"/.test(s.replace('import type { JSX } from "solid-js";', ""))
    || /from "\.\/(shown|inline|body)"/.test(s);
  const findPolicy = (s: string) => /\b(renderedBlockText|parseBlock|isRenderHiddenProp|textContent|innerText)\b|\b(resolveBlockRef|resolveMacro)\s*:/.test(s);
  expect(textOwner(owner)).toBe(false);
  for (const s of [owner, shown, find, replace]) expect(forwards(s)).toBe(false);
  expect(find).toMatch(/import \{ buildBlockFindModel, findBlockOccurrences, findParts, findRootRanges,[^}]*\} from "\.\/render\/shown";/);
  expect(findPolicy(find)).toBe(false);
  expect(findPolicy(replace)).toBe(false);
  const loaded = shown.slice(shown.indexOf("const renderedTextOptions"), shown.indexOf("type Slot"));
  expect(loaded.match(/\brenderedBlockText\(/g)).toHaveLength(1);
  expect(shown.match(/\brenderedBlockText\(/g)).toHaveLength(1);
  expect(/resolve|true/.test(loaded)).toBe(false);
  // Planted negatives.
  expect(forwards('export { findParts } from "./shown";')).toBe(true);
  expect(textOwner(owner.replace('import type { JSX } from "solid-js";', 'import { JSX } from "solid-js";'))).toBe(true);
  expect(textOwner(owner + '\nimport { findParts } from "./shown";')).toBe(true);
  expect(findPolicy(find + '\nimport { renderedBlockText } from "./render/renderedText";')).toBe(true);
  expect(findPolicy(find.replace("buildBlockFindModel(raw, format, hidden, linkable)", "root.textContent"))).toBe(true);
  expect(findPolicy(find + "\nconst hidden = isRenderHiddenProp(key);")).toBe(true);
  expect(findPolicy(find + "\nconst o = { resolveMacro: (n) => null };")).toBe(true);
});
