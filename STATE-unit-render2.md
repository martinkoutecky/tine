# STATE — batch/unit-render2 (Round 2: review HOLD 2 on 96c9420fa)

- Landing base (`origin/develop`): `74d6a3354771f95e75661fda7dc7c66ee2942061`
- Branch HEAD before Round 2 edits: `96c9420fa664573b616e2a3f69f4086cfdc61df4`

## Step log
- [done] Step 1: Fail-before proof for F1 (`export_snippets_follow_the_shared_sanitizer_policy` failed on `96c9420fa`: live `<a href="javascript:alert(1)">js-link</a>`).
- [done] Step 2: Fixed F1 (`StaticHooks::export_snippet` in `crates/tine-graph-features/src/render.rs` sanitizes `"html"` export snippets via `tine_core::html_sanitize::sanitize`); pass-after verified across static publish, print/PDF, and sheet exports in Markdown + Org.
- [done] Step 3: Fixed F2 (`visit_block_properties` calls `swallowed_rows::visit_author_facet`; deleted dead `pub fn extend_author_facet`, its re-export in `block_regions.rs`, and its `public-api.txt` entry).
- [done] Step 4: Fixed F3 (`docs/adr/0019-raw-html-sanitizer.md` updated from deleted `body_html`/`decorate` to `StaticHooks::hiccup_rendered`, `StaticHooks::export_snippet`, and `StaticHooks::external_link_open`). Audited F5 (skipped: not accidental).
- [done] Step 5: Write-set escape in `crates/tine-store/src/store/checkpoint.rs` (`PARSER`: `"lsdoc v0.5.17"` -> `"lsdoc v0.5.18"` per ADR 0070 / `the_parser_tag_matches_the_lsdoc_pin`). `cargo fmt --all --check` ok; `scripts/check-crate-api.sh --bless` ok (`api rules: ok`, `crate checks: ok`); `npm run build:wasm` + `scripts/check-wasm-pin.mjs` ok (`src/render/wasm`: 1,715,895 / 1,717,898 B; `src/render/wasm-core`: 4,961,144 / 4,966,845 B; `lsdoc v0.5.18`).
- [done] Step 6:
  - `tine-deletes-check`: `Deletes check ok (9 promised deletion(s))`
  - `tine-deciders`: `render` `witness_gone=4` (`live_body=10`), `W-render` `witness_gone=5` (`live_body=15`)
  - `prod-lines.py`: `rust 151921 window 103189 total 255110` vs base `74d6a3354` (`rust 152109 window 103166 total 255275`) -> **`-165`** (`rust -188, window +23`)
  - Window harness: `controls driven 86; same 80; listed 6; finding 0`
  - Native harness: `controls driven 19; same 17; listed 2; finding 0` (+ adversarial MD/Org publish+print probe: 0 leaks)
  - `npx tsc --noEmit`: exit 0
  - `npm run check:window`: 13/13, 0 dependency violations
  - Full Node Vitest: `698 passed | 3 skipped (701)`, `6703 passed | 5 skipped (6708)`, `0 failed`
  - Full Render Vitest: `748 passed (748)`, `9965 passed | 4 skipped (9969)`, `0 failed`
  - Full Rust workspace (`cargo test --offline --workspace -j 1`): `50 suites, 6041 passed, 62 ignored, 0 failed`
- [done] Step 7: Wrote `RECEIPT-unit-render2.md` and `.lane-result-unit-render2.json`.
