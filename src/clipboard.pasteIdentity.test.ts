// A pasted block's id and fold against an independent oracle, then against the
// reopened page (the native reader), over a generated family of id and fold
// rows in both formats: ordinary paste with no holder, a bare holder, a holder of
// the spelling reopen reads and of the trimmed spelling; copy; cut with the
// source retired; a parent with a child; across formats.
import { readFileSync } from "node:fs";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { clearClipboardPayload, copyBlockOutline, peekClipboardPayload, type ClipboardPayloadData } from "./clipboard";
import { buildClipboardPayload, deleteBlock, flushPage, loadFeed, pageByName, pasteClipboardPayload, resetStore, sanitizeOutlineIdsForPaste } from "./document";
import { insertOutlineWithEdit } from "./document/edits/blocks";
import { doc } from "./document/model";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { initParser } from "./render/parse";
import { parse_block_json } from "./render/wasm/lsdoc_wasm.js";
import { loadBrowserCore } from "./browserCore";
import { setGraphEpoch, setGraphMeta } from "./graphSession";
import { setGraphTransitioning } from "./ui";
import { setToasts } from "./toasts";
import type { BlockDto, Format, PageDto } from "./types";

const U = "aaaaaaaa-0000-4000-8000-000000000001";
const V = "bbbbbbbb-0000-4000-8000-000000000002";
const HOST = "cccccccc-0000-4000-8000-000000000003";
const SOURCE = "dddddddd-0000-4000-8000-000000000004";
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
  const tree = JSON.parse(parse_block_json(normalized(raw), org)) as { kind: string; props?: [string, string][] }[];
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
/** The raw with the row that carries the block's id removed (its own
 *  terminator, or the one before it when it is the last line), and a drawer
 *  frame left empty when both frame lines are exact; null when no single line
 *  removes exactly that entry. */
function withoutIdRow(raw: string, org: boolean, id: string): string | null {
  const before = idEntries(raw, org);
  const rows = lines(raw);
  for (let i = 0; i < rows.length; i++) {
    if (!rows[i].includes(id) || !/id/i.test(rows[i])) continue;
    const kept = rows.filter((_, j) => j !== i);
    const last = i === rows.length - 1 && !/[\r\n]$/.test(rows[i]);
    if (last && i > 0) kept[i - 1] = kept[i - 1].replace(/(\r\n|\r|\n)$/, "");
    if (idEntries(kept.join(""), org).join("\u0000") === before.join("\u0000")) continue;
    const drawerRow = /^[^:]*:id:/i.test(rows[i]);
    if (drawerRow && i > 0 && i + 1 < rows.length && exactFrame(rows[i - 1], ":PROPERTIES:") && exactFrame(rows[i + 1], ":END:")) {
      const framed = rows.filter((_, j) => j < i - 1 || j > i + 1);
      if (i + 1 === rows.length - 1 && !/[\r\n]$/.test(rows[i + 1]) && i - 1 > 0) framed[i - 2] = framed[i - 2].replace(/(\r\n|\r|\n)$/, "");
      return framed.join("");
    }
    return kept.join("");
  }
  return null;
}
/** Paste's rule: while the block's id is held, its row goes and the block is
 *  read again. */
function oraclePaste(raw: string, org: boolean, held: (id: string) => boolean) {
  let out = raw, removed = false;
  for (;;) {
    const id = readId(out, org);
    if (id === null || !held(id)) return { raw: out, id, removed, fold: readFold(out, org) };
    const next = withoutIdRow(out, org, id);
    if (next === null) return { raw: out, id, removed, fold: readFold(out, org) };
    out = next;
    removed = true;
  }
}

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
  // The check's items and the recheck.
  add("md bare CR", md(`id:: ${U}\rid:: ${V}`), false);
  add("org bare CR", org(`:id: ${U}\r:id: ${V}`), true);
  add("md bare CR before x", md(`id:: ${U}\rid:: x`), false);
  add("md CR after BOM", md(`﻿\rid:: ${U}`), false);
  add("md second id row", md(`id:: ${U}\nid:: ${V}`), false);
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
  add("org BOM fold parent", org(`:collapsed:﻿\u0085true\n:id:﻿\u0085${U}`), true, `C\n:PROPERTIES:\n:id: ${V}\n:END:`);
  add("md parent and child share an id", md(`id:: ${U}`), false, md(`id:: ${U}`));
  add("org parent and child share an id", org(`:id: ${U}`), true, org(`:id: ${U}`));
  add("md parent and child, padded and plain", md(`id::  \u001a${U}`), false, md(`id:: \u001a${U}`));
  return out;
}

/** The holder sets a case is pasted against: none, a bare holder of U, and when
 *  the block reads an id, a holder of that spelling and of its JS-trimmed one.
 *  A holder is a saved block, so only a spelling its own row reads back as. */
function holderSets(c: Case): string[][] {
  const id = readId(c.raw, c.org);
  const sets = [[], [U]];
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
function page(name: string, blocks: BlockDto[], format: Format): PageDto & { id: string } {
  return { id: name === "Target" ? fileOf(format) : `pages/${name}.md`, rev: "r0", name, kind: "page", title: name, pre_block: null, blocks, format } as any;
}
async function seed(pages: (PageDto & { id: string })[]): Promise<void> {
  loadFeed(pages);
  setGraphMeta({ root: "/graph" } as any);
  files = new Map(pages.map((dto) => [dto.name, structuredClone(dto)]));
  writes = [];
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: (_key, name) => files.get(name) ?? null,
    write: (key, dto) => {
      writes.push(dto);
      files.set(dto.name, { ...dto, id: key, rev: `w${++rev}` } as PageDto);
      return `w${rev}`;
    },
  });
}
const encode = (text: string) => new TextEncoder().encode(text);
const holderFile = (): [string, string] => ["pages/Holder.md", holders.map((h) => `- held\n  id:: ${h}`).join("\n") + "\n"];
/** The target page saved by the native writer and read again as reopen reads it. */
function reopened(format: Format, dto: PageDto) {
  const key = fileOf(format);
  const host: [string, string] = [key, format === "org" ? "* host\n" : "- host\n"];
  const writer = new core.BrowserGraph([holderFile()[0], key], [encode(holderFile()[1]), encode(host[1])], JSON.stringify({ editable: true }));
  const answer = JSON.parse(writer.submit_page_json(key, JSON.stringify(dto), writer.version(key)));
  writer.free();
  const text: string = answer.written?.text;
  if (typeof text !== "string") throw new Error(`native save refused: ${JSON.stringify(answer)}`);
  return new core.BrowserGraph([holderFile()[0], key], [encode(holderFile()[1]), encode(text)]);
}
type Live = { key: string; raw: string; collapsed: boolean; children: Live[] };
const live = (key: string): Live => ({ key, raw: doc.byId[key].raw, collapsed: !!doc.byId[key].collapsed, children: doc.byId[key].children.map(live) });

/** (ii): every pasted block, on the reopened page, has the id and fold paste
 *  gave it, and an id two blocks claim is none of them. */
async function readBack(format: Format, pasted: Live[]): Promise<string[]> {
  expect(await flushPage("Target")).toBe(true);
  const dto = writes.filter((w) => w.name === "Target").at(-1);
  if (!dto) return ["the target page was not saved"];
  const graph = reopened(format, dto);
  const problems: string[] = [];
  try {
    const flat = (blocks: BlockDto[]): BlockDto[] => blocks.flatMap((b) => [b, ...flat(b.children)]);
    const saved = flat(JSON.parse(graph.get_page_json("Target", false)).blocks as BlockDto[]);
    const claimed = new Map<string, string>();
    for (const h of holders) claimed.set(h, "held");
    const walk = (blocks: Live[]) => blocks.forEach((b) => {
      const row = saved.find((s) => normalized(s.raw) === normalized(b.raw));
      if (!row) return problems.push(`not saved: ${JSON.stringify(b.raw)}`);
      if (row.collapsed !== b.collapsed) problems.push(`fold ${b.collapsed} reopens as ${row.collapsed}: ${JSON.stringify(b.raw)}`);
      const id = readId(b.raw, format === "org");
      if (id !== null) {
        if (claimed.has(id)) problems.push(`id ${JSON.stringify(id)} claimed twice`);
        claimed.set(id, b.raw);
        const [group] = JSON.parse(graph.resolve_blocks_json(JSON.stringify([id])));
        const found = (group?.blocks ?? []) as BlockDto[];
        if (!found.some((f) => normalized(f.raw) === normalized(b.raw))) problems.push(`id ${JSON.stringify(id)} reopens elsewhere: ${JSON.stringify(found.map((f) => f.raw))}`);
      }
      walk(b.children);
    });
    walk(pasted);
    for (const h of holders) {
      const [group] = JSON.parse(graph.resolve_blocks_json(JSON.stringify([h])));
      if (!(group?.blocks ?? []).some((f: BlockDto) => f.raw.startsWith("held"))) problems.push(`holder ${JSON.stringify(h)} reopens elsewhere`);
    }
  } finally {
    graph.free();
  }
  return problems;
}

const pastedRoots = () => pageByName("Target")!.roots.filter((key) => key !== HOST);
const show = (s: unknown) => JSON.stringify(s);

/** Ordinary outline paste: the sanitizer, then the kernel, as the editor calls them. */
async function ordinary(c: Case, format: Format): Promise<string[]> {
  await seed([page("Target", [{ id: HOST, raw: "host", collapsed: false, children: [] }], format)]);
  const nodes = [{ raw: c.raw, children: c.child ? [{ raw: c.child, children: [] }] : [] }];
  const prepared: any = await sanitizeOutlineIdsForPaste(HOST, nodes);
  if (!prepared) return ["nothing pasted"];
  const list = Array.isArray(prepared) ? prepared : prepared.nodes;
  (insertOutlineWithEdit as any)(HOST, list, null, "paste", "after", prepared.held ?? []);
  return check(c, format, "ordinary", false);
}

async function viaSlot(c: Case, format: Format, op: "copy" | "cut", sourceFormat: Format): Promise<string[]> {
  const sourceOrg = sourceFormat === "org";
  const id = readId(c.raw, sourceOrg);
  const key = id !== null && UUID_RE.test(id) ? id.toLowerCase() : SOURCE;
  const target = page("Target", [{ id: HOST, raw: "", collapsed: false, children: [] }], format);
  if (op === "cut") {
    await seed([page("Source", [{ id: key, raw: c.raw, collapsed: readFold(c.raw, sourceOrg), children: [] }], sourceFormat), target]);
    const payload = buildClipboardPayload([key])!;
    await copyBlockOutline("cut", "- T", payload);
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
  try {
    await pasteClipboardPayload(HOST, slot);
  } catch (error) {
    return [`paste threw: ${error}`];
  }
  const problems = check(c, format, op, sourceFormat !== format);
  if (op === "cut") {
    const roots = pastedRoots();
    const final = doc.byId[roots[0]]?.raw ?? "";
    const crossed = sourceFormat !== format;
    // Across formats a cut moves only when the target raw reads the source's id
    // and kept it (a held translated id is removed, so the two then differ).
    const finalId = readId(final, format === "org");
    const expectMove = crossed
      ? readId(c.raw, sourceOrg) === finalId && (finalId === null || !held()(finalId))
      : !oraclePaste(c.raw, sourceOrg, held()).removed;
    const moved = roots[0] === key;
    if (moved !== expectMove) problems.push(`cut ${expectMove ? "should move" : "should copy"}, ${moved ? "moved" : "copied"} (key ${roots[0]}): ${show(final)}`);
  }
  return problems;
}

const held = () => {
  const lower = new Set(holders.map((h) => h.toLowerCase()));
  return (id: string) => lower.has(id.toLowerCase());
};

/** (i) and (ii) for the pasted roots. */
async function checkAll(problems: string[], format: Format): Promise<string[]> {
  if (problems.length) return problems;
  return readBack(format, pastedRoots().map(live));
}
function check(c: Case, format: Format, path: string, crossed: boolean): string[] {
  const problems: string[] = [];
  const roots = pastedRoots();
  if (roots.length !== 1) return [`${path}: ${roots.length} roots pasted`];
  const root = live(roots[0]);
  const isOrg = format === "org";
  if (crossed) {
    // Across formats the translated raw is C114's; the id and fold are what M1 reads on it.
    const id = readId(root.raw, isOrg);
    if (id !== null && held()(id) && withoutIdRow(root.raw, isOrg, id) !== null) problems.push(`kept a held id ${show(id)}: ${show(root.raw)}`);
    if (root.collapsed !== readFold(root.raw, isOrg)) problems.push(`live fold ${root.collapsed} on ${show(root.raw)}`);
    return problems;
  }
  const claimed = new Set(holders.map((h) => h.toLowerCase()));
  const expected = oraclePaste(c.raw, isOrg, (id) => claimed.has(id.toLowerCase()));
  if (root.raw !== expected.raw) problems.push(`text ${show(root.raw)}, expected ${show(expected.raw)}`);
  if (root.collapsed !== expected.fold) problems.push(`live fold ${root.collapsed}, expected ${expected.fold}`);
  if (c.child) {
    if (expected.id !== null) claimed.add(expected.id.toLowerCase());
    const child = oraclePaste(c.child, isOrg, (id) => claimed.has(id.toLowerCase()));
    const got = root.children[0];
    if (!got) problems.push("child missing");
    else {
      if (got.raw !== child.raw) problems.push(`child text ${show(got.raw)}, expected ${show(child.raw)}`);
      if (got.collapsed !== child.fold) problems.push(`child live fold ${got.collapsed}, expected ${child.fold}`);
    }
  }
  return problems;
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

async function run(c: Case, r: Run, hs: string[]): Promise<string[]> {
  holders = hs;
  try {
    const own = c.org ? "org" : "md";
    const target = r.source === r.target ? (own as Format) : r.target;
    if (r.source !== r.target && (r.source === "org") !== c.org) return [];
    if (r.path === "cut" && c.child) return [];
    const problems = r.path === "ordinary" ? await ordinary(c, target) : await viaSlot(c, target, r.path, r.source === r.target ? target : r.source);
    return await checkAll(problems, target);
  } finally {
    clearClipboardPayload();
    resetStore();
    setToasts([]);
  }
}

it("a pasted block keeps an id or fold exactly when the reopened page reads it (generated family)", async () => {
  const failures: string[] = [];
  let runs = 0;
  for (const c of family()) {
    for (const hs of holderSets(c)) {
      for (const r of RUNS) {
        runs++;
        for (const p of await run(c, r, hs)) failures.push(`${c.name} | ${r.path} ${c.org ? "org" : "md"} | holders ${show(hs)} | ${p}`);
      }
    }
    for (const hs of [[], [U]]) {
      for (const r of ACROSS) {
        runs++;
        for (const p of await run(c, r, hs)) failures.push(`${c.name} | ${r.path} ${r.source}->${r.target} | holders ${show(hs)} | ${p}`);
      }
    }
  }
  expect(runs).toBeGreaterThan(500);
  expect(failures.length, `${failures.length} of ${runs} runs:\n${failures.slice(0, 60).join("\n")}`).toBe(0);
});

// The model's acceptance inputs, named (expected outcomes as the model's table states them).
async function one(raw: string, isOrg: boolean, path: Run["path"], hs: string[], child?: string) {
  holders = hs;
  const c = { name: "", raw, org: isOrg, child };
  const format: Format = isOrg ? "org" : "md";
  const problems = path === "ordinary" ? await ordinary(c, format) : await viaSlot(c, format, path, format);
  const roots = pastedRoots();
  const root = live(roots[0]);
  const back = problems.length ? problems : await readBack(format, [root]);
  const out = { raw: root.raw, collapsed: root.collapsed, child: root.children[0]?.raw, moved: roots[0] !== undefined && doc.byId[roots[0]] !== undefined && path === "cut" && (roots[0] === U || roots[0] === SOURCE), problems: back };
  clearClipboardPayload();
  resetStore();
  return out;
}

it("acceptance 1: a padded id is held only by its own spelling", async () => {
  for (const [raw, isOrg] of [[md(`id::  \u001a${U}`), false], [org(`:id:  \u001a${U}`), true]] as const) {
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

it("acceptance 4: rows led by invisible characters, a bare CR, and the recheck's R1-R2", async () => {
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
  expect(await one(md(`id:: ${V}\n#+id: ${U}`), false, "ordinary", [U, V])).toMatchObject({ raw: md(`#+id: ${U}`), problems: [] });
  const untitled = await one(`\nid:: ${V}\n﻿id:: ${U}`, false, "ordinary", [U, V]);
  expect(untitled.raw).not.toContain(U);
  expect(untitled.raw).not.toContain(V);
  expect(untitled.problems).toEqual([]);
});

it("acceptance 5: folds read as reopen reads them", async () => {
  const fold = async (rows: string) => (await one(md(rows), false, "copy", [])).collapsed;
  expect(await fold("collapsed::  \u001atrue")).toBe(false);
  expect(await fold("collapsed:: \u001atrue")).toBe(true);
  expect(await fold("collapsed:: \u0085true")).toBe(false);
  expect(await fold("collapsed:: TRUE")).toBe(false);
  expect(await fold("collapsed:: false\ncollapsed:: true")).toBe(false);
  expect(await fold("> Q\n collapsed:: true")).toBe(false);
  expect(await fold("k:: v\n#+collapsed: ﻿true")).toBe(false);
});

// Acceptance 7: reopen's two call sites and paste read through the one reader;
// nothing else selects an id or fold key, or trims a value, for paste.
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
  const kernel = item(read("crates/tine-outline/src/outline/insert.rs"), "pub(super) fn insert_outline(");
  expect(kernel).toContain("block_identity::paste(");
  expect(kernel).not.toMatch(/"id"|"collapsed"|block_regions::parse|HidePolicy::Keys|\.trim\(\)/);
  const typescript = [
    read("src/document/edits/paste.ts"),
    item(read("src/document/model.ts"), "export function loadedPasteHolders("),
    item(read("src/document/edits/blocks.ts"), "function importedOutlineChange("),
  ];
  for (const text of typescript) {
    expect(text).not.toMatch(/["'](id|collapsed)["']|HIDE_ID|\.trim(Start|End)?\(|"true"/);
  }
  for (const gone of ["clipboardProperties", "clipboardRowTexts", "clipboardIdsForBlock", "clipboardCollapsed", "idsValid"]) {
    expect(read("src/document/edits/paste.ts")).not.toContain(gone);
    expect(read("src/document/index.ts")).not.toContain(gone);
  }
});
