import { describe, it, expect } from "vitest";
import dateGoldenRaw from "./fixtures/date-golden.json?raw";
import journalTitleGoldenRaw from "../tests/fixtures/i12-journal-title-golden.json?raw";
import { JOURNAL_TITLE_FORMATS } from "./journalTitleFormats";
import ogFormats from "../tests/fixtures/og-journal-formats.json";
import {
  formatJournal,
  parseJournalWith,
  setJournalTitleFormat,
  parseJournalTitle,
  localDayKey,
  localDateFromDayKey,
  localDayRolloverDelay,
  shiftJournalDay,
  type JournalDateParts,
} from "./journal";

const isJournalTitle = (name: string): boolean => parseJournalTitle(name) !== null;

it("shifts ordinals across a skipped local date and month boundary", () => {
  expect(shiftJournalDay(19930820, 1)).toBe(19930821);
  expect(shiftJournalDay(19930821, 1)).toBe(19930822);
  expect(shiftJournalDay(20260301, -1)).toBe(20260228);
});

it("inverts a valid journal day key in years below 100", () => {
  const day = localDateFromDayKey(10102);
  expect([day.getFullYear(), day.getMonth() + 1, day.getDate()]).toEqual([1, 1, 2]);
});

type FormatVector = {
  fmt: string;
  date: JournalDateParts;
  title: string;
};

type ParseVector = {
  fmt: string;
  input: string;
  date: JournalDateParts | null;
};

type DateGoldenFixture = {
  _readme: string;
  format: FormatVector[];
  parse: ParseVector[];
};

const dateGolden = JSON.parse(dateGoldenRaw) as DateGoldenFixture;
const journalTitleGolden = JSON.parse(journalTitleGoldenRaw) as { cases: { name: string; expected: boolean }[] };

it("formats and parses every source-derived OG journal preset through wasm (I-12)", () => {
  for (const { pattern, title } of ogFormats.formats) {
    expect(formatJournal(new Date(2024, 0, 5), pattern), pattern).toBe(title);
    expect(parseJournalWith(title, pattern), pattern).toEqual({ y: 2024, m: 1, d: 5 });
  }
  expect(formatJournal(new Date(2024, 0, 5), "EE, yyyy-MM-dd")).toBe("Fri, 2024-01-05");
  for (const [pattern, title] of [["E, yyyy-MM-dd", "F, 2024-01-05"], ["EE, yyyy-MM-dd", "Fr, 2024-01-05"]]) {
    expect(parseJournalWith(title, pattern)).toEqual({ y: 2024, m: 1, d: 5 });
  }
});

it("offers exactly the source-derived OG preset list", () => {
  expect([...JOURNAL_TITLE_FORMATS]).toEqual(ogFormats.formats.map(f => f.pattern));
});

function localDate({ y, m, d }: JournalDateParts): Date {
  return new Date(y, m - 1, d);
}

describe("isJournalTitle (route [[date]] links to journals)", () => {
  it("matches the Rust journal title fixture", () => {
    setJournalTitleFormat(null);
    for (const { name, expected } of journalTitleGolden.cases) {
      expect(isJournalTitle(name), name).toBe(expected);
    }
  });
  it("recognizes the default MMM do, yyyy format", () => {
    setJournalTitleFormat("MMM do, yyyy");
    expect(isJournalTitle("Jun 26th, 2026")).toBe(true);
    expect(isJournalTitle("January 1st, 2020")).toBe(true);
    expect(isJournalTitle("Some Page")).toBe(false);
    expect(isJournalTitle("kitchen-sink")).toBe(false);
    expect(isJournalTitle("")).toBe(false);
  });

  it("recognizes a custom weekday format", () => {
    setJournalTitleFormat("EEEE, dd-MM-yyyy");
    expect(isJournalTitle("Friday, 26-06-2026")).toBe(true);
    expect(isJournalTitle("Thursday, 25-06-2026")).toBe(true);
    expect(isJournalTitle("not a date")).toBe(false);
    // The weekday word is consumed but not validated (mirrors the backend).
    expect(isJournalTitle("Monday, 26-06-2026")).toBe(true);
  });

  it("always accepts ISO + the default as fallbacks, whatever the active format", () => {
    setJournalTitleFormat("EEEE, dd-MM-yyyy");
    expect(isJournalTitle("2026-06-26")).toBe(true);
    expect(isJournalTitle("Jun 26th, 2026")).toBe(true);
  });

  it("rejects out-of-range values and trailing junk", () => {
    setJournalTitleFormat("yyyy-MM-dd");
    expect(isJournalTitle("2026-13-26")).toBe(false); // month 13
    expect(isJournalTitle("2026-06-40")).toBe(false); // day 40
    expect(isJournalTitle("2026-06-26 extra")).toBe(false);
    expect(isJournalTitle("Feb 31st, 2026")).toBe(false);
    expect(isJournalTitle("2026_06_26")).toBe(true);
  });
});

describe("journal date grammar golden fixture", () => {
  it("formatJournal matches Rust date.rs vectors", () => {
    for (const vector of dateGolden.format) {
      expect(formatJournal(localDate(vector.date), vector.fmt), vector.fmt).toBe(vector.title);
    }
  });

  it("parseJournalWith matches Rust date.rs vectors", () => {
    // Wrong ordinal suffixes are intentional: OG cljs-time's
    // internal/parse.cljs parse-ordinal-suffix accepts any st/nd/rd/th suffix.
    for (const vector of dateGolden.parse) {
      expect(parseJournalWith(vector.input, vector.fmt), `${vector.fmt} <- ${vector.input}`).toEqual(
        vector.date,
      );
    }
  });
});

it("parses the containing journal's date across configured and fallback titles", () => {
  setJournalTitleFormat("dd.MM.yyyy");
  expect(localDayKey(parseJournalTitle("21.07.2026")!)).toBe(20260721);
  expect(localDayKey(parseJournalTitle("2026-07-21")!)).toBe(20260721);
  expect(parseJournalTitle("ordinary page")).toBeNull();
  setJournalTitleFormat(null);
});

it("computes the next local calendar rollover without 24-hour arithmetic", () => {
  expect(localDayRolloverDelay(new Date(2026, 6, 21, 23, 59, 59, 900))).toBe(125);
});

it("offers all three dotted Logseq journal title formats", () => {
  for (const pattern of ["E, dd.MM.yyyy", "EEE, dd.MM.yyyy", "EEEE, dd.MM.yyyy"]) {
    expect(JOURNAL_TITLE_FORMATS).toContain(pattern);
    const title = formatJournal(new Date(2026, 6, 21), pattern);
    expect(parseJournalWith(title, pattern)).toEqual({ y: 2026, m: 7, d: 21 });
  }
});

 it("classification and conversion agree for trimmed titles and early years (D17)", () => {
   setJournalTitleFormat(null);
   for (const title of ["0099-01-01", " 0099-01-01 ", "0000_02_29"]) {
     expect(isJournalTitle(title)).toBe(true);
     const date = parseJournalTitle(title)!;
     expect(date).not.toBeNull();
     expect(date.getFullYear()).toBe(Number(title.trim().slice(0, 4)));
   }
 });
