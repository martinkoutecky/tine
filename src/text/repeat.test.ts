import { beforeAll, describe, it, expect, vi } from "vitest";
import { initParser } from "./parse";
import { advanceRepeat } from "./repeat";
import { checkboxTarget } from "./marker";
import { leadingMarker } from "../markers";
import { cycled, titled } from "../tests/title.test.support";
import { setWorkflow } from "../taskWorkflow";

beforeAll(() => initParser());

/** A parser-owned planning repeater exists exactly when `advanceRepeat` advances it. */
const hasRepeater = (raw: string, format: "md" | "org"): boolean => advanceRepeat(raw, format) !== null;
type Flow = "todo" | "now";
/** The block completed through the one title function. */
const rollRepeat = (raw: string, flow: Flow, format: "md" | "org") => {
  setWorkflow(flow);
  try { return titled(raw, { marker: "DONE" }, format); } finally { setWorkflow("todo"); }
};
/** A click on the checkbox; null without one. */
const toggleTaskDone = (raw: string, flow: Flow, format: "md" | "org") => {
  setWorkflow(flow);
  try {
    return checkboxTarget(leadingMarker(raw, format), flow) === undefined ? null
      : titled(raw, ({ marker }) => ({ marker: checkboxTarget(marker, flow) }), format);
  } finally { setWorkflow("todo"); }
};

describe("repeaters", () => {
  it("threads Org through planning and protects Org literal repeaters", () => {
    const literal = "#+BEGIN_SRC text\nSCHEDULED: <2026-06-16 Tue +1w>\n#+END_SRC";
    const raw = `DOING task\nSCHEDULED: <2026-06-16 Tue +1w>\n${literal}`;
    expect(hasRepeater(raw, "org")).toBe(true);
    expect(rollRepeat(raw, "todo", "org")).toBe(`TODO task\nSCHEDULED: <2026-06-23 Tue +1w>\n${literal}`);
    expect(hasRepeater(`TODO task\n${literal}`, "org")).toBe(false);
  });
  it("detects a repeater on scheduled/deadline", () => {
    expect(hasRepeater("TODO x\nSCHEDULED: <2026-06-16 Tue +1w>", "md")).toBe(true);
    expect(hasRepeater("TODO x\nSCHEDULED: <2026-06-16 Tue>", "md")).toBe(false);
    expect(hasRepeater("plain", "md")).toBe(false);
  });

  it("rolls a weekly repeater forward and resets the marker", () => {
    const out = rollRepeat("DOING water plants\nSCHEDULED: <2026-06-16 Tue +1w>", "todo", "md");
    expect(out).toBe("TODO water plants\nSCHEDULED: <2026-06-23 Tue +1w>");
  });

  it("rolls monthly + uses :now workflow open state (LATER)", () => {
    const out = rollRepeat("NOW pay rent\nDEADLINE: <2026-06-16 Tue +1m>", "now", "md");
    expect(out).toBe("LATER pay rent\nDEADLINE: <2026-07-16 Thu +1m>");
  });

  it("the state key rolls a repeater instead of marking DONE", () => {
    const raw = cycled("DOING jog\nSCHEDULED: <2026-06-16 Tue +1d>");
    expect(raw).toBe("TODO jog\nSCHEDULED: <2026-06-17 Wed +1d>");
  });

  it("the state key behaves normally for non-repeating tasks", () => {
    const raw = cycled("DOING jog");
    expect(raw).toBe("DONE jog");
  });

  it("toggleTaskDone checks an open task to DONE and unchecks back to the open marker", () => {
    expect(toggleTaskDone("TODO buy milk", "todo", "md")).toBe("DONE buy milk");
    expect(toggleTaskDone("DOING buy milk", "todo", "md")).toBe("DONE buy milk");
    expect(toggleTaskDone("DONE buy milk", "todo", "md")).toBe("TODO buy milk");
    // `now` workflow unchecks to LATER, not TODO.
    expect(toggleTaskDone("DONE buy milk", "now", "md")).toBe("LATER buy milk");
  });

  it("toggleTaskDone preserves following lines (properties/scheduled) on line 0 rewrite", () => {
    expect(toggleTaskDone("TODO ship\nSCHEDULED: <2026-07-10 Fri>", "todo", "md")).toBe(
      "DONE ship\nSCHEDULED: <2026-07-10 Fri>"
    );
  });

  it("toggleTaskDone rolls a repeater forward instead of closing it", () => {
    expect(toggleTaskDone("TODO water\nSCHEDULED: <2026-06-16 Tue +1w>", "todo", "md")).toBe(
      "TODO water\nSCHEDULED: <2026-06-23 Tue +1w>"
    );
  });

  it("toggleTaskDone returns null for blocks with no checkbox (no marker / CANCELED)", () => {
    expect(toggleTaskDone("just a note", "todo", "md")).toBeNull();
    expect(toggleTaskDone("CANCELED nope", "todo", "md")).toBeNull();
  });

  it("a ++ catch-up repeater advances past today and preserves the ++ kind", () => {
    // Stored date far in the past so catch-up must skip many occurrences.
    const out = rollRepeat("TODO standup\nSCHEDULED: <2020-01-06 Mon ++1w>", "todo", "md")!;
    expect(out).toContain("++1w"); // NOT downgraded to +1w
    const m = /<(\d{4})-(\d{2})-(\d{2})/.exec(out)!;
    const d = new Date(+m[1], +m[2] - 1, +m[3]);
    const todayStart = new Date();
    todayStart.setHours(0, 0, 0, 0);
    expect(d.getTime()).toBeGreaterThan(todayStart.getTime());
  });
});

it("D19 completing a timed task advances its date and preserves the time", () => {
  for (const format of ["md", "org"] as const) {
    expect(toggleTaskDone("TODO task\nSCHEDULED: <2026-09-30 Wed 09:00 +1w>", "todo", format))
      .toBe("TODO task\nSCHEDULED: <2026-10-07 Wed 09:00 +1w>");
  }
});

it("D19 timed repetition shares all supported modes, both planning kinds and literal exclusions", () => {
  vi.useFakeTimers(); vi.setSystemTime(new Date(2026,8,30,12));
  try {
    for (const format of ["md","org"] as const) for (const kind of ["SCHEDULED","DEADLINE"]) {
      for (const [cookie, next] of [["+1w","2026-10-07 Wed"],[".+1w","2026-10-07 Wed"],["++1w","2026-10-07 Wed"]]) {
        const raw = `TODO résumé\r\n${kind}: <2026-09-30 Wed 9:05 ${cookie}>\r\nbody`;
        expect(toggleTaskDone(raw,"todo",format)).toBe(`TODO résumé\r\n${kind}: <${next} 09:05 ${cookie}>\r\nbody`);
      }
    }
    expect(toggleTaskDone("TODO zero\nSCHEDULED: <2026-09-30 Wed +0d>","todo","md"))
      .toBe("TODO zero\nSCHEDULED: <2026-09-30 Wed +0d>");
    expect(toggleTaskDone("TODO hour\nSCHEDULED: <2026-09-30 Wed +1h>","todo","md"))
      .toBe("DONE hour\nSCHEDULED: <2026-09-30 Wed +1h>");
  } finally { vi.useRealTimers(); }
});

describe("catch-up repeater with a date centuries old (L7s7-02)", () => {
  it("still lands past today, however old the date is", () => {
    vi.useFakeTimers({ now: new Date(2026, 10, 2, 12) });
    try {
      expect(rollRepeat("TODO x\nSCHEDULED: <0026-10-22 Thu ++1d>", "todo", "md")).toMatch(/<2026-11-03 \w+ \+\+1d>/);
      expect(rollRepeat("TODO x\nSCHEDULED: <0026-10-22 Thu ++2w>", "todo", "md")).toMatch(/<2026-11-\d\d \w+ \+\+2w>/);
    } finally { vi.useRealTimers(); }
  });
  it("rolls an ordinary overdue daily and weekly catch-up to the same day as stepping would", () => {
    vi.useFakeTimers({ now: new Date(2026, 5, 16, 12) });
    try {
      expect(rollRepeat("TODO x\nSCHEDULED: <2026-06-16 Tue ++1d>", "todo", "md")).toContain("<2026-06-17");
      expect(rollRepeat("TODO x\nSCHEDULED: <2026-06-02 Tue ++1w>", "todo", "md")).toContain("<2026-06-23");
      expect(rollRepeat("TODO x\nSCHEDULED: <2026-06-20 Sat ++1w>", "todo", "md")).toContain("<2026-06-27");
    } finally { vi.useRealTimers(); }
  });
});
