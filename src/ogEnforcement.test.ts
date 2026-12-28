import { describe, expect, it } from "vitest";
import path from "node:path";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  PINNED_FORMAT_COUNT, PERSISTED_FORMATS,
  checkFormatCount, checkOrgExtensionSites, checkSizeRatchet, checkWriterSites, isProduction,
  orgExtensionSites, readOrgExtensionSites, readSizeCounts, readWriterSiteCounts, writerSiteCounts,
} from "../scripts/lib/og-enforcement.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
// Whole-repository scans belong to collection, outside Vitest's per-assertion
// timer; the assertions still inspect the exact source snapshot read here.
const sizeCounts = readSizeCounts(root);
const writerCounts = readWriterSiteCounts(root);
const orgExtensionCounts = readOrgExtensionSites(root);

describe("og campaign enforcement", () => {
  it("treats out-of-line Rust test modules as test code", () => {
    expect(isProduction("crates/tine-pagehost/src/page_host/tests.rs")).toBe(false);
    expect(isProduction("crates/tine-pagehost/src/page_host/driver_tests.rs")).toBe(false);
    expect(isProduction("crates/tine-pagehost/src/page_host/driver.rs")).toBe(true);
    expect(isProduction("src-tauri/src/owner/output_tests/mod.rs")).toBe(false);
    expect(isProduction("src/i18n/messages.gen.ts")).toBe(false);
    expect(isProduction("src/i18n/messages.ts")).toBe(true);
    expect(isProduction("crates/tine-owner/src/serve.rs")).toBe(true);
    expect(isProduction("crates/tine-store/src/contests.rs")).toBe(true);
    expect(isProduction("crates/tine-pagehost/src/page_state/mod.rs")).toBe(false);
    // That exemption holds only while the transcription stays test-gated.
    expect(readFileSync(path.join(root, "crates/tine-pagehost/src/lib.rs"), "utf8")).toMatch(/#\[cfg\(test\)\]\nmod page_state;/);
  });

  it("ratchets production file size against the post-batch-5 baseline", () => {
    const { current, baseline } = sizeCounts;
    expect(() => checkSizeRatchet(current, baseline)).not.toThrow();
  }, 30_000);

  it("pins persisted format count and low-level writer sites", () => {
    expect(PINNED_FORMAT_COUNT).toBe(36);
    expect(PERSISTED_FORMATS).toEqual([
      "page-markdown", "page-org", "graph-config-edn", "graph-custom-css",
      "graph-assets", "asset-sidecar-edn", "asset-trash", "graph-trash",
      "device-settings-json", "graph-session-json", "workspace-registry-json",
      "backup-page-copy", "backup-config-copy", "backup-asset-copy", "backup-snapshot-json",
      "pdf-highlights-edn", "published-site", "restore-recovery",
      "plugin-package", "desktop-launcher", "debug-log",
      "diagnostic-history-jsonl", "diagnostic-session-marker", "diagnostic-report-json",
      "concord-base-ledger",
      "draft-store-json",
      "backup-graph-text-copy",
      "launch-checkpoint",
      "graph-link-identity",
      "share-inbox",
      "backup-zip-snapshot",
      "quick-share-records-json", "quick-share-account-json",
      "git-credentials-json",
      "seen-git-json",
      "kept-text-json",
    ]);
    expect(() => checkFormatCount()).not.toThrow();
    const { current, baseline } = writerCounts;
    expect(() => checkWriterSites(current, baseline)).not.toThrow();
  }, 30_000);

  it("fails on planted shape violations", () => {
    expect(() => checkSizeRatchet({ "src/new.ts": 1501 }, {})).toThrow(/split along a seam first/);
    expect(() => checkSizeRatchet({ "src/old.ts": 1502 }, { "src/old.ts": 1501 })).toThrow(/Right shape/);
  });

  it("fails on planted format and writer violations", () => {
    expect(() => checkFormatCount(Array.from({ length: PINNED_FORMAT_COUNT + 1 }, (_, i) => `kind-${i}`))).toThrow(/Martin's approval/);
    expect(() => checkWriterSites({ "src-tauri/src/new.rs": 1 }, {})).toThrow(/Martin's approval/);
    expect(() => checkWriterSites({ "src-tauri/src/flight_store.rs": 4 }, {})).toThrow(/3 → 4 writer sites/);
    expect(writerSiteCounts("#[cfg(test)]\nmod tests {\n fs::write(foo, bar);\n}\nfs::write(path, bytes);\n")).toBe(1);
    expect(writerSiteCounts("#[cfg(all(test, any(unix, windows)))]\nmod tests {\n fs::write(foo, bar);\n}\nfs::write(path, bytes);\n")).toBe(1);
    expect(writerSiteCounts("fn f() {\n    #[cfg(all(test, unix))]\n    mod tests {\n        fs::write(foo, bar);\n    }\n    fs::write(path, bytes);\n}\n")).toBe(1);
    // The audited replace primitive is a writer site too (ADR 0070's checkpoint).
    expect(writerSiteCounts("crate::atomic_file::atomic_write_with_check(&path, &bytes, || Ok(()));\n")).toBe(1);
  });

  it("only Format::from_path judges a graph file Org or Markdown", () => {
    expect(() => checkOrgExtensionSites(orgExtensionCounts)).not.toThrow();
    // Planted copies: each spelling the old copies used is caught, test modules are not.
    expect(orgExtensionSites('let org = path.ends_with(".org");\n')).toBe(1);
    expect(orgExtensionSites('if path.to_ascii_lowercase().ends_with(".org")\n')).toBe(1);
    expect(orgExtensionSites('const org = pagePath.toLowerCase().endsWith(".org");\n')).toBe(1);
    expect(orgExtensionSites('return /\\.org$/i.test(path) ? "org" : "md";\n')).toBe(1);
    expect(orgExtensionSites('#[cfg(test)]\nmod tests {\n    let org = p.ends_with(".org");\n}\n')).toBe(0);
    expect(() => checkOrgExtensionSites({ "src/new.ts": 1 })).toThrow(/Format::from_path/);
  });
});


it("I-4/I-12: edit only addressed content; imitate queryBuilder.ts edit and removeAt", () => {
  const source = (name: string) => readFileSync(path.join(root, "src", name), "utf8");
  // The tree edits live in queryTree.ts (re-exported by queryBuilder.ts): scan both.
  const query = source("query/queryBuilder.ts") + source("query/queryTree.ts");
  expect(query, "Query edits must retain untouched groups; queryBuilder.ts edit is the answerer (I-4/I-12)").not.toContain("normalize(");
  expect(query, "Query edits must not globally prune; imitate queryBuilder.ts removeAt (I-4)").not.toContain("children.map(prune)");
  expect(source("editor/htmlPaste.ts"), "Preserve Turndown code bytes; imitate htmlPaste.ts (I-4)").toContain("markdown = lines(service.turndown(doc.body));");
  expect(source("favorites.ts"), "Preserve disk preambles; imitate favorites.ts writeArrangementPage (I-4)").toContain("read.value?.pre_block ?? markerFor(format)");
  expect(source("sheet/restructure.ts"), "Keep group content unless represented; imitate restructure.ts flatten (I-4)").toContain("if (!group.retain) deleteBlock(group.id)");
});

it("automatic Favorites saves share one flat-list decision", () => {
  const source = readFileSync(path.join(root, "src/favorites.ts"), "utf8");
  const save = source.slice(source.indexOf("function persistArrangement("), source.indexOf("function writeFavoritesToConfig("));
  expect(save.match(/carriesArrangement\(/g)).toHaveLength(1);
  expect(save.match(/saveList\(/g)).toHaveLength(2);
  expect(save.match(/backend\(\).changeFavorites\(/g)).toHaveLength(2); // implicit list and first pointer
});

it("I-21: workspace resource ownership observes identity, not route replacement", () => {
  const source = readFileSync(path.join(root, "src/query/QueryWorkspace.tsx"), "utf8");
  const rule = "I-21: only workspace identity changes release the search; imitate QueryWorkspace's identity memo";
  expect(source, rule).toContain("const workspaceIdentity = createMemo(() => props.route.id);");
  expect(source, rule).toContain("createEffect(on(workspaceIdentity,");
});


it("I-12: all automatic updates use the preference-aware updater door", () => {
  const app = readFileSync(path.join(root, "src/App.tsx"), "utf8");
  const updater = readFileSync(path.join(root, "src/update.ts"), "utf8");
  const rule = "I-12: automatic scheduling/checks belong to update.ts; imitate scheduleAutomaticUpdateCheck";
  expect(app, rule).toContain("onCleanup(scheduleAutomaticUpdateCheck())");
  expect(app, rule).not.toMatch(/\bcheckForUpdate\(/);
  expect(updater, rule).toContain("await initUpdateSettings()");
  expect(updater, rule).toContain("await offerUpdate(latest, cur, checkForUpdatesAutomatically)");
});
