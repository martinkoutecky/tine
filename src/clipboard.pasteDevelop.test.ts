// Paste equals develop's: paste's outcome over a generated family (every created block's text and live fold, which
// key it got: the host, the cut source or a new one; a refusal; the toasts shown) against develop's, recorded from
// develop's own code. The family: ordinary, copy and cut paste, both formats and across them, a parent with a child,
// held and unheld ids (held through the lookup or by a loaded block), the reuse path into a host with and without
// hidden metadata and a later sibling, after a numbered anchor. It drives only paste's public entries, so the file
// runs unchanged on develop: `clipboard.pasteDevelop.generate.mjs` runs it there to record the fixture. The runs read
// no id, fold or property: the inputs are spelled out, and holders are named, not derived. Where paste reads a row
// with a control or invisible character through the parser (Logseq's reading) and develop's line reader did not, the
// run is pinned in `fixtures/paste-develop-exceptions.json` by its class (`differenceClass`, which asks the parser
// for property regions) and its outcome; every other run equals develop's.
import { readFileSync, writeFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { clearClipboardPayload, copyBlockOutline, peekClipboardPayload, type ClipboardPayloadData } from "./clipboard";
import { buildClipboardPayload, deleteBlock, insertEditorOutline, loadFeed, pageByName, pasteClipboardPayload, resetStore, sanitizeOutlineIdsForPaste } from "./document";
import { doc } from "./document/model";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { BUILTIN_HIDE } from "./text/properties";
import { setGraphEpoch, setGraphMeta } from "./graphSession";
import { setGraphTransitioning } from "./ui";
import { setToasts, toasts } from "./toasts";
import { blockRegions, initParser } from "./render/parse";
import type { BlockDto, Format, PageDto } from "./types";

const U = "aaaaaaaa-0000-4000-8000-000000000001";
const V = "bbbbbbbb-0000-4000-8000-000000000002";
const HOST = "cccccccc-0000-4000-8000-000000000003";
const SOURCE = "dddddddd-0000-4000-8000-000000000004";
const CHILD = "eeeeeeee-0000-4000-8000-000000000005";
const Z = "ffffffff-0000-4000-8000-00000000000f";
const X = "abababab-0000-4000-8000-0000000000ab";
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;

// ---- The family: r13's id and fold rows, both formats ----
type Case = { name: string; raw: string; org: boolean; child?: string; key?: string; childKey?: string; own: string[] };
const md = (rows: string) => `T\n${rows}`;
const org = (rows: string) => `T\n:PROPERTIES:\n${rows}\n:END:`;
const VALUES = [U, `\u001a${U}`, ` \u001a${U}`, `\u0085${U}`, `\ufeff\u0085${U}`, `\u00a0${U}`, `\u3000${U}`, `\ufeff${U}`,
  `${U}\u00a0`, `${U}\u001a`, `${U}\u0085`, "x", ""];
const LEADS = ["\u001a", " ", "\u0085", "\u3000", "\u00a0", "\u000b", "\ufeff"];
const FOLDS = ["true", "\u001atrue", " \u001atrue", "\u0085true", "\ufeff\u0085true", "TRUE", "\ufefftrue", "\u00a0true", "\u3000true", "false"];

function family(): Case[] {
  const out: Case[] = [];
  // `own`: spellings of the case's id a holder may carry besides U and V; `key`/`childKey`: the cut source's keys.
  const add = (name: string, raw: string, isOrg: boolean, more: Partial<Case> = {}) =>
    out.push({ name, raw, org: isOrg, own: [], ...more });
  for (const v of VALUES) {
    const own = [...new Set([v, v.trim()])].filter((s) => s !== U && s !== "");
    add(`md id ${JSON.stringify(v)}`, md(`id:: ${v}`), false, { own });
    add(`org id ${JSON.stringify(v)}`, org(`:id: ${v}`), true, { own });
    add(`org no-gap id ${JSON.stringify(v)}`, org(`:id:${v}`), true, { own });
  }
  for (const gap of [" ", "  ", " \t", " \u000c"]) {
    add(`md gap ${JSON.stringify(gap)}`, md(`id::${gap}\u001a${U}`), false, { own: [`\u001a${U}`] });
    add(`org gap ${JSON.stringify(gap)}`, org(`:id:${gap}\u001a${U}`), true, { own: [`\u001a${U}`] });
  }
  for (const lead of LEADS) {
    add(`md lead ${JSON.stringify(lead)}`, md(`${lead}id:: ${U}`), false);
    add(`org lead ${JSON.stringify(lead)}`, org(`${lead}:id: ${U}`), true);
  }
  for (const f of FOLDS) {
    add(`md fold ${JSON.stringify(f)}`, md(`collapsed:: ${f}\nid:: ${U}`), false);
    add(`org fold ${JSON.stringify(f)}`, org(`:collapsed: ${f}\n:id: ${U}`), true);
  }
  add("md bare CR", md(`id:: ${U}\rid:: ${V}`), false);
  add("org bare CR", org(`:id: ${U}\r:id: ${V}`), true);
  add("md bare CR before x", md(`id:: ${U}\rid:: x`), false, { own: ["x"] });
  add("md CR after BOM", md(`\ufeff\rid:: ${U}`), false);
  add("md second id row", md(`id:: ${U}\nid:: ${V}`), false);
  add("org second id row", org(`:id: ${U}\n:id: ${V}`), true);
  add("md same id twice", md(`id:: ${U}\nid:: ${U}`), false);
  add("org same id twice", org(`:id: ${U}\n:id: ${U}`), true);
  add("md second row led by SUB", md(`id:: ${U}\n\u001aid:: ${V}`), false);
  add("md empty then id", md(`id::\nid:: ${U}`), false);
  add("md empty SUB", md("id::\u001a"), false, { own: ["\u001a"] });
  add("md SUB-led empty", md("\u001aid::"), false);
  add("md SUB-led x", md("\u001aid:: x"), false, { own: ["x"] });
  add("directive after a row", md(`id:: ${V}\n#+id: ${U}`), false);
  add("untitled", `\nid:: ${V}\n\ufeffid:: ${U}`, false);
  add("org END junk", `T\n:PROPERTIES:\n:id: ${U}\n:END: junk`, true);
  add("org drawer after body", `T\nbody\n:PROPERTIES:\n:id: ${U}\n:END:`, true);
  add("md block carrying an org drawer", org(`:id: ${U}`), false);
  add("CRLF rows", `T\r\nid:: ${U}\r\ncollapsed:: true\r\n`, false);
  add("md fold false then true", md("collapsed:: false\ncollapsed:: true"), false);
  add("md fold after CR", md("collapsed:: true\rcollapsed:: false"), false);
  add("md fold quote swallowed", md("> Q\n collapsed:: true"), false);
  add("md directive fold", md("k:: v\n#+collapsed: true"), false);
  add("md directive fold BOM", md("k:: v\n#+collapsed: \ufefftrue"), false);
  add("md SUB-led fold", md("\u001acollapsed:: true"), false);
  add("org fold trailing space", org(":collapsed: true "), true);
  add("md padded values", md("k::  \u00a0v\u00a0\ntags:: \u001a[[a]], b\u3000"), false);
  add("org padded values", org(":k:  \u00a0v\u00a0\n:tags: \u001a[[a]], b\u3000"), true);
  add("org BOM fold parent", org(`:collapsed:\ufeff\u0085true\n:id:\ufeff\u0085${U}`), true, { child: `C\n:PROPERTIES:\n:id: ${V}\n:END:`, childKey: V });
  add("md parent and child share an id", md(`id:: ${U}`), false, { child: md(`id:: ${U}`), key: U, childKey: CHILD });
  add("org parent and child share an id", org(`:id: ${U}`), true, { child: org(`:id: ${U}`), key: U, childKey: CHILD });
  add("md parent and child, padded and plain", md(`id:: \u00a0\u001a${U}`), false, { child: md(`id:: \u001a${U}`) });
  add("md parent with a child of its own id", md(`id:: ${V}`), false, { child: md(`id:: ${U}`), key: V, childKey: U });
  add("md parent and child, distinct ids", md(`id:: ${U}`), false, { child: md(`id:: ${V}`), key: U, childKey: V });
  // A cut's source key: the id when the case spells a plain one, else SOURCE.
  for (const c of out) c.key ??= c.raw.includes(`id:: ${U}`) || c.raw.includes(`:id: ${U}`) ? U : SOURCE;
  return out;
}

// ---- A window over a disk; holders answer the backend's lookup, and some are loaded blocks too ----
type Holders = { ids: string[]; loaded: boolean };
let holders: Holders = { ids: [], loaded: false };
let files = new Map<string, PageDto>();

const dto = (id: string, raw: string, children: BlockDto[] = [], collapsed = false): BlockDto => ({ id, raw, collapsed, children } as BlockDto);
function page(name: string, blocks: BlockDto[], format: Format): PageDto & { id: string } {
  return { id: `pages/${name}.${format === "org" ? "org" : "md"}`, rev: "r0", name, kind: "page", title: name, pre_block: null, blocks, format } as any;
}
async function seed(pages: (PageDto & { id: string })[]): Promise<void> {
  if (holders.loaded) {
    // A loaded page holding each id, under a key that is not the id (the lookup reads the row).
    pages = [...pages, page("Holder", holders.ids.map((h, i) => dto(`99999999-0000-4000-8000-00000000000${i}`, `held\nid:: ${h}`)), "md")];
  }
  loadFeed(pages);
  setGraphMeta({ root: "/graph" } as any);
  files = new Map(pages.map((p) => [p.name, structuredClone(p)]));
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: (_key, name) => files.get(name) ?? null,
    write: (key, written) => {
      files.set(written.name, { ...written, id: key, rev: `w${++rev}` } as PageDto);
      return `w${rev}`;
    },
  });
}

/** What a paste left on the target page and showed: `[depth, key role, raw, live fold]` per block in document
 *  order (the host included when it stays), the toasts, a thrown error, and for a private paste whether the
 *  clipboard slot is still there. */
type Outcome = { blocks: [number, string, string, boolean][]; toasts: string[]; error?: string; slotKept?: boolean };
function outcome(roles: Record<string, string>, error?: unknown): Outcome {
  const blocks: Outcome["blocks"] = [];
  const visit = (key: string, depth: number) => {
    const node = doc.byId[key];
    blocks.push([depth, roles[key] ?? (UUID.test(key) ? "id-key" : "new"), node.raw, !!node.collapsed]);
    node.children.forEach((child) => visit(child, depth + 1));
  };
  for (const key of pageByName("Target")?.roots ?? []) visit(key, 0);
  const out: Outcome = { blocks, toasts: toasts().map((t) => `${t.kind}: ${t.message}`) };
  if (error !== undefined) out.error = String(error);
  return out;
}

/** The editor's multi-line paste into `host`: the sanitizer, then the insertion, as the editors call them. */
async function editorPaste(host: string, hostRaw: string, nodes: { raw: string; children: any[] }[]): Promise<void> {
  const edit = { raw: hostRaw, write() {} };
  const prepared = await sanitizeOutlineIdsForPaste(host, nodes);
  if (!prepared?.length) return;
  insertEditorOutline(host, prepared, edit, "paste", { children: false, hide: BUILTIN_HIDE, tooDeep: "too deep" as any, refused: "refused" as any });
}

const tree = (raw: string, child?: string) => [{ raw, children: child ? [{ raw: child, children: [] }] : [] }];

async function ordinary(c: Case): Promise<Outcome> {
  const format: Format = c.org ? "org" : "md";
  await seed([page("Target", [dto(HOST, "host")], format)]);
  try {
    await editorPaste(HOST, "host", tree(c.raw, c.child));
  } catch (error) {
    return outcome({ [HOST]: "host" }, error);
  }
  return outcome({ [HOST]: "host" });
}

async function viaSlot(c: Case, op: "copy" | "cut", source: Format, target: Format): Promise<Outcome> {
  const key = c.key!.toLowerCase();
  const childKey = (c.childKey ?? CHILD).toLowerCase();
  const roles = { [HOST]: "host", [key]: "source", [childKey]: "child" };
  const host = page("Target", [dto(HOST, "")], target);
  if (op === "cut") {
    const child = c.child ? [dto(childKey, c.child)] : [];
    await seed([page("Source", [dto(key, c.raw, child)], source), host]);
    await copyBlockOutline("cut", "- T", buildClipboardPayload([key])!);
    deleteBlock(key);
  } else {
    await seed([host]);
    const payload: ClipboardPayloadData = {
      blocks: [{ raw: c.raw, sourceFormat: source, children: c.child ? [{ raw: c.child, sourceFormat: source, children: [] }] : [] }],
      sourcePages: [],
    };
    await copyBlockOutline("copy", "- T", payload);
  }
  const slot = peekClipboardPayload();
  if (!slot) return { blocks: [], toasts: [], error: "no clipboard slot" };
  let error: unknown;
  try {
    await pasteClipboardPayload(HOST, slot);
  } catch (e) {
    error = e;
  }
  return { ...outcome(roles, error), slotKept: !!peekClipboardPayload() };
}

// ---- The reuse path: the first block replaces a visually empty host and keeps its hidden metadata ----
const idRow = (isOrg: boolean, v: string) => isOrg ? `:PROPERTIES:\n:id: ${v}\n:END:` : `id:: ${v}`;
async function intoHost(format: Format, hostRaw: string, parent: string, child: string, sibling: string): Promise<Outcome> {
  await seed([page("Target", [dto(HOST, hostRaw)], format)]);
  try {
    await editorPaste(HOST, hostRaw, [{ raw: parent, children: [{ raw: child, children: [] }] }, { raw: sibling, children: [] }]);
  } catch (error) {
    return outcome({ [HOST]: "host" }, error);
  }
  return outcome({ [HOST]: "host" });
}

// ---- After a numbered anchor: every block gets the list type ----
async function afterNumbered(format: Format, nodes: { raw: string; children: any[] }[]): Promise<Outcome> {
  const anchor = format === "org" ? "A\n:PROPERTIES:\n:logseq.order-list-type: number\n:END:" : "A\nlogseq.order-list-type:: number";
  await seed([page("Target", [dto(HOST, anchor)], format)]);
  try {
    await editorPaste(HOST, anchor, nodes);
  } catch (error) {
    return outcome({ [HOST]: "host" }, error);
  }
  return outcome({ [HOST]: "host" });
}

/** `inputs`: the texts pasted and pasted into, in format `source`; `texts`: those and the holders' ids; `target`:
 *  the target page's format. */
type Run = { label: string; holders: Holders; inputs: string[]; texts: string[]; source: Format; target: Format; go: () => Promise<Outcome> };
/** Every run of the family, labelled; the labels are the fixture's keys. */
function runs(): Run[] {
  const out: Run[] = [];
  let texts: string[] = [];
  let source: Format = "md";
  const push = (label: string, ids: string[], loaded: boolean, go: () => Promise<Outcome>, target = source) =>
    out.push({ label: `${label} | holders ${JSON.stringify(ids)}${loaded ? " loaded" : ""}`, holders: { ids, loaded },
      inputs: texts, texts: [...texts, ...ids], source, target, go });
  for (const c of family()) {
    texts = [c.raw, c.child ?? ""];
    const own: Format = c.org ? "org" : "md";
    const other: Format = c.org ? "md" : "org";
    source = own;
    const sets = [[], [U], [U, V], ...c.own.map((s) => [s])];
    for (const ids of sets) push(`${c.name} | ordinary`, ids, false, () => ordinary(c));
    for (const ids of [[U], ...c.own.map((s) => [s])]) push(`${c.name} | ordinary`, ids, true, () => ordinary(c));
    push(`${c.name} | copy`, [], false, () => viaSlot(c, "copy", own, own));
    for (const ids of [[], [U], ...c.own.map((s) => [s])]) push(`${c.name} | cut`, ids, false, () => viaSlot(c, "cut", own, own));
    push(`${c.name} | cut`, [U], true, () => viaSlot(c, "cut", own, own));
    push(`${c.name} | copy ${own}->${other}`, [], false, () => viaSlot(c, "copy", own, other), other);
    for (const ids of [[], [U]]) push(`${c.name} | cut ${own}->${other}`, ids, false, () => viaSlot(c, "cut", own, other), other);
  }
  for (const format of ["md", "org"] as Format[]) {
    const isOrg = format === "org";
    source = format;
    const rows = (...r: string[]) => isOrg ? `:PROPERTIES:\n${r.map((x) => `:${x.replace(":: ", ": ")}`).join("\n")}\n:END:` : r.join("\n");
    const hosts = [idRow(isOrg, Z), rows("collapsed:: true"), rows("collapsed:: false"), rows(`id:: ${Z}`, "collapsed:: true")];
    const parents = [`P\n${idRow(isOrg, X)}`, `P\nbody\n${idRow(isOrg, X)}`, `P\n#+id: ${X}`, "P", `P\n${idRow(isOrg, Z)}`,
      idRow(isOrg, X), `\n${idRow(isOrg, X)}`, `P\n${rows(`id:: ${X}`, `id:: ${V}`)}`,
      isOrg ? `P\n:PROPERTIES:\n\u001a:id: ${X}\n:END:` : `P\n\u001aid:: ${X}`, `P\n${rows("collapsed:: false", `id:: ${X}`)}`];
    const kin: [string, string][] = [[`C\n${idRow(isOrg, X)}`, `S\n${idRow(isOrg, X)}`], ["C", "S"], [`C\n${idRow(isOrg, Z)}`, `S\n${idRow(isOrg, Z)}`]];
    for (const host of hosts) {
      for (const parent of parents) {
        for (const [child, sibling] of kin) {
          const label = `reuse ${format} host ${JSON.stringify(host)} parent ${JSON.stringify(parent)} child ${JSON.stringify(child)} sibling ${JSON.stringify(sibling)}`;
          const go = () => intoHost(format, host, parent, child, sibling);
          texts = [host, parent, child, sibling];
          push(label, [], false, go);
          push(label, [X], false, go);
          push(label, [X], true, go);
        }
      }
    }
    const parent = `P\n${idRow(isOrg, X)}`;
    const numbered: [string, { raw: string; children: any[] }[], string[]][] = [
      ["directive id", [{ raw: `P\n#+id: ${X}`, children: [] }], [X]],
      ["directive id", [{ raw: `P\n#+id: ${X}`, children: [] }], []],
      ["directive fold", [{ raw: "P\n#+collapsed: true", children: [] }], []],
      ["child directive under its id", [{ raw: parent, children: [{ raw: `C\n#+id: ${X}`, children: [] }] }], []],
      ["child directive under its id", [{ raw: parent, children: [{ raw: `C\n#+id: ${X}`, children: [] }] }], [X]],
    ];
    for (const [name, nodes, ids] of numbered) {
      texts = nodes.flatMap((n) => [n.raw, ...n.children.map((c: { raw: string }) => c.raw)]);
      push(`numbered ${format} ${name}`, ids, false, () => afterNumbered(format, nodes));
    }
  }
  return out;
}

// Control and invisible characters: C0 controls but tab and LF, C1 controls, a byte-order mark, a bare CR, a
// no-break, ideographic or other Unicode space.
const EDGE = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\ufeff\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]|\r(?!\n)/;
/** The labels of the runs whose input (a pasted raw, a host, a holder's id) holds a control or invisible
 *  character. */
function edgeLabels(): Set<string> {
  return new Set(runs().filter((run) => run.texts.some((text) => EDGE.test(text))).map((run) => run.label));
}

// ---- Where paste differs from develop's: the two classes accepted ----
const utf8 = new TextEncoder();
/** Each row of each block, and whether the parser puts it in the block's property region (a property row, or a
 *  drawer line around one), in `format`. */
function blockRows(raws: string[], format: Format): { text: string; property: boolean }[] {
  return raws.flatMap((raw) => {
    const regions = blockRegions(raw, format).property_regions;
    let at = 0;
    return raw.split("\n").map((text) => {
      const start = at;
      at += utf8.encode(text).length + 1;
      return { text, property: regions.some(([from, to]) => from <= start && at - 1 <= to) };
    });
  });
}
const outcomeRows = (o: Outcome, format: Format) => blockRows(o.blocks.map(([, , raw]) => raw), format);
/** The rows of `a` that `b` lacks, with multiplicity. */
function rowsMissing<T extends { text: string }>(a: T[], b: { text: string }[]): T[] {
  const left = b.map((row) => row.text);
  return a.filter((row) => {
    const k = left.indexOf(row.text);
    if (k >= 0) left.splice(k, 1);
    return k < 0;
  });
}
/** Whether some input row the parser puts in a property region holds a control or invisible character (leading the
 *  row, at an edge of its value, or a bare CR inside it). */
function parserReadsAnEdgeRow(run: Run): boolean {
  return blockRows(run.inputs, run.source).some((row) => row.property && EDGE.test(row.text));
}
/** The class of a run whose outcome differs from develop's, or null (neither: the test fails).
 *  "a": paste keeps every input row develop's kept, adds only input rows, verbatim, and lacks develop's row only where
 *  develop's rewrote an input row (then it adds one), with no toast, refusal or clipboard state develop's did not
 *  have: the run differs in a fold, a key, a toast, or a row kept, or kept unrewritten, that develop's removed or
 *  rewrote. Paste drops or rewrites no text.
 *  "b": an input row the parser puts in a property region holds a control or invisible character, and every row removed
 *  or rewritten against develop's lies in a property region (of its block on the target page, or of the input it
 *  came from, in the source's format): develop's own rule (a held, duplicate or copied id row removed, the pasted id
 *  or fold taken over the host's, a property translated across formats or not) applied to the parser's reading of
 *  that row. */
function differenceClass(run: Run, develop: Outcome, here: Outcome): "a" | "b" | null {
  if (here.error !== develop.error) return null;
  const want = outcomeRows(develop, run.target), got = outcomeRows(here, run.target);
  const dropped = rowsMissing(want, got), added = rowsMissing(got, want);
  const inputRows = blockRows(run.inputs, run.source);
  const isInput = (row: { text: string }) => inputRows.some((input) => input.text === row.text);
  if (!dropped.some(isInput) && (!dropped.length || added.length) && added.every(isInput)
    && here.slotKept === develop.slotKept && here.toasts.every((toast) => develop.toasts.includes(toast))) return "a";
  const inputProperty = new Set(inputRows.filter((row) => row.property).map((row) => row.text));
  if (parserReadsAnEdgeRow(run) && [...dropped, ...added].every((row) => row.property || inputProperty.has(row.text))) return "b";
  return null;
}

/** Install the backend's lookup over the current holders (call in `beforeEach`). */
function mockHolderLookup(): void {
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) =>
    ids.map((id) => holders.ids.some((h) => h.toLowerCase() === id.toLowerCase()) ? { page: "Holder", kind: "page", blocks: [] } as any : null));
}

// ---- The fixture's form: one outcome per line in run order, the ids spelled by name, empty fields left out ----
const NAMES: [string, string][] = Object.entries({ U, V, HOST, SOURCE, CHILD, Z, X });
/** The run labels' digest, so a fixture recorded for another family is refused. */
const labelDigest = (labels: string[]) => createHash("sha256").update(labels.join("\n")).digest("hex");
/** A fixture line for `o`. */
function encodeOutcome(o: Outcome): string {
  const compact: Partial<Outcome> = { ...o };
  if (!o.toasts.length) delete compact.toasts;
  let line = JSON.stringify(compact);
  for (const [name, id] of NAMES) line = line.replaceAll(id, `<${name}>`);
  return line;
}
/** The outcome a fixture line records. */
function decodeOutcome(line: string): Outcome {
  for (const [name, id] of NAMES) line = line.replaceAll(`<${name}>`, id);
  const o = JSON.parse(line) as Outcome;
  return { ...o, toasts: o.toasts ?? [] };
}

/** Every run's outcome, by label, in run order. */
async function pasteOutcomes(): Promise<Record<string, Outcome>> {
  const out: Record<string, Outcome> = {};
  for (const run of runs()) {
    if (run.label in out) throw new Error(`duplicate run ${run.label}`);
    holders = run.holders;
    try {
      out[run.label] = await run.go();
    } catch (error) {
      out[run.label] = { blocks: [], toasts: [], error: `harness: ${error}` };
    } finally {
      clearClipboardPayload();
      resetStore();
      setGraphMeta(null);
      setGraphTransitioning(false);
      setGraphEpoch(0);
      setToasts([]);
    }
  }
  return out;
}

// ---- The test ----
// Paste compares against develop's recorded outcomes with pinned model changes. The fixture is recorded by
// `clipboard.pasteDevelop.generate.mjs`, which runs this same file in a develop checkout with $PASTE_OUTCOMES_OUT
// set: there it records instead of comparing.
const RECORD = process.env.PASTE_OUTCOMES_OUT;

beforeAll(async () => {
  await initParser();
});
beforeEach(mockHolderLookup);
afterEach(() => vi.restoreAllMocks());

it.runIf(RECORD)("records paste's outcomes", async () => {
  const outcomes = await pasteOutcomes();
  const lines = Object.values(outcomes).map(encodeOutcome);
  writeFileSync(RECORD!, JSON.stringify({ labels: labelDigest(Object.keys(outcomes)), outcomes: lines }));
}, 1_200_000);

it.skipIf(RECORD)("paste matches the recorded outcomes with case-sensitive fold values", async () => {
  const fixture = JSON.parse(readFileSync("src/fixtures/paste-develop-outcomes.json", "utf8")) as { develop: string; labels: string; outcomes: unknown[] };
  const outcomes = await pasteOutcomes();
  const labels = Object.keys(outcomes);
  expect(labelDigest(labels), "the fixture was recorded for another family: regenerate it").toBe(fixture.labels);
  expect(labels.length).toBe(fixture.outcomes.length);
  expect(labels.length).toBeGreaterThan(2000);
  const edge = edgeLabels();
  const byLabel = new Map(runs().map((run) => [run.label, run]));
  const differing: { label: string; develop: Outcome; here: Outcome }[] = [];
  let caseSensitiveFolds = 0;
  const differences = labels.flatMap((label, i) => {
    const here = decodeOutcome(encodeOutcome(outcomes[label]));
    const develop = decodeOutcome(JSON.stringify(fixture.outcomes[i]));
    if (/^(md|org) fold "TRUE" \| (copy|cut) /.test(label)) {
      expect(develop.blocks).toHaveLength(1);
      expect(develop.blocks[0][3]).toBe(true);
      develop.blocks[0][3] = false;
      caseSensitiveFolds += 1;
    }
    const got = JSON.stringify(here), want = JSON.stringify(develop);
    if (got === want) return [];
    differing.push({ label, develop, here });
    return [`${label}\n  develop ${want}\n  here    ${got}`];
  });
  expect(caseSensitiveFolds).toBe(14);
  // The whole list, for a diagnosis (the message shows the first 40).
  if (process.env.PASTE_DIFFERENCES_OUT) writeFileSync(process.env.PASTE_DIFFERENCES_OUT, differences.join("\n"));
  const plain = differences.filter((_, i) => !edge.has(differing[i].label));
  expect(plain.length, `${plain.length} of ${labels.length - edge.size} runs without a control or invisible character differ from develop ${fixture.develop}:\n${plain.slice(0, 40).join("\n")}`).toBe(0);
  // Runs whose input holds a control or invisible character differ where the parser (Logseq's reading) reads a row
  // or a value develop's line reader did not. Each such run is pinned by its class (`differenceClass`) and by its
  // outcome here; a run of neither class, a changed outcome or a pinned run that no longer differs fails.
  const classes = differing.map((d) => ({ ...d, class: differenceClass(byLabel.get(d.label)!, d.develop, d.here) }));
  // $PASTE_EXCEPTIONS_OUT writes the runs that differ, their class and outcome here, for review before they replace
  // the pinned file (after a change of the family or of develop's fixture).
  if (process.env.PASTE_EXCEPTIONS_OUT) {
    const lines = classes.map((d) => `${JSON.stringify(d.label)}: {"class": ${JSON.stringify(d.class)}, "outcome": ${encodeOutcome(d.here)}}`);
    writeFileSync(process.env.PASTE_EXCEPTIONS_OUT, `{"develop": ${JSON.stringify(fixture.develop)}, "exceptions": {\n${lines.join(",\n")}\n}}\n`);
  }
  const pinned = JSON.parse(readFileSync("src/fixtures/paste-develop-exceptions.json", "utf8")) as
    { exceptions: Record<string, { class: "a" | "b"; outcome: unknown }> };
  const problems = classes.flatMap((d) => {
    const pin = pinned.exceptions[d.label];
    if (d.class === null) return [`neither class: ${d.label}\n  develop ${JSON.stringify(d.develop)}\n  here    ${JSON.stringify(d.here)}`];
    if (!pin) return [`not pinned: ${d.label} (class ${d.class})`];
    if (pin.class !== d.class) return [`class ${d.class}, pinned ${pin.class}: ${d.label}`];
    const outcome = JSON.stringify(decodeOutcome(JSON.stringify(pin.outcome)));
    return outcome === JSON.stringify(d.here) ? [] : [`outcome changed: ${d.label}\n  pinned ${outcome}\n  here   ${JSON.stringify(d.here)}`];
  });
  const still = new Set(differing.map((d) => d.label));
  problems.push(...Object.keys(pinned.exceptions).filter((label) => !still.has(label)).map((label) => `pinned, now develop's: ${label}`));
  expect(problems.slice(0, 40)).toEqual([]);
}, 600_000);
