import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  pinyinDefault,
  pinyinMatchingEnabled,
  initPinyinMatchingSetting,
  setPinyinMatchingEnabled,
  resetPinyinMatchingSetting,
  rankLauncherItems,
  recordLauncherActivation,
  resetLauncherRanking,
  setLauncherRankingEnabled,
  type LauncherRankable,
} from "./prefs/launcherRanking";

import { backend } from "./interface/backend";

const item = (id: string, adaptiveClass: LauncherRankable["adaptiveClass"]): LauncherRankable => ({
  adaptiveIdentity: id,
  adaptiveClass,
});

class TestStorage implements Storage {
  private values = new Map<string, string>();
  writes = 0;
  get length() { return this.values.size; }
  clear() { this.values.clear(); }
  getItem(key: string) { return this.values.get(key) ?? null; }
  key(index: number) { return [...this.values.keys()][index] ?? null; }
  removeItem(key: string) { this.values.delete(key); }
  setItem(key: string, value: string) { this.writes += 1; this.values.set(key, value); }
}

let storage: Storage;

beforeEach(() => {
  storage = new TestStorage();
  vi.stubGlobal("localStorage", storage);
  setLauncherRankingEnabled(true);
  vi.restoreAllMocks();
});

describe("Pinyin preference and relevance (GH #151)", () => {
  it("defaults to Chinese UI or system language and resets to that language default", async () => {
    expect(pinyinDefault("zh-CN", "en-US")).toBe(true);
    expect(pinyinDefault("en", "zh-TW")).toBe(true);
    expect(pinyinDefault("en", "ja")).toBe(false);
    const read = vi.spyOn(backend(), "getAppBool").mockResolvedValue(true);
    const write = vi.spyOn(backend(), "setAppBool").mockResolvedValue(undefined);
    await initPinyinMatchingSetting();
    expect(pinyinMatchingEnabled()).toBe(true);
    setPinyinMatchingEnabled(false);
    expect(pinyinMatchingEnabled()).toBe(false);
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith("pinyin-page-matching", false));
    resetPinyinMatchingSetting();
    expect(pinyinMatchingEnabled()).toBe(pinyinDefault());
    await vi.waitFor(() => expect(write).toHaveBeenLastCalledWith("pinyin-page-matching", pinyinDefault()));
    read.mockRestore(); write.mockRestore();
  });

  it("favorites and repeated choices cannot promote expansion over native fuzzy", () => {
    const native = item("native", "fuzzy");
    const expansion = { ...item("expansion", "transliteration"), adaptiveFavorite: true };
    recordLauncherActivation({ session_id: "graph" }, "bj", "expansion", 100);
    recordLauncherActivation({ session_id: "graph" }, "bj", "expansion", 101);
    expect(rankLauncherItems({ session_id: "graph" }, "bj", [expansion, native], 101)).toEqual([native, expansion]);
  });
});

describe("bounded Ctrl+K frecency (GH #143)", () => {
  it("requires repetition and never crosses objective classes", () => {
    const items = [item("exact", "exact"), item("a", "prefix"), item("b", "prefix")];
    recordLauncherActivation({ session_id: "graph" }, "ti", "b", 100);
    expect(rankLauncherItems({ session_id: "graph" }, "ti", items, 100).map((x) => x.adaptiveIdentity))
      .toEqual(["exact", "a", "b"]);
    recordLauncherActivation({ session_id: "graph" }, "ti", "b", 101);
    expect(rankLauncherItems({ session_id: "graph" }, "ti", items, 101).map((x) => x.adaptiveIdentity))
      .toEqual(["exact", "b", "a"]);
  });

  it("uses favorite status only inside the same objective class", () => {
    const exact = item("exact", "exact");
    const ordinary = item("ordinary", "prefix");
    const favorite = { ...item("favorite", "prefix"), adaptiveFavorite: true };
    const weakerFavorite = { ...item("weaker-favorite", "substring"), adaptiveFavorite: true };
    expect(rankLauncherItems({ session_id: "graph" }, "ti", [exact, ordinary, favorite, weakerFavorite], 100)
      .map((x) => x.adaptiveIdentity))
      .toEqual(["exact", "favorite", "ordinary", "weaker-favorite"]);
    // Defend the contract even if a future producer accidentally interleaves
    // shallow rows; the ranking comparator must remain transitive.
    expect(rankLauncherItems({ session_id: "graph" }, "ti", [ordinary, weakerFavorite, favorite, exact], 100)
      .map((x) => x.adaptiveIdentity))
      .toEqual(["exact", "favorite", "ordinary", "weaker-favorite"]);
  });

  it("isolates queries and graphs, decays, resets, and obeys disable", () => {
    const items = [item("a", "body_evidence"), item("b", "body_evidence")];
    recordLauncherActivation({ session_id: "one" }, "query", "b", 100);
    recordLauncherActivation({ session_id: "one" }, "query", "b", 101);
    expect(rankLauncherItems({ session_id: "one" }, "other", items, 101)[0].adaptiveIdentity).toBe("a");
    expect(rankLauncherItems({ session_id: "two" }, "query", items, 101)[0].adaptiveIdentity).toBe("a");
    resetLauncherRanking({ session_id: "one" });
    expect(rankLauncherItems({ session_id: "one" }, "query", items, 101)[0].adaptiveIdentity).toBe("a");
    setLauncherRankingEnabled(false);
    recordLauncherActivation({ session_id: "one" }, "query", "b", 102);
    recordLauncherActivation({ session_id: "one" }, "query", "b", 103);
    expect(rankLauncherItems({ session_id: "one" }, "query", items, 103)[0].adaptiveIdentity).toBe("a");
  });

  it("keeps storage bounded and never writes while ranking", () => {
    for (let index = 0; index < 520; index += 1) {
      recordLauncherActivation({ session_id: "graph" }, `q${index}`, `id${index}`, index);
    }
    const key = storage.key(0)!;
    const parsed = JSON.parse(storage.getItem(key)!) as { records: unknown[] };
    expect(parsed.records).toHaveLength(400);
    const writes = (storage as TestStorage).writes;
    rankLauncherItems(
      { session_id: "graph" },
      "q519",
      [item("id518", "fuzzy"), item("id519", "fuzzy")],
      520,
    );
    expect((storage as TestStorage).writes).toBe(writes);
  });

  it("shares adaptive history across canonically equivalent query forms", () => {
    const items = [item("a", "fuzzy"), item("b", "fuzzy")];
    recordLauncherActivation({ session_id: "graph" }, "Cafe\u0301", "b", 100);
    recordLauncherActivation({ session_id: "graph" }, "Cafe\u0301", "b", 101);
    expect(rankLauncherItems({ session_id: "graph" }, "Café", items, 101)[0].adaptiveIdentity).toBe("b");
  });
});
