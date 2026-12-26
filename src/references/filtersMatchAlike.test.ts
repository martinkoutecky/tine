import { afterEach, describe, expect, it } from "vitest";
import type { PageEntry } from "../types";
import { setGraphMeta } from "../graphSession";
import { orderAcItems } from "../editor/autocomplete";
import { searchFold } from "../text/searchFold";
import { searchRemoveAccents } from "../ui";
import { buildVocabulary, displayFieldEntries } from "../query/QueryVocabularyPicker";
import { buildAllPagesRows } from "./allPagesList";
import { indexNamespaces, matchingEntries } from "./namespacesList";

// The same names go to each list; each finds exactly what the owner of the fold finds (page completion,
// Linked References), with the graph's accent setting on and off.
const NAMES = ["Café Notes", "Cafe\u0301 Menu", "cafe plain", "ŠKODA", "Straße", "Other"];
const TYPED = ["cafe", "café", "CAFÉ n", "skoda", "straße", "zzz"];
const page = (name: string): PageEntry => ({ name, path: `pages/${name}.md`, kind: "page", date_key: null });
const row = (name: string) => ({ normalized_name: name, observed_type: "text", cardinality: "one", count_blocks: 3,
  count_pages: 1, histogram: [], mismatch_count: 0, top_values: [] }) as never;

const lists: [string, (typed: string) => string[]][] = [
  ["All pages", (typed) => buildAllPagesRows(NAMES.map(page), typed, { key: "title", desc: false }).map((r) => r.entry.name)],
  ["Namespaces", (typed) => {
    const entries = indexNamespaces(NAMES.map((name) => ({ full: name, seg: name, children: [] }) as never));
    return matchingEntries(entries, typed).map((i) => entries[i].node.full);
  }],
  ["condition picker", (typed) => buildVocabulary({ anchor: "page", rows: NAMES.map(row), search: typed })
    .filter((e) => e.section === "Properties").map((e) => e.label)],
  ["field picker", (typed) => displayFieldEntries({ slot: "group", rowKind: "block", rows: NAMES.map(row), search: typed })
    .map((e) => e.label).filter((label) => NAMES.includes(label))],
];

afterEach(() => setGraphMeta(null));

describe.each([true, false])("filters over names, remove accents = %s", (removeAccents) => {
  const owner = (typed: string) => NAMES.filter((name) => searchFold(name, removeAccents).includes(searchFold(typed, removeAccents)));

  it.each(lists)("%s finds the names the fold's owner finds", (_list, filter) => {
    setGraphMeta({ enable_search_remove_accents: removeAccents } as never);
    expect(searchRemoveAccents()).toBe(removeAccents);
    for (const typed of TYPED) expect(filter(typed).sort(), typed).toEqual(owner(typed).sort());
  });

  it("page completion ranks what the lists find as a prefix match", () => {
    const items = NAMES.map((name) => ({ name, item: name }));
    const ordered = orderAcItems(items, { name: "new", item: "new" }, { query: "cafe", policy: "existing", removeAccents });
    expect(ordered.slice(0, owner("cafe").length).sort()).toEqual(owner("cafe").sort());
  });

  it("'cafe' finds the precomposed 'Café Notes' only when accents are removed", () => {
    expect(owner("cafe").includes("Café Notes")).toBe(removeAccents);
  });
});
