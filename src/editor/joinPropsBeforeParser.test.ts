import { describe, it, expect, vi } from "vitest";

// Capture draws the real editor before the wasm parser has loaded. Until then
// splitProps hides nothing, so a commit joins with empty hidden text and must
// not call into the wasm (outline-kernel M1 review F1).
describe("an editor commit before the parser is ready", () => {
  it("splits and joins without the wasm", async () => {
    vi.resetModules();
    const parse = await import("../text/parse");
    const { splitProps, joinProps, BUILTIN_HIDE } = await import("../text/properties");
    expect(parse.parserReady()).toBe(false);
    const raw = "hello\nid:: 6501b0f0-0000-4000-8000-000000000000";
    const { visible, hidden } = splitProps(raw, BUILTIN_HIDE);
    expect(hidden).toBe("");
    expect(joinProps(`${visible} edited`, hidden, "md")).toBe(`${raw} edited`);
    expect(joinProps("* org", hidden, "org")).toBe("* org");
  });

  it("offers a menu, or none, for every trigger and pastes an id as text", async () => {
    vi.resetModules();
    const { parserReady } = await import("../text/parse");
    const { detectTrigger } = await import("./autocomplete");
    const { isBlockRefSyntax } = await import("../blockIdentity");
    expect(parserReady()).toBe(false);
    const kinds = ["#", "#a", "x #a", "[[a", "::", "/a"].map(raw => detectTrigger(raw, raw.length)?.kind ?? null);
    expect(kinds).toEqual([null, null, null, "page", "property-name", "command"]);
    expect(isBlockRefSyntax("((6501b0f0-0000-4000-8000-000000000000))")).toBe(false);
  });
});
