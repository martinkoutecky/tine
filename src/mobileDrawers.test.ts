import { afterEach, describe, expect, it } from "vitest";
import { clearTransientLayersForTest, dismissTopTransient, registerTransientLayer } from "./actions/transientLayers";

afterEach(clearTransientLayersForTest);

describe("mobile drawer policy", () => {
  it("dismisses only one newest transient and does not fall through a stale layer", () => {
    const calls: string[] = [];
    registerTransientLayer({ id: "drawer-menu", dismiss: () => { calls.push("menu"); return true; } });
    registerTransientLayer({ id: "stale", dismiss: () => { calls.push("stale"); return false; } });
    expect(dismissTopTransient("escape")).toBe(true);
    expect(calls).toEqual(["stale"]);
    expect(dismissTopTransient("escape")).toBe(true);
    expect(calls).toEqual(["stale", "menu"]);
  });

  it("reactivating a layer makes it topmost deterministically", () => {
    const calls: string[] = [];
    const unregA = registerTransientLayer({ id: "a", dismiss: () => { calls.push("a"); return true; } });
    registerTransientLayer({ id: "b", dismiss: () => { calls.push("b"); return true; } });
    unregA();
    registerTransientLayer({ id: "a", dismiss: () => { calls.push("a"); return true; } });
    dismissTopTransient("back");
    expect(calls).toEqual(["a"]);
  });

  it("does not let an old same-id disposer remove its replacement", () => {
    const calls: string[] = [];
    const stale = registerTransientLayer({ id: "shared", dismiss: () => { calls.push("old"); return true; } });
    registerTransientLayer({ id: "shared", dismiss: () => { calls.push("new"); return true; } });
    stale();
    expect(dismissTopTransient("escape")).toBe(true);
    expect(calls).toEqual(["new"]);
  });
});
