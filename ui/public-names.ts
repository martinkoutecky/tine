// The names by which a style sheet of the user's, or a theme made by others, colours Tine (chapter 17), and those of ours that listen
// to them. The build writes it into look.css and themes.css, where nothing of it is seen: what these set as `--link` becomes `--_link`,
// Tine's own choice, and `--link` is the public name where somebody gives one, else that. Whoever adds a name of ours adds a line here
// if others may set it. Names that only one rule asks for stand there (`--tine-missing-page-color` in missing.ts).
import type { Declaration, Plugin, Rule } from "postcss";

interface Heard {
  /** The strongest first. Unset, each means Tine's own choice, and so has no value to be read. */
  readonly tine?: readonly string[];
  /** Logseq's, weaker than those; style sheets read it, too, so it says what is in force. */
  readonly ls?: string;
  /** In the place of a colour that means none of its own. */
  readonly none?: string;
}
export const PUBLIC: Readonly<Record<string, Heard>> = {
  back: { ls: "primary-background-color" },
  side: { ls: "secondary-background-color" },
  raised: { ls: "tertiary-background-color" },
  under: { ls: "quaternary-background-color" },
  text: { ls: "primary-text-color" },
  quiet: { ls: "secondary-text-color" },
  "title-ink": { ls: "title-text-color" },
  line: { ls: "border-color" },
  link: { ls: "link-text-color" },
  "link-over": { ls: "link-text-hover-color" },
  accent: { ls: "active-primary-color" },
  chosen: { ls: "a-chosen-bg" },
  "block-chosen": { ls: "block-highlight-color" },
  selection: { ls: "selection-background-color", none: "Highlight" },
  tag: { tine: ["tine-tag-color"], ls: "tag-text-color" },
  bullet: { tine: ["tine-bullet-color"], ls: "block-bullet-color" },
  highlight: { tine: ["tine-highlight-bg"], ls: "page-mark-bg-color" },
  "highlight-text": { ls: "page-mark-color" },
  "code-ground": { ls: "page-inline-code-bg-color" },
  "code-ink": { ls: "page-inline-code-color", none: "currentcolor" },
  "said-ground": { ls: "block-properties-background-color" },
  "title-font": {},
  "page-font": { tine: ["tine-content-font", "tine-editable-font"], ls: "font-family" },
  "code-font": { tine: ["tine-mono-font"] },
  "text-size": { tine: ["tine-font-size"] },
  "title-size": { tine: ["tine-page-title-size"] },
  "day-size": { tine: ["tine-page-title-size"] },
  "bullet-size": { tine: ["tine-bullet-size"] },
  "text-wide": { tine: ["tine-content-width"] },
  harm: { tine: ["tine-danger-color"] },
  embed: { tine: ["tine-embed-accent"] },
  "embed-shade": { tine: ["tine-embed-bg"] },
  // Logseq's name for the lines can't be read: it is one for six
  guide: { tine: ["guide-color", "ls-guideline-color"] },
  ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((n) => [`guide-${n}`, { tine: [`guide-level-${n}`, `guide-hued-${n}`, "guide-color", "ls-guideline-color"] }])),
};
/** Whatever fonts are named, by us, a theme or a style sheet: the pictures of emoji stand before them. */
export const EMOJI = '"Twemoji"';
const isOfLetters = (name: string): boolean => name.endsWith("-font");
const WIDE = "text-wide", WIDE_ONE = "tine-content-width-wide";

/** What holds for the whole page, or in the small picture of a theme. */
const isOfAll = (selector: string): boolean => /^(:where\()?(:root|\[data-colours\b)[^ >+~]*$/.test(selector.trim().replace(/, /g, ","));
/** What Tine has where no theme is chosen; the sheets of the others may stand before it. */
const isTines = (selector: string): boolean => /:root\s*(,|\)|$)/.test(selector);
/** One made by others: the colours that it gives, each in its two looks, over those that Tine has (app/src/wears.js sets them). */
function given(tines: ReadonlyMap<string, string>): string {
  const names = Object.entries(PUBLIC).flatMap(([name, { ls, none }]) => (ls && !isOfLetters(name) ? [[name, ls, none ?? tines.get(name)!] as const] : []));
  const guides = ["guide", "guide-1", "guide-2", "guide-3", "guide-4", "guide-5", "guide-6"].map((name) => [name, "guideline-color", tines.get(name)!] as const);
  return `[data-colours="Made"]{${[...names, ...guides].map(([name, ls, own]) => (/^(light-dark|var|color-mix|#|currentcolor|Highlight)/.test(own) ? `--_${name}:light-dark(var(--given-light-${ls},${own}),var(--given-dark-${ls},${own}));` : "")).join("")}}`;
}
const chain = (name: string, others: readonly string[]): string => others.reduceRight((rest, one) => `var(--${one}, ${rest})`, `var(--_${name})`);
const hears = ({ tine = [], ls }: Heard): readonly string[] => [...tine, ...(ls ? [`ls-${ls}`] : [])];

function bindings(): string {
  const all = Object.entries(PUBLIC);
  const said = (line: (name: string, heard: Heard) => string): string => all.map(([name, heard]) => line(name, heard)).join("");
  const hues = [1, 2, 3, 4, 5, 6].map((n) => `--guide-hued-${n}:light-dark(hsl(var(--guide-hue-${n}) 47% 51% / 0.54),hsl(var(--guide-hue-${n}) 75% 71% / 0.55));`).join("");
  return `:where(:root){${said((name, { ls }) => (ls ? `--ls-${ls}:var(--_${name});` : ""))}--tine-editable-emoji-font:${EMOJI};}
:where(:root,body){${hues}${said((name, heard) => `--${name}:${isOfLetters(name) ? `${EMOJI}, ` : ""}${chain(name, hears(heard))};`)}}
:where(:root[data-wide="true"],:root[data-wide="true"] body){--${WIDE}:var(--${WIDE_ONE},var(--_${WIDE}));}
:where([data-colours]:not(:root)){${said((name) => `--${name}:var(--_${name});`)}}`;
}

export const publicNames = (): Plugin => ({
  postcssPlugin: "public-names",
  Once(root, { parse }) {
    const missing = new Set(Object.keys(PUBLIC));
    const tines = new Map<string, string>();
    let first: Rule | null = null;
    let last: Rule | null = null;
    root.walkRules((rule) => {
      if (!/\/shell\/(look|themes)\.css$/.test(rule.source?.input.file?.replaceAll("\\", "/") ?? "")) return;
      const ours = rule.nodes.filter((one): one is Declaration => one.type === "decl" && one.prop.slice(2) in PUBLIC);
      const selectors = rule.selectors, all = selectors.filter(isOfAll);
      if (rule.parent?.type !== "root" || !ours.length || !all.length) return;
      if (all.length < selectors.length) {
        // what it says of a thing in the page stays as it is
        rule.cloneBefore({ selectors: selectors.filter((one) => !isOfAll(one)) });
        rule.selectors = all;
      }
      for (const one of ours) {
        missing.delete(one.prop.slice(2));
        if (isTines(rule.selector) && !tines.has(one.prop.slice(2))) tines.set(one.prop.slice(2), one.value);
        one.prop = `--_${one.prop.slice(2)}`;
      }
      first ??= rule;
      last = rule;
    });
    if (!last) return; // a sheet that doesn't hold them
    if (missing.size) throw root.error(`public-names: look.css gives no value to ${[...missing].join(", ")}`);
    const unknown = Object.keys(PUBLIC).filter((name) => !tines.has(name));
    if (unknown.length) throw root.error(`public-names: look.css gives no value for the whole page to ${unknown.join(", ")}`);
    (first as unknown as Rule).after(parse(given(tines)).nodes); // what is chosen in the settings comes behind it
    (last as Rule).after(parse(bindings()).nodes);
  },
});
