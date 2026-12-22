import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { setGraphMeta } from "./graphSession";
import { ensureExportsPage, exportsMarker, pageSelectorMacro, pageSelectorQuery, selectorPageName } from "./exportsPage";
import { EXPORTS_OVERVIEW } from "./interface/wasm/lsdoc_wasm_bytes";
import selectorFixture from "../crates/tine-index/src/query/fixtures/share/page_selector.json";

const created = vi.hoisted(() => ({ calls: [] as [string, unknown][], refuse: new Set<string>() }));
vi.mock("./document", async (original) => ({
  ...await original<typeof import("./document")>(),
  createPage: vi.fn(async (name: string, dto: unknown) => {
    if (created.refuse.has(name)) throw new Error("conflict");
    created.calls.push([name, dto]);
    return null;
  }),
}));
vi.mock("./owned", async (original) => ({ ...await original<typeof import("./owned")>(), graphOwner: () => () => true }));

afterEach(() => { setGraphMeta(null); vi.restoreAllMocks(); created.calls.length = 0; created.refuse.clear(); });

const absent = null;
function engine(located: string[], read: (name: string) => unknown, format: "md" | "org" = "md") {
  setGraphMeta({ preferred_format: format } as never);
  vi.spyOn(backend(), "parseQuery").mockResolvedValue({ query: { anchor: "page" }, view: {} } as never);
  vi.spyOn(backend(), "queryRun").mockResolvedValue({ rev: "0", answer: { anchor: "page", pages: located.map((name) => ({ name })) } } as never);
  vi.spyOn(backend(), "getPage").mockImplementation(async (name: string) => read(name) as never);
}

describe("the exports page (contract: export-definitions.md)", () => {
  it("is created on first use with the marker, public:: false and the overview, in Markdown and Org", async () => {
    engine([], () => absent);
    expect(await ensureExportsPage()).toBe("Exports");
    expect(created.calls[0][1]).toMatchObject({
      name: "Exports", format: "md", pre_block: "tine.exports:: true\npublic:: false",
      blocks: [{ raw: "{{query (or (property tine.export) (property tine.share))}}" }],
    });
    created.calls.length = 0;
    engine([], () => absent, "org");
    await ensureExportsPage();
    expect(created.calls[0][1]).toMatchObject({ format: "org", pre_block: "#+tine.exports: true\n#+public: false" });
  });

  it("is found by its marker, so a renamed page is still the exports page", async () => {
    engine(["Shared things"], () => { throw new Error("must not look for a free name"); });
    expect(await ensureExportsPage()).toBe("Shared things");
    expect(created.calls).toEqual([]);
  });

  it("chooses the same marked destination in every locale", async () => {
    const fixtures = [
      { names: ["Shared things"], expected: "Shared things" },
      { names: ["ALPHA", "alpha"], expected: "ALPHA" },
      { names: ["alpha", "ALPHA"], expected: "ALPHA" },
      { names: ["Åland", "Äland"], expected: "Äland" },
      { names: ["Älmhult", "Zebra"], expected: "Zebra" },
      { names: ["Chata", "Hrad"], expected: "Chata" },
      { names: ["Page 2", "Page 10"], expected: "Page 10" },
      { names: ["日本", "中文"], expected: "中文" },
      { names: ["🍎Start", "Notes"], expected: "Notes" },
      { names: ["!Notes", "Notes"], expected: "!Notes" },
      { names: ["🍎Start", "!Notes"], expected: "!Notes" },
      { names: ["Işık", "İpek"], expected: "Işık" },
    ];
    const nativeLocaleCompare = String.prototype.localeCompare;
    const localeCompare = vi.spyOn(String.prototype, "localeCompare");
    for (const locale of ["en-US", "cs-CZ", "sv-SE", "tr-TR", "en-US-u-va-posix"]) {
      localeCompare.mockImplementation(function (this: string, other, locales, options) {
        return nativeLocaleCompare.call(this, other, locales ?? locale, options);
      });
      for (const { names, expected } of fixtures) {
        engine(names, () => { throw new Error("must not look for a free name"); });
        expect.soft(await ensureExportsPage(), `${locale}: ${names.join(", ")}`).toBe(expected);
      }
    }
    expect(created.calls).toEqual([]);
  });

  it("never overwrites a user's page of the default name", async () => {
    engine([], (name) => name === "Exports" ? { name: "Exports", blocks: [] } : absent);
    expect(await ensureExportsPage()).toBe("Exports 2");
    // A file that appears between the name check and the create is a conflict: the next name is tried.
    created.calls.length = 0;
    created.refuse.add("Exports");
    engine([], () => absent);
    expect(await ensureExportsPage()).toBe("Exports 2");
  });

  it("lists every definition with the contract's destination properties", () => {
    const rust = readFileSync("crates/tine-render/src/export_definition.rs", "utf8");
    expect(rust).toContain('DESTINATION_KEYS: [&str; 2] = [tine_text::tine_keys::EXPORT, "tine.share"]');
    expect(readFileSync("crates/tine-text/src/tine_keys.rs", "utf8")).toContain('pub const EXPORT: &str = "tine.export";');
    expect(EXPORTS_OVERVIEW).toBe("{{query (or (property tine.export) (property tine.share))}}");
    expect(exportsMarker("md")).toBe("tine.exports:: true\npublic:: false");
    expect(exportsMarker("org")).toBe("#+tine.exports: true\n#+public: false");
  });
});

describe("the this-page selector", () => {
  it("is the wire value the Rust test prints as `@page and name = 'Project'`", () => {
    expect(pageSelectorQuery("Project")).toEqual(selectorFixture);
    expect(selectorPageName(pageSelectorQuery("Project"))).toBe("Project");
    expect(selectorPageName({ ...pageSelectorQuery("Project"), anchor: "block" })).toBeNull();
  });

  it("is spelled by the engine's printer as a tine-query macro", async () => {
    const print = vi.spyOn(backend(), "printQuery").mockResolvedValue("@page and name = 'Project'");
    expect(await pageSelectorMacro("Project")).toBe("{{tine-query @page and name = 'Project'}}");
    expect(print).toHaveBeenCalledWith(pageSelectorQuery("Project"), {}, "tql_macro");
  });
});
