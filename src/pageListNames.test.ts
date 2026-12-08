import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import { afterEach, expect, it, vi } from "vitest";

vi.mock("./pageIndex", () => ({}));

const names = ["cherry", "Page 2", "Élan", "Zebra", "日本", "a/b", "a/B", "🍎Start",
  "ALPHA", "!Notes", "Banana", "apple", "Page 10", "中文", "Ärger", "A/c", "alpha", "Dec 7th, 2026", "eclair"];
const latin = ["a/b", "a/B", "A/c", "ALPHA", "alpha", "apple", "Ärger", "Banana", "cherry", "Dec 7th, 2026",
  "eclair", "Élan", "Page 2", "Page 10", "Zebra"];
const Collator = Intl.Collator;

afterEach(() => vi.restoreAllMocks());

it.each([
  { locale: "en-US", expected: ["!Notes", "🍎Start", ...latin, "中文", "日本"], accents: ["Elan", "Élan"] },
  { locale: "zh-CN", expected: ["!Notes", "🍎Start", "日本", "中文", ...latin], accents: ["Élan", "Elan"] },
  { locale: "en-US-u-va-posix", expected: ["🍎Start", "!Notes", ...latin, "中文", "日本"], accents: ["Elan", "Élan"] },
])("orders displayed names in $locale", async ({ locale, expected, accents }) => {
  vi.resetModules();
  vi.spyOn(Intl, "Collator").mockImplementation(function (locales, options) {
    return new Collator(locales ?? locale, options);
  });
  const { comparePageListNames } = await import("./pages");
  expect([...names].sort(comparePageListNames)).toEqual(expected);
  expect([...accents].reverse().sort(comparePageListNames)).toEqual(accents);
  expect(["ς", "Σ"].sort(comparePageListNames)).toEqual(["ς", "Σ"]);
});

it("lists exported Pages ascending and Journals descending in display name order", async () => {
  const { comparePageListNames } = await import("./pages");
  const source = readFileSync("crates/tine-graph-features/src/render.rs", "utf8");
  const script = source.match(/const APP_JS: &str = r#"([\s\S]*?)"#;/)?.[1];
  expect(script).toBeDefined();
  const titles = ["Banana", "Jan 10th, 2026", "Jan 2nd, 2026", "Page 10", "Page 2", "apple"];
  const pages = titles.map((title, i) => ({
    title, ref: title.toLowerCase(), slug: `page-${i}`, journal: title.startsWith("Jan"), favorite: i === 0 || i === 5,
  }));
  const nav = { innerHTML: "" };
  runInNewContext(script!, {
    comparePageListNames,
    window: { __tinePages: pages },
    location: { pathname: "/page-0.html" },
    document: { getElementById: (id: string) => id === "tine-pages" ? nav : null },
  });

  const sections = Object.fromEntries([...nav.innerHTML.matchAll(/<h3>(.*?)<\/h3><ul>(.*?)<\/ul>/g)]
    .map(([, heading, list]) => [heading, [...list.matchAll(/<a [^>]+>(.*?)<\/a>/g)].map(([, title]) => title)]));
  expect(sections).toEqual({
    Favorites: ["Banana", "apple"],
    Journals: ["Jan 10th, 2026", "Jan 2nd, 2026"],
    Pages: ["apple", "Banana", "Page 2", "Page 10"],
  });
});
