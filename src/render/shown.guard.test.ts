import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

function bypassesBinding(source: string, path = "") {
  const reader = /^(?:render\/renderedSelection|editor\/renderedSelection|comments\/view\/resolvedCommentAnchor|sheet\/interactions)\.ts$/.test(path);
  const conversion = /\b(?:rawOffsetToVisibleOffset|visibleOffsetToRawByte|editorOffsetOfRaw|rawByteOfEditor)\b/.test(source);
  if (reader && (conversion || /\b(?:ShownText|utf8ByteToUtf16Offset|TextDecoder)\b/.test(source))) return true;
  if (conversion && /\b(?:startContainer|closestSpanElement|spanDataFromElement|ShownText)\b|\bdata-so\b/.test(source)) return true;
  if (/querySelectorAll\s*\([^)]*\[data-so\]/.test(source)) return true;
  if (path !== "render/spans.ts" && /\bmountedEditor\b/.test(source)) return true;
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

it("rejects a second mounted projection while allowing unrelated text conversions", () => {
  const editor = "editor/renderedSelection.ts";
  const alias = 'import { rawOffsetToVisibleOffset as visible } from "../text";';
  expect(bypassesBinding(alias + 'function renamed(r) { return visible(raw, find(r.startContainer), hide) }')).toBe(true);
  expect(bypassesBinding('for (const x of node.querySelectorAll("[data-so]")) visit(x)')).toBe(true);
  expect(bypassesBinding('import { mountedEditor as other } from "./shown"')).toBe(true);
  expect(bypassesBinding(alias + 'visible(raw, n, hide)', editor)).toBe(true);
  expect(bypassesBinding('import { visibleOffsetToRawByte as byte } from "../text"', "sheet/interactions.ts")).toBe(true);
  expect(bypassesBinding(alias + 'visible(raw, n, hide)')).toBe(false);
  expect(bypassesBinding('return { "data-so": String(span[0]) }')).toBe(false);
});

it("keeps the logical text walk and plain segment decisions in shown.ts", () => {
  const others = readdirSync("src", { recursive: true, encoding: "utf8" }).filter(path => {
    if (!/\.tsx?$/.test(path) || /\.test\.|_bytes\.ts$/.test(path)) return false;
    if (path.replaceAll("\\", "/") === "render/shown.ts") return false;
    const source = readFileSync(`src/${path}`, "utf8");
    if (bypassesBinding(source, path.replaceAll("\\\\", "/"))) return true;
    return /\b(?:childNodes|firstChild|createTreeWalker)\b/.test(source)
      && /\b(?:TEXT_NODE|textContent|nodeValue)\b/.test(source)
      && /(?:===?|case)\s*["']br["']/i.test(source) && /["']img["']/i.test(source)
      && /["']alt["']|\.alt\b/.test(source);
  });
  expect(others).toEqual([]);
});
