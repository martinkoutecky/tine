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
// (crates/tine-core/src/local_target.rs, about 12k of code). Both modules must
// export it (src/browserCoreParser.test.ts); trimming its code saved 1.1k of the
// 2.3k overshoot, and no further trim fits without dropping a rule.
// 2026-11-28, drawer delimiters: the parser ceiling moved to 1,570,000 (about
// 0.5% above the vendored 1,562,761) for lsdoc v0.5.13's drawer spans and the
// writers' guards that use them (about 2.9k); dropping a sort, a collect and a
// trim saved 4.6k of the first build's overshoot.
// 2026-11-29, one reader of a block's id and fold: the parser ceiling moved to
// 1,580,800 and the core ceiling to 4,826,600 (about 0.5% above the measured
// 1,572,626 and 4,804,306) for crates/tine-outline/src/block_identity.rs, the
// reopen read paste and the native reader share, and its window export (about
// 5.3k in the parser module, 4.8k in core; stubbing the read alone gives back
// 5.2k). A derived struct is 0.3k smaller than a tuple or `json!`; dropping the
// line-ending normalization (0.4k) or the no-key prefilter (0.1k) would change
// the read or its cost, and no smaller trim reaches the old ceilings.
// 2026-11-30, paste asks the owner: the parser ceiling moved to 1,609,900 and the
// core ceiling to 4,839,400 (about 1 KB above the measured 1,608,816 and
// 4,838,314) for the paste exports the window now asks instead of reading ids
// itself (paste_plan_json, outline_paste_ids_json; about 23k unoptimized) and the
// planner behind them. Dropping both exports still leaves the modules over the
// old ceilings.
export const wasmArtifacts = [
  { dir: "src/render/wasm", feature: null, maxBytes: 1_609_900 },
  { dir: "src/render/wasm-core", feature: "core", maxBytes: 4_839_400 },
];

/** The one size check for a vendored module, used before regeneration writes
 *  and by the shipping guard. */
export function assertWithinCeiling(dir, bytes, maxBytes) {
  if (bytes > maxBytes) throw new Error(`${dir}: ${bytes} Wasm bytes exceed the ${maxBytes}-byte ceiling`);
}

export function readLsdocTag() {
  const manifests = ["tine-core", "tine-outline", "tine-text", "tine-query", "lsdoc-wasm", "tine-graph-features"];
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
