import { createRoot } from "solid-js";
import { afterEach, expect, it, vi } from "vitest";
import { backend } from "../interface";
import { bumpGraphEpoch, setGraphMeta } from "../graphSession";
import { editorCompletions } from "./editorCompletions";
import { registerSlashCommands, slashCommands } from "./hosts";

const folds = vi.hoisted(() => new Map<string, number>());
vi.mock("../text/searchFold", async (original) => {
  const real = await original<typeof import("../text/searchFold")>();
  return { searchFold: (value: string, removeAccents?: boolean) => {
    folds.set(value, (folds.get(value) ?? 0) + 1);
    return real.searchFold(value, removeAccents);
  } };
});

const before = slashCommands();
afterEach(() => { registerSlashCommands(before!); setGraphMeta(null); vi.restoreAllMocks(); folds.clear(); });

const setting = (on: boolean) => setGraphMeta({ enable_search_remove_accents: on } as never);
const COMBINING = "Cafe\u0301"; // the same word as the one-character "Caf\u00e9"

/** What one editor offers for `typed`, with `name` as a template, a plugin command and a property's value and key. */
function editor(name: string) {
  vi.spyOn(backend(), "listTemplates").mockResolvedValue([{ name, blocks: [] }] as never);
  vi.spyOn(backend(), "queryFacets").mockImplementation((async (ask: { keys?: true }) =>
    ask.keys ? [[name, []]] : [["kind", [name]]]) as never);
  registerSlashCommands({ list: () => [{ pluginId: "p", id: "c", title: `${name} command`, insertText: "" }], invoke: () => null });
  bumpGraphEpoch();
  let text = "";
  const { completion, dispose } = createRoot(dispose => ({ dispose, completion: editorCompletions({
    id: "scratch", format: () => "md", current: () => true, composing: () => false, suppressTriggers: () => false,
    text: () => text, selection: () => [text.length, text.length], caret: () => text.length,
    rawBeforeCommit: () => text, visible: () => text, element: () => document.body, closed: () => {},
    languagePicker: () => {},
  } as unknown as Parameters<typeof editorCompletions>[0]) }));
  const offered = async (typed: string) => {
    text = typed;
    await completion.updateAutocomplete();
    await new Promise(resolve => setTimeout(resolve)); // property values arrive after the first answer
    return completion.acItems();
  };
  return {
    dispose,
    commands: async (query: string) => (await offered(`/${query}`)).map(item => item.label),
    values: async (query: string) => (await offered(`kind:: ${query}`)).flatMap(item => item.label === name ? [name] : []),
    keys: async (query: string) => (await offered(query)).flatMap(item => item.label === name ? [name] : []),
  };
}

it.each([["Caf\u00e9"], [COMBINING]])("offers %j for the unaccented spelling only while accents are ignored", async (name) => {
  const at = editor(name);
  try {
    for (const on of [true, false]) {
      setting(on);
      const labels = await at.commands("cafe");
      expect(labels.includes(`Template: ${name}`), `template ${on}`).toBe(on);
      expect(labels.includes(`${name} command`), `command ${on}`).toBe(on);
      expect(await at.values("cafe"), `value ${on}`).toEqual(on ? [name] : []);
    }
  } finally { at.dispose(); }
});

it.each([["Caf\u00e9", COMBINING], [COMBINING, "Caf\u00e9"]])("finds %j when %j is typed, in both settings", async (name, typed) => {
  const at = editor(name);
  try {
    for (const on of [true, false]) {
      setting(on);
      const labels = await at.commands(typed);
      expect(labels).toContain(`Template: ${name}`);
      expect(labels).toContain(`${name} command`);
      expect(await at.values(typed)).toEqual([name]);
      expect(await at.keys(`${typed}::`)).toEqual([name]);
    }
  } finally { at.dispose(); }
});

it("folds a name once, not once per letter, and again when the accent setting changes", async () => {
  const name = "Caf\u00e9 folded";
  const at = editor(name);
  try {
    setting(true);
    for (const typed of ["c", "ca", "caf", "cafe"]) { await at.commands(typed); await at.values(typed); }
    expect([folds.get(name), folds.get(`${name} command`)]).toEqual([1, 1]);
    expect(folds.get("ca"), "the typed text, once per list").toBeLessThanOrEqual(2);
    setting(false);
    await at.commands("caf");
    expect([folds.get(name), folds.get(`${name} command`)]).toEqual([2, 2]);
  } finally { at.dispose(); }
});
