// The door over generated inputs: what every stored string reads as, what every write stores, and what a refused
// or missing storage does. The keys are the stored data's compatibility surface, so they are spelled here.
import { createEffect, createRoot } from "solid-js";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { filePref, pref, prefChoices, setPref, updatePref } from ".";
import { setToasts, toasts } from "../toasts";

type Spec =
  | { kind: "bool"; key: string; def: boolean }
  | { kind: "text"; key: string; def: string | null }
  | { kind: "choice"; key: string; choices: string[] }
  | { kind: "num"; key: string; def: number; coerce: (n: number) => number; bounds: [number, number]; reads?: [number, number] }
  | { kind: "json"; key: string; shape: "object" | "array" };
const clamp = (lo: number, hi: number, n: number) => Math.min(hi, Math.max(lo, n));
const bool = (key: string, def: boolean): Spec => ({ kind: "bool", key, def });
const json = (key: string, shape: "object" | "array"): Spec => ({ kind: "json", key, shape });
const days = (key: string, lo: number, def: number, fallback: number): Spec =>
  ({ kind: "num", key, def, bounds: [lo, 3650], coerce: (n) => clamp(lo, 3650, Math.floor(n) || fallback) });
const width = (key: string, def: number, lo: number, hi: number): Spec => ({ kind: "num", key, def, bounds: [lo, hi], reads: [lo, hi], coerce: (n) => n });

// Entry name → [spec, sub-key]; the families take a settings tab and a graph root.
const GRAPH = { session_id: "graph" };
const SPECS: Record<string, [Spec, ...unknown[]]> = {
  accent: [{ kind: "text", key: "logseq-claude.accent", def: null }],
  wide: [bool("logseq-claude.wide", false)],
  documentMode: [bool("logseq-claude.doc-mode", false)],
  typography: [{ kind: "choice", key: "logseq-claude.typography", choices: ["render", "off", "type"] }],
  autoPairing: [bool("logseq-claude.autopair", true)],
  dim: [bool("logseq-claude.dim", false)],
  dimInFocus: [bool("logseq-claude.dimInFocus", true)],
  carryKeepsContext: [bool("logseq-claude.carryKeepsContext", true)],
  carryHeader: [bool("logseq-claude.carryHeader", false)],
  showCarryButtons: [bool("logseq-claude.showCarryButtons", true)],
  carryDays: [days("logseq-claude.carryDays", 1, 7, 7)],
  agendaDaysBack: [days("logseq-claude.agendaDaysBack", 0, 7, 0)],
  agendaDaysAhead: [days("logseq-claude.agendaDaysAhead", 0, 7, 0)],
  leftSidebarOpen: [bool("logseq-claude.sidebarOpen", true)],
  legacyRecent: [json("logseq-claude.recent", "array")],
  shortcuts: [json("logseq-claude.shortcuts", "object")],
  rightSidebarItems: [json("logseq-claude.rightSidebarItems", "array")],
  rightSidebarOpen: [bool("logseq-claude.rightSidebarOpen", false)],
  theme: [{ kind: "choice", key: "logseq-claude.theme", choices: ["light", "dark", "system"] }],
  zoom: [{ kind: "num", key: "logseq-claude.zoom", def: 1, bounds: [0.5, 3], coerce: (n) => clamp(0.5, 3, Math.round(n * 100) / 100) }],
  sidebarWidth: [width("logseq-claude.sidebarWidth", 246, 180, 600)],
  rightSidebarWidth: [width("logseq-claude.rightSidebarWidth", 360, 220, 4096)],
  commentMarginHidden: [bool("logseq-claude.comment-margin-hidden", false)],
  commentsInPopup: [bool("logseq-claude.comments-in-popup", false)],
  authorMarksHidden: [bool("logseq-claude.author-marks-hidden", false)],
  graphPath: [{ kind: "text", key: "tine.graphPath", def: "" }],
  pdfTheme: [{ kind: "choice", key: "ls-pdf-viewer-theme", choices: ["light", "warm", "dark"] }],
  exportOptions: [json("tine.exportOptions", "object")],
  pdfExportOptions: [json("tine.pdfExportOpts", "object")],
  settingsAdvanced: [bool("tine.settings.advanced.general", false), "general"],
  launcherRanking: [json("tine.launcher-ranking.v2.graph", "object"), GRAPH],
};

const defaultOf = (s: Spec): unknown =>
  s.kind === "choice" ? s.choices[0] : s.kind === "json" ? (s.shape === "array" ? [] : {}) : s.def;
/** What a stored string reads as: a fixed point of the entry's coerce, else the default. */
function expectedRead(s: Spec, raw: string | null): unknown {
  if (raw === null) return defaultOf(s);
  switch (s.kind) {
    case "bool": return raw === "1" ? true : raw === "0" ? false : s.def;
    case "text": return raw;
    case "choice": return s.choices.includes(raw) ? raw : s.choices[0];
    case "num": {
      const x = raw.trim() === "" ? NaN : Number(raw);
      return Number.isFinite(x) && s.coerce(x) === x && (!s.reads || (x >= s.reads[0] && x <= s.reads[1])) ? x : s.def;
    }
    case "json": {
      let v: unknown;
      try { v = JSON.parse(raw); } catch { return defaultOf(s); }
      return v !== null && typeof v === "object" && Array.isArray(v) === (s.shape === "array") ? v : defaultOf(s);
    }
  }
}
function expectedWrite(s: Spec, v: unknown): unknown {
  return s.kind === "num" ? (Number.isFinite(v as number) ? s.coerce(v as number) : s.def) : v;
}
const RAW = ["garbage", "", "true", "false", "0", "1", "-5", "2.5", "99999", "[]", "null", '"x"', "{", "TYPE", "DARK",
  "0.4", "3.01", "179", "219", "601", "4097", "Infinity", "1.5px", "1.234", "#ff0000", "/g", '{"a":"in"}', "[1]"];
function rawCases(s: Spec): string[] {
  if (s.kind === "choice") return [...RAW, ...s.choices];
  if (s.kind !== "num") return RAW;
  const [lo, hi] = s.bounds;
  return [...RAW, ...[lo - 1, lo, lo + 1, hi - 1, hi, hi + 1, s.def].map(String)];
}
function writeCases(s: Spec): unknown[] {
  switch (s.kind) {
    case "bool": return [true, false];
    case "text": return ["", "x", "#00f", ...(s.def === null ? [null] : [])];
    case "choice": return s.choices;
    case "num": {
      const [lo, hi] = s.bounds;
      return [lo - 1, lo, lo + 1, hi - 1, hi, hi + 1, s.def, 0, -5, 2.5, 1.234, 99999, NaN, Infinity, -Infinity];
    }
    case "json": return s.shape === "array" ? [[], [1], [{ kind: "page", name: "a" }]] : [{}, { a: 1 }, { version: 1, records: [] }];
  }
}

const store = new Map<string, string>();
const storage = {
  getItem: (k: string) => store.get(k) ?? null,
  setItem: (k: string, v: string) => void store.set(k, v),
  removeItem: (k: string) => void store.delete(k),
};
// The door's signature is typed per entry; this test drives every entry by name.
const door = { pref, setPref, updatePref } as unknown as {
  pref(name: string, ...sub: unknown[]): unknown;
  setPref(name: string, value: unknown, ...sub: unknown[]): unknown;
  updatePref(name: string, f: (v: unknown) => unknown, ...sub: unknown[]): void;
};
const toastTexts = () => toasts().map((t) => t.message);
const refuse = (method: keyof typeof storage) => vi.spyOn(storage, method).mockImplementation(() => { throw new Error("denied"); });

beforeEach(() => {
  store.clear();
  setToasts([]);
  vi.stubGlobal("localStorage", storage);
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

it("reads every raw value as the entry's fixed point or its default, and stores exactly what it returns", async () => {
  for (const [name, [spec, ...sub]] of Object.entries(SPECS)) {
    for (const raw of [null, ...rawCases(spec)]) {
      store.clear();
      if (raw !== null) store.set(spec.key, raw);
      expect(door.pref(name, ...sub), `${name} reading ${raw}`).toEqual(expectedRead(spec, raw));
    }
    for (const value of writeCases(spec)) {
      store.clear();
      const w = expectedWrite(spec, value);
      expect(door.setPref(name, value, ...sub), `${name} writing ${String(value)}`).toEqual(w);
      expect(door.pref(name, ...sub)).toEqual(spec.kind === "num" ? expectedRead(spec, String(w)) : w);
      expect(store.has(spec.key), `${name} stores ${String(value)}`).toBe(JSON.stringify(w) !== JSON.stringify(defaultOf(spec)));
    }
  }
  expect(prefChoices("pdfTheme")).toEqual(["light", "warm", "dark"]);
  await Promise.resolve();
  expect(toasts()).toEqual([]);
});

it("a refused write returns the value and toasts once; a refused read gives the default, toasts once and writes nothing", async () => {
  refuse("setItem");
  refuse("removeItem");
  for (const [name, [spec, ...sub]] of Object.entries(SPECS)) {
    for (const value of writeCases(spec)) expect(door.setPref(name, value, ...sub)).toEqual(expectedWrite(spec, value));
  }
  await Promise.resolve();
  expect(toastTexts()).toEqual(["Could not save display preference."]);
  vi.restoreAllMocks();

  setToasts([]);
  store.set("tine.exportOptions", '{"A":{"b":"in"}}');
  refuse("getItem");
  const setItem = vi.spyOn(storage, "setItem");
  const removeItem = vi.spyOn(storage, "removeItem");
  for (const [name, [spec, ...sub]] of Object.entries(SPECS)) {
    expect(door.pref(name, ...sub)).toEqual(defaultOf(spec));
    door.updatePref(name, () => expectedWrite(spec, writeCases(spec)[1]), ...sub);
  }
  expect(setItem).not.toHaveBeenCalled();
  expect(removeItem).not.toHaveBeenCalled();
  expect(store.get("tine.exportOptions")).toBe('{"A":{"b":"in"}}');
  await Promise.resolve();
  expect(toastTexts()).toEqual(["Could not load display preference."]);
});

it("updatePref replaces a malformed stored map with the updated one", () => {
  store.set("tine.exportOptions", "[1]");
  door.updatePref("exportOptions", (m) => ({ ...(m as object), q: true }));
  expect(store.get("tine.exportOptions")).toBe('{"q":true}');
});

it("with no storage at all, reads give the default and writes are dropped, silently", async () => {
  vi.stubGlobal("localStorage", undefined);
  for (const [name, [spec, ...sub]] of Object.entries(SPECS)) {
    expect(door.pref(name, ...sub)).toEqual(defaultOf(spec));
    expect(door.setPref(name, writeCases(spec)[1], ...sub)).toEqual(expectedWrite(spec, writeCases(spec)[1]));
  }
  await Promise.resolve();
  expect(toasts()).toEqual([]);
});

it("a refusal inside a tracking computation runs it once and toasts once per kind, after it", async () => {
  let attempts = 0; // storage recovers after three refusals, so a re-running computation stops
  const flaky = () => { if (++attempts <= 3) throw new Error("denied"); return null; };
  vi.spyOn(storage, "getItem").mockImplementation(flaky);
  vi.spyOn(storage, "setItem").mockImplementation(() => void flaky());
  let runs = 0;
  const dispose = createRoot((dispose) => { createEffect(() => { runs++; pref("refFilters", GRAPH); setPref("wide", true); }); return dispose; });
  await Promise.resolve();
  dispose();
  expect(runs).toBe(1);
  expect(toasts().map((t) => [t.message, t.count ?? 1])).toEqual([["Could not load display preference.", 1], ["Could not save display preference.", 1]]);
});

const FILTERS = "logseq-claude.refFilters", FOLDS = "logseq-claude.queryCollapsed";
it.each([["refFilters", FILTERS], ["queryCollapsed", FOLDS]] as const)("%s are the graph's own; a graph with none reads the one all graphs shared", (name, shared) => {
  const [a, b] = [{ session_id: "a" }, { session_id: "b" }];
  const today = '{"Page":{"Tag":"in"}}';
  store.set(shared, today);
  expect(pref(name, a)).toEqual({ Page: { Tag: "in" } });
  updatePref(name, (map) => ({ ...map, Page: { Tag: "out" } }), a);
  expect(pref(name, a)).toEqual({ Page: { Tag: "out" } });
  expect(pref(name, b)).toEqual({ Page: { Tag: "in" } });
  // A graph that cleared its last one does not get the shared one back.
  setPref(name, {}, a);
  expect(pref(name, a)).toEqual({});
  expect(store.get(shared)).toBe(today);
  // With no graph open there is nothing to read, and nothing is stored.
  const before = new Map(store);
  setPref(name, { x: 1 }, null);
  expect(pref(name, null)).toEqual({});
  expect(store).toEqual(before);
});

it("a graph's setting takes the graph, never a path, and a new one says whose it is", () => {
  // @ts-expect-error a path is no graph
  void (() => pref("refFilters", "/home/me/notes"));
  // @ts-expect-error it does not say which graph
  void (() => pref("queryCollapsed"));
  // @ts-expect-error a path is no graph
  void (() => filePref("cssDraft", "/home/me/notes"));
});
