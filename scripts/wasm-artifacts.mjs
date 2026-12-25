import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const root = resolve(fileURLToPath(new URL("..", import.meta.url)));

// Fixed size ceilings, about 0.5% above the committed modules (1,551,997 and
// 4,631,781 bytes on 2026-11-22): wasm-opt's output differs by a few hundred
// bytes between hosts (CI, F-Droid), and every build path applies the same
// ceiling. Growth past one is a decision, not an automatic raise.
// 2026-11-23, browser core slice 5a: the core ceiling moved to 4,768,000 for the
// mock's edit API (measured: submit through the one page serializer 54.7k,
// file replace 36.1k, five shared answers 20.3k; tine-agents
// subagent-tasks/notes/browser-core-5a-size.md). No trim fits the old ceiling
// without a second serializer.
// 2026-11-24, local-target owner: the core ceiling moved to 4,794,000 (about
// 0.5% above the measured 4,770,096) for the one owner of link targets
// (crates/tine-index/src/local_target.rs, about 12k of code). Both modules must
// export it (src/browserCoreParser.test.ts); trimming its code saved 1.1k of the
// 2.3k overshoot, and no further trim fits without dropping a rule.
// 2026-11-28, drawer delimiters: the parser ceiling moved to 1,570,000 (about
// 0.5% above the vendored 1,562,761) for lsdoc v0.5.13's drawer spans and the
// writers' guards that use them (about 2.9k); dropping a sort, a collect and a
// trim saved 4.6k of the first build's overshoot.
// 2026-11-30, the tine-text crate: the core ceiling moved to 4,801,000 (the module
// measures 4,800,634 with tine-text's reader, lsdoc v0.5.16).
// 2026-12-02, the page-name key moved to the names crate: the parser ceiling moved to 1,597,630 and the core ceiling to 4,827,099 (measured 1,596,630 and 4,826,099).
// The shared task vocabulary measures 1,596,493 parser bytes and 4,826,449
// browser-core bytes.
export const wasmArtifacts = [
  // 2026-12-04: NameIndex builds measured 1,693,772 and 4,905,463 bytes.
  // 2026-12-06: the built-in key list merged with the macro classifier measured 1,694,936 bytes; the ceiling is the measured size.
  // Shared BMP and AVIF labels measured 1,695,007 parser bytes.
  // Shared visible tag names and source spans measured 1,697,049 parser bytes on the merge.
  // Page-header placement and replay in the outline kernel measured 1,704,928 parser bytes on the merge.
  // Sheet key identity batches carry the new-line fallback permission for space-named fields.
  // Outline paste identity measured 1,728,609 parser bytes on the merge.
  // The shared authored line projection and its window bridge measured 1,734,307 parser bytes on the merge.
  // lsdoc v0.5.17 destination-span pin measured 1,713,178 parser bytes on the merge.
  // Effective block properties, nested reference ranges, and refused URL scheme exports measured 1,715,898 parser bytes on the merge.
  // Rust paste_outline and lsdoc::parse_outline moved into lite wasm (text unit 3): 1,730,480 parser bytes on the merge.
  // The export's colour rule (html_sanitize) and the pages moved since: 1,734,108 parser bytes on the merge (WSM: measured + 2,000).
  // Drawer bytes taken from the parser, merged with develop: 1,747,386 parser bytes (WSM: measured + 2,000).
  { dir: "src/interface/wasm", feature: null, maxBytes: 1_749_386 },
  // 2026-12-05: The journal selector and feed measured 4,912,842 bytes. Ceiling 4,913,842.
  // Advanced query scopes measured 1,694,994 parser and 4,938,063 core bytes.
  // Served graph reads and the optional execution day measured 4,942,743 core bytes on the merge.
  // Shared visible tag names and source spans measured 4,943,446 core bytes on the merge.
  // Page-header placement and replay in the outline kernel measured 4,951,298 core bytes on the merge.
  // Property key admission with the shared layout rule measured 4,953,613 core bytes on the merge.
  // Outline paste identity measured 4,977,785 core bytes on the merge.
  // Shared authored lines and native breadcrumb labels measured 4,985,018 core bytes on the merge.
  // Replacing hand-written introsort in PhysicalClaims/DayIndex with slice::sort_unstable_by measured 4,964,845 core bytes.
  // text unit 3 save_page and unified pair_lines measured 4,971,566 core bytes.
  // Text unit 3 on the merge: 4,974,200 core bytes (WSM: measured + 2,000).
  // Row 17c lanes A and C on the merge: 4,976,851 core bytes (WSM: measured + 2,000).
  // Outline stamps on pages, result groups and hits, on the merge: 4,981,975 core bytes (WSM: measured + 2,000).
  // The same rebuild: 4,986,097 core bytes (WSM: measured + 2,000).
  // Definition lists, byte marks and the page icon in the text crate, on the merge with the rename step: 4,985,115 core bytes (WSM: measured + 2,000).
  // A split save keeps the keys of the blocks it wrote: 4,989,800 core bytes (WSM: measured + 2,000).
  // The property writer takes a drawer's closer from the parser: 5,001,145 core bytes (WSM: measured + 2,000).
  // Merged with develop (both modules regenerated): 5,002,531 core bytes (WSM: measured + 2,000).
  { dir: "src/interface/wasm-core", feature: "core", maxBytes: 5_004_531 },
];

/** The one size check for a vendored module, used before regeneration writes
 *  and by the shipping guard. */
export function assertWithinCeiling(dir, bytes, maxBytes) {
  if (bytes > maxBytes) throw new Error(`${dir}: ${bytes} Wasm bytes exceed the ${maxBytes}-byte ceiling`);
}

export function readLsdocTag() {
  const manifests = ["tine-index", "tine-text", "tine-names", "tine-query", "lsdoc-wasm", "tine-graph-features", "tine-ops", "tine-render"];
  const tags = manifests.map((name) => {
    const rel = `crates/${name}/Cargo.toml`;
    const pin = readFileSync(join(root, rel), "utf8").match(/lsdoc\s*=\s*\{[^}]*\btag\s*=\s*"([^"]+)"/);
    if (!pin) throw new Error(`could not find lsdoc tag in ${rel}`);
    return pin[1];
  });
  if (!tags.every((tag) => tag === tags[0])) {
    throw new Error(`lsdoc pin mismatch: ${manifests.map((name, i) => `${name}=${tags[i]}`).join(", ")}`);
  }
  return tags[0];
}
