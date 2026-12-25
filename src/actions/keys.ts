/** Which command a key names: the chord a key event normalizes to and the merged binding table (defaults plus
 * config overrides) it is matched against. The window's global dispatcher (src/actions/keybindings.ts) and the editors'
 * key handlers resolve keys through this one table, so every listed command is remappable from config.edn. The
 * dispatcher's ladder (which handler a key goes to) is src/actions/dispatch.ts. */
import { shortcutKey } from "../base/shortcutKey";
import { bindingAlternatives } from "./shortcutBindings";
import type { ShortcutBinding } from "../interface/ipc.gen";
import { browserPlatform } from "../interface";
import { isElementNode } from "../windowRealm";

export function textFieldOf(target: EventTarget | null): Element | null {
  if (!isElementNode(target)) return null;
  return target.closest("textarea, input, select") ?? target.closest('[contenteditable]:not([contenteditable="false"])');
}

const CARET_INPUT_TYPES = new Set(["text", "search", "url", "tel", "email", "password", "number"]);

export function hasTextCaret(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el?.tagName) return false;
  if (el.tagName === "TEXTAREA") return true;
  if (el.tagName === "INPUT") return CARET_INPUT_TYPES.has((el as HTMLInputElement).type);
  return el.isContentEditable ?? (el.closest?.("[contenteditable]")?.getAttribute("contenteditable") ?? "false") !== "false";
}

export const isMac = typeof navigator !== "undefined" && browserPlatform("", navigator.platform).macKeyboard;

export interface Chord {
  mod: boolean;
  // Physical Control is distinct from portable `mod` on macOS. Elsewhere the
  // same key remains `mod`, preserving existing cross-platform bindings (GH #378).
  ctrl: boolean;
  shift: boolean;
  alt: boolean;
  // The Super/Win key on Linux/Windows (distinct from `mod`); on macOS Cmd is
  // already `mod`, so `meta` is only meaningful off-Mac.
  meta: boolean;
  key: string; // lowercase, normalized
}

function normKey(k: string): string {
  switch (k) {
    case "arrowup": return "up";
    case "arrowdown": return "down";
    case "arrowleft": return "left";
    case "arrowright": return "right";
    case "escape": return "esc";
    case " ":
    case "spacebar": return "space";
    default: return k;
  }
}

// A bare modifier-key press (so chord recording / sequence matching keeps
// waiting for the real key). Covers Super/Windows — WebKitGTK reports its
// `key` as "Super"/"OS", not "Meta" — plus the standard names; also matches by
// `code` as a fallback.
const MODIFIER_KEYS = new Set([
  "control", "shift", "alt", "meta", "super", "hyper", "os", "altgraph", "capslock",
]);
export function isModifierKey(e: KeyboardEvent): boolean {
  if (MODIFIER_KEYS.has(e.key.toLowerCase())) return true;
  return /^(Control|Shift|Alt|Meta|OS|Super|Hyper)(Left|Right)?$/.test(e.code);
}

function parseChord(s: string): Chord {
  const parts = s.toLowerCase().split("+");
  const chord: Chord = { mod: false, ctrl: false, shift: false, alt: false, meta: false, key: "" };
  for (const p of parts) {
    if (p === "mod" || p === "cmd") chord.mod = true;
    else if (p === "ctrl") {
      if (isMac) chord.ctrl = true;
      else chord.mod = true;
    }
    else if (p === "meta" || p === "super" || p === "win") chord.meta = true;
    else if (p === "shift") chord.shift = true;
    else if (p === "alt" || p === "option") chord.alt = true;
    else chord.key = normKey(p);
  }
  return chord;
}

function parseBinding(b: string): Chord[] {
  return b.trim().split(/\s+/).map(parseChord);
}

// Is this the Super/Windows key itself? (its own keydown/keyup, used to track
// held state — WebKitGTK/Wayland doesn't reliably set e.metaKey for it.)
function isSuperKey(e: KeyboardEvent): boolean {
  const k = e.key.toLowerCase();
  return k === "super" || k === "os" || k === "meta" || /^(Meta|OS|Super)(Left|Right)?$/.test(e.code);
}
// Whether the Super key is currently held. Maintained from keydown/keyup because
// e.metaKey is unreliable on this platform; reset on blur so a missed keyup
// (e.g. the WM grabbed the combo) doesn't leave it stuck.
let superDown = false;
export function trackSuperKey(e: KeyboardEvent): void {
  if (isSuperKey(e)) superDown = e.type === "keydown";
}
export function releaseSuperKey(): void {
  superDown = false;
}

export function eventToChord(e: KeyboardEvent): Chord {
  // WebKitGTK reports Shift+Tab with e.key != "Tab"; e.code is reliable.
  let key = e.code === "Tab" ? "tab" : shortcutKey(e);
  // Real WebKitGTK reports Shift+/ as key "?"; Playwright/Chromium's synthetic
  // Shift+/ reports key "/". Normalize both to the binding string we expose.
  if (e.shiftKey && e.code === "Slash" && key === "/") key = "?";
  key = normKey(key);
  return {
    mod: isMac ? e.metaKey : e.ctrlKey,
    ctrl: isMac && e.ctrlKey,
    shift: e.shiftKey,
    alt: e.altKey,
    // Super/Win on non-Mac (on Mac, metaKey is already `mod`). Fall back to the
    // tracked held state when the event's own metaKey flag is missing.
    meta: !isMac && (e.metaKey || superDown),
    key,
  };
}

/** WebKitGTK can report Shift+Tab with a non-Tab key, but preserves its code. */
export function isTabLikeEvent(e: KeyboardEvent, chord = eventToChord(e)): boolean {
  return e.code === "Tab" || chord.key === "tab";
}

/** Bare Tab permits Shift but declines every platform modifier.
 *
 * Raw Control is deliberate: on macOS eventToChord maps `mod` from Meta, so
 * Ctrl+Tab must not normalize into a plain editor Tab. */
export function isPermittedTabGesture(e: KeyboardEvent, chord = eventToChord(e)): boolean {
  return isTabLikeEvent(e, chord) && !e.ctrlKey && !chord.mod && !chord.alt && !chord.meta;
}

const chordEq = (a: Chord, b: Chord) =>
  a.key === b.key && a.mod === b.mod && a.ctrl === b.ctrl && a.shift === b.shift && a.alt === b.alt && a.meta === b.meta;

export type KeyContext = "editor" | "selection" | "window";
/** A command's claim on one chord sequence. rank 0 saved, 1 default, 2 alias. */
export interface Claim { id: string; scope: string; select?: boolean; overBoxes?: boolean; run?: () => void; hidden?: () => boolean; chords: Chord[]; rank: number }
let byKey = new Map<string, Claim[]>();
export let hasTypingHistory = false;

export const typingChord = (c: Chord) => !c.mod && !c.ctrl && !c.alt;
export const HISTORY_COMMANDS = new Set(["go/backward", "go/forward"]);
const live = (c: Claim, ctx: KeyContext) => (ctx === "selection" && c.select ? true
  : c.scope === "editor" || c.select ? ctx === "editor" && c.scope === "editor"
  : !!c.run && (ctx !== "editor" || c.chords.every((k) => !typingChord(k)) || (c.chords.length === 1 && HISTORY_COMMANDS.has(c.id))))
  && !c.hidden?.();
function matchAt(hay: readonly Chord[], needle: readonly Chord[], off: number): boolean {
  for (let i = 0; i < needle.length; i++) if (!chordEq(needle[i], hay[off + i])) return false;
  return true;
}

/** Compare every alternative using the dispatcher's platform/key normalization.
 * A sequence prefix conflicts too: its shorter command would consume the key. */
export function shortcutBindingsConflict(a: ShortcutBinding, b: ShortcutBinding): boolean {
  return bindingAlternatives(a).some((left) => bindingAlternatives(b).some((right) => {
    const x = parseBinding(left), y = parseBinding(right);
    return x.slice(0, Math.min(x.length, y.length)).every((chord, i) => chordEq(chord, y[i]));
  }));
}

/** One pass over the ranked table (saved > default > alias), testing chords before live/hidden.
 *  A claim never cuts short a better-ranked longer sequence it begins ("prefix"). */
export function commandAt(ctx: KeyContext, seq: readonly Chord[]): Claim | "prefix" | null {
  const n = seq.length, list = byKey.get(seq[n - 1].key);
  if (!list) return null;
  let prefixRank = Infinity;
  for (let i = 0; i < list.length; i++) {
    const c = list[i], m = c.chords.length;
    if (m <= n && matchAt(seq, c.chords, n - m) && live(c, ctx)) return prefixRank < c.rank ? "prefix" : c;
    if (prefixRank === Infinity && m > n && matchAt(c.chords, seq, 0) && live(c, ctx)) prefixRank = c.rank;
  }
  return prefixRank < Infinity ? "prefix" : null;
}

const singleChord: [Chord] = [{ mod: false, ctrl: false, shift: false, alt: false, meta: false, key: "" }];
const singleFor = (e: KeyboardEvent) => (singleChord[0] = eventToChord(e), singleChord);
export const commandFor = (e: KeyboardEvent, ctx: KeyContext): string | null => {
  const hit = commandAt(ctx, singleFor(e));
  return typeof hit === "object" && hit ? hit.id : null;
};
export const editorCommandFor = (e: KeyboardEvent): string | null => {
  const hit = commandAt("editor", singleFor(e));
  return typeof hit === "object" && hit?.scope === "editor" ? hit.id : null;
};


/** Turn a keyboard event into a binding string like "mod+shift+down". Returns
 *  null for a bare modifier press (keep waiting). */
export function eventToBindingString(e: KeyboardEvent): string | null {
  if (isModifierKey(e)) return null;
  const c = eventToChord(e);
  if (!c.key) return null;
  const parts: string[] = [];
  if (c.ctrl) parts.push("ctrl");
  if (c.mod) parts.push("mod");
  if (c.meta) parts.push("super"); // the Super/Windows key (clearer than "meta")
  if (c.alt) parts.push("alt");
  if (c.shift) parts.push("shift");
  parts.push(c.key);
  return parts.join("+");
}

/** The webview's own reload chords: Ctrl/Cmd+R, Ctrl/Cmd+Shift+R and F5 (any
 *  modifier but Alt). WebView2 on Windows reloads the whole app on them, so a stray
 *  press while using other hotkeys discarded the UI state (GH #797). Tine consumes
 *  them in the Tauri app and offers the explicit `ui/reload-window` command. */
export function isWebviewReloadChord(e: KeyboardEvent): boolean {
  if (e.altKey) return false;
  if (e.key === "F5" || e.code === "F5") return true;
  return (e.ctrlKey || e.metaKey) && (e.code === "KeyR" || e.key.toLowerCase() === "r");
}

/** Replaces the module-private binding table with `all`'s claims, ranked saved (0) > default (1) > alias (2).
 *  Overrides drop a command's alias. */
export function installBindings<C extends Omit<Claim, "chords" | "rank"> & { binding: string; alias?: string }>(
  all: C[], overrides: Record<string, ShortcutBinding>): void {
  const claims = all.flatMap((c) => [
    ...bindingAlternatives(overrides[c.id] ?? c.binding).map((b) => ({ ...c, chords: parseBinding(b), rank: c.id in overrides ? 0 : 1 })),
    ...(c.alias && !(c.id in overrides) ? [{ ...c, chords: parseBinding(c.alias), rank: 2 }] : []),
  ]).sort((a, b) => a.rank - b.rank);
  byKey = new Map();
  for (const c of claims) for (const k of new Set(c.chords.map((ch) => ch.key))) { const l = byKey.get(k); l ? l.push(c) : byKey.set(k, [c]); }
  hasTypingHistory = claims.some((c) => HISTORY_COMMANDS.has(c.id) && c.chords.length === 1 && typingChord(c.chords[0]));
}

// When true, the global dispatcher runs no command — used while the Settings
// modal is recording a new binding so chords like "mod+k" get captured instead
// of firing their command. Escape still closes the top overlay, a blank-space
// selection is still cleared, and the Super key is still tracked.
let suspended = false;
export function setKeybindingsSuspended(b: boolean) {
  suspended = b;
}
export function isKeybindingsSuspended(): boolean {
  return suspended;
}
