import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

function bypassesBinding(source: string) {
  if (/\bPlainRuns\b/.test(source)) return true;
  return source.split(/^(?:export )?(?:function|class|const) /m).some(body => {
    const triples = /for\s*\(\s*(?:let|const)\s*\[\s*\w+\s*,\s*\w+\s*,\s*\w+\s*\]\s+of/.test(body);
    const lookup = triples && /(?:return|=)\s*\w+\s*\+\s*\(\s*\w+\s*-\s*\w+\s*\)/.test(body);
    const ownership = /parentElement/.test(body) && /data-so|hasForeignSourceWithin/.test(body)
      && /\.span\s*\[|\.kind\s*===?\s*["']plain/.test(body);
    return lookup || ownership;
  });
}

it("detects copied segment and ownership decisions and aliased cursor imports", () => {
  expect(bypassesBinding("for (const [a,b,n] of parts) if (x < a+n) return b + (x-a)")).toBe(true);
  expect(bypassesBinding('for (let p = e.parentElement; p; p = p.parentElement) if (p.hasAttribute("data-so") && d.span[0] < low) return null')).toBe(true);
  expect(bypassesBinding('import { PlainRuns as Alias } from "./shown"')).toBe(true);
});

it("keeps the logical text walk and plain segment decisions in shown.ts", () => {
  const others = readdirSync("src", { recursive: true, encoding: "utf8" }).filter(path => {
    if (!/\.tsx?$/.test(path) || /\.test\.|_bytes\.ts$/.test(path)) return false;
    if (path.replaceAll("\\", "/") === "render/shown.ts") return false;
    const source = readFileSync(`src/${path}`, "utf8");
    if (bypassesBinding(source)) return true;
    return /\b(?:childNodes|firstChild|createTreeWalker)\b/.test(source)
      && /\b(?:TEXT_NODE|textContent|nodeValue)\b/.test(source)
      && /(?:===?|case)\s*["']br["']/i.test(source) && /["']img["']/i.test(source)
      && /["']alt["']|\.alt\b/.test(source);
  });
  expect(others).toEqual([]);
});
