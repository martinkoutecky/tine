import { createRoot } from "solid-js";
import { afterEach, expect, it, vi } from "vitest";
import { backend } from "../interface";
import { bumpGraphEpoch, setGraphMeta } from "../graphSession";
import { editorCompletions } from "./editorCompletions";
import { registerSlashCommands, slashCommands } from "./hosts";
import { nameFilter } from "../query";
import { propertyKeyFold } from "./autocomplete";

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

/** What one editor offers for typed text, over the given names. Its first row is what Enter takes. */
function editorOver(names: { templates?: string[]; plugins?: string[]; values?: string[]; keys?: string[] }) {
  vi.spyOn(backend(), "listTemplates").mockResolvedValue((names.templates ?? []).map(name => ({ name, blocks: [] })) as never);
  vi.spyOn(backend(), "queryFacets").mockImplementation((async (ask: { keys?: true }) =>
    ask.keys ? (names.keys ?? []).map(key => [key, []]) : [["kind", names.values ?? []]]) as never);
  registerSlashCommands({ list: () => (names.plugins ?? []).map((title, i) => ({ pluginId: "p", id: `c${i}`, title, insertText: "" })), invoke: () => null });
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
    return completion.acItems().map(item => item.label);
  };
  return {
    dispose,
    commands: (query: string) => offered(`/${query}`),
    values: (query: string) => offered(`kind:: ${query}`),
    keys: (query: string) => offered(`${query}::`),
    bareKeys: offered,
  };
}

/** One name as a template, a plugin command and a property's value and key. */
function editor(name: string) {
  const at = editorOver({ templates: [name], plugins: [`${name} command`], values: [name], keys: [name] });
  const only = (labels: string[]) => labels.filter(label => label === name);
  return {
    ...at,
    values: async (query: string) => only(await at.values(query)),
    keys: async (query: string) => only(await at.bareKeys(query)),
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

const ACUTE = "Caf\u00e9", PLAIN = "Cafe";
const PAIRS = [[PLAIN, ACUTE], [ACUTE, PLAIN], [ACUTE.toLowerCase(), "cafe"], ["cafe", ACUTE.toLowerCase()],
  ["file", "\ufb01le"], ["\ufb01le", "file"], ["Tine", "\uff34\uff49\uff4e\uff45"]];

it.each(PAIRS)("puts the name written as typed (%j after %j) first, in every list", async (typed, other) => {
  const names = [other, typed]; // the other spelling is listed first
  const plugins = editorOver({ plugins: names });
  try {
    for (const on of [true, false]) {
      setting(on);
      expect((await plugins.commands(typed))[0], `plugin ${on}`).toBe(typed);
    }
  } finally { plugins.dispose(); }
  const asKey = (name: string) => name.replace(/[A-Z]/g, c => c.toLowerCase()); // as the core lists keys
  const lists = editorOver({ templates: names, values: names, keys: names.map(asKey) });
  try {
    for (const on of [true, false]) {
      setting(on);
      expect((await lists.commands(typed))[0], `template ${on}`).toBe(`Template: ${typed}`);
      expect((await lists.values(typed))[0], `value ${on}`).toBe(typed);
      expect((await lists.keys(typed))[0], `key ${on}`).toBe(asKey(typed));
    }
  } finally { lists.dispose(); }
});

it("puts the name written in the typed case before the same name in another case", async () => {
  const at = editorOver({ values: ["cafe", PLAIN, "caf\u00e9", ACUTE] });
  try {
    setting(true);
    expect((await at.values(PLAIN))[0]).toBe(PLAIN);
    expect((await at.values(ACUTE))[0]).toBe(ACUTE);
  } finally { at.dispose(); }
  const other = editorOver({ values: ["cafe", "caf\u00e9"] });
  try {
    expect((await other.values(ACUTE))[0], "no name in that case: the same spelling").toBe("caf\u00e9");
  } finally { other.dispose(); }
});

it("puts an exactly typed template or plugin command before a built-in that only reads the same", async () => {
  setting(true);
  const template = editorOver({ templates: ["D\u00f3ne"] });
  try {
    expect((await template.commands("D\u00f3ne"))[0]).toBe("Template: D\u00f3ne");
    expect((await template.commands("DONE"))[0]).toBe("DONE");
  } finally { template.dispose(); }
  const plugin = editorOver({ plugins: ["todo"] });
  try { expect((await plugin.commands("todo"))[0]).toBe("todo"); } finally { plugin.dispose(); }
  const listed = editorOver({ templates: ["tem"], plugins: ["Tem"] }); // "tem" also lists every template
  try { expect((await listed.commands("tem"))[0]).toBe("Template: tem"); } finally { listed.dispose(); }
});

// Full-width and ASCII brackets, accent signs on their own, a combining mark on its own, and the ignored punctuation.
it.each(["\uff08", "\u00b4", "\u00a8", "\u0301", "(", "[", "_"])("finds only names that contain %j when that is typed", async (sign) => {
  const at = editorOver({ values: ["alpha beta", `x${sign}y`], keys: ["alpha beta"], templates: ["alpha beta"], plugins: ["alpha beta"] });
  try {
    for (const on of [true, false]) {
      setting(on);
      const values = await at.values(sign);
      expect(values.slice(0, -1), `value ${on}`).toEqual([`x${sign}y`]); // then Create
    }
  } finally { at.dispose(); }
});

it.each(["\u0301", "_"])("offers no command for %j, which no command's name contains", async (sign) => {
  const at = editorOver({ templates: ["alpha beta"], plugins: ["alpha beta"] });
  try {
    for (const on of [true, false]) {
      setting(on);
      expect(await at.commands(sign), `${on}`).toEqual([]);
    }
  } finally { at.dispose(); }
});

it("lets a list filter find only names that contain a sign the fold drops", () => {
  setting(true);
  for (const sign of ["\u0301", "\u00b4"]) {
    expect(["alpha beta", `x${sign}y`].filter(nameFilter()(sign))).toEqual([`x${sign}y`]);
  }
});

it("takes the key that is the typed one by the key rule, and the value written as typed", async () => {
  setting(true);
  const at = editorOver({ keys: ["my-cafe", "my-caf\u00e9"], values: ["[_", "_"] });
  try {
    expect((await at.keys("my_caf\u00e9"))[0]).toBe("my-caf\u00e9");
    expect((await at.values("_"))[0]).toBe("_");
  } finally { at.dispose(); }
});

it("keeps a value that already stands in the line when it is typed again", async () => {
  setting(true);
  const at = editorOver({ values: ["cafe", "caf\u00e9"] });
  try {
    expect((await at.values("caf\u00e9, caf\u00e9"))[0]).toBe("caf\u00e9");
  } finally { at.dispose(); }
});

it("offers to create a value that is listed only in another case, after that one", async () => {
  setting(true);
  const at = editorOver({ values: [PLAIN] });
  try {
    expect(await at.values("cafe")).toEqual([PLAIN, 'Create "cafe"']);
    expect(await at.values(PLAIN)).toEqual([PLAIN]);
  } finally { at.dispose(); }
});

it("puts a template or plugin command before a built-in that has the typed text only as a short alias", async () => {
  const at = editorOver({ templates: ["Kanban"] });
  try { expect((await at.commands("Kanban"))[0]).toBe("Template: Kanban"); } finally { at.dispose(); }
});

// Names that read alike: every mix of accent (none, one character, combining), case, separator, bracket and width.
const ALIKE = ["e", "\u00e9", "e\u0301"].flatMap(e => ["c", "C", "\uff43"].flatMap(c => ["-", "_"].flatMap(sep =>
  ["", "["].map(open => `${open}my${sep}${c}af${e}`))));
/** One spelling per name of a list, by what that list counts as the same name. */
const distinct = (names: string[], same: (name: string) => string) => [...new Map(names.map(name => [same(name), name])).values()];
const written = (name: string) => name.normalize("NFC");

it.each([true, false])("never takes another name than the typed one while that one is listed (accents ignored: %s)", async (on) => {
  setting(on);
  const signs = ["_", "[_", "[", "-", "(", "\uff08", "\u00b4", "\u0301"];
  const values = distinct([...signs, ...ALIKE], written);
  const keys = distinct(ALIKE.filter(name => !name.startsWith("[")).map(propertyKeyFold), name => name);
  const commands = distinct(ALIKE.filter(name => !name.startsWith("[")), written); // a `/` query holds no bracket
  for (const order of [(list: string[]) => list, (list: string[]) => list.slice().reverse()]) {
    const lists = editorOver({ values: order(values), keys: order(keys), templates: order(commands) });
    try {
      const wrong: string[] = [];
      for (const name of values) {
        for (const typed of [name, `${name}, ${name}`]) {
          const first = (await lists.values(typed))[0];
          if (written(first ?? "") !== written(name)) wrong.push(`value ${typed} -> ${first}`);
        }
      }
      for (const typed of ALIKE.filter(name => !name.startsWith("["))) {
        const first = (await lists.keys(typed))[0];
        if (first !== propertyKeyFold(typed)) wrong.push(`key ${typed} -> ${first}`);
        const template = (await lists.commands(typed))[0];
        if (written(template ?? "") !== written(`Template: ${typed}`)) wrong.push(`template ${typed} -> ${template}`);
      }
      expect(wrong).toEqual([]);
    } finally { lists.dispose(); }
    const plugins = editorOver({ plugins: order(commands) });
    try {
      const wrong: string[] = [];
      for (const typed of commands) {
        const first = (await plugins.commands(typed))[0];
        if (written(first ?? "") !== written(typed)) wrong.push(`plugin ${typed} -> ${first}`);
      }
      expect(wrong).toEqual([]);
    } finally { plugins.dispose(); }
  }
});
