// The window's device preferences kept in the webview's localStorage. Each entry states its key, its default and
// which values are valid, once; this file is the only code that reads or writes that storage. Owners keep the
// window's current value (their signals) and the side effects of a change.
import { msg, type Msg } from "../i18n";
import { pushToast } from "../toasts";

/** The graph a stored value belongs to: its `session_id` comes from Rust and stays when the folder moves, so graph
 * paths stay out of the keys, and a path is no graph here. */
type Graph = { readonly session_id: string } | null;
interface OfGraph { graph: (sessionId: string) => string; shared?: string }
/** A key says whose the value is: the device's (one, or one per sub-key), or one graph's. */
type Key = string | ((sub: string) => string) | OfGraph;
interface Entry<T, K extends Key = Key> {
  key: K;
  def: T;
  /** The value a stored string stands for, or undefined when it stands for none (the default is read). */
  decode(raw: string): T | undefined;
  encode(value: T): string;
  /** What a write stores; a stored value is valid exactly when it is a fixed point of this. */
  coerce(value: T): T;
  choices?: readonly T[];
}

function entry<T, K extends Key>(key: K, def: T, decode: (raw: string) => T | undefined,
  encode: (value: T) => string = String, coerce: (value: T) => T = (value) => value): Entry<T, K> {
  return { key, def, decode, encode, coerce };
}
const bool = <K extends Key>(key: K, def: boolean) =>
  entry(key, def, (raw) => (raw === "1" ? true : raw === "0" ? false : undefined), (value) => (value ? "1" : "0"));
const text = <K extends Key, T extends string | null>(key: K, def: T) => entry<string | T, K>(key, def, (raw) => raw);
function choice<K extends Key, const C extends readonly [string, ...string[]]>(key: K, choices: C) {
  const e = entry<C[number], K>(key, choices[0], (raw) => ((choices as readonly string[]).includes(raw) ? raw : undefined));
  return { ...e, choices };
}
/** A number read with `Number`; a non-finite write stores the default. */
const num = <K extends Key>(key: K, def: number, coerce: (n: number) => number) =>
  entry(key, def, (raw) => {
    const x = raw.trim() === "" ? NaN : Number(raw);
    return Number.isFinite(x) && coerce(x) === x ? x : undefined;
  }, String, (n) => (Number.isFinite(n) ? coerce(n) : def));
/** A stored width: a number in min..max reads as stored, anything else as the default; a write stores any finite
 * number (a non-finite one stores the default), so a width beyond the range is kept until the next start. */
const width = <K extends Key>(key: K, def: number, min: number, max: number) =>
  entry(key, def, (raw) => (raw.trim() !== "" && Number(raw) >= min && Number(raw) <= max ? Number(raw) : undefined),
    String, (n) => (Number.isFinite(n) ? n : def));
/** JSON whose top level is an object (not an array) or an array; owners check the rest. The default is frozen,
 * so an owner that edits a value it read must copy it first. */
function json<K extends Key, S extends "object" | "array">(key: K, shape: S) {
  type T = S extends "array" ? unknown[] : object;
  return entry<T, K>(key, Object.freeze(shape === "array" ? [] : {}) as T, (raw) => {
    const value: unknown = JSON.parse(raw);
    return value !== null && typeof value === "object" && Array.isArray(value) === (shape === "array") ? value as T : undefined;
  }, JSON.stringify);
}

const clamp = (lo: number, hi: number, n: number) => Math.min(hi, Math.max(lo, n));

/** One value per graph. `shared` was one for all graphs: a graph reads it until its first change makes its own. */
const ofGraph = (shared: string): OfGraph => ({ graph: (sessionId) => `${shared}.${sessionId}`, shared });

const PREFS = {
  accent: text("logseq-claude.accent", null),
  wide: bool("logseq-claude.wide", false),
  documentMode: bool("logseq-claude.doc-mode", false),
  typography: choice("logseq-claude.typography", ["render", "off", "type"]),
  autoPairing: bool("logseq-claude.autopair", true),
  dim: bool("logseq-claude.dim", false),
  dimInFocus: bool("logseq-claude.dimInFocus", true),
  carryKeepsContext: bool("logseq-claude.carryKeepsContext", true),
  carryHeader: bool("logseq-claude.carryHeader", false),
  showCarryButtons: bool("logseq-claude.showCarryButtons", true),
  carryDays: num("logseq-claude.carryDays", 7, (n) => clamp(1, 3650, Math.floor(n) || 7)),
  agendaDaysBack: num("logseq-claude.agendaDaysBack", 7, (n) => clamp(0, 3650, Math.floor(n) || 0)),
  agendaDaysAhead: num("logseq-claude.agendaDaysAhead", 7, (n) => clamp(0, 3650, Math.floor(n) || 0)),
  leftSidebarOpen: bool("logseq-claude.sidebarOpen", true),
  legacyRecent: json("logseq-claude.recent", "array"),
  shortcuts: json("logseq-claude.shortcuts", "object"),
  rightSidebarItems: json("logseq-claude.rightSidebarItems", "array"),
  rightSidebarOpen: bool("logseq-claude.rightSidebarOpen", false),
  theme: choice("logseq-claude.theme", ["light", "dark", "system"]),
  zoom: num("logseq-claude.zoom", 1, (n) => clamp(0.5, 3, Math.round(n * 100) / 100)),
  /** Any finite width; its bounds depend on the window, so the owner (sidebarSizing) applies them. */
  sidebarWidth: width("logseq-claude.sidebarWidth", 246, 180, 600),
  rightSidebarWidth: width("logseq-claude.rightSidebarWidth", 360, 220, 4096),
  commentMarginHidden: bool("logseq-claude.comment-margin-hidden", false),
  commentsInPopup: bool("logseq-claude.comments-in-popup", false),
  authorMarksHidden: bool("logseq-claude.author-marks-hidden", false),
  graphPath: text("tine.graphPath", ""),
  /** Roots of the graphs whose app-storage notice was answered (Android). */
  graphHomeTold: json("tine.graphHomeTold", "array"),
  pdfTheme: choice("ls-pdf-viewer-theme", ["light", "warm", "dark"]),
  refFilters: json(ofGraph("logseq-claude.refFilters"), "object"),
  queryCollapsed: json(ofGraph("logseq-claude.queryCollapsed"), "object"),
  exportOptions: json("tine.exportOptions", "object"),
  pdfExportOptions: json("tine.pdfExportOpts", "object"),
  /** Sub-key: the settings tab. */
  settingsAdvanced: bool((tab: string) => `tine.settings.advanced.${tab}`, false),
  /** v1, keyed by a 32-bit window hash, is not read: each graph's ranking starts over once. */
  launcherRanking: json({ graph: (sessionId) => `tine.launcher-ranking.v2.${sessionId}` } as OfGraph, "object"),
};

type PrefName = keyof typeof PREFS;
type PrefValue<N extends PrefName> = (typeof PREFS)[N] extends Entry<infer T, infer _K> ? T : never;
type SubKey<N extends PrefName> = (typeof PREFS)[N]["key"] extends string ? []
  : (typeof PREFS)[N]["key"] extends OfGraph ? [graph: Graph] : [sub: string];
type ChoiceName = { [N in PrefName]: (typeof PREFS)[N] extends { choices: readonly string[] } ? N : never }[PrefName];

/** Where the value is. `key` is undefined for a graph's value while no graph is open: it reads as the default and is
 * not stored. `shared` is what a graph without a value of its own reads. */
function lookup<N extends PrefName>(name: N, [sub]: readonly (string | Graph)[]): { e: Entry<PrefValue<N>>; key?: string; shared?: string } {
  const e = PREFS[name] as unknown as Entry<PrefValue<N>>;
  if (typeof e.key === "string") return { e, key: e.key };
  if (typeof e.key === "function") return { e, key: e.key(sub as string) };
  const id = (sub as Graph)?.session_id;
  return id ? { e, key: e.key.graph(id), shared: e.key.shared } : { e };
}

const pending = { load: false, save: false };
/** The door is non-reactive: a refusal is toasted in a microtask, once per kind, so the effect or memo that read
 * or wrote neither reads nor changes `toasts()` and is not re-run by it. */
function refused(kind: keyof typeof pending, text: Msg): void {
  if (pending[kind]) return;
  pending[kind] = true;
  queueMicrotask(() => { pending[kind] = false; pushToast(text, "error"); });
}
/** The stored string; null when missing or when there is no storage at all; undefined when storage refused. */
function stored(key?: string, shared?: string): string | null | undefined {
  try {
    if (key === undefined || typeof globalThis.localStorage === "undefined") return null;
    return globalThis.localStorage.getItem(key) ?? (shared === undefined ? null : globalThis.localStorage.getItem(shared));
  } catch {
    refused("load", msg("ui-ui-could-not-load-display-preference"));
    return undefined;
  }
}
function decoded<T>(e: Entry<T>, raw: string | null | undefined): T {
  if (raw == null) return e.def;
  try {
    return e.decode(raw) ?? e.def;
  } catch {
    return e.def; // malformed JSON
  }
}

/** The stored value of `name` (family entries take their sub-key, a settings tab; a graph's take the graph), or its
 * default when missing, unreadable or invalid. One storage read (two while a graph has none of its own) and one decode, O(stored length + sub-key length); never
 * graph work; never out of date against this webview's storage. A refused read toasts (deduplicated) and gives
 * the default. */
function pref<N extends PrefName>(name: N, ...sub: SubKey<N>): PrefValue<N> {
  const { e, key, shared } = lookup(name, sub);
  return decoded(e, stored(key, shared));
}

/** Store `coerce(value)` (removed when it equals the default, unless a shared value would then be read) and return it. A refused write toasts and returns
 * the same value: the caller applies what it gets back, saved or not. One storage write. */
function setPref<N extends PrefName>(name: N, value: PrefValue<N>, ...sub: SubKey<N>): PrefValue<N> {
  const { e, key, shared } = lookup(name, sub);
  const next = e.coerce(value);
  // A JSON value equals the default when its text does; it is encoded once.
  const text = typeof next === "object" && next !== null ? e.encode(next) : null;
  try {
    if (key === undefined || typeof globalThis.localStorage === "undefined") return next;
    if (shared === undefined && (text === null ? next === e.def : text === e.encode(e.def))) globalThis.localStorage.removeItem(key);
    else globalThis.localStorage.setItem(key, text ?? e.encode(next));
  } catch {
    refused("save", msg("ui-save-preference-failed"));
  }
  return next;
}

/** Read, transform, write: `setPref(name, f(pref(name)))`, except that a refused read toasts and writes nothing,
 * so a map is never overwritten from a default it did not read. For the stored maps updated one entry at a time. */
function updatePref<N extends PrefName>(name: N, f: (value: PrefValue<N>) => PrefValue<N>, ...sub: SubKey<N>): void {
  const { e, key, shared } = lookup(name, sub);
  const raw = stored(key, shared);
  if (raw !== undefined) setPref(name, f(decoded(e, raw)), ...sub);
}

/** The allowed values of a choice entry, default first. */
function prefChoices<N extends ChoiceName>(name: N): readonly PrefValue<N>[] {
  return lookup(name, []).e.choices!;
}

export { pref, setPref, updatePref, prefChoices };
export type { Graph, PrefValue };

// Settings-file metadata and reads use the caller's backend transport.
export { filePref, readFileBool, readFileString } from "./settingsFile";
