// The answer in force for a window (H2). Only the command list knows the defaults.
import type { Settings } from "../channel";
import type { Column } from "../surface";
import { type Added, type AnyCommand, type AnyName, isAdded } from "./commands";

export const isMac: boolean = /Mac|iPhone|iPad/.test(navigator.platform);
type Shortcuts = NonNullable<Settings["shortcuts"]>;
type Fault = "keys.invalid" | "keys.types" | "keys.fixed";
export interface Binding {
  readonly text: string;
  readonly command: AnyCommand;
  readonly fault?: Fault;
  lostTo?: Binding;
  readonly wins: Binding[];
}
interface Row {
  readonly own: boolean;
  readonly bindings: Binding[];
  /** Its entry in the file can't be read as keys, so it can't be written either. */
  readonly blocked: boolean;
}
class Step {
  readonly next = new Map<string, Step>();
  end?: Binding;
  /** First command that needs at least one more key here. */
  longer?: Binding;
}

/** What types a letter, by its name. */
export const isPlain = (name: string): boolean => /^(shift\+)?(.|space)$/u.test(name);
const fixed = new Set([
  "escape", "contextmenu", "shift+f10", "mod+v", "shift+insert",
  "up", "down", "left", "right", "shift+up", "shift+down", "shift+left", "shift+right",
  "mod+home", "mod+end", "mod+shift+home", "mod+shift+end",
]);
const modifiers = ["mod", isMac ? "ctrl" : "meta", "alt", "shift"];
/** By our names, what Logseq calls three keys: it understands nothing else there (its shortcut/utils.cljs, Closure's KeyNames). */
const LOGSEQS = new Map([["pageup", "pg-up"], ["pagedown", "pg-down"], ["-", "dash"]]);
const aliases = new Map([
  ...[...LOGSEQS].map(([ours, its]) => [its, ours] as const),
  ["open-square-bracket", "["], ["close-square-bracket", "]"], ["semicolon", ";"], ["equals", "="], ["single-quote", "'"], // it reads the signs too
  ["control", isMac ? "ctrl" : "mod"], [isMac ? "meta" : "ctrl", "mod"], ["cmd", isMac ? "mod" : "meta"], ["option", "alt"], ["return", "enter"], ["esc", "escape"], ["del", "delete"], ["plus", "shift+="],
]);
/** As it is written into the file, for Logseq too. */
export const written = (keys: string): string => keys.split(" ").map((one) => one.replace(/[^+]+$/, (key) => LOGSEQS.get(key) ?? key)).join(" ");

/** File spellings to the names glass hands us. Invalid keys must never accidentally become valid ones: "?" is "shift+/". */
function stroke(text: string): string | null {
  const parts = text.split("+").map((part) => aliases.get(part) ?? part);
  const key = parts.pop()!.replace(/^arrow(?=left$|right$|up$|down$)/, "");
  if (!/^([^\s!@#$%^&*()_+{}|:"<>?~]|shift\+=|f([1-9]|1\d|2[0-4])|tab|home|end|pageup|pagedown|left|right|up|down|space|enter|escape|insert|delete|backspace|contextmenu)$/u.test(key)) return null;
  const sorted = modifiers.filter((m) => parts.includes(m));
  return sorted.length === parts.length ? [...sorted, key].join("+") : null;
}

function named(text: string): string | null {
  const keys = text.trim().split(/\s+/).map(stroke);
  return keys.includes(null) ? null : keys.join(" ");
}

export class Keys {
  private readonly commands: ReadonlyMap<string, AnyCommand>;
  private readonly root = new Step();
  private readonly rows = new Map<AnyName, Row>();
  /** What in the file is not done as it says; `key`: only this one of its keys. */
  readonly problems: { command: AnyCommand; key?: string; why: "keys.duplicate" | Fault }[] = [];
  /** Plugins' commands that aren't there now, but have keys of his own: they stay theirs, and say so when they are pressed. */
  readonly gone: Added[] = [];
  /** Ids of Logseq or of its plugins that nobody here has. */
  readonly unknown: string[] = [];
  private readonly entries: Shortcuts;
  readonly unreadable: boolean;
  private waiting: Step | undefined;
  private target: Column | undefined;
  private writes = false;
  private before = "";

  constructor(commands: ReadonlyMap<string, AnyCommand>, entries: Shortcuts | null, before?: Keys) {
    this.commands = commands;
    this.unreadable = entries === null;
    this.entries = entries ?? [];
    const locked = new Set<string>();
    const times = new Map<string, number>();
    for (const [id] of this.entries) times.set(id, (times.get(id) ?? 0) + 1);
    const unsafe = new Set(this.entries.filter(([id, keys]) => !keys || times.get(id)! > 1).map(([id]) => id));
    const add = (command: AnyCommand, texts: readonly string[], own: boolean): void => {
      const row: Row = { own, bindings: [], blocked: this.unreadable || command.fixed === true || unsafe.has(command.name) };
      this.rows.set(command.name, row);
      for (const text of texts) {
        const name = named(text);
        const keys = name?.split(" ") ?? [];
        const fault = name === null ? "keys.invalid"
          : !command.fixed && keys.some((k) => locked.has(k) || fixed.has(k)) ? "keys.fixed"
          : isMac && keys.some((k) => /^alt\+(shift\+)?.$/u.test(k)) ? "keys.types" : null;
        if (fault) {
          this.problems.push({ command, key: text, why: fault });
          row.bindings.push({ text, command, fault, wins: [] });
          continue;
        }
        const binding: Binding = { text: name!, command, wins: [] };
        row.bindings.push(binding);
        this.claim(binding);
      }
    };
    for (const c of commands.values()) if (c.fixed) {
      add(c, c.keys, false);
      for (const k of c.keys) locked.add(k);
    }
    const seen = new Set<string>();
    for (const [id, keys] of this.entries) {
      const isAgain = seen.has(id);
      const c = commands.get(id) ?? (isAdded(id) ? this.asGone(id) : undefined);
      seen.add(id);
      if (!c) {
        if (!isAgain) this.unknown.push(id);
      } else if (c.fixed) {
        if (keys?.map(named).join() !== c.keys.join()) this.problems.push({ command: c, why: "keys.fixed" }); // many a Logseq file says "enter" for a new block
      } else if (isAgain || !keys) this.problems.push({ command: c, why: isAgain ? "keys.duplicate" : "keys.invalid" });
      else add(c, keys, true);
    }
    for (const c of commands.values()) if (!this.rows.has(c.name)) add(c, c.keys, false);
    if (before) this.goesOnFrom(before);
  }

  private asGone(name: Added["name"]): Added {
    const had = this.gone.find((c) => c.name === name);
    const c = had ?? { name, words: name.slice(name.indexOf(".") + 1), keys: [], act: { what: () => null } };
    if (!had) this.gone.push(c);
    return c;
  }

  /** Between two keys that belong together a plugin may come or go, or a setting change. */
  private goesOnFrom({ before, target, writes }: Keys): void {
    let at: Step | undefined = this.root;
    for (const key of before.split(" ")) at = at?.next.get(key);
    if (at && !at.end) [this.waiting, this.before] = [at, before];
    if (at || !before) [this.target, this.writes] = [target, writes];
  }

  private claim(binding: Binding): void {
    let at = this.root;
    for (const key of binding.text.split(" ")) {
      if (at.end) break;
      at.longer ??= binding;
      if (!at.next.has(key)) at.next.set(key, new Step());
      at = at.next.get(key)!;
    }
    const winner = at.end ?? at.longer;
    if (winner) {
      binding.lostTo = winner;
      winner.wins.push(binding);
    } else at.end = binding;
  }

  /** Same resolution for a proposed change, retaining the command's position in the file. */
  with(name: AnyName, keys: string[]): Keys {
    const entries = this.entries.slice();
    const i = entries.findIndex(([id]) => id === name);
    entries[i < 0 ? entries.length : i] = [name, keys];
    return new Keys(this.commands, entries);
  }

  row(name: AnyName): Row {
    return this.rows.get(name)!;
  }

  /** Those that do it now: none of what only a menu can give. */
  of(name: AnyName): readonly string[] {
    return (this.rows.get(name)?.bindings ?? []).filter((b) => !b.lostTo && !b.fault).map((b) => b.text);
  }

  label(name: AnyName): string | undefined {
    return this.of(name).map(readable).join(" · ") || undefined;
  }
  /** For a menu, which is not to be wide: one that does it. All are in the help and the settings. */
  short(name: AnyName): string | undefined {
    const [key] = this.of(name);
    return key === undefined ? undefined : readable(key);
  }

  /** A key used inside a field or a dialog, without starting a sequence behind it. */
  single(name: string): AnyCommand | undefined {
    return this.root.next.get(name)?.end?.command;
  }

  get first(): string {
    return this.before;
  }

  anew(): void {
    this.waiting = undefined;
    this.target = undefined;
    this.before = "";
    this.writes = false;
  }

  /** Glass gives every stroke to the completion menu in W6 order before keeping text and basic movement for itself. */
  beforeText(name: string, column: Column, taken: boolean): void {
    if (taken || fixed.has(name) || this.single(name)?.fixed || (this.waiting && isPlain(name) && column.cursorNow)) this.anew();
  }

  /** Q45. A letter that missed is part of a word. A non-letter still gets its ordinary meaning. */
  press(name: string, target: Column): AnyCommand | "begins" | "writes" | undefined {
    if (this.target !== target) this.anew();
    const text = isPlain(name);
    if (text && this.writes) return "writes";
    const continuation = this.waiting?.next.get(name);
    const step = continuation ?? ((!this.waiting || !text) ? this.root.next.get(name) : undefined);
    if (step && !step.end) {
      this.before = continuation ? this.before + " " + name : name;
      this.target = target;
      this.waiting = step;
      return "begins";
    }
    this.anew();
    if (step) return step.end!.command;
    this.target = target;
    this.writes = text;
    return text ? "writes" : undefined;
  }
}

const SHOWN: Readonly<Record<string, string>> = { mod: isMac ? "⌘" : "Ctrl", ctrl: "⌃", alt: isMac ? "⌥" : "Alt", shift: isMac ? "⇧" : "Shift", up: "↑", down: "↓", left: "←", right: "→", pageup: "PageUp", pagedown: "PageDown" };

/** "Ctrl" on Linux and Windows, "⌘" on macOS. */
export const modKey = (): string => SHOWN["mod"]!;

/** A key whose first press is a plain letter, so while typing you press Escape first. */
export const needsEscape = (keys: string): boolean => isPlain(keys.split(" ")[0]!);

/** "mod+shift+up" as one reads it on the keyboard: "Ctrl+Shift+↑". */
export const readable = (keys: string): string =>
  keys
    .split(" ")
    .map((one) => one.split("+").map((part) => SHOWN[part] ?? (part === "ß" ? part : part.charAt(0).toUpperCase() + part.slice(1))).join(isMac ? "" : "+"))
    .join(" ");
