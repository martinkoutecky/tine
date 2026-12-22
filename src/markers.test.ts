import { beforeAll, describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { initParser } from "./text/parse";
import { clearSeededFacets, facetsOf } from "./text/facets";
import { MARKERS, OPEN_MARKERS, DONE_MARKERS, matchLeadingMarker, leadingMarker, taskCheckboxState } from "./markers";
import { cycleMarker, leadingMarker as leadingMarkerViaEditor, setMarker } from "./text/marker";
import { setPriority } from "./text/format";
import { visibleBody } from "./render/block";
import { MARKERS as QUERY_MARKERS } from "./query/queryBuilder";
import { buildBoardColumns } from "./sheet/boardColumns";

describe("task markers (single source of truth)", () => {
  it("ships the task vocabulary in the text owner's order", () => {
    const source = readFileSync("crates/tine-base/src/lib.rs", "utf8");
    const block = /pub const MARKERS: &\[&str\] = &\[([^\]]*)\];/.exec(source)?.[1] ?? "";
    const rust = [...block.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect(rust.length).toBeGreaterThan(0);
    expect([...MARKERS.all]).toEqual(rust);
  });

  it("offers DONE after DOING in the task filter", () => {
    expect(QUERY_MARKERS.slice(0, 3)).toEqual(["TODO", "DOING", "DONE"]);
  });

  it("orders the additional state columns by the shared vocabulary", () => {
    const rows = ["STARTED", "CANCELED"].map(id => ({ id, page: "Board", stamp: undefined }));
    const columns = buildBoardColumns(rows, "state", [], { workflow: "todo", rowKeys: row => [row.id] });
    expect(columns.map(column => column.key)).toEqual(["TODO", "DOING", "DONE", "CANCELED", "STARTED"]);
  });

  it("OPEN ∪ DONE partitions MARKERS with no overlap", () => {
    expect(OPEN_MARKERS.size + DONE_MARKERS.length).toBe(MARKERS.all.length);
    for (const m of MARKERS.all) {
      expect(OPEN_MARKERS.has(m) !== DONE_MARKERS.includes(m)).toBe(true); // exactly one
    }
    // The drift that prompted this: IN-PROGRESS and WAIT are OPEN (carried forward).
    expect(OPEN_MARKERS.has("IN-PROGRESS")).toBe(true);
    expect(OPEN_MARKERS.has("WAIT")).toBe(true);
    expect(OPEN_MARKERS.has("STARTED")).toBe(true); // in-progress-like → carried forward
    expect(DONE_MARKERS.includes("CANCELLED")).toBe(true);
  });

  it("finished markers match Rust so the query hint's Open tasks rewrite and carry-over cannot drift (GH #422)", () => {
    const source = readFileSync("crates/tine-base/src/lib.rs", "utf8");
    const block = /pub const DONE_MARKERS: &\[&str\] = &\[([^\]]*)\];/.exec(source)?.[1];
    expect(block).toBeDefined();
    const rust = [...block!.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
    expect([...DONE_MARKERS].sort()).toEqual(rust.sort());
    expect([...OPEN_MARKERS].sort()).toEqual(MARKERS.all.filter((m) => !rust.includes(m)).sort());
  });

  it("taskCheckboxState: DONE checked, open markers unchecked, canceled/none none (OG block-checkbox)", () => {
    expect(taskCheckboxState("DONE")).toBe(true);
    for (const m of ["TODO", "DOING", "NOW", "LATER", "WAITING", "WAIT", "STARTED", "IN-PROGRESS"]) {
      expect(taskCheckboxState(m)).toBe(false); // open task → unchecked box
    }
    expect(taskCheckboxState("CANCELED")).toBeNull(); // closed-but-not-done → no box (OG)
    expect(taskCheckboxState("CANCELLED")).toBeNull();
    expect(taskCheckboxState("NOT-A-MARKER")).toBeNull(); // Rust render_facets::task_checkbox_state, same table
    expect(taskCheckboxState(null)).toBeNull();
    expect(taskCheckboxState(undefined)).toBeNull();
  });

  it("the one recognizer anchors every marker as a whole word, prefix-safe (WAITING vs WAIT)", () => {
    for (const m of MARKERS.all) {
      expect(matchLeadingMarker(`${m} do the thing`)?.marker).toBe(m);
      expect(leadingMarker(`${m} do the thing`)).toBe(m);
    }
    // "WAITING" must not be read as "WAIT".
    expect(matchLeadingMarker("WAITING x")?.marker).toBe("WAITING");
    // A non-marker word isn't matched.
    expect(matchLeadingMarker("TODOLIST x")).toBeNull();
  });

  it("does NOT match a marker word followed by punctuation — audit C2 (carry overmatch)", () => {
    // `\b` matched these (lsdoc marks none); the carry `isOpenTask` would move non-task
    // prose. The marker must be followed by whitespace or end-of-line.
    expect(matchLeadingMarker("TODO: not a task")).toBeNull();
    expect(matchLeadingMarker("DONE. a sentence")).toBeNull();
    expect(matchLeadingMarker("WAIT-LIST item")).toBeNull();
    expect(matchLeadingMarker("TODO real task")?.marker).toBe("TODO");
    expect(matchLeadingMarker("DONE")?.marker).toBe("DONE"); // bare marker at end-of-input
  });

  it.each(["md", "org"] as const)("GH741 recognizes a bare task title before its accepted LOGBOOK (%s)", format => {
    const raw = "DOING\n:LOGBOOK:\nCLOCK: [2026-10-21 Wed 08:54:45]\n:END:";
    expect(matchLeadingMarker(raw, format)).toEqual({ marker: "DOING", start: 0, end: 5 });
    expect(facetsOf(raw, format).marker).toBe("DOING");
    expect(visibleBody(raw, format).join("").trim()).toBe("");
    expect(cycleMarker(raw, "now").raw.split("\n")[0].trim()).toBe("DONE");
    expect(setMarker(raw, "DONE").split("\n")[0]).toBe("DONE ");
    for (const prose of ["DOING\nbody", "DOING: sentence", "DOING\n```\n:LOGBOOK:\n:END:\n```", "> DOING\n> :LOGBOOK:\n> :END:"]) {
      expect(matchLeadingMarker(prose, format)).toBeNull();
    }
  });

  // REG-BARE-TASK-HIDDEN-ROWS review r11: the shipped wasm reads an Org
  // directive beside a bare task as a row, as the drawer that folds it in
  // once an id is added, so the id edit does not flip prose and task.
  it("an Org directive beside a bare task is a row in the vendored parser", () => {
    initParser();
    for (const raw of ["TODO\n#+comment: x", "TODO\n:PROPERTIES:\n:id: x\n:END:\n#+comment: x"]) {
      clearSeededFacets();
      expect(facetsOf(raw, "org").marker, raw).toBe("TODO");
    }
    for (const [raw, format] of [["TODO\n#+comment: x\nbody", "org"], ["TODO\n#+comment: x", "md"]] as const) {
      clearSeededFacets();
      expect(facetsOf(raw, format).marker, raw).toBeNull();
    }
  });

  // lsdoc parity (DUP-7, 2026-08-25 duplication audit). Every case is
  // byte-verified against the vendored lsdoc v0.5.5 wasm (`parse_block_json`,
  // the SAME one-block boundary the rendered checkbox derives from): leading
  // whitespace is skipped, then the marker needs a LITERAL ASCII space or must
  // be the entire rest of the input (`marker_eof`). One rule sits on top of
  // lsdoc: a bare marker followed only by blank lines, rows or a LOGBOOK is a
  // task (`restore_bare_task`, docs/contracts/block-regions.md).
  describe("lsdoc marker parity (DUP-7)", () => {
    const cases: [string, string | null][] = [
      ["TODO x", "TODO"],
      ["TODO\tx", null], // a tab after the marker is NOT a marker (chip absent)
      ["TODO", "TODO"], // bare marker only at absolute end of input
      ["TODO\nbody line", null], // bare marker with a continuation line: NO marker
      ["TODO\n", "TODO"], // only blank lines follow: the bare-task rule keeps the task
      ["TODO\n\n", "TODO"],
      ["TODO \nbody", "TODO"], // marker with an empty (space-only) title
      ["\nTODO x", "TODO"], // the boundary trim skips leading newlines too
      ["  TODO x", "TODO"], // leading space skipped (trim_start)
      ["\tTODO x", "TODO"], // leading tab skipped
      ["\fTODO x", "TODO"], // form feed is an lsdoc parser space
      ["TODO  x", "TODO"],
      ["todo x", null], // case-sensitive
      ["DONE", "DONE"],
      ["WAITING x", "WAITING"], // prefix-safe: not WAIT
      ["TODOLIST x", null],
      ["TODO: not a task", null],
    ];
    it.each(cases)("matchLeadingMarker %j -> %s", (raw, want) => {
      expect(matchLeadingMarker(raw)?.marker ?? null).toBe(want);
      // leadingMarker is the same recognizer's name-only view, twice over.
      expect(leadingMarker(raw)).toBe(want);
      expect(leadingMarkerViaEditor(raw)).toBe(want);
    });

    // The table above is a claim about lsdoc; hold it against the wasm this
    // build actually ships (the renderer's own marker projection).
    beforeAll(() => initParser());
    it.each(cases)("vendored lsdoc agrees: %j -> %s", (raw, want) => {
      clearSeededFacets();
      expect(facetsOf(raw, "md").marker).toBe(want);
    });

    it("exposes splice-safe marker offsets (start/end) for editor splices", () => {
      expect(matchLeadingMarker("TODO x")).toEqual({ marker: "TODO", start: 0, end: 4 });
      expect(matchLeadingMarker("  TODO x")).toEqual({ marker: "TODO", start: 2, end: 6 });
      // Offsets of an indented marker point at the marker itself, so cycling
      // preserves the indent instead of prepending a second marker.
      expect(matchLeadingMarker("\n\nWAITING x")?.start).toBe(2);
      expect(matchLeadingMarker("\n\nWAITING x")?.end).toBe(9);
    });
  });

  // DUP-7 consumers splice at the recognized offsets: an indented or
  // blank-line-led task gets its marker replaced, never a second one prepended,
  // and a tab-separated word that renders no checkbox is not treated as a task.
  it("marker writers splice at the shared recognizer's offsets", () => {
    expect(cycleMarker("  TODO x", "todo").raw).toBe("  DOING x");
    expect(setMarker("\nTODO x", "DONE")).toBe("\nDONE x");
    expect(setMarker("TODO\tx", "DONE")).toBe("DONE TODO\tx");
    expect(setPriority("TODO\tx", "A")).toBe("[#A] TODO\tx");
  });
});
