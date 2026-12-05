// Conceptual model conformance, step 2 (journal dates and what a link opens):
// the frontend's REAL link decision, run against the conceptual model.
//
// The Rust harness (`crates/tine-store/src/cm_conformance_tests.rs`) writes one
// case per fixture graph to `crates/tine-store/tests/fixtures/cm-conformance/
// frontend/` (and fails when a committed case is stale): the store's
// `page_inventory` entries in their wire shape, the title format GraphMeta hands
// the frontend, and per spelling the model's answer. This test installs that
// inventory in `pageIndex.ts` and the real claim publication in `nameIndex.ts`.
// PageRef's target carries the exact file or proposal to navigation.
//
// Differences are compared with the `frontend` part of
// `expected-differences.json`; `CM_REFRESH=1` rewrites that part.
// Harness gap closed: H3 (the TS click path was emulated in Rust).
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PageInventoryEntry, PageKind } from "./types";

const backendMock = vi.hoisted(() => ({ pageInventory: vi.fn(), nameSnapshot: vi.fn(), graphBindingGeneration: vi.fn(() => 1) }));
vi.mock("./backend", () => ({ backend: () => backendMock }));

type Page = [string, string];
interface Case {
  journalTitleFormat: string | null;
  journalFileFormat: string | null;
  conflicts: string[];
  inventory: PageInventoryEntry[];
  spellings: Record<string, { day: [number, number, number] | null; model: Page; backend: Page }>;
  open: Record<string, Record<PageKind, Page>>;
  /** Per routable name and kind, the file `Store::page_named` opens (CM step 2,
   *  batch 2: which file owns a name, census Q4 / AL2). */
  owner: Record<string, Record<PageKind, string | null>>;
}

const FIXTURES = path.resolve(__dirname, "../crates/tine-store/tests/fixtures/cm-conformance");
const EXPECTED = path.join(FIXTURES, "expected-differences.json");

function cases(): [string, Case][] {
  const dir = path.join(FIXTURES, "frontend");
  return readdirSync(dir)
    .filter((f) => f.endsWith(".json"))
    .sort()
    .map((f) => [f.slice(0, -".json".length), JSON.parse(readFileSync(path.join(dir, f), "utf8")) as Case]);
}

const show = (p: Page | undefined) => (p ? `("${p[0]}", "${p[1]}")` : "nothing");
const sameDay = (d: Date | null, want: [number, number, number] | null) =>
  d === null ? want === null : want !== null && d.getFullYear() === want[0] && d.getMonth() + 1 === want[1] && d.getDate() === want[2];
const showDay = (d: Date | null) =>
  d ? `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}` : "none";
const showWant = (w: [number, number, number] | null) =>
  w ? `${w[0]}-${String(w[1]).padStart(2, "0")}-${String(w[2]).padStart(2, "0")}` : "none";

/** Sorted keys, so the file matches what serde_json (BTreeMap) writes. */
function sorted(v: unknown): unknown {
  if (Array.isArray(v)) return v.map(sorted);
  if (v && typeof v === "object") {
    return Object.fromEntries(Object.keys(v).sort().map((k) => [k, sorted((v as Record<string, unknown>)[k])]));
  }
  return v;
}

async function runCase(name: string, c: Case): Promise<string[]> {
  backendMock.pageInventory.mockReset().mockResolvedValue({ rev: "1", entries: c.inventory });
  await (await import("./render/parse")).initParser();
  const journal = await import("./journal");
  // graph.ts: setJournalFormats(meta.journal_page_title_format, meta.journal_file_name_format).
  journal.setJournalFormats(c.journalTitleFormat, c.journalFileFormat);
  const index = await import("./pageIndex");
  const { testPublishedBackend } = await import("./publishedBackend.methods.test.support");
  const names = await import("./nameIndex");
  const { installNameIndex, resolveName } = names;
  const targets = await import("./routeTypes");
  const { invalidateBinding } = await import("./binding");
  const { setGraphMeta } = await import("./graphSession");
  const { pageIdentityKey } = await import("./pageIdentity");
  const { files, config, favoritesPage } = JSON.parse(readFileSync(path.join(FIXTURES, `${name}.json`), "utf8"));
  const settings = [
    ...(config?.edn ?? []),
    ...(c.journalTitleFormat ? [`:journal/page-title-format ${JSON.stringify(c.journalTitleFormat)}`] : []),
    ...(c.journalFileFormat ? [`:journal/file-name-format ${JSON.stringify(c.journalFileFormat)}`] : []),
    ...(config?.fileNameFormat ? [`:file/name-format :${config.fileNameFormat}`] : []),
    ...(favoritesPage ? [`:tine/favorites-page ${JSON.stringify(favoritesPage)}`] : []),
  ];
  const api = testPublishedBackend({ ...files, "logseq/config.edn": `{${settings.join(" ")}}` });
  const loaded = await api.loadGraph("");
  if (loaded.kind !== "loaded") throw new Error("Conformance fixture did not open");
  invalidateBinding();
  backendMock.nameSnapshot.mockImplementation(() => api.nameSnapshot!());
  setGraphMeta(loaded.meta);
  installNameIndex();
  // Each graph gets fresh inventory state without reinitializing the module tree.
  index.resetPageIndex();
  index.installPageIndex();
  await index.refreshPageIndex();
  await vi.waitFor(() => expect(index.allPages()).toBeDefined());
  await vi.waitFor(() => expect(resolveName("Oracle absent").kind).toBe("absent"));
  const diffs: string[] = [];
  const conflicts = new Set(c.conflicts);
  for (const [s, want] of Object.entries(c.spellings)) {
    // The frontend's "is this a journal date, which day" (journal.ts, the
    // Rust answerer through wasm) against the native parse list.
    const day = journal.parseJournalTitle(s);
    if (!sameDay(day, want.day)) {
      diffs.push(`frontend date [[${s}]]: native ${showWant(want.day)}, frontend ${showDay(day)}`);
    }
    if (conflicts.has(want.model[1])) continue;
    const route = targets.namedTarget(s);
    const kind = route.pageKind;
    const routed = route.name;
    const file = route.path ? await api.getPageByPath(route.path) : null;
    if (route.path && !file) {
      diffs.push(`harness: frontend routes [[${s}]] to (${kind}, ${routed}), which the case has no answer for`);
      continue;
    }
    const ordinal = file?.day ?? route[targets.openingAnswer]?.day;
    const digits = ordinal == null ? null : String(ordinal).padStart(8, "0");
    const opened: Page = digits
      ? ["journal", `Day ${digits.slice(0, 4)}-${digits.slice(4, 6)}-${digits.slice(6)}`]
      : [kind, pageIdentityKey(file?.name ?? routed)];
    if (opened[0] !== want.model[0] || opened[1] !== want.model[1]) {
      const agrees = opened[0] === want.backend[0] && opened[1] === want.backend[1];
      diffs.push(
        `frontend navigate [[${s}]]: model ${show(want.model)}, frontend ${show(opened)} via (${kind}, ${routed}); ` +
          `backend ${agrees ? "agrees with the frontend" : show(want.backend)}`,
      );
    } else if (opened[0] !== want.backend[0] || opened[1] !== want.backend[1]) {
      diffs.push(`frontend navigate [[${s}]]: frontend agrees with the model ${show(want.model)}, backend ${show(want.backend)}`);
    }
  }
  // Census Q4 / AL2 (batch 2): which file owns a name. The backend's answer is
  // `Store::page_named` (`owner`); the frontend must arrive at the same file.
  // Every frontend owner pick goes through `ownerPath` (pageIndex.ts; the
  // guard forbids indexing `owners` elsewhere): router.ts, deepLinkNavigation.ts,
  // document/model.ts, document/host/wiring.ts, QuickSwitcher.tsx. Run for real:
  // `ownerPath` on the inventory's `ResolvedPage`, `navigationName` and
  // `formatForPage`.
  const model = await import("./document/model");
  for (const [name, at] of Object.entries(c.owner)) {
    for (const kind of ["page", "journal"] as const) {
      const want = at[kind];
      const target = index.resolvedTarget(name, kind);
      if (!target || target.kind === "absent") continue;
      const first = index.ownerPath(target);
      if (first !== want) {
        diffs.push(`frontend owner ownerPath ${kind} [[${name}]]: backend opens ${want}, ownerPath gives ${first}`);
      }
    }
    const want = at.page;
    if (!want || index.resolvedTarget(name, "page")?.kind === "absent") continue;
    const named = targets.namedTarget(name);
    const file = await api.getPageByPath(want);
    if (named.path !== want || named.name !== file?.name) {
      diffs.push(`frontend owner namedTarget [[${name}]]: backend opens ${want} (${file?.name}), frontend opens ${named.path} (${named.name})`);
    }
    const format = model.formatForPage(name);
    const wantFormat = want.endsWith(".org") ? "org" : "md";
    if (format !== wantFormat) {
      diffs.push(`frontend owner formatForPage [[${name}]]: backend opens ${want} (${wantFormat}), frontend ${format}`);
    }
  }
  return diffs.sort();
}

beforeEach(() => {
  vi.resetModules();
  backendMock.graphBindingGeneration.mockReset().mockReturnValue(1);
});

describe("conceptual model conformance: the frontend's link decision", () => {
  it("differs from the model exactly as expected-differences.json records", async () => {
    const now: Record<string, string[]> = {};
    for (const [name, c] of cases()) {
      const diffs = await runCase(name, c);
      if (diffs.length) now[name] = diffs;
    }
    const file = JSON.parse(readFileSync(EXPECTED, "utf8")) as Record<string, unknown>;
    if (process.env.CM_REFRESH) {
      file.frontend = { fixtures: now };
      writeFileSync(EXPECTED, JSON.stringify(sorted(file), null, 2) + "\n");
      return;
    }
    const was = ((file.frontend as { fixtures?: Record<string, string[]> } | undefined)?.fixtures) ?? {};
    expect(
      now,
      "the frontend's differences changed; if intended, refresh with CM_REFRESH=1 npx vitest run src/cmConformanceNavigate.test.ts",
    ).toEqual(was);
    expect(Object.values(now).flat().filter((d) => d.startsWith("harness:"))).toEqual([]);
  }, 60_000);
});
