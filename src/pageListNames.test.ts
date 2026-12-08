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
