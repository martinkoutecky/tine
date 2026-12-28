// GH #1012: a date picked on a block without title text goes after an empty
// first line, because Logseq reads a block's first line as its title and takes
// no date from it. The commands that run on that shape afterwards keep it.
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { blockRegions, initParser } from "../text/parse";
import { resetStore } from "./index";
import { loadSingle } from "./workingSet";
import { doc } from "./model";
import { readSchedule, setSchedule } from "./edits/properties";
import { cycled, titled } from "../tests/title.test.support";
import { setWorkflow } from "../taskWorkflow";
import { facetsOf } from "../text/facets";
import { advanceRepeat, parseRepeater } from "../text/repeat";
import type { Format } from "../types";

beforeAll(() => initParser());
beforeEach(() => { resetStore(); setWorkflow("todo"); });

const LB = ":LOGBOOK:\nCLOCK: [2026-10-01 Wed 10:00]--[2026-10-01 Wed 10:05] =>  00:05:00\n:END:";

function load(raw: string, format: Format) {
  resetStore();
  loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, blocks: [{ id: "b", raw, collapsed: false, children: [] }], format });
}
function picked(raw: string, format: Format, repeater: string | null = null): string {
  load(raw, format);
  setSchedule("b", "scheduled", { y: 2026, m: 9, d: 3 }, repeater, null); // m is 0-based; as the picker, it names the time too
  return doc.byId.b.raw;
}
const datedOffLine0 = (raw: string, format: Format) => {
  const planning = blockRegions(raw, format).planning;
  return planning.length > 0 && planning.every(p => p.line[0] > 0);
};

describe("a date picked on a block without title text (GH #1012)", () => {
  it.each(["md", "org"] as const)("is written after an empty first line (%s)", (format) => {
    expect(picked("", format)).toBe("\nSCHEDULED: <2026-10-03 Sat>");
    expect(picked(LB, format)).toBe(`\nSCHEDULED: <2026-10-03 Sat>\n${LB}`);
    expect(picked("x", format)).toBe("x\nSCHEDULED: <2026-10-03 Sat>");
  });

  it.each(["md", "org"] as const)("a marker goes on the empty title line and comes off it again (%s)", (format) => {
    const raw = picked("", format);
    const todo = cycled(raw, "todo", format);
    expect(todo).toBe("TODO \nSCHEDULED: <2026-10-03 Sat>");
    expect(blockRegions(todo, format).header.marker).toBe("TODO");
    expect(datedOffLine0(todo, format)).toBe(true);
    const done = titled(todo, { marker: "DONE" }, format);
    expect(cycled(done, "todo", format)).toBe("\nSCHEDULED: <2026-10-03 Sat>");
    expect(titled(todo, { marker: null }, format)).toBe("\nSCHEDULED: <2026-10-03 Sat>");
  });

  it.each(["md", "org"] as const)("completing a repeating task rolls the date on its own line (%s)", (format) => {
    const todo = titled(picked("", format, "+1w"), { marker: "TODO" }, format);
    expect(titled(todo, { marker: "DONE" }, format)).toBe("TODO \nSCHEDULED: <2026-10-10 Sat +1w>");
  });

  it.each(["md", "org"] as const)("the date an older Tine wrote on the first line is no date of the block; picking it again is the way back (%s)", (format) => {
    const old = "SCHEDULED: <2026-09-26 Sat 09:30 .+1w>";
    for (const raw of [old, `${old}\n${LB}`]) {
      load(raw, format);
      expect(facetsOf(raw, format).scheduled).toBeNull();
      // The picker starts from the date its pick replaces, so the time and repeat are kept.
      expect(readSchedule("b", "scheduled")).toEqual({ y: 2026, m: 8, d: 26, time: "09:30", repeater: ".+1w" });
      expect(advanceRepeat(raw, format)).toBeNull();
      const after = picked(raw, format);
      expect(after).toBe(`\nSCHEDULED: <2026-10-03 Sat>${raw.slice(old.length)}`);
      expect(facetsOf(after, format).scheduled).toBe("2026-10-03 Sat");
    }
  });

  it.each([[".+1w", { mode: ".+", num: 1, unit: "w" }], ["++2d", { mode: "++", num: 2, unit: "d" }], ["+3m", { mode: "+", num: 3, unit: "m" }]] as const)(
    "a repeat of %s picked in the date picker is read back and rolls the task", (cookie, parts) => {
      vi.useFakeTimers({ now: new Date(2026, 9, 5, 12), toFake: ["Date"] });
      try {
        expect(parseRepeater(cookie)).toEqual(parts);
        const next = { ".+1w": "2026-10-12 Mon", "++2d": "2026-10-07 Wed", "+3m": "2027-01-03 Sun" }[cookie];
        expect(titled(titled(picked("", "md", cookie), { marker: "TODO" }), { marker: "DONE" })).toBe(`TODO \nSCHEDULED: <${next} ${cookie}>`);
      } finally { vi.useRealTimers(); }
    });

  it("a heading on a titled block after an empty first line is unchanged", () => {
    expect(titled("\nTitle", { heading: 1 })).toBe("# Title");
  });
});
