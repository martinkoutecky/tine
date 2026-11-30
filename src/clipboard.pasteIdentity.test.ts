// A pasted block's id and fold against an independent oracle, then against the
// reopened page (the native reader), over a generated family of id and fold
// rows in both formats: ordinary paste with no holder, a bare holder, a holder of
// the spelling reopen reads and of the trimmed spelling, two holders; copy; cut
// with the source retired, a parent with a child; across formats against a holder
// of the translated id; the reuse path into a metadata-only host; after a
// numbered anchor. A block still holding a held id after its one removal refuses
// the paste.
import { readFileSync } from "node:fs";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { clearClipboardPayload, copyBlockOutline, peekClipboardPayload, type ClipboardPayloadData } from "./clipboard";
import { buildClipboardPayload, deleteBlock, flushPage, insertEditorOutline, loadFeed, pageByName, pasteClipboardPayload, resetStore, sanitizeOutlineIdsForPaste } from "./document";
import { doc } from "./document/model";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { BUILTIN_HIDE, HIDE_ALL, HIDE_ID, splitProps } from "./editor/properties";
import { blockRegions, initParser } from "./render/parse";
import * as wasm from "./render/wasm/lsdoc_wasm.js";
import { loadBrowserCore } from "./browserCore";
import { setGraphEpoch, setGraphMeta } from "./graphSession";
import { setGraphTransitioning } from "./ui";
import { setToasts } from "./toasts";
import type { BlockDto, Format, PageDto } from "./types";

const U = "aaaaaaaa-0000-4000-8000-000000000001";
const V = "bbbbbbbb-0000-4000-8000-000000000002";
const HOST = "cccccccc-0000-4000-8000-000000000003";
const SOURCE = "dddddddd-0000-4000-8000-000000000004";
const CHILD = "eeeeeeee-0000-4000-8000-000000000005";
const Z = "ffffffff-0000-4000-8000-00000000000f";
const X = "abababab-0000-4000-8000-0000000000ab";
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

// ---- The oracle: the native reader's rule over the parser's properties ----
// Line endings normalized as reopen normalizes them; keys trimmed as Rust's
// `str::trim` trims (Unicode White_Space), never JavaScript's `trim`.
const RUST_WS = "\t\n\v\f\r \u0085                 　";
const rustTrim = (s: string) => {
  let a = 0, b = s.length;
  while (a < b && RUST_WS.includes(s[a])) a++;
  while (b > a && RUST_WS.includes(s[b - 1])) b--;
  return s.slice(a, b);
};
const asciiLower = (s: string) => s.replace(/[A-Z]/g, (c) => c.toLowerCase());
const isKey = (key: string, name: string) => asciiLower(rustTrim(key)) === name;
const normalized = (raw: string) => raw.replace(/\r\n?/g, "\n");
function entries(raw: string, org: boolean): [string, string][] {
  const tree = JSON.parse(wasm.parse_block_json(normalized(raw), org)) as { kind: string; props?: [string, string][] }[];
  return tree.filter((b) => b.kind === "properties").flatMap((b) => b.props ?? []);
}
function readId(raw: string, org: boolean): string | null {
  const entry = entries(raw, org).find(([key]) => isKey(key, "id"));
  return entry && entry[1] !== "" ? entry[1] : null;
}
function readFold(raw: string, org: boolean): boolean {
  return entries(raw, org).find(([key]) => isKey(key, "collapsed"))?.[1] === "true";
}
const idEntries = (raw: string, org: boolean) => entries(raw, org).filter(([key]) => isKey(key, "id")).map(([, v]) => v);
const lines = (raw: string) => raw.match(/[^\r\n]*(?:\r\n|\r|\n)|[^\r\n]+$/g) ?? [];
const exactFrame = (line: string | undefined, frame: string) => line !== undefined && line.replace(/^[\t\n\f\r ]+|[\t\n\f\r ]+$/g, "") === frame;
type Step = (p: string) => string;
const asIs: Step = (p) => p;
/** `raw` (P) with the row its final raw `F(P)` reads the id from removed (its own terminator, or the one before
 *  it when it is the last line), and a drawer frame left empty when both frame lines are exact: the first row of P
 *  whose removal changes the id entries of F; null when no row of P does. */
function withoutIdRow(raw: string, org: boolean, id: string, F: Step): string | null {
  const before = idEntries(F(raw), org);
  const rows = lines(raw);
  for (let i = 0; i < rows.length; i++) {
    if (!rows[i].includes(id) || !/id/i.test(rows[i])) continue;
    const kept = rows.filter((_, j) => j !== i);
    const last = i === rows.length - 1 && !/[\r\n]$/.test(rows[i]);
    if (last && i > 0) kept[i - 1] = kept[i - 1].replace(/(\r\n|\r|\n)$/, "");
    if (idEntries(F(kept.join("")), org).join("\u0000") === before.join("\u0000")) continue;
    // The frame lines around the row: the drawer is left with no entries.
    if (i > 0 && i + 1 < rows.length && exactFrame(rows[i - 1], ":PROPERTIES:") && exactFrame(rows[i + 1], ":END:")) {
      const framed = rows.filter((_, j) => j < i - 1 || j > i + 1);
      if (i + 1 === rows.length - 1 && !/[\r\n]$/.test(rows[i + 1]) && i - 1 > 0) framed[i - 2] = framed[i - 2].replace(/(\r\n|\r|\n)$/, "");
      return framed.join("");
    }
    return kept.join("");
  }
  return null;
}
type Expected = { refused: true } | { refused: false; raw: string; id: string | null; fold: boolean; removed: boolean };
/** Paste's rule for one block: read F(P); when its id is held, remove that row from P once, apply F again and
 *  read once more; a held id then refuses the paste. An id no row of P carries is the host's (F added it): the
 *  block claims it. */
function oraclePaste(raw: string, org: boolean, held: (id: string) => boolean, F: Step = asIs): Expected {
  const built = F(raw);
  const id = readId(built, org);
  const final = { refused: false as const, raw: built, id, fold: readFold(built, org), removed: false };
  if (id === null || !held(id) || !raw.includes(id)) return final;
  const next = withoutIdRow(raw, org, id, F);
  if (next === null) return { refused: true };
  const again = F(next);
  const second = readId(again, org);
  if (second !== null && held(second)) return { refused: true };
  return { refused: false, raw: again, id: second, fold: readFold(again, org), removed: true };
}
/** Every block of a paste in document order: each later block is held against the ids earlier ones claim. */
function oracleForest(raws: string[], org: boolean, holders: string[], steps: Step[] = []): Expected[] | null {
  const claimed = new Set(holders.map((h) => h.toLowerCase()));
  const out: Expected[] = [];
  for (const [i, raw] of raws.entries()) {
    const e = oraclePaste(raw, org, (id) => claimed.has(id.toLowerCase()), steps[i] ?? asIs);
    if (e.refused) return null;
    if (e.id !== null) claimed.add(e.id.toLowerCase());
    out.push(e);
  }
  return out;
}
const storable = (value: string): string => (wasm as any).storable_property_value?.(value) ?? value;
/** The kernel's join (`editor_text::join`, a step taken as given): `hidden` rows placed in `p`. */
const join = (p: string, hidden: string, format: Format) =>
  wasm.editor_text_join(p, hidden, format === "org", blockRegions(p, format as "md" | "org"), undefined, undefined);
/** C114's translation, computed here from the source raw: every primary row in the target syntax with the value
 *  the target row reads back, placed in the text by the join. */
function translated(raw: string, from: Format, to: Format): string {
  if (from === to) return raw;
  const visible = splitProps(raw, HIDE_ALL, from).visible;
  const rows = blockRegions(raw, from as "md" | "org").properties.filter((p) => p.primary)
    .map(({ key, value }) => to === "org" ? `:${key}: ${storable(value)}` : `${key}:: ${storable(value)}`);
  return rows.length ? join(visible, rows.join("\n"), to) : visible;
}
/** The kernel's join of a reused host's hidden metadata (its step, as given). */
const joined = (hidden: string, format: Format): Step => (p) => join(p, hidden, format);
/** The reuse path's step: a host with an id keeps it, so the first block's own id rows (the strip, as given)
 *  are dropped before the join. */
const reused = (hostRaw: string, format: Format): Step => {
  const hidden = splitProps(hostRaw, BUILTIN_HIDE, format).hidden;
  return readId(hostRaw, format === "org") === null ? joined(hidden, format)
    : (p) => join(splitProps(p, HIDE_ID, format).visible, hidden, format);
};
const LIST_ORG = ":logseq.order-list-type: number";
const LIST_MD = "logseq.order-list-type:: number";
/** The kernel's inherited list type (its step, as given). */
const listed = (format: Format): Step => joined(format === "org" ? LIST_ORG : LIST_MD, format);

// ---- The generated family ----
type Case = { name: string; raw: string; org: boolean; child?: string };
const md = (rows: string) => `T\n${rows}`;
const org = (rows: string) => `T\n:PROPERTIES:\n${rows}\n:END:`;
const VALUES = [U, `\u001a${U}`, ` \u001a${U}`, `\u0085${U}`, `﻿\u0085${U}`, ` ${U}`, `　${U}`, `﻿${U}`,
  `${U} `, `${U}\u001a`, `${U}\u0085`, "x", ""];
const LEADS = ["\u001a", " ", "\u0085", "　", " ", "\u000b", "﻿"];
const FOLDS = ["true", "\u001atrue", " \u001atrue", "\u0085true", "﻿\u0085true", "TRUE", "﻿true", " true", "　true", "false"];
function family(): Case[] {
  const out: Case[] = [];
  const add = (name: string, raw: string, isOrg: boolean, child?: string) => out.push({ name, raw, org: isOrg, child });
  for (const v of VALUES) {
    add(`md id ${JSON.stringify(v)}`, md(`id:: ${v}`), false);
    add(`org id ${JSON.stringify(v)}`, org(`:id: ${v}`), true);
    add(`org no-gap id ${JSON.stringify(v)}`, org(`:id:${v}`), true);
  }
  for (const gap of [" ", "  ", " \t", " \u000c"]) {
    add(`md gap ${JSON.stringify(gap)}`, md(`id::${gap}\u001a${U}`), false);
    add(`org gap ${JSON.stringify(gap)}`, org(`:id:${gap}\u001a${U}`), true);
  }
  for (const lead of LEADS) {
    add(`md lead ${JSON.stringify(lead)}`, md(`${lead}id:: ${U}`), false);
    add(`org lead ${JSON.stringify(lead)}`, org(`${lead}:id: ${U}`), true);
  }
  for (const f of FOLDS) {
    add(`md fold ${JSON.stringify(f)}`, md(`collapsed:: ${f}\nid:: ${U}`), false);
    add(`org fold ${JSON.stringify(f)}`, org(`:collapsed: ${f}\n:id: ${U}`), true);
  }
  // The check's items and the rechecks.
  add("md bare CR", md(`id:: ${U}\rid:: ${V}`), false);
  add("org bare CR", org(`:id: ${U}\r:id: ${V}`), true);
  add("md bare CR before x", md(`id:: ${U}\rid:: x`), false);
  add("md CR after BOM", md(`﻿\rid:: ${U}`), false);
  add("md second id row", md(`id:: ${U}\nid:: ${V}`), false);
  add("org second id row", org(`:id: ${U}\n:id: ${V}`), true);
  add("md same id twice", md(`id:: ${U}\nid:: ${U}`), false);
  add("org same id twice", org(`:id: ${U}\n:id: ${U}`), true);
  add("md second row led by SUB", md(`id:: ${U}\n\u001aid:: ${V}`), false);
  add("md empty then id", md(`id::\nid:: ${U}`), false);
  add("md empty SUB", md("id::\u001a"), false);
  add("md SUB-led empty", md("\u001aid::"), false);
  add("md SUB-led x", md("\u001aid:: x"), false);
  add("R1 directive after a row", md(`id:: ${V}\n#+id: ${U}`), false);
  add("R2 untitled", `\nid:: ${V}\n﻿id:: ${U}`, false);
  add("org END junk", `T\n:PROPERTIES:\n:id: ${U}\n:END: junk`, true);
  add("org drawer after body", `T\nbody\n:PROPERTIES:\n:id: ${U}\n:END:`, true);
  add("md block carrying an org drawer", org(`:id: ${U}`), false);
  add("CRLF rows", `T\r\nid:: ${U}\r\ncollapsed:: true\r\n`, false);
  add("md fold false then true", md("collapsed:: false\ncollapsed:: true"), false);
  add("md fold after CR", md("collapsed:: true\rcollapsed:: false"), false);
  add("md fold quote swallowed", md("> Q\n collapsed:: true"), false);
  add("md directive fold", md("k:: v\n#+collapsed: true"), false);
  add("md directive fold BOM", md("k:: v\n#+collapsed: ﻿true"), false);
  add("md SUB-led fold", md("\u001acollapsed:: true"), false);
  add("org fold trailing space", org(":collapsed: true "), true);
  add("org BOM fold parent", org(`:collapsed:﻿\u0085true\n:id:﻿\u0085${U}`), true, `C\n:PROPERTIES:\n:id: ${V}\n:END:`);
  add("md parent and child share an id", md(`id:: ${U}`), false, md(`id:: ${U}`));
  add("org parent and child share an id", org(`:id: ${U}`), true, org(`:id: ${U}`));
  add("md parent and child, padded and plain", md(`id:: \u00a0\u001a${U}`), false, md(`id:: \u001a${U}`));
  add("md parent with a child of its own id", md(`id:: ${V}`), false, md(`id:: ${U}`));
  return out;
}

/** The holder sets a case is pasted against: none, a bare holder of U, both U and V, and when the block reads an
 *  id, a holder of that spelling and of its JS-trimmed one. A holder is a saved block, so only a spelling its own
 *  row reads back as. */
function holderSets(c: Case, isOrg = c.org, raw = c.raw): string[][] {
  const id = readId(raw, isOrg);
  const sets = [[], [U], [U, V]];
  if (id !== null) sets.push([id], [id.trim()]);
  const seen = new Set<string>();
  return sets
    .filter((s) => s.every((h) => readId(md(`id:: ${h}`), false) === h))
    .filter((s) => !seen.has(s.join("|")) && !!seen.add(s.join("|")));
}

// ---- The window over a disk, and the native reader over the saved page ----
let files = new Map<string, PageDto>();
let writes: PageDto[] = [];
let holders: string[] = [];
let core: Awaited<ReturnType<typeof loadBrowserCore>>;

beforeAll(async () => {
  await initParser();
  core = await loadBrowserCore();
});
beforeEach(() => {
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) =>
    ids.map((id) => holders.some((h) => h.toLowerCase() === id.toLowerCase()) ? { page: "Holder", kind: "page", blocks: [] } as any : null));
});
afterEach(() => {
  clearClipboardPayload();
  resetStore();
  setGraphMeta(null);
  setGraphTransitioning(false);
  setGraphEpoch(0);
  setToasts([]);
  vi.restoreAllMocks();
});

const fileOf = (format: Format) => `pages/Target.${format === "org" ? "org" : "md"}`;
const dto = (id: string, raw: string, children: BlockDto[] = [], collapsed = false): BlockDto => ({ id, raw, collapsed, children } as BlockDto);
function page(name: string, blocks: BlockDto[], format: Format): PageDto & { id: string } {
  return { id: name === "Target" ? fileOf(format) : `pages/${name}.${format === "org" ? "org" : "md"}`, rev: "r0", name, kind: "page", title: name, pre_block: null, blocks, format } as any;
}
async function seed(pages: (PageDto & { id: string })[]): Promise<void> {
  loadFeed(pages);
  setGraphMeta({ root: "/graph" } as any);
  files = new Map(pages.map((p) => [p.name, structuredClone(p)]));
  writes = [];
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: (_key, name) => files.get(name) ?? null,
    write: (key, written) => {
      writes.push(written);
      files.set(written.name, { ...written, id: key, rev: `w${++rev}` } as PageDto);
      return `w${rev}`;
    },
  });
}
const encode = (text: string) => new TextEncoder().encode(text);
const holderFile = (): [string, string] => ["pages/Holder.md", holders.map((h) => `- held\n  id:: ${h}`).join("\n") + "\n"];
/** The target page saved by the native writer and read again as reopen reads it. */
function reopened(format: Format, saved: PageDto) {
  const key = fileOf(format);
  const host = format === "org" ? "* host\n" : "- host\n";
  const writer = new core.BrowserGraph([holderFile()[0], key], [encode(holderFile()[1]), encode(host)], JSON.stringify({ editable: true }));
  const answer = JSON.parse(writer.submit_page_json(key, JSON.stringify(saved), writer.version(key)));
  writer.free();
  const text: string = answer.written?.text;
  if (typeof text !== "string") throw new Error(`native save refused: ${JSON.stringify(answer)}`);
  return new core.BrowserGraph([holderFile()[0], key], [encode(holderFile()[1]), encode(text)]);
}
type Live = { key: string; raw: string; collapsed: boolean; children: Live[] };
const live = (key: string): Live => ({ key, raw: doc.byId[key].raw, collapsed: !!doc.byId[key].collapsed, children: doc.byId[key].children.map(live) });
const flatLive = (blocks: Live[]): Live[] => blocks.flatMap((b) => [b, ...flatLive(b.children)]);

/** (ii): every pasted block, on the reopened page, has the id and fold paste gave it, and an id two blocks claim
 *  is none of them. */
async function readBack(format: Format, pasted: Live[]): Promise<string[]> {
  expect(await flushPage("Target")).toBe(true);
  const saved = writes.filter((w) => w.name === "Target").at(-1);
  if (!saved) return ["the target page was not saved"];
  const graph = reopened(format, saved);
  const problems: string[] = [];
  try {
    const flat = (blocks: BlockDto[]): BlockDto[] => blocks.flatMap((b) => [b, ...flat(b.children)]);
    const rows = flat(JSON.parse(graph.get_page_json("Target", false)).blocks as BlockDto[]);
    const claimed = new Map<string, string>();
    for (const h of holders) claimed.set(h.toLowerCase(), "held");
    for (const b of flatLive(pasted)) {
      const row = rows.find((s) => normalized(s.raw) === normalized(b.raw));
      if (!row) {
        problems.push(`not saved: ${JSON.stringify(b.raw)}`);
        continue;
      }
      if (row.collapsed !== b.collapsed) problems.push(`fold ${b.collapsed} reopens as ${row.collapsed}: ${JSON.stringify(b.raw)}`);
      const id = readId(b.raw, format === "org");
      if (id === null) continue;
      if (claimed.has(id.toLowerCase())) problems.push(`id ${JSON.stringify(id)} claimed twice`);
      claimed.set(id.toLowerCase(), b.raw);
      const [group] = JSON.parse(graph.resolve_blocks_json(JSON.stringify([id])));
      const found = (group?.blocks ?? []) as BlockDto[];
      if (!found.some((f) => normalized(f.raw) === normalized(b.raw))) problems.push(`id ${JSON.stringify(id)} reopens elsewhere: ${JSON.stringify(found.map((f) => f.raw))}`);
    }
    for (const h of holders) {
      const [group] = JSON.parse(graph.resolve_blocks_json(JSON.stringify([h])));
      if (!(group?.blocks ?? []).some((f: BlockDto) => f.raw.startsWith("held"))) problems.push(`holder ${JSON.stringify(h)} reopens elsewhere`);
    }
  } finally {
    graph.free();
  }
  return problems;
}

const show = (s: unknown) => JSON.stringify(s);
const targetRoots = () => pageByName("Target")!.roots;
const batches = () => vi.mocked(backend().resolveBlocks).mock.calls.length;

/** What the window pasted, against the oracle's blocks in document order (null: refused). */
function compare(expected: Expected[] | null, pasted: Live[], refused: boolean, path: string): string[] {
  if (expected === null) return refused && !pasted.length ? [] : [`${path}: should refuse, pasted ${show(flatLive(pasted).map((b) => b.raw))}`];
  if (refused) return [`${path}: refused, expected ${show(expected.map((e) => !e.refused && e.raw))}`];
  const got = flatLive(pasted);
  if (got.length !== expected.length) return [`${path}: ${got.length} blocks pasted, expected ${expected.length}`];
  const problems: string[] = [];
  got.forEach((b, i) => {
    const e = expected[i] as Exclude<Expected, { refused: true }>;
    if (b.raw !== e.raw) problems.push(`block ${i} text ${show(b.raw)}, expected ${show(e.raw)}`);
    if (b.collapsed !== e.fold) problems.push(`block ${i} live fold ${b.collapsed}, expected ${e.fold}`);
  });
  return problems;
}

/** The editor's multi-line paste into `host` (raw `hostRaw`): the sanitizer, then the insertion, as `Block.tsx`
 *  calls them. True when the paste was refused. */
async function editorPaste(host: string, hostRaw: string, nodes: { raw: string; children: any[] }[]): Promise<boolean> {
  const edit = { raw: hostRaw, write() {} };
  const placement = { children: false, hide: BUILTIN_HIDE };
  let prepared: any;
  try {
    prepared = await (sanitizeOutlineIdsForPaste as any)(host, nodes, edit, placement);
  } catch {
    return true;
  }
  if (!prepared) return true;
  const list = Array.isArray(prepared) ? prepared : prepared.nodes;
  if (!list.length) return true;
  const inserted = (insertEditorOutline as any)(host, list, edit, "paste", {
    ...placement, tooDeep: "too deep", refused: "refused", held: prepared.held, lookups: prepared.lookups,
  });
  return inserted === null;
}

/** Ordinary outline paste after a plain host. */
async function ordinary(c: Case, format: Format): Promise<string[]> {
  await seed([page("Target", [dto(HOST, "host")], format)]);
  const refused = await editorPaste(HOST, "host", [{ raw: c.raw, children: c.child ? [{ raw: c.child, children: [] }] : [] }]);
  const pasted = targetRoots().filter((k) => k !== HOST).map(live);
  const expected = oracleForest(c.child ? [c.raw, c.child] : [c.raw], format === "org", holders);
  const problems = compare(expected, pasted, refused, "ordinary");
  return problems.length || !pasted.length ? problems : readBack(format, pasted);
}

/** A private copy or cut (the source retired) from `sourceFormat` into a `format` page. */
async function viaSlot(c: Case, format: Format, op: "copy" | "cut", sourceFormat: Format): Promise<string[]> {
  const sourceOrg = sourceFormat === "org";
  const keyOf = (raw: string, fallback: string, taken?: string) => {
    const id = readId(raw, sourceOrg);
    const key = id !== null && UUID_RE.test(id) ? id.toLowerCase() : fallback;
    return key === taken ? fallback : key;
  };
  const key = keyOf(c.raw, SOURCE);
  const childKey = c.child ? keyOf(c.child, CHILD, key) : undefined;
  const target = page("Target", [dto(HOST, "")], format);
  if (op === "cut") {
    const child = c.child ? [dto(childKey!, c.child, [], readFold(c.child, sourceOrg))] : [];
    await seed([page("Source", [dto(key, c.raw, child, readFold(c.raw, sourceOrg))], sourceFormat), target]);
    await copyBlockOutline("cut", "- T", buildClipboardPayload([key])!);
    deleteBlock(key);
  } else {
    await seed([target]);
    const payload: ClipboardPayloadData = {
      blocks: [{ raw: c.raw, sourceFormat, children: c.child ? [{ raw: c.child, sourceFormat, children: [] }] : [] }],
      sourcePages: [],
    };
    await copyBlockOutline("copy", "- T", payload);
  }
  const slot = peekClipboardPayload();
  if (!slot) return ["no clipboard slot"];
  let refused = false;
  try {
    await pasteClipboardPayload(HOST, slot);
  } catch {
    refused = true;
  }
  const raws = (c.child ? [c.raw, c.child] : [c.raw]).map((raw) => translated(raw, sourceFormat, format));
  const expected = oracleForest(raws, format === "org", holders);
  const pasted = targetRoots().filter((k) => k !== HOST).map(live);
  const problems = compare(expected, pasted, refused, op);
  if (expected === null && !peekClipboardPayload()) problems.push("a refused paste dropped the clipboard slot");
  if (op === "cut" && expected !== null && pasted.length) {
    // A move iff no row was removed and, across formats, every block claims on the target the id its source claims.
    const sources = c.child ? [c.raw, c.child] : [c.raw];
    const expectMove = expected.every((e) => !e.refused && !e.removed)
      && sources.every((raw, i) => sourceFormat === format || readId(raw, sourceOrg) === (expected[i] as any).id);
    const moved = pasted[0].key === key;
    if (moved !== expectMove) problems.push(`cut ${expectMove ? "should move" : "should copy"}, ${moved ? "moved" : "copied"} (key ${pasted[0].key})`);
  }
  return problems.length || !pasted.length ? problems : readBack(format, pasted);
}

type Run = { path: "ordinary" | "copy" | "cut"; target: Format; source: Format };
const RUNS: Run[] = [
  { path: "ordinary", target: "md", source: "md" },
  { path: "copy", target: "md", source: "md" },
  { path: "cut", target: "md", source: "md" },
];
const ACROSS: Run[] = [
  { path: "copy", target: "org", source: "md" },
  { path: "cut", target: "org", source: "md" },
  { path: "copy", target: "md", source: "org" },
  { path: "cut", target: "md", source: "org" },
];

/** One run's problems; null when the run does not apply to the case (not counted). */
async function run(c: Case, r: Run, hs: string[]): Promise<string[] | null> {
  const crossed = r.source !== r.target;
  if (crossed && (r.source === "org") !== c.org) return null;
  holders = hs;
  try {
    const own: Format = c.org ? "org" : "md";
    const target = crossed ? r.target : own;
    const before = batches();
    const problems = r.path === "ordinary" ? await ordinary(c, target) : await viaSlot(c, target, r.path, crossed ? r.source : own);
    if (batches() - before > 2) problems.push(`${batches() - before} lookup batches`);
    return problems;
  } catch (error) {
    return [`threw: ${error}`];
  } finally {
    clearClipboardPayload();
    resetStore();
    setToasts([]);
  }
}

it("a pasted block keeps an id or fold exactly when the reopened page reads it (generated family)", async () => {
  const failures: string[] = [];
  let runs = 0;
  const record = (label: string, problems: string[] | null) => {
    if (problems === null) return;
    runs++;
    for (const p of problems) failures.push(`${label} | ${p}`);
  };
  for (const c of family()) {
    for (const hs of holderSets(c)) {
      for (const r of RUNS) record(`${c.name} | ${r.path} ${c.org ? "org" : "md"} | holders ${show(hs)}`, await run(c, r, hs));
    }
    for (const r of ACROSS) {
      if ((r.source === "org") !== c.org) continue;
      // Holders of the translated id too: the oracle translates the source raw itself.
      for (const hs of holderSets(c, r.target === "org", translated(c.raw, r.source, r.target))) {
        record(`${c.name} | ${r.path} ${r.source}->${r.target} | holders ${show(hs)}`, await run(c, r, hs));
      }
    }
  }
  expect(runs).toBeGreaterThan(900);
  expect(failures.length, `${failures.length} of ${runs} runs:\n${failures.slice(0, 80).join("\n")}`).toBe(0);
});

// ---- The reuse path: the first block replaces a visually empty host and keeps its hidden metadata ----
const idRow = (isOrg: boolean, v: string) => isOrg ? `:PROPERTIES:\n:id: ${v}\n:END:` : `id:: ${v}`;
/** A parent with a child, then a later sibling, pasted into the metadata-only host `hostRaw`. */
async function intoHost(format: Format, hostRaw: string, parent: string, child: string, sibling: string): Promise<string[]> {
  await seed([page("Target", [dto(HOST, hostRaw)], format)]);
  const isOrg = format === "org";
  const refused = await editorPaste(HOST, hostRaw, [{ raw: parent, children: [{ raw: child, children: [] }] }, { raw: sibling, children: [] }]);
  const pasted = targetRoots().map(live);
  const expected = oracleForest([parent, child, sibling], isOrg, holders, [reused(hostRaw, format)]);
  const problems = compare(expected, pasted, refused, "reuse");
  if (!refused && pasted[0]?.key !== HOST) problems.push(`the host was not reused (roots ${show(targetRoots())})`);
  // The model's own guard, beside the oracle: a host's id is the first block's id.
  const hostId = readId(hostRaw, isOrg);
  if (!refused && hostId !== null && readId(pasted[0]?.raw ?? "", isOrg) !== hostId) problems.push(`the host's id ${show(hostId)} is not the first block's`);
  return problems.length || refused ? problems : readBack(format, pasted);
}
/** Every input class where the join or M1 could drop or replace a host line: hosts with an id, a fold, or both;
 *  parents titled, untitled, with body text, a directive, two id rows, a row led by U+001A, their own fold, or the
 *  host's id; a child and a later sibling carrying the parent's X, nothing, or the host's Z. */
function reuseInputs(): { name: string; format: Format; host: string; parent: string; child: string; sibling: string; holders: string[][] }[] {
  const out: ReturnType<typeof reuseInputs> = [];
  for (const format of ["md", "org"] as Format[]) {
    const isOrg = format === "org";
    const rows = (...r: string[]) => isOrg ? `:PROPERTIES:\n${r.map((x) => `:${x.replace(":: ", ": ")}`).join("\n")}\n:END:` : r.join("\n");
    const hosts = [idRow(isOrg, Z), rows("collapsed:: true"), rows("collapsed:: false"), rows(`id:: ${Z}`, "collapsed:: true")];
    const parents = [`P\n${idRow(isOrg, X)}`, `P\nbody\n${idRow(isOrg, X)}`, `P\n#+id: ${X}`, "P", `P\n${idRow(isOrg, Z)}`,
      idRow(isOrg, X), `\n${idRow(isOrg, X)}`, `P\n${rows(`id:: ${X}`, `id:: ${V}`)}`,
      isOrg ? `P\n:PROPERTIES:\n\u001a:id: ${X}\n:END:` : `P\n\u001aid:: ${X}`, `P\n${rows("collapsed:: false", `id:: ${X}`)}`];
    const kin: [string, string][] = [[`C\n${idRow(isOrg, X)}`, `S\n${idRow(isOrg, X)}`], ["C", "S"], [`C\n${idRow(isOrg, Z)}`, `S\n${idRow(isOrg, Z)}`]];
    for (const host of hosts) {
      for (const parent of parents) {
        for (const [child, sibling] of kin) {
          out.push({ name: `${format} host ${show(host)} parent ${show(parent)} child ${show(child)} sibling ${show(sibling)}`,
            format, host, parent, child, sibling, holders: [[], [X]] });
        }
      }
    }
  }
  return out;
}

it("the reuse path reads each block's joined raw in document order, and the host is not a holder against itself", async () => {
  const failures: string[] = [];
  let runs = 0;
  for (const input of reuseInputs()) {
    for (const hs of input.holders) {
      holders = hs;
      runs++;
      try {
        for (const p of await intoHost(input.format, input.host, input.parent, input.child, input.sibling)) failures.push(`${input.name} | holders ${show(hs)} | ${p}`);
      } catch (error) {
        failures.push(`${input.name} | holders ${show(hs)} | threw: ${error}`);
      } finally {
        resetStore();
        setToasts([]);
      }
    }
  }
  expect(runs).toBe(480);
  expect(failures.length, `${failures.length} of ${runs} runs:\n${failures.slice(0, 60).join("\n")}`).toBe(0);
});

it("N1: a host's id stays the first block's, X held or not, with or without a child carrying X (both formats)", async () => {
  for (const format of ["md", "org"] as Format[]) {
    const isOrg = format === "org";
    for (const hs of [[], [X]]) {
      for (const child of ["C", `C\n${idRow(isOrg, X)}`]) {
        holders = hs;
        expect(await intoHost(format, idRow(isOrg, Z), `P\n${idRow(isOrg, X)}`, child, "S")).toEqual([]);
        expect(doc.byId[HOST].raw).toBe(`P\n${idRow(isOrg, Z)}`);
        resetStore();
      }
    }
  }
});

// ---- After a numbered anchor: every block, children included, gets the list type ----
async function afterNumbered(format: Format, nodes: { raw: string; children: any[] }[], flat: string[]): Promise<string[]> {
  const anchor = format === "org" ? `A\n:PROPERTIES:\n${LIST_ORG}\n:END:` : `A\n${LIST_MD}`;
  await seed([page("Target", [dto(HOST, anchor)], format)]);
  const refused = await editorPaste(HOST, anchor, nodes);
  const pasted = targetRoots().filter((k) => k !== HOST).map(live);
  const expected = oracleForest(flat, format === "org", holders, flat.map(() => listed(format)));
  const problems = compare(expected, pasted, refused, "numbered");
  return problems.length || refused ? problems : readBack(format, pasted);
}

it("N2: the list type is part of the raw paste reads (the list-type inputs, children included)", async () => {
  const cases: [string, Format, { raw: string; children: any[] }[], string[], string[]][] = [];
  for (const format of ["org", "md"] as Format[]) {
    const isOrg = format === "org";
    cases.push([`${format} directive id held`, format, [{ raw: `P\n#+id: ${X}`, children: [] }], [`P\n#+id: ${X}`], [X]]);
    cases.push([`${format} directive id`, format, [{ raw: `P\n#+id: ${X}`, children: [] }], [`P\n#+id: ${X}`], []]);
    cases.push([`${format} directive fold`, format, [{ raw: "P\n#+collapsed: true", children: [] }], ["P\n#+collapsed: true"], []]);
    const parent = `P\n${idRow(isOrg, X)}`;
    cases.push([`${format} child directive under its id`, format, [{ raw: parent, children: [{ raw: `C\n#+id: ${X}`, children: [] }] }], [parent, `C\n#+id: ${X}`], []]);
  }
  const failures: string[] = [];
  for (const [name, format, nodes, flat, hs] of cases) {
    holders = hs;
    for (const p of await afterNumbered(format, nodes, flat)) failures.push(`${name} | ${p}`);
    resetStore();
  }
  expect(failures).toEqual([]);
  // Org: below the list-type drawer `#+id: X` is a property; held, it goes.
  holders = [X];
  expect(await afterNumbered("org", [{ raw: `P\n#+id: ${X}`, children: [] }], [`P\n#+id: ${X}`])).toEqual([]);
  expect(doc.byId[targetRoots()[1]].raw).toBe(`P\n:PROPERTIES:\n${LIST_ORG}\n:END:`);
});

// ---- Named cases: the model's acceptance inputs ----
async function one(raw: string, isOrg: boolean, path: Run["path"], hs: string[], child?: string) {
  holders = hs;
  const c = { name: "", raw, org: isOrg, child };
  const format: Format = isOrg ? "org" : "md";
  const problems = path === "ordinary" ? await ordinary(c, format) : await viaSlot(c, format, path, format);
  const roots = targetRoots().filter((k) => k !== HOST);
  const root = roots[0] ? live(roots[0]) : undefined;
  const out = { refused: !root, raw: root?.raw, collapsed: root?.collapsed, child: root?.children[0]?.raw,
    moved: path === "cut" && !!root && (root.key === U || root.key === SOURCE), problems };
  clearClipboardPayload();
  resetStore();
  return out;
}

it("acceptance 1: a padded id is held only by its own spelling", async () => {
  for (const [raw, isOrg] of [[md(`id:: \u00a0\u001a${U}`), false], [org(`:id: \u00a0\u001a${U}`), true]] as const) {
    expect(await one(raw, isOrg, "ordinary", [U])).toMatchObject({ raw, problems: [] });
    expect(await one(raw, isOrg, "ordinary", [` \u001a${U}`])).toMatchObject({ raw: "T", problems: [] });
  }
  for (const gap of ["", " ", "\t", "\u000c"]) {
    expect(await one(md(`id:: ${gap}\u001a${U}`), false, "ordinary", [U])).toMatchObject({ raw: "T", problems: [] });
  }
});

it("acceptance 2: a cut of a C1-padded id with no holder is a move that keeps the row", async () => {
  for (const [raw, isOrg] of [[md(`id:: \u0085${U}`), false], [org(`:id: \u0085${U}`), true]] as const) {
    expect(await one(raw, isOrg, "cut", [])).toMatchObject({ raw, moved: true, problems: [] });
  }
});

it("acceptance 3: a BOM-led padded id is kept beside a bare holder, moves on a cut, and its fold reads unfolded", async () => {
  for (const [raw, isOrg] of [[org(`:id:﻿\u0085${U}`), true], [md(`id:: ﻿\u0085${U}`), false]] as const) {
    expect(await one(raw, isOrg, "ordinary", [U])).toMatchObject({ raw, problems: [] });
    expect(await one(raw, isOrg, "cut", [])).toMatchObject({ raw, moved: true, problems: [] });
  }
  const parent = org(`:collapsed:﻿\u0085true\n:id: ${U}`);
  expect(await one(parent, true, "copy", [], `C\n:PROPERTIES:\n:id: ${V}\n:END:`)).toMatchObject({ raw: parent, collapsed: false, problems: [] });
});

it("acceptance 4: rows led by invisible characters, a bare CR, and the rechecks' R1-R2", async () => {
  expect(await one(md(`\u001aid:: ${U}`), false, "ordinary", [U])).toMatchObject({ raw: "T", problems: [] });
  expect(await one(org(`\u001a:id: ${U}`), true, "ordinary", [U])).toMatchObject({ raw: "T", problems: [] });
  for (const raw of [md(`\u001aid:: ${U}`), md("\u001aid::"), md("\u001aid:: x"), md(`id:: ${U}\n\u001aid:: ${V}`)]) {
    expect(await one(raw, false, "cut", [])).toMatchObject({ raw, moved: true, problems: [] });
  }
  expect(await one(md(`﻿\rid:: ${U}`), false, "ordinary", [U])).toMatchObject({ raw: "T\n﻿", problems: [] });
  expect(await one(md(`id:: ${U}\rid:: x`), false, "ordinary", ["x"])).toMatchObject({ raw: md(`id:: ${U}\rid:: x`), problems: [] });
  expect(await one(md(`id:: ${U}\rid:: x`), false, "ordinary", [U])).toMatchObject({ raw: md("id:: x"), problems: [] });
  expect(await one(org(`:id: ${U}\r:id: ${V}`), true, "ordinary", [U])).toMatchObject({ raw: org(`:id: ${V}`), problems: [] });
  expect(await one(md(`﻿id:: ${U}`), false, "ordinary", [U])).toMatchObject({ raw: md(`﻿id:: ${U}`), problems: [] });
  expect(await one(md(`\u0085id:: ${U}`), false, "ordinary", [U])).toMatchObject({ raw: "T", problems: [] });
  expect(await one(`T\n:PROPERTIES:\n:id: ${U}\n:END: junk`, true, "ordinary", [U])).toMatchObject({ raw: "T\n:PROPERTIES:\n:END: junk", problems: [] });
  // R1: V's row goes; `#+id: U` is then body text, kept.
  expect(await one(md(`id:: ${V}\n#+id: ${U}`), false, "ordinary", [U, V])).toMatchObject({ raw: md(`#+id: ${U}`), problems: [] });
  // R2: once V's row goes the next row reads U, held too: the paste is refused, and the clipboard keeps the block.
  for (const path of ["ordinary", "copy"] as const) {
    expect(await one(`\nid:: ${V}\n﻿id:: ${U}`, false, path, [U, V])).toMatchObject({ refused: true, problems: [] });
  }
});

it("acceptance 5 and F2: folds read as reopen reads them", async () => {
  const fold = async (raw: string, isOrg = false) => (await one(raw, isOrg, "copy", [])).collapsed;
  expect(await fold(md("collapsed::  \u001atrue"))).toBe(false);
  expect(await fold(md("collapsed:: \u001atrue"))).toBe(true);
  expect(await fold(md("collapsed:: \u0085true"))).toBe(false);
  expect(await fold(md("collapsed:: TRUE"))).toBe(false);
  expect(await fold(md("collapsed:: false\ncollapsed:: true"))).toBe(false);
  expect(await fold(md("> Q\n collapsed:: true"))).toBe(false);
  expect(await fold(md("k:: v\n#+collapsed: ﻿true"))).toBe(false);
  // F2: what develop's private paste folded.
  for (const v of [" true", "　true", "﻿true", "\u0085true"]) {
    expect(await fold(md(`collapsed:: ${v}`)), show(v)).toBe(false);
    expect(await fold(org(`:collapsed: ${v}`), true), show(v)).toBe(false);
  }
  expect(await fold(org(":collapsed: true "), true)).toBe(false);
});

it("I9: a block still holding a held id after its one removal refuses the whole paste", async () => {
  for (const path of ["ordinary", "copy"] as const) {
    expect(await one(md(`id:: ${U}\nid:: ${U}`), false, path, [U])).toMatchObject({ refused: true, problems: [] });
    expect(await one(md(`id:: ${U}\nid:: ${V}`), false, path, [U, V])).toMatchObject({ refused: true, problems: [] });
    expect(await one(org(`:id: ${U}\n:id: ${V}`), true, path, [U, V])).toMatchObject({ refused: true, problems: [] });
  }
});

it("a cut of a parent with children moves when nothing is removed, else copies", async () => {
  expect(await one(md(`id:: ${U}`), false, "cut", [], md(`id:: ${V}`))).toMatchObject({ raw: md(`id:: ${U}`), child: md(`id:: ${V}`), moved: true, problems: [] });
  expect(await one(md(`id:: ${U}`), false, "cut", [V], md(`id:: ${V}`))).toMatchObject({ raw: md(`id:: ${U}`), child: "T", moved: false, problems: [] });
});

// Acceptance 7: reopen's two call sites and paste read through the one reader; nothing else selects an id or fold
// key, or trims a value, for paste.
it("one reader: the native reader and paste select no id or fold key themselves", () => {
  const read = (path: string) => readFileSync(path, "utf8");
  /** From `marker` to the end of the item it opens (the first line that closes at its indent). */
  const item = (text: string, marker: string) => {
    const at = text.indexOf(marker);
    expect(at, marker).toBeGreaterThanOrEqual(0);
    const indent = text.slice(text.lastIndexOf("\n", at) + 1, at).match(/^\s*/)![0];
    const end = text.indexOf(`\n${indent}}`, at);
    return text.slice(at, end < 0 ? undefined : end);
  };
  const authored = item(read("crates/tine-store/src/model/block_index.rs"), "fn authored_id(");
  expect(authored).toContain("block_identity::authored_id(");
  expect(authored).not.toMatch(/"id"|eq_ignore_ascii_case|trim/);
  const collapsed = item(read("crates/tine-core/src/doc.rs"), "pub fn collapsed(&self)");
  expect(collapsed).toContain("block_identity::folded(");
  expect(collapsed).not.toMatch(/"collapsed"|eq_ignore_ascii_case|"true"/);
  const kernel = item(read("crates/tine-outline/src/outline/insert.rs"), "fn planned(");
  expect(kernel).toContain("block_identity::plan(");
  expect(kernel).not.toMatch(/"id"|"collapsed"|block_regions::parse|HidePolicy::Keys|\.trim\(\)/);
  const typescript = [
    read("src/document/edits/paste.ts"),
    item(read("src/document/model.ts"), "export function loadedPasteHolders("),
    item(read("src/document/edits/blocks.ts"), "function importedOutlineChange("),
  ];
  for (const text of typescript) {
    expect(text).not.toMatch(/["'](id|collapsed)["']|HIDE_ID|\.trim(Start|End)?\(|"true"/);
  }
  for (const gone of ["clipboardProperties", "clipboardRowTexts", "clipboardIdsForBlock", "clipboardCollapsed", "idsValid", "pastedBlock("]) {
    expect(read("src/document/edits/paste.ts")).not.toContain(gone);
    expect(read("src/document/index.ts")).not.toContain(gone);
  }
});
