import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";

// Ratchet baseline: og after batch 5 and its one-time `cargo fmt --all` reflow
// (the ratchet landed after that batch; see og/batches/05-edit-vocabulary.md).
export const BASE = "2d0349368";
export const SIZE_LIMIT = 1500;
const roots = ["src", "src-tauri/src", "crates"];
const extensions = new Set([".rs", ".ts", ".tsx", ".css"]);

export function isProduction(file) {
  if (!roots.some((root) => file.startsWith(`${root}/`))) return false;
  if (!extensions.has(path.extname(file))) return false;
  // `x_tests/` is a test directory module (`#[cfg(test)] mod x_tests;` with `x_tests/mod.rs`).
  if (/(^|\/)(tests|examples|fixtures|vendor|target|gen|[^/]*_tests)\//.test(file)) return false;
  if (/(^|\/)([^/]*\.test\.[^/]+|[^/]*_tests\.rs|tests\.rs|test_[^/]*\.rs)$/.test(file)) return false;
  // Generated sources (`x.gen.ts`, e.g. the i18n message types) grow with their
  // input; the seam to split along is the input (the .ftl catalogs), not the output.
  if (/\.gen\.[^/]+$/.test(file)) return false;
  // The storage model's executable transcription (`#[cfg(test)] mod page_state;`
  // in tine-store's lib.rs): a test oracle shaped like storage-s3.qnt, never
  // compiled into Tine; scripts/s2/net_lines.py classifies it the same way.
  if (file.startsWith("crates/tine-pagehost/src/page_state/")) return false;
  return true;
}

export function filesAtBase(root) {
  return execFileSync("git", ["ls-tree", "-r", "--name-only", BASE], { cwd: root, encoding: "utf8" })
    .trim().split("\n").filter(isProduction);
}

export function currentFiles(root) {
  const found = [];
  function walk(dir) {
    if (!fs.existsSync(path.join(root, dir))) return;
    for (const entry of fs.readdirSync(path.join(root, dir), { withFileTypes: true })) {
      const rel = path.posix.join(dir, entry.name);
      if (entry.isDirectory()) {
        if (!/(^|\/)(tests|examples|fixtures|vendor|target|gen)$/.test(rel)) walk(rel);
      } else if (isProduction(rel)) found.push(rel);
    }
  }
  for (const dir of roots) walk(dir);
  return [...new Set(found)].sort();
}

// Inline Rust test modules can occur near the start of a very large file.
// Remove each complete top-level module, preserving production code after it.
export function productionSource(source) {
  // `#[cfg(test)]` and `#[cfg(all(test, …))]` modules, nested ones included:
  // the block ends at the closing brace with the module's own indentation.
  return source.replace(/^([ \t]*)#\[cfg\((?:test|all\(test\b[^\]]*)\)\]\s*mod\s+\w+\s*\{[\s\S]*?^\1\}/gm, "");
}

/** Production lines: inline `#[cfg(test)] mod` blocks do not count. */
export function lines(source) {
  source = productionSource(source ?? "");
  if (!source) return 0;
  return source.split("\n").length - Number(source.endsWith("\n"));
}

export function checkSizeRatchet(current, baseline) {
  const failures = [];
  for (const [file, count] of Object.entries(current)) {
    const old = baseline[file];
    if (old === undefined && count > SIZE_LIMIT) failures.push(`${file}: new production file has ${count} lines (limit ${SIZE_LIMIT})`);
    if (old > SIZE_LIMIT && count > old) failures.push(`${file}: oversized production file grew ${old} → ${count} lines`);
    if (old !== undefined && old <= SIZE_LIMIT && count > SIZE_LIMIT) failures.push(`${file}: crossed ${SIZE_LIMIT} lines (${old} → ${count})`);
  }
  if (failures.length) throw new Error(`PARITY-CAMPAIGN §3 "Right shape": split along a seam first.\n${failures.join("\n")}`);
}

export function readSizeCounts(root) {
  const baseline = Object.fromEntries(filesAtBase(root).map((file) => [file, lines(execFileSync("git", ["show", `${BASE}:${file}`], { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 }))]));
  baseline["src/render/BlockView.tsx"] = baseline["src/components/Block.tsx"];
  delete baseline["src/components/Block.tsx"];
  baseline["src/pdf/view/PdfViewer.tsx"] = baseline["src/components/PdfViewer.tsx"];
  delete baseline["src/components/PdfViewer.tsx"];
  // Pagehost move (12/19): the page host runtime moved into crates/tine-pagehost.
  for (const file of Object.keys(baseline)) {
    const moved = file.match(/^crates\/tine-store\/src\/(page_host\/.*|page_state\/.*|host_write\.rs)$/);
    if (moved) {
      baseline[`crates/tine-pagehost/src/${moved[1]}`] = baseline[file];
      delete baseline[file];
    }
  }
  // Render home (12/19): the render unit moved into crates/tine-render.
  baseline["crates/tine-render/src/render.rs"] = baseline["crates/tine-graph-features/src/render.rs"];
  delete baseline["crates/tine-graph-features/src/render.rs"];
  // Engine split (finish-17a): the write engine moved into crates/tine-engine.
  for (const file of Object.keys(baseline)) {
    const moved = file.match(/^crates\/tine-store\/src\/(transaction\.rs|transaction\/.*)$/);
    if (moved) {
      baseline[`crates/tine-engine/src/${moved[1]}`] = baseline[file];
      delete baseline[file];
    }
  }
  const current = Object.fromEntries(currentFiles(root).map((file) => [file, lines(fs.readFileSync(path.join(root, file), "utf8"))]));
  return { current, baseline };
}

// A format is a durable layout, not each filename or each field within JSON.
// The census in docs/og-persisted-formats.md cites the source for every entry.
export const PERSISTED_FORMATS = Object.freeze([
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
  // Martin 2026-10-10 (Rule 8 new persisted format: share-inbox); docs/adr/0073.
  "share-inbox",
  // ADR 0074 (Martin 2026-10-11, "for now do full zips"; ADR acceptance pending).
  "backup-zip-snapshot",
  // Martin 2026-10-18 (D-20261018-Q1 S1: Rule 8 approval of quick share's device-local records); docs/adr/0076.
  "quick-share-records-json", "quick-share-account-json",
  // PENDING Martin: GIT-CRED (ADR 0078 open question 2) and its Rule 8 approval; not to integrate before.
  "git-credentials-json",
  // D-20261028-SG, seen design rev 2; docs/adr/0079.
  "seen-git-json",
  // Texts of boxes that wait for a button; docs/adr/0084.
  "kept-text-json",
]);
export const PINNED_FORMAT_COUNT = 36;
// Writer sites Martin approved after the base, each with its ADR. Only an
// approved format may add sites here; the count is exact, not a budget.
export const APPROVED_WRITER_SITES = Object.freeze({
  // Not a new format: one rename of an existing git file, `.git/index.lock`, aside to `tine-stale-index-<uuid>.lock`
  // in the same gitdir before deleting it, on the person's "Remove the stale lock" click (ADR 0078 §1 slice 3).
  // Martin approved 2026-10-29, D-20261029-GSL.
  "crates/tine-owner/src/git_stale_lock.rs": { sites: 1, approval: "docs/adr/0078 §1 slice 3" },
  "crates/tine-owner/src/seen.rs": { sites: 1, approval: "Martin 2026-10-28 D-20261028-SG; seen design rev 2; docs/adr/0079" },
  "src-tauri/src/flight_store.rs": { sites: 3, approval: "og QUESTIONS Q5 2026-09-29; docs/adr/0058" },
  "crates/tine-pagehost/src/concord_ledger.rs": { sites: 1, approval: "og QUESTIONS Q4 2026-09-29; docs/adr/0056" },
  "src-tauri/src/drafts.rs": { sites: 1, approval: "og QUESTIONS Q6 2026-09-29; docs/adr/0061" },
  // Reuses atomic_write_new + no-replace move; moved home from deleted src-tauri/src/device_io.rs.
  "crates/tine-files/src/no_replace.rs": { sites: 1, approval: "og QUESTIONS Q7 2026-09-29; OG-R6 copy_tree moved from deleted src-tauri/src/device_io.rs" },
  // The one checkpoint write (temp + fsync + rename + directory sync).
  "crates/tine-store/src/store/checkpoint.rs": { sites: 1, approval: "Martin 2026-10-02 (SPEC-storage §7.6); docs/adr/0070" },
  // Not a new format: the graph-text rewrite of a moved page, made crash-durable
  // by 3a40f0ca1 through the audited atomic_write_with_check, which this census
  // did not see until it learned that name (2026-10-02).
  "crates/tine-engine/src/transaction/move_file.rs": { sites: 1, approval: "graph text via the audited save path; 3a40f0ca1 crash-durable rewritten moves" },
  // Not a new format: rename_replace's one rename gained a Windows arm
  // (MoveFileExW with WRITE_THROUGH, falling back to std's rename; REVIEW-2b F10).
  // Plus the private writer (create_new owner-only temporary + write_all, then fsync + rename) of the two quick
  // share records, the only caller (src-tauri/src/quick_share/records.rs via tine_files::atomic_file::atomic_write_private).
  "crates/tine-files/src/atomic_file.rs": { sites: 3, approval: "storage s3 step 2b (Martin 2026-10-08/09 delegation); same graph-text rename, per-platform arm. +2: atomic_write_private, Martin 2026-10-18 D-20261018-Q1 S1; docs/adr/0076" },
  // Not a persisted format: the in-memory gzip of the share document. Martin 2026-10-18 D-20261018-Q1 S1;
  // docs/adr/0076.
  "crates/tine-render/src/quick_share.rs": { sites: 1, approval: "Martin 2026-10-18 D-20261018-Q1 S1 (in-memory gzip); docs/adr/0076" },
  // Bench-only NDJSON event log: written only when TINE_BENCH_EVENTS names a
  // path, never read back by Tine, absent in normal use (docs/bench-storage-ab.md
  // on og-storage-perf-ab). Not a persisted format.
  "crates/tine-base/src/bench_events.rs": { sites: 1, approval: "Martin 2026-10-11 (\"ok\" to approved-writer, not a format); storage s3 gate-2 A/B" },
  // The one prepared.json write of the share inbox; producers are native
  // code outside this census, and they never write the graph.
  "src-tauri/src/share_inbox.rs": { sites: 2, approval: "Martin 2026-10-10 (Rule 8 new persisted format: share-inbox); docs/adr/0073. Second site: the commit tombstone inside that format (review round 2, manager-specified)" },
  // Compiled executable resource in a private temporary directory, removed on
  // exit; no durable layout or graph state. Uses the existing audited writer.
  // CLI slice 1: none is a persisted format. Martin 2026-10-13 ("ok" to TM3.1).
  // A reply line on the owner's local socket (IPC, never stored).
  "crates/tine-owner/src/wire.rs": { sites: 1, approval: "Martin 2026-10-13: CLI owner socket reply, not a persisted format" },
  "crates/tine-owner/src/endpoint.rs": { sites: 1, approval: "Martin 2026-10-13: CLI owner socket reply, not a persisted format" },
  // The command's answer on stdout.
  "crates/tine-owner/src/terminal.rs": { sites: 1, approval: "Martin 2026-10-13: CLI stdout output, not a persisted format" },
  // The detached serve's stderr capture, emptied past 1 MiB (serve.rs bound_start_log); read only to report a failed start.
  "crates/tine-owner/src/client.rs": { sites: 1, approval: "Martin 2026-10-13: tine serve start log, bounded diagnostic, not a persisted format" },
  // CLI slice 3 git runs: git's own index file, under git's index.lock protocol
  // (create_new lock + write_all + rename, with a scratch copy for libgit2 to
  // read). Git's format in .git, not a Tine format; never a graph file.
  "crates/tine-owner/src/git_run.rs": { sites: 4, approval: "docs/adr/0078, CLI run Git metadata" },
  // Git autocommit (ADR 0078 slice 1): the chunked copy of a staged file into
  // libgit2's blob writer, i.e. a git object in .git (git's format, not Tine's;
  // never a graph file). Same category as git_run's CL4 entry.
  "crates/tine-owner/src/git_autocommit.rs": { sites: 1, approval: "docs/adr/0078, autocommit Git objects" },
  "crates/tine-owner/src/git_way_out.rs": { sites: 1, approval: "docs/adr/0078 §4, ignore files in a scratch folder inside .git, removed at once, not a persisted format" },
  "src-tauri/src/youtube_identity.rs": { sites: 1, approval: "Martin's OG-QBY native YouTube identity task; temporary bundled WebProcess module, no new persisted format" },
});

export function checkFormatCount(formats = PERSISTED_FORMATS) {
  if (formats.length !== PINNED_FORMAT_COUNT || new Set(formats).size !== formats.length) {
    throw new Error(`OG-RULES Rule 8: persisted-format count is pinned at ${PINNED_FORMAT_COUNT}; a new format needs an ADR and Martin's approval.`);
  }
}

// Catch new low-level writer sites, including a new format that has not yet
// been entered in the census. Existing generic writers are audited by callers
// in the census. Counts are per file, so moving a writer needs a census update.
const writePattern = /(?:\b(?:fs|std::fs|tokio::fs)::(?:write|copy|rename)\s*\(|\b(?:File::create|io::copy|std::io::copy|atomic_write|atomic_write_new|atomic_write_with_check|write_payload|write_manifest|write_all)\s*\(|\.create_new\(true\)|\.writeFile\s*\(|\b(?:localStorage|sessionStorage)\.setItem\s*\()/g;
export function writerSiteCounts(source) {
  return [...productionSource(source).matchAll(writePattern)].length;
}

export function checkWriterSites(current, baseline, approved = APPROVED_WRITER_SITES) {
  const failures = [];
  for (const [file, count] of Object.entries(current)) {
    const allowed = (baseline[file] ?? 0) + (approved[file]?.sites ?? 0);
    if (count > allowed) failures.push(`${file}: ${allowed} → ${count} writer sites`);
  }
  if (failures.length) throw new Error(`OG-RULES Rule 8: a new format needs an ADR and Martin's approval. Review new writer sites and the persisted-format census:\n${failures.join("\n")}`);
}

export function readWriterSiteCounts(root) {
  const baseline = Object.fromEntries(filesAtBase(root).map((file) => [file, writerSiteCounts(execFileSync("git", ["show", `${BASE}:${file}`], { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 }))]));
  // QBC moved the two existing device-local width writes out of ui.ts.
  // Transfer their allowance; neither the total nor the persisted formats grow.
  baseline["src/ui.ts"] -= 2;
  baseline["src/sidebarSizing.ts"] = 2;
  // QF3b moved stage-2 verification, with its five test-fault writes of
  // simulated external edits, out of transaction.rs. Transfer their allowance.
  baseline["crates/tine-store/src/transaction.rs"] -= 5;
  baseline["crates/tine-store/src/transaction/read_checks.rs"] = 5;
  // The refused-link-scheme list and export scheme partitions moved into
  // tine-names. Its build script writes generated Rust into OUT_DIR — a build
  // output, not a persisted format.
  baseline["src-tauri/build.rs"] -= 1;
  baseline["crates/tine-names/build.rs"] = 1;
  // The window's twelve localStorage writes moved into the preference door, which writes through one site.
  for (const [file, sites] of [["src/ui.ts", 2], ["src/sidebarSizing.ts", 2], ["src/zoom.ts", 1], ["src/graph.ts", 1],
    ["src/references/view/ExportModal.tsx", 1], ["src/references/view/LinkedReferences.tsx", 1], ["src/components/Macro.tsx", 1],
    ["src/pdf/view/PdfExportDialog.tsx", 1], ["src/pdf/view/PdfViewer.tsx", 1], ["src/components/Settings.tsx", 1]]) {
    baseline[file] -= sites;
  }
  baseline["src/prefs/index.ts"] = 1;
  // The shared leaf utilities and the file-write recipe moved into their own
  // crates, tine-base and tine-files. Transfer each moved file's allowance.
  for (const [from, to] of [
    ["crates/tine-store/src/bench_events.rs", "crates/tine-base/src/bench_events.rs"],
    ["crates/tine-store/src/atomic_file.rs", "crates/tine-files/src/atomic_file.rs"],
    ["crates/tine-store/src/no_replace.rs", "crates/tine-files/src/no_replace.rs"],
    ["crates/tine-store/src/directory_durability.rs", "crates/tine-files/src/directory_durability.rs"],
  ]) {
    baseline[to] = (baseline[to] ?? 0) + (baseline[from] ?? 0);
    baseline[from] = 0;
  }
  // finish-17a moved the four existing low-level file-writer helpers whole out of
  // model.rs into model/write_rules.rs for the write door. Transfer their allowance;
  // neither the total nor the persisted formats grow.
  baseline["crates/tine-store/src/model.rs"] -= 4;
  baseline["crates/tine-store/src/model/write_rules.rs"] = 4;
  // Backup restore moved from tine-store to tine-pagehost, its no-replace create
  // staying behind the store's RestoreSession. Transfer the four sites it had;
  // neither the total nor the persisted formats grow.
  baseline["crates/tine-store/src/restore.rs"] -= 4;
  baseline["crates/tine-pagehost/src/restore.rs"] = 3;
  baseline["crates/tine-store/src/store/restore.rs"] = 1;
  // Engine split (finish-17a): transfer the write engine's baseline writer-site
  // allowance into crates/tine-engine; neither the total nor persisted formats grow.
  for (const file of Object.keys(baseline)) {
    const moved = file.match(/^crates\/tine-store\/src\/(transaction\.rs|transaction\/.*)$/);
    if (moved) {
      baseline[`crates/tine-engine/src/${moved[1]}`] = (baseline[`crates/tine-engine/src/${moved[1]}`] ?? 0) + (baseline[file] ?? 0);
      baseline[file] = 0;
    }
  }
  const current = Object.fromEntries(currentFiles(root).map((file) => [file, writerSiteCounts(fs.readFileSync(path.join(root, file), "utf8"))]));
  return { current, baseline };
}

// "is this graph file Org or Markdown" has one answerer,
// `Format::from_path` (crates/tine-outline/src/page_format.rs); TypeScript asks it
// through the wasm `page_file_format` (`formatOfFile`) or reads a page DTO's
// `format`. A production `ends_with(".org")`, `endsWith(".org")` or `\.org$`
// regex is a second copy of that rule. Other spellings (`extension() ==
// Some("org")`) are out of this guard's reach.
const orgExtensionPattern = /\bends_?with\(\s*["']\.org["']\s*\)|\\\.org\$/gi;
export function orgExtensionSites(source) {
  return [...productionSource(source).matchAll(orgExtensionPattern)].length;
}

export function checkOrgExtensionSites(current) {
  const failures = Object.entries(current).filter(([, count]) => count > 0).map(([file, count]) => `${file}: ${count}`);
  if (failures.length) throw new Error(`A graph file's format is Format::from_path's answer (TypeScript: formatOfFile or the page DTO's format), never a copy of its extension rule:\n${failures.join("\n")}`);
}

export function readOrgExtensionSites(root) {
  return Object.fromEntries(currentFiles(root).filter((file) => file.endsWith(".rs") || file.endsWith(".ts") || file.endsWith(".tsx"))
    .map((file) => [file, orgExtensionSites(fs.readFileSync(path.join(root, file), "utf8"))]));
}
