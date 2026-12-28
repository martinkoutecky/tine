// A text of another graph stood in "Unsaved work" as one endless line, because the rule that makes a kept text
// wrap named the other kinds of entry. jsdom has no layout, so this pins the one rule for every kind.
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("wraps every kept text in the panel and limits its height by one rule", () => {
  const css = readFileSync(new URL("./unsavedRecovery.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(([, selector]) => /\bpre\b/.test(selector));
  expect(rules.map(([, selector]) => selector.trim())).toEqual([".unsaved-recovery-panel pre"]);
  for (const line of [/white-space:\s*pre-wrap;/, /word-break:\s*break-word;/, /max-height:\s*12rem;/, /overflow:\s*auto;/]) expect(rules[0][2]).toMatch(line);
});
