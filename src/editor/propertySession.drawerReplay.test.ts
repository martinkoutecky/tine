import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { blockRegions, initParser } from "../render/parse";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";
import {
  BUILTIN_HIDE,
  HIDE_ALL,
  SHEET_CELL_HIDE,
  splitProps,
  type PropFormat,
} from "../text/properties";
import { propertyEditorSession } from "../render/propertySession";

beforeAll(() => initParser());
afterEach(() => setGraphMeta(null));

const ID = "11111111-1111-4111-8111-111111111111";
const OLD_CLOCK = "CLOCK: [2026-10-20 Tue 08:00:00]";
const NEW_CLOCK = "CLOCK: [2026-10-21 Wed 09:00:00]";
const THIRD_CLOCK = "CLOCK: [2026-10-22 Thu 10:00:00]";
const OLD_DRAWER = `:LOGBOOK:\n${OLD_CLOCK}\n:END:`;
const NEW_DRAWER = `:LOGBOOK:\n${NEW_CLOCK}\n:END:`;
const THIRD_DRAWER = `:LOGBOOK:\n${THIRD_CLOCK}\n:END:`;

function countOccurrences(haystack: string, needle: string): number {
  return haystack.split(needle).length - 1;
}

function propsOf(format: PropFormat, withOwner = true): string {
  if (format === "md") return withOwner ? `id:: ${ID}\nowner:: Ada` : `id:: ${ID}`;
  return withOwner ? `:PROPERTIES:\n:id: ${ID}\n:owner: Ada\n:END:` : `:PROPERTIES:\n:id: ${ID}\n:END:`;
}

describe("TX-window-drawer multi-keystroke session seam", () => {
  it.each([
    ["md", BUILTIN_HIDE, "builtin"],
    ["md", HIDE_ALL, "all"],
    ["md", SHEET_CELL_HIDE, "sheet_cell"],
    ["md", BUILTIN_HIDE, "configured"],
    ["org", BUILTIN_HIDE, "builtin"],
    ["org", HIDE_ALL, "all"],
    ["org", SHEET_CELL_HIDE, "sheet_cell"],
    ["org", BUILTIN_HIDE, "configured"],
  ] as const)(
    "R2: char-by-char typing :LOGBOOK:... :END: suffix never resurrects or duplicates (%s, %s)",
    (format, hide, mode) => {
      if (mode === "configured") setGraphMeta({ block_hidden_properties: ["owner"] } as GraphMeta);
      const raw0 = `plain\n${propsOf(format, true)}\n${OLD_DRAWER}`;
      const session = propertyEditorSession();
      const parts0 = session.split(raw0, hide, format);
      let previous = raw0;
      let visible = parts0.visible;
      let seenValidEnd = false;

      for (const ch of `\n${NEW_DRAWER} suffix`) {
        visible += ch;
        const current = session.split(previous, hide, format);
        previous = session.join(visible, current.hidden, previous, hide, format);

        expect(blockRegions(previous, format).id?.value).toBe(ID);

        if (!seenValidEnd && !visible.includes(NEW_DRAWER)) {
          // Incomplete drawer before `:END:` MUST retain old history (`noLoss`).
          expect(previous).toContain(OLD_CLOCK);
        } else if (visible.endsWith(NEW_DRAWER) || visible.endsWith(`${NEW_DRAWER} `)) {
          seenValidEnd = true;
          expect(session.split(previous, hide, format).visible).toBe(visible);
          expect(previous).not.toContain(OLD_CLOCK);
          expect(countOccurrences(previous, NEW_CLOCK)).toBe(1);
        } else {
          // Broken `:END: s...` after replacement MUST NOT resurrect OLD_CLOCK or duplicate NEW_CLOCK.
          expect(seenValidEnd).toBe(true);
          expect(previous).not.toContain(OLD_CLOCK);
          expect(countOccurrences(previous, NEW_CLOCK)).toBe(1);
          expect(previous).toContain(visible.slice(visible.indexOf(":LOGBOOK:")));
        }
      }
      expect(previous).toContain(`${NEW_DRAWER} suffix`);
      expect(previous).not.toContain(OLD_CLOCK);
    },
  );

  it.each([
    ["md", true],
    ["md", false],
    ["org", true],
    ["org", false],
  ] as const)(
    "R3: keystroke 2+ stays canonical without layout jump (format=%s, withId=%s)",
    (format, withId) => {
      const raw0 = withId ? `DOING x\n${propsOf(format, false)}\n${OLD_DRAWER}` : `DOING x\n${OLD_DRAWER}`;
      const expectedCanon = (body: string, clocks: string[]) => {
        const drawer = `:LOGBOOK:\n${clocks.join("\n")}\n:END:`;
        const head = withId ? `DOING x\n${propsOf(format, false)}\n${drawer}` : `DOING x\n${drawer}`;
        return body ? `${head}\n${body}` : head;
      };

      const session = propertyEditorSession();
      let previous = raw0;

      // Keystroke 1: typed drawer after body -> canonical placement (M2).
      const vis1 = `DOING x\nbody\n${NEW_DRAWER}`;
      previous = session.join(vis1, session.split(previous, BUILTIN_HIDE, format).hidden, previous, BUILTIN_HIDE, format);
      expect(previous).toBe(expectedCanon("body", [NEW_CLOCK]));
      expect(session.split(previous, BUILTIN_HIDE, format).visible).toBe(vis1);

      // Keystroke 2: edit body -> MUST stay canonical (no jump back to `body2\n:LOGBOOK:`).
      const vis2 = `DOING x\nbody2\n${NEW_DRAWER}`;
      previous = session.join(vis2, session.split(previous, BUILTIN_HIDE, format).hidden, previous, BUILTIN_HIDE, format);
      expect(previous).toBe(expectedCanon("body2", [NEW_CLOCK]));
      expect(session.split(previous, BUILTIN_HIDE, format).visible).toBe(vis2);

      // Keystroke 3: add a second drawer -> stays merged canonically across further edits.
      const vis3 = `DOING x\nbody2\n${NEW_DRAWER}\n${THIRD_DRAWER}`;
      previous = session.join(vis3, session.split(previous, BUILTIN_HIDE, format).hidden, previous, BUILTIN_HIDE, format);
      expect(previous).toBe(expectedCanon("body2", [NEW_CLOCK, THIRD_CLOCK]));
      const vis4 = `DOING x\nbody3\n${NEW_DRAWER}\n${THIRD_DRAWER}`;
      previous = session.join(vis4, session.split(previous, BUILTIN_HIDE, format).hidden, previous, BUILTIN_HIDE, format);
      expect(previous).toBe(expectedCanon("body3", [NEW_CLOCK, THIRD_CLOCK]));
    },
  );

  it.each([
    ["md", true, "backspace"],
    ["md", false, "backspace"],
    ["md", true, "suffix"],
    ["md", false, "suffix"],
    ["md", true, "fence"],
    ["org", true, "backspace"],
    ["org", false, "backspace"],
    ["org", true, "suffix"],
    ["org", false, "suffix"],
  ] as const)(
    "R4: break :END: then edit then restore :END: roundtrips canonically (%s, withId=%s, break=%s)",
    (format, withId, mode) => {
      const raw0 = withId ? `DOING x\n${propsOf(format, false)}\n${OLD_DRAWER}` : `DOING x\n${OLD_DRAWER}`;
      const session = propertyEditorSession();
      const vis1 = `DOING x\nbody\n${NEW_DRAWER}`;
      const raw1 = session.join(vis1, session.split(raw0, BUILTIN_HIDE, format).hidden, raw0, BUILTIN_HIDE, format);
      expect(raw1).not.toContain(OLD_CLOCK);
      expect(raw1.indexOf(":LOGBOOK:")).toBeLessThan(raw1.indexOf("\nbody"));
      if (withId) expect(raw1.indexOf(ID)).toBeLessThan(raw1.indexOf(":LOGBOOK:"));

      // Break `:END:`.
      const visBroken =
        mode === "backspace"
          ? vis1.slice(0, -1)
          : mode === "suffix"
            ? `${vis1} suffix`
            : `DOING x\nbody\n\`\`\`\n${NEW_DRAWER}\n\`\`\``;
      const rawBroken = session.join(
        visBroken,
        session.split(raw1, BUILTIN_HIDE, format).hidden,
        raw1,
        BUILTIN_HIDE,
        format,
      );
      expect(rawBroken).not.toContain(OLD_CLOCK);
      expect(countOccurrences(rawBroken, NEW_CLOCK)).toBe(1);
      if (withId) expect(blockRegions(rawBroken, format).id?.value).toBe(ID);

      // Edit body while broken.
      const visBrokenEdited = visBroken.replace("body", "body2");
      const rawBrokenEdited = session.join(
        visBrokenEdited,
        session.split(rawBroken, BUILTIN_HIDE, format).hidden,
        rawBroken,
        BUILTIN_HIDE,
        format,
      );
      expect(rawBrokenEdited).not.toContain(OLD_CLOCK);
      expect(countOccurrences(rawBrokenEdited, NEW_CLOCK)).toBe(1);

      // Restore `:END:` (and revert body2 -> body) -> exact canonical roundtrip!
      const rawRestored = session.join(
        vis1,
        session.split(rawBrokenEdited, BUILTIN_HIDE, format).hidden,
        rawBrokenEdited,
        BUILTIN_HIDE,
        format,
      );
      expect(rawRestored).toBe(raw1);
    },
  );

  it.each(["md", "org"] as const)(
    "R4b: two drawers partial break -> full break -> restore merges canonically (%s)",
    (format) => {
      const raw0 = `DOING x\n${propsOf(format, false)}\n${OLD_DRAWER}`;
      const session = propertyEditorSession();
      const visTwo = `DOING x\nbody\n${NEW_DRAWER}\n${THIRD_DRAWER}`;
      const raw1 = session.join(visTwo, session.split(raw0, BUILTIN_HIDE, format).hidden, raw0, BUILTIN_HIDE, format);
      expect(countOccurrences(raw1, ":LOGBOOK:")).toBe(1);

      // Break only the second drawer.
      const visPartial = `${visTwo} broken`;
      const raw2 = session.join(visPartial, session.split(raw1, BUILTIN_HIDE, format).hidden, raw1, BUILTIN_HIDE, format);
      expect(raw2).not.toContain(OLD_CLOCK);
      expect(countOccurrences(raw2, NEW_CLOCK)).toBe(1);
      expect(countOccurrences(raw2, THIRD_CLOCK)).toBe(1);

      // Break both drawers.
      const visBothBroken = `DOING x\nbody\n${NEW_DRAWER} a\n${THIRD_DRAWER} b`;
      const raw3 = session.join(visBothBroken, session.split(raw2, BUILTIN_HIDE, format).hidden, raw2, BUILTIN_HIDE, format);
      expect(raw3).not.toContain(OLD_CLOCK);
      expect(countOccurrences(raw3, NEW_CLOCK)).toBe(1);
      expect(countOccurrences(raw3, THIRD_CLOCK)).toBe(1);

      // Restore both drawers -> exact canonical roundtrip.
      const raw4 = session.join(visTwo, session.split(raw3, BUILTIN_HIDE, format).hidden, raw3, BUILTIN_HIDE, format);
      expect(raw4).toBe(raw1);
    },
  );

  it.each(["md", "org"] as const)(
    "R5: deleting the typed drawer removes history without resurrecting the old drawer (%s)",
    (format) => {
      const raw0 = `DOING x\n${propsOf(format, false)}\n${OLD_DRAWER}`;
      const session = propertyEditorSession();
      const raw1 = session.join(`DOING x\n${NEW_DRAWER}`, session.split(raw0, BUILTIN_HIDE, format).hidden, raw0, BUILTIN_HIDE, format);
      const raw2 = session.join("DOING x", session.split(raw1, BUILTIN_HIDE, format).hidden, raw1, BUILTIN_HIDE, format);
      expect(raw2).not.toContain("LOGBOOK");
      expect(raw2).not.toContain(OLD_CLOCK);
      expect(raw2).not.toContain(NEW_CLOCK);
      expect(blockRegions(raw2, format).id?.value).toBe(ID);

      const raw3 = session.join("DOING y", session.split(raw2, BUILTIN_HIDE, format).hidden, raw2, BUILTIN_HIDE, format);
      expect(raw3).not.toContain("LOGBOOK");
      expect(blockRegions(raw3, format).id?.value).toBe(ID);
    },
  );

  it.each(["md", "org"] as const)(
    "R6: paste-identical-drawer (next === raw) ignores stale pre-commit hidden memo (%s)",
    (format) => {
      const raw0 = `DOING x\n${propsOf(format, false)}\n${OLD_DRAWER}`;
      const session = propertyEditorSession();
      const staleParts = session.split(raw0, BUILTIN_HIDE, format);
      expect(staleParts.hidden).toContain(OLD_CLOCK);

      // Paste identical drawer -> committed raw equals raw0 (`next === raw`).
      const vis1 = `DOING x\n${OLD_DRAWER}`;
      const raw1 = session.join(vis1, staleParts.hidden, raw0, BUILTIN_HIDE, format);
      expect(raw1).toBe(raw0);

      // Simulate Solid createMemo not re-running (caller passes staleParts.hidden with OLD_DRAWER).
      const vis2 = `${vis1} suffix`;
      const raw2 = session.join(vis2, staleParts.hidden, raw1, BUILTIN_HIDE, format);
      expect(countOccurrences(raw2, OLD_CLOCK)).toBe(1);
      expect(blockRegions(raw2, format).drawers).toEqual([]);
      expect(blockRegions(raw2, format).id?.value).toBe(ID);
    },
  );

  it.each(["md", "org"] as const)(
    "R7: ABA policy flip and external Undo/begin() invalidate stale session state (%s)",
    (format) => {
      const raw0 = `DOING x\n${propsOf(format, true)}\n${OLD_DRAWER}`;
      const session = propertyEditorSession();

      // Replace drawer, then delete drawer -> raw2 has NO drawer, `replaced` is active under BUILTIN_HIDE.
      const raw1 = session.join(`DOING x\n${NEW_DRAWER}`, session.split(raw0, BUILTIN_HIDE, format).hidden, raw0, BUILTIN_HIDE, format);
      const raw2 = session.join("DOING x", session.split(raw1, BUILTIN_HIDE, format).hidden, raw1, BUILTIN_HIDE, format);
      expect(raw2).not.toContain("LOGBOOK");

      // ABA settings flip: BUILTIN -> Configured(["owner"]) -> BUILTIN, calling session.split on each render.
      setGraphMeta({ block_hidden_properties: ["owner"] } as GraphMeta);
      session.split(raw2, BUILTIN_HIDE, format);
      setGraphMeta(null);
      const afterFlip = session.split(raw2, BUILTIN_HIDE, format);

      // Now raw2 has NO prior drawer and session state was invalidated by the flip -> typing a drawer uses non-M2 typed layout.
      const visAfterFlip = `DOING x\nbody\n${THIRD_DRAWER}`;
      const rawAfterFlip = session.join(visAfterFlip, afterFlip.hidden, raw2, BUILTIN_HIDE, format);
      expect(rawAfterFlip.indexOf("body")).toBeLessThan(rawAfterFlip.indexOf(":LOGBOOK:"));

      // External Undo back to raw0 resets state cleanly.
      const undone = session.split(raw0, BUILTIN_HIDE, format);
      expect(undone.hidden).toContain(OLD_CLOCK);
      const afterUndoPlain = session.join("DOING undone", undone.hidden, raw0, BUILTIN_HIDE, format);
      expect(afterUndoPlain).toContain(OLD_CLOCK);

      // Exit & re-entry via begin() hides the committed drawer.
      const replacedAgain = session.join(
        `DOING x\n${NEW_DRAWER}`,
        session.split(raw0, BUILTIN_HIDE, format).hidden,
        raw0,
        BUILTIN_HIDE,
        format,
      );
      expect(session.split(replacedAgain, BUILTIN_HIDE, format).visible).toContain(NEW_CLOCK);
      session.begin();
      expect(session.split(replacedAgain, BUILTIN_HIDE, format).visible).not.toContain("LOGBOOK");
      expect(splitProps(replacedAgain, BUILTIN_HIDE, format).hidden).toContain(NEW_CLOCK);
    },
  );

  it("R8: typed hidden property + typed drawer + Org CRLF + fenced/quoted LOGBOOK", () => {
    // 1. Typed hidden property (`heading:: true`) beside typed drawer.
    const rawMd = `DOING x\nid:: ${ID}\n${OLD_DRAWER}`;
    const s1 = propertyEditorSession();
    const vis1 = `DOING x\nheading:: true\n${NEW_DRAWER}`;
    const r1 = s1.join(vis1, s1.split(rawMd, BUILTIN_HIDE, "md").hidden, rawMd, BUILTIN_HIDE, "md");
    expect(r1).not.toContain(OLD_CLOCK);
    expect(s1.split(r1, BUILTIN_HIDE, "md").visible).toBe(vis1);
    const vis2 = `DOING x\nheading:: true\n${NEW_DRAWER} s`;
    const r2 = s1.join(vis2, s1.split(r1, BUILTIN_HIDE, "md").hidden, r1, BUILTIN_HIDE, "md");
    expect(r2).not.toContain(OLD_CLOCK);
    expect(countOccurrences(r2, NEW_CLOCK)).toBe(1);
    expect(s1.split(r2, BUILTIN_HIDE, "md").visible).toBe(vis2);
    const r3 = s1.join("DOING x\nheading:: true", s1.split(r2, BUILTIN_HIDE, "md").hidden, r2, BUILTIN_HIDE, "md");
    expect(r3).not.toContain("LOGBOOK");
    expect(blockRegions(r3, "md").id?.value).toBe(ID);
    expect(s1.split(r3, BUILTIN_HIDE, "md").visible).toBe("DOING x\nheading:: true");

    // 2. Org CRLF hidden `:id:` survives replacement + break + restore.
    const rawCrlf = `DOING x\r\n:PROPERTIES:\r\n:id: ${ID}\r\n:owner: Ada\r\n:END:\r\n${OLD_DRAWER.replace(/\n/g, "\r\n")}`;
    const s2 = propertyEditorSession();
    const pCrlf = s2.split(rawCrlf, BUILTIN_HIDE, "org");
    const visC1 = `${pCrlf.visible}\n${NEW_DRAWER}`;
    const rc1 = s2.join(visC1, pCrlf.hidden, rawCrlf, BUILTIN_HIDE, "org");
    expect(rc1).not.toContain(OLD_CLOCK);
    expect(blockRegions(rc1, "org").id?.value).toBe(ID);
    const rc2 = s2.join(`${visC1} s`, s2.split(rc1, BUILTIN_HIDE, "org").hidden, rc1, BUILTIN_HIDE, "org");
    expect(rc2).not.toContain(OLD_CLOCK);
    expect(countOccurrences(rc2, NEW_CLOCK)).toBe(1);
    expect(blockRegions(rc2, "org").id?.value).toBe(ID);

    // 3. Fenced and quoted `:LOGBOOK:` never replace retained history.
    for (const fmt of ["md", "org"] as const) {
      const raw = `DOING x\n${propsOf(fmt, false)}\n${OLD_DRAWER}`;
      for (const literal of [
        `DOING x\n\`\`\`\n${NEW_DRAWER}\n\`\`\``,
        `DOING x\n> ${NEW_DRAWER.replace(/\n/g, "\n> ")}`,
      ]) {
        const s = propertyEditorSession();
        const out = s.join(literal, s.split(raw, BUILTIN_HIDE, fmt).hidden, raw, BUILTIN_HIDE, fmt);
        expect(out).toContain(OLD_CLOCK);
      }
    }
  });

  it("R9: blocks without prior LOGBOOK keep non-M2 typed layout across break/restore without duplication", () => {
    for (const format of ["md", "org"] as const) {
      const raw0 = `DOING x\n${propsOf(format, false)}`;
      const session = propertyEditorSession();
      const vis1 = `DOING x\nbody\n${NEW_DRAWER}`;
      const raw1 = session.join(vis1, session.split(raw0, BUILTIN_HIDE, format).hidden, raw0, BUILTIN_HIDE, format);
      expect(raw1.indexOf("body")).toBeLessThan(raw1.indexOf(":LOGBOOK:"));
      if (format === "md") expect(raw1.indexOf(":LOGBOOK:")).toBeLessThan(raw1.indexOf(ID));

      const rawBroken = session.join(`${vis1} suffix`, session.split(raw1, BUILTIN_HIDE, format).hidden, raw1, BUILTIN_HIDE, format);
      expect(countOccurrences(rawBroken, NEW_CLOCK)).toBe(1);
      expect(blockRegions(rawBroken, format).id?.value).toBe(ID);

      const rawRestored = session.join(vis1, session.split(rawBroken, BUILTIN_HIDE, format).hidden, rawBroken, BUILTIN_HIDE, format);
      expect(rawRestored).toBe(raw1);
    }
  });
});
