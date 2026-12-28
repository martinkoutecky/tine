// Title commands on blocks put together at random. What must hold is asked of the parser; only which piece is the
// block's title is known from how the block was made. A failure prints its block: add it to title.test.ts.
import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { setGraphMeta } from "../graphSession";
import { headerTokens, taskCheckboxState, WORKFLOW_CHAIN } from "../markers";
import { flatten } from "../sheet/restructure";
import { writeTagDelta } from "../sheet/fields";
import { setWorkflow } from "../taskWorkflow";
import { clearSeededFacets } from "../text/facets";
import { blockRegions, initParser, parseBlock, renderPlanningOf } from "../text/parse";
import type { Format, GraphMeta } from "../types";
import { nextMarker } from "../text";
import { changeTitle, resetStore } from "./index";
import { doc, setDoc } from "./model";
import { loadSingle } from "./workingSet";

const BLOCKS = 2000;
/** `title`: words, with the state and the priority they begin with. `row`: cannot leave the rows below it. */
type Piece = { text: string; is: "meta" | "title" | "row" | "code"; marker?: string; priority?: string };
const DATES = "SCHEDULED: <2026-07-01 Wed +1w> DEADLINE: <2026-07-02 Thu +1w>";
const meta: Piece[] = ["", "SCHEDULED: <2026-07-03 Fri +1w>", DATES, "DEADLINE: <2026-08-01 Sat>",
  ":LOGBOOK:\nCLOCK: [2026-07-01 Wed 09:00:00]\n:END:", ":LOGBOOK:\n\nCLOCK: [2026-07-01 Wed 08:00:00]--[2026-07-01 Wed 08:30:00] =>  00:30:00\n:END:"].map((text) => ({ text, is: "meta" }));
const titles: Piece[] = [
  { text: "Text" }, { text: "TODO list", marker: "TODO" }, { text: "WAIT for Bob", marker: "WAIT" }, { text: "[#B] plan", priority: "B" }, { text: "#tag word" },
  { text: "DOING [#A] sum", marker: "DOING", priority: "A" }, { text: "NOW go", marker: "NOW" }, { text: "DONE TODO items", marker: "DONE" }, { text: "DONE WAIT here", marker: "DONE" },
  { text: "TODO [#A] [#B] twice", marker: "TODO", priority: "A" }, { text: "Ex ``one\ntwo`` end" }, { text: `${DATES} call` }, { text: "SCHEDULED: <2026-07-04 Sat +1w> TODO buy", marker: "TODO" },
].map((piece) => ({ ...piece, is: "title" }));
const rows: Piece[] = [{ text: "#+BEGIN_QUOTE\nSCHEDULED: <2026-07-05 Sun +1w>\n#+END_QUOTE", is: "row" }, { text: "- one\n- two", is: "row" }, { text: "| a | b |\n|---|---|\n| c | d |", is: "row" }];
const code: Piece[] = ["NOTE\nSCHEDULED: <2026-07-06 Mon +1w>", "SRC js\nSCHEDULED: <2026-07-03 Fri +1w>"].map((text) => ({ text: `#+BEGIN_${text}\n#+END_${text.split(/\W/, 1)[0]}`, is: "code" }));
const PIECES: Record<Format, Piece[][]> = {
  md: [[...meta, { text: "id:: u", is: "meta" }, { text: "a:: b", is: "meta" }], titles, titles, [...rows, { text: "> q\n> r", is: "row" }],
    [...code, { text: "```\nSCHEDULED: <2026-07-03 Fri +1w>\n```", is: "code" }]],
  org: [[...meta, { text: ":PROPERTIES:\n:id: u\n:END:", is: "meta" }], titles.filter(({ text }) => !text.includes("``")), rows, code],
};

/** mulberry32 */
let seed = 20261228;
function random(below: number): number {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
  t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
  return ((t ^ (t >>> 14)) >>> 0) % below;
}
const isClock = ({ text }: Piece) => text.startsWith(":LOGBOOK:");
function block(format: Format): Piece[] {
  const out: Piece[] = [], groups = PIECES[format];
  for (let left = 1 + random(5); left > 0; left--) {
    // Metadata as often as all the rest.
    const from = groups[random(2) && 1 + random(groups.length - 1)], piece = from[random(from.length)];
    // A row that opens the block is its title, and cannot stay a row behind a mark.
    // The clock is kept in the block's first LOGBOOK only.
    if (!out.includes(piece) && (out.length || piece.is !== "row") && !(isClock(piece) && out.some(isClock))) out.push(piece);
  }
  return out.length ? out : [meta[0]];
}

let format: Format = "md";
let loaded = "";
/** The block `b`, under a table's bare group DONE when `group`. The page is loaded again only when it changed its shape. */
const load = (raw: string, group: boolean) => {
  if (loaded !== `${format}${group}` || group) {
    resetStore();
    const row = { id: "b", raw, collapsed: false, children: [] };
    loadSingle({ name: "P", kind: "page", title: "P", pre_block: null, format, blocks: [{ id: "first", raw: "first", collapsed: false, children: group
      ? [{ id: "g", raw: "DONE", collapsed: false, children: [row] }] : [row] }] });
    clearSeededFacets();
    loaded = `${format}${group}`;
  } else setDoc("byId", "b", "raw", raw);
};

type Want = { marker?: string | null; priority?: string | null; heading?: number | null; tag?: string; group?: true };
const COMMANDS: (Want | "cycle")[] = [
  ...["TODO", "DOING", "LATER", "NOW", "DONE", "WAITING", "CANCELED", null].map((marker) => ({ marker })), "cycle",
  { priority: "A" }, { priority: null }, { heading: 2 }, { heading: null }, { tag: "x" }, { group: true },
];

/** The words of a text in order of the alphabet, without the clock's. */
const words = (raw: string) => raw.split(/\r?\n/).filter((line) => !/^(CLOCK: |:LOGBOOK:|:END:|:PROPERTIES:|:heading: )/.test(line)).join(" ").split(/\s+/).filter(Boolean).sort();
const without = (from: string[], less: string[]) => { const rest = [...less]; return from.filter((word) => { const at = rest.indexOf(word); if (at >= 0) rest.splice(at, 1); return at < 0; }); };
/** How the parser reads everything but the flowing text: tables, quotes, lists, code, drawers and their words. */
function body(raw: string) {
  const plain = JSON.stringify(parseBlock(raw, format === "org").filter(({ kind }) => !["paragraph", "bullet", "heading", "properties", "drawer", "hr"].includes(kind)),
    (key, value) => /span|positions|^line$|entries/.test(key) ? undefined : value);
  const { properties, drawers, literal_blocks } = blockRegions(raw, format);
  return [plain, properties.filter(({ key }) => key !== "heading").map(({ key, value }) => `${key}=${value}`).sort().join(), String(literal_blocks.length),
    drawers.filter(({ name }) => !/^logbook$/i.test(name)).length].join("\n");
}
let bodyOf = { raw: "", body: "" };
const clocks = (raw: string) => blockRegions(raw, format).drawers.flatMap(({ clocks }) => clocks);
const running = (raw: string) => clocks(raw).some(([from, to]) => /\]\s*$/.test(new TextDecoder().decode(new TextEncoder().encode(raw).slice(from, to))));
const moved = (date: string) => date.replace(/2026-(\d\d)-(\d\d)/, (_, month, day) => new Date(Date.UTC(2026, Number(month) - 1, Number(day) + 7)).toISOString().slice(0, 10));

const runs = (marker?: string | null) => marker === "DOING" || marker === "NOW";

/** Which condition the command breaks on `raw`, whose title is `title` (undefined: it opens with code). */
function broken(raw: string, pieces: Piece[], title: Piece | undefined, command: Want | "cycle", flow: "todo" | "now"): string | null {
  setWorkflow(flow);
  load(raw, typeof command === "object" && !!command.group);
  const was = { marker: title?.marker ?? null, priority: title?.priority ?? null };
  const want: Want = command === "cycle" ? { marker: nextMarker(was.marker, flow) } : { ...command };
  if (want.group && !was.marker && title) want.marker = "DONE";
  const run = () => want.group ? flatten("first") : want.tag ? writeTagDelta("b", { add: want.tag })
    : command === "cycle" ? changeTitle("b", ({ marker }) => ({ marker: nextMarker(marker, flow) })) : changeTitle("b", want);
  const chips = renderPlanningOf(parseBlock(raw, format === "org")).map((p) => new TextDecoder().decode(new TextEncoder().encode(raw).slice(p.span_start, p.span_end)));
  const done = run(), next = doc.byId.b.raw;
  if (want.group && was.marker) return next === raw && (was.marker === "DONE") !== !!doc.byId.g ? null : "a row with another state keeps it, and the group its label";
  if (!done || !title) {
    if (next !== raw) return "a refusal writes nothing";
    if (want.tag && (format === "org" || !title || title.text.startsWith("SCHEDULED") || headerTokens(raw, format).marker === null)) return null;
    return title ? "what was asked can be done" : null;
  }
  if (next.includes("\r") && /[^\r]\n/.test(next)) return "line endings";

  const rolls = want.marker === "DONE" && !want.group && taskCheckboxState(was.marker) === false && chips.some((date) => date.includes("+1w"));
  const marker = rolls ? WORKFLOW_CHAIN[flow][0] : want.marker;
  const repeats = rolls ? chips.filter((date) => date.includes("+1w")) : [];
  const pair = (now: string | null, asked: string | null | undefined, mark: (value: string) => string) =>
    asked === undefined || asked === now ? [[], []] : [now ? [mark(now)] : [], asked ? [mark(asked)] : []];
  const state = pair(was.marker, marker, (m) => m), priority = pair(was.priority, want.priority, (p) => `[#${p}]`);
  const split = (dates: string[]) => dates.flatMap((date) => date.split(" "));
  const lost = [...state[0], ...priority[0], ...split(repeats)], added = [...state[1], ...priority[1], ...split(repeats.map(moved)),
    ...(want.heading && format === "md" ? ["##"] : []), ...(want.tag ? ["#x"] : [])];
  if (JSON.stringify(words(next)) !== JSON.stringify([...without(words(raw), lost), ...added].sort())) return "a, d: every word is there once, and only the chips' dates move";

  // An Org heading is a property, and the property writer takes a first row below a blank line for the title, as the parser does.
  if (format === "org" && want.heading && !title.text) return null;
  // The parser still reads a table whose first row follows a mark; the user does not see one.
  const lines = `\n${next.replaceAll("\r", "")}\n`;
  if (pieces.some(({ is, text }) => (is === "row" || is === "code") && !lines.includes(`\n${text}\n`))) return "c: tables, quotes, lists and code keep their lines";
  const has = headerTokens(next, format), marks = { marker: has.marker?.text ?? null, priority: has.priority?.text ?? null };
  if (marker && marks.marker !== marker || want.priority && marks.priority !== want.priority) return "b: what was asked is there";
  // A first row below a blank line alone is read as the title's words until there is a title.
  if (next !== raw && body(next) !== (bodyOf.raw === raw ? bodyOf : bodyOf = { raw, body: body(title.text ? raw : `x\n${raw}`) }).body) return "c: what stood below the title reads as before";
  // A running state set again starts the clock it never had, as in Logseq.
  const again = !(runs(marker) && !clocks(next).length) && marker !== null && want.priority !== null && command !== "cycle" && !rolls && !want.group;
  if (again) { run(); if (doc.byId.b.raw !== next) return "e: the same command again changes nothing"; }
  if (marker && runs(was.marker) && !runs(marker) && running(raw) && running(next)) return "f: the clock stands";
  return null;
}

beforeAll(async () => {
  await initParser();
  setGraphMeta({ enable_timetracking: true, logbook_with_second_support: true } as GraphMeta);
  vi.useFakeTimers({ toFake: ["Date"], now: new Date(2026, 6, 1, 10) });
});
afterAll(() => { resetStore(); setGraphMeta(null); setWorkflow("now"); vi.useRealTimers(); });

it("a title command on any block keeps every word, does what was asked and leaves the rest as it reads", () => {
  const failures = new Map<string, string[]>();
  for (let i = 0; i < BLOCKS; i++) {
    format = random(3) ? "md" : "org";
    const pieces = block(format), raw = pieces.map(({ text }) => text).join("\n").replaceAll("\n", random(4) ? "\n" : "\r\n");
    // Dates alone on the first line are its words.
    const first = /^(SCHEDULED|DEADLINE)/.test(pieces[0].text) ? { ...pieces[0], is: "title" as const } : pieces.find(({ is }) => is !== "meta"), title = first?.is === "code" ? undefined : first?.is === "title" ? first : { text: "", is: "title" as const };
    // Each block gets every third command, and three blocks after each other get them all.
    for (const command of COMMANDS.filter((_, at) => at % 3 === i % 3)) {
      const flow = random(2) ? "todo" : "now", fault = broken(raw, pieces, title, command, flow);
      if (fault) failures.set(fault, [...failures.get(fault) ?? [], `${format} ${flow} ${JSON.stringify(command)} on ${JSON.stringify(raw)} gave ${JSON.stringify(doc.byId.b?.raw)}`]);
    }
  }
  const shortest = [...failures].map(([fault, on]) => `${on.length} x ${fault}\n  ${on.sort((a, b) => a.length - b.length).slice(0, 3).join("\n  ")}`);
  expect(shortest.join("\n")).toBe("");
}, 60_000);
