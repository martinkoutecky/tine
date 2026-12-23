import { parserReady, refusedRead, type BlockRegions } from "./text/parse";
import { header_tokens_json, task_checkbox_state, __tineReinstantiate } from "./interface/wasm/lsdoc_wasm.js";
import { TASK_MARKERS } from "./interface/wasm/lsdoc_wasm_bytes";
import { utf8ToUtf16Cursor } from "./text/utf16Cursor";
import { reportUiFailure } from "./uiFailure";

export const MARKERS = { all: TASK_MARKERS[0], logseq: TASK_MARKERS[2] };

/** "Closed" markers — a task in one of these is finished/dropped (not an open task,
 *  not carried forward). `done` chip styling keys off this too. */
export const DONE_MARKERS: readonly string[] = TASK_MARKERS[1];

/** Each workflow's chain, as OG's cycle-marker-state: the cycle steps along it, a state board shows it first. */
export const WORKFLOW_CHAIN: Readonly<Record<"todo" | "now", readonly string[]>> = { todo: ["TODO", "DOING", "DONE"], now: ["LATER", "NOW", "DONE"] };
/** The chain a marker stands in and its step, or null outside both chains. */
export function chainStep(marker: string | null | undefined): { chain: readonly string[]; at: number } | null {
  for (const chain of Object.values(WORKFLOW_CHAIN)) if (chain.includes(marker ?? "")) return { chain, at: chain.indexOf(marker!) };
  return null;
}

/** "Open" (unfinished) task markers = all markers minus the closed ones. Used by
 *  "carry unfinished tasks" and any open-task scan. */
export const OPEN_MARKERS: ReadonlySet<string> = new Set(
  MARKERS.all.filter((m) => !DONE_MARKERS.includes(m))
);

/** Where a recognized leading marker sits in the block raw. `start`/`end` are
 *  UTF-16 offsets of the marker text itself, so editors can splice exactly the
 *  marker without touching anything else. */
export interface LeadingMarkerMatch {
  marker: string;
  start: number;
  end: number;
}

/** A header token the parser accepted: its text and UTF-16 span in the block raw. */
export interface HeaderToken {
  text: string;
  start: number;
  end: number;
}

/** The accepted header tokens with a position; `unplaced` when an accepted one has none. */
export interface HeaderTokens {
  marker: HeaderToken | null;
  priority: HeaderToken | null;
  unplaced: boolean;
}

let memo: { raw: string; format: "md" | "org"; tokens: HeaderTokens } | undefined;

/**
 * The ONE accepted marker / priority answer for readers and writers (I-12): lsdoc's header facts
 * (`header_tokens_json`: the regions door's header without the regions walk, marker and priority
 * spans located inside the accepted header only), converted to UTF-16. Whatever whitespace the parser skips before the marker (U+0085 yes, U+FEFF
 * no), the literal-space rule after it, and `[#X]` placement come from the parser, not from here.
 * The substring test is only a cheap pre-filter that cannot reject any parser-accepted marker, so
 * ordinary blocks never reach the parser. Before the parser is ready there is no answer (null).
 * One-entry memo: a typing step reads the previous raw (hit) and the new one (one light parse).
 * A caller holding regions for the same raw and format can reuse their header without a call.
 */
export function headerTokens(raw: string, format: "md" | "org" = "md", header?: BlockRegions["header"]): HeaderTokens {
  const none = { marker: null, priority: null, unplaced: false };
  if (!parserReady() || (!MARKERS.all.some((m) => raw.includes(m)) && !raw.includes("[#"))) return none;
  if (memo?.raw !== raw || memo.format !== format) {
    if (!header && refusedRead(raw, format === "org")) {
      reportUiFailure("marker-read", new Error("block refused by the parser"));
      return none;
    }
    if (!header) {
      let json: string | undefined;
      for (let attempt = 0; attempt < 2 && json === undefined; attempt++) {
        try { json = header_tokens_json(raw, format === "org"); } catch (error) {
          __tineReinstantiate();
          // The retry recovers a poisoned instance; only a second failure is shown.
          if (attempt === 1) reportUiFailure("marker-read", error);
        }
      }
      if (json === undefined) return none;
      header = JSON.parse(json) as BlockRegions["header"];
    }
    const toUtf16 = utf8ToUtf16Cursor(raw);
    const token = (text: string | null, range: [number, number] | null): HeaderToken | null =>
      text !== null && range ? { text, start: toUtf16(range[0]), end: toUtf16(range[1]) } : null;
    const unplaced = (header.marker !== null && !header.marker_range) || (header.priority !== null && !header.priority_range);
    memo = { raw, format, tokens: { marker: token(header.marker, header.marker_range), priority: token(header.priority, header.priority_range), unplaced } };
  }
  return memo.tokens;
}

/** Whether a writer may splice at the header tokens: false when the parser accepted a marker or
 *  priority it gives no position for, so the writer leaves the text unchanged instead of adding a
 *  second token. */
export function headerSpliceable(raw: string): boolean {
  return !headerTokens(raw).unplaced;
}

/** The leading task marker the parser accepted, with its UTF-16 span, or null. */
export function matchLeadingMarker(raw: string, format: "md" | "org" = "md"): LeadingMarkerMatch | null {
  const marker = headerTokens(raw, format).marker;
  return marker ? { marker: marker.text, start: marker.start, end: marker.end } : null;
}

/** The recognized leading marker's name, or null. */
export function leadingMarker(raw: string, format: "md" | "org" = "md"): string | null {
  return matchLeadingMarker(raw, format)?.marker ?? null;
}

/** Whether a block with this leading marker renders a task checkbox, and if so
 *  its state — matching OG's `block-checkbox`: `DONE` → checked, any OPEN task
 *  marker → unchecked, everything else (CANCELED/CANCELLED/none) → no checkbox.
 *  Returns `true` (checked) / `false` (unchecked) / `null` (no checkbox). */
export function taskCheckboxState(marker: string | null | undefined): boolean | null {
  if (!marker) return null;
  return task_checkbox_state(marker) ?? null;
}
