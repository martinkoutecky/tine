#!/bin/bash
# Checks the join of a page (crates/tine-text/src/join.rs) against the rule proved in docs/block-text-model/lean.
# 1. Lean accepts the proofs, without `sorry` and with no axiom but Lean's own three.
# 2. The Rust join runs on small pages and on random edits of larger ones, in Markdown and Org; Lean computes each
#    page again by the proved rule and compares.
# JOIN_EVERY=n takes one of n small pages (default 40; 1 takes all), JOIN_RANDOM the number of random ones.
# Needs Lean's version in docs/block-text-model/lean/lean-toolchain (elan finds it), and a C compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
out=${JOIN_OUT:-$root/target/join-check}
mkdir -p "$out"

cd docs/block-text-model/lean
if grep -n -w "sorry\|admit\|native_decide" Join.lean; then
  echo "Join.lean leaves something unproved" >&2
  exit 1
fi
lean -o "$out/Join.olean" -i "$out/Join.ilean" -c "$out/Join.c" Join.lean > "$out/proofs.txt" || { cat "$out/proofs.txt" >&2; exit 1; }
rests=$(grep -c "axioms" "$out/proofs.txt")
echo "$rests theorems proved"
if grep "depends on axioms" "$out/proofs.txt" | sed 's/.*\[//; s/\]//' | tr ',' '\n' | tr -d ' ' |
  grep -v -x "propext\|Classical.choice\|Quot.sound"; then
  echo "a proof rests on another axiom" >&2
  exit 1
fi
LEAN_PATH=$out lean -c "$out/Check.c" Check.lean
leanc -O2 -o "$out/check" "$out/Join.c" "$out/Check.c"

cd "$root"
export JOIN_CASES=$out/cases JOIN_PARTS=${JOIN_PARTS:-4}
# Not --release: that builds slowly, with one unit per crate.
cargo test -p tine-text --lib -- --ignored --exact join::rule_tests::write_the_cases --nocapture | grep "^part\|^test result"
failed=0
pids=()
for part in $(seq 0 $((JOIN_PARTS - 1))); do
  "$out/check" < "$out/cases.$part" & pids+=($!)
done
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
exit $failed
