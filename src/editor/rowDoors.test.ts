import { beforeAll, expect, it } from "vitest";
import doors from "../../crates/tine-text/tests/fixtures/row-doors.json";
import { editBlock, editorTextJoin, initParser } from "../text/parse";
beforeAll(() => initParser());

type Request = { kind: string; hidden?: string };

/** An edit made with the regions the window has cached writes the text the core writes
 * with its own reading (`row_place.rs::the_window_fixture_holds_what_every_edit_writes`). */
it("every edit through the browser module writes what the core writes", () => {
  const differ: unknown[] = [];
  let driven = 0;
  for (const [org, raw, answers] of doors.blocks as [boolean, string, (string | { refused: string })[]][]) {
    const format = org ? "org" : "md";
    const asked = (doors.requests as Request[]).filter(r => org || r.kind !== "reattach_properties");
    expect(asked).toHaveLength(answers.length);
    asked.forEach((request, i) => {
      let got: unknown;
      try {
        got = request.kind === "join" ? editorTextJoin(raw, request.hidden!, format) : editBlock(raw, format, request);
      } catch (e) {
        got = { refused: e instanceof Error ? e.message : e };
      }
      driven++;
      if (JSON.stringify(got) !== JSON.stringify(answers[i])) differ.push({ request, raw, core: answers[i], window: got });
    });
  }
  expect(driven).toBeGreaterThan(600);
  expect(differ).toEqual([]);
});
