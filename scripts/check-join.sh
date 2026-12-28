#!/bin/bash
# Checks the join of a page (crates/tine-text/src/join.rs, diff.rs) against the rule proved in docs/block-text-model/lean.
# 1. Lean accepts the proofs, without `sorry` and with no axiom but Lean's own three.
# 2. Lean computes every page again that the crate joined, by the proved rule: all small pages, and JOIN_RANDOM (5,000)
#    random edits of larger ones in Markdown and Org.
# 3. On JOIN_RANDOM random pages, read by the real parser, no written word is gone and no `id::` stands twice.
# 4. With each rule of the join broken in turn, one of these, or an example page, says so. (JOIN_FAULTS= skips it.)
# The crate has neither a trace nor a switch to break it: join-check/hooks.py puts both into a copy in target/join-check.
# Needs Lean's version in docs/block-text-model/lean/lean-toolchain (elan finds it), python3 and a C compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD kit=$PWD/scripts/join-check out=$PWD/target/join-check
export N=${JOIN_RANDOM:-5000} JOBS=${JOBS:-4}
mkdir -p "$out/kit/src"

cd docs/block-text-model/lean
if grep -n -w "sorry\|admit\|native_decide" Join.lean; then
  echo "Join.lean leaves something unproved" >&2
  exit 1
fi
lean -o "$out/Join.olean" -i "$out/Join.ilean" -c "$out/Join.c" Join.lean > "$out/proofs.txt" || { cat "$out/proofs.txt" >&2; exit 1; }
if ! grep -q "axioms" "$out/proofs.txt" ||
  grep "depends on axioms" "$out/proofs.txt" | sed 's/.*\[//; s/\]//' | tr ',' '\n' | tr -d ' ' | grep -v -x "propext\|Classical.choice\|Quot.sound"; then
  echo "a proof rests on another axiom, or Lean named none" >&2
  exit 1
fi
LEAN_PATH=$out lean -c "$out/Check.c" Check.lean
leanc -O2 -o "$out/check" "$out/Join.c" "$out/Check.c"
echo "proofs: $(grep -c axioms "$out/proofs.txt") theorems"

cd "$root"
rm -rf "$out/tree"
mkdir -p "$out/tree"
git ls-files -co --exclude-standard -z Cargo.toml Cargo.lock crates src-tauri | xargs -0 cp --parents -t "$out/tree"
text=$out/tree/crates/tine-text
python3 "$kit/hooks.py" "$text/src"
cp "$kit/join_trace.rs" "$text/src/"
printf '#[cfg(feature = "trace")]\npub mod join_trace;\n' >> "$text/src/lib.rs"
sed -i 's/^\[features\]$/[features]\ntrace = []/' "$text/Cargo.toml"
cp "$kit"/src/*.rs "$out/kit/src/"
sed -i "s|@TREE@|$out/tree|" "$out/kit/src/main.rs"
sed "s|@TREE@|$out/tree|" "$kit/Cargo.toml.in" > "$out/kit/Cargo.toml"
cp Cargo.lock "$out/kit/Cargo.lock"
CARGO_TARGET_DIR=$out/target cargo build --quiet --release --manifest-path "$out/kit/Cargo.toml"
export P=$out/target/release/join-check C=$out/check CASES=$text/tests/fixtures/join-cases.txt

echo "== against the proved rule"
{ seq 0 39 | sed 's/$/ 40/; s/^/small /'; echo "random 11 $N"; } |
  xargs -P "$JOBS" -L 1 bash -c 'set -o pipefail; "$P" "$@" | "$C"' one > "$out/compared.txt" || { cat "$out/compared.txt"; exit 1; }
awk '{ cases += $1; differ += $(NF - 1) } END { print cases " pages, " differ " differences"; exit differ > 0 || cases == 0 }' "$out/compared.txt"

echo "== search for lost text"
"$P" search 1 "$N" | tee "$out/search.txt"
# 1 a written word is gone, 2 an untouched one, 4 a word nobody wrote, 5 an id twice, 6 an id gone, 7 a property twice,
# 8 the page is read otherwise, 9 not the one side's page, 10 and 11 your blocks are not named. The other kinds are
# known: something written alike by both that stands twice, or under one of two bullets.
export KINDS='^  (1|2|4|5|6|7|8|9|9b|10|11) '
if grep -E "$KINDS" "$out/search.txt"; then exit 1; fi

[ "${JOIN_FAULTS-yes}" ] || exit 0
echo "== each rule broken"
fault() {
  lean=$({ BREAK=$1 "$P" random 1 1500; BREAK=$1 "$P" small 0 80; } 2> /dev/null | "$C" | awk '/differences/ { n += $(NF - 1) } END { print n + 0 }')
  cases=$(BREAK=$1 "$P" cases "$CASES" 2> /dev/null || echo stops)
  search=$( (BREAK=$1 "$P" search 1 4000 2> /dev/null || echo "  1 stops") | grep -cE "$KINDS" || true)
  echo "$1: Lean $lean, examples $cases, search $search"
  if [ "$1" = none ]; then [ "$lean$cases$search" = 000 ]; else [ "$lean$cases$search" != 000 ]; fi ||
    { echo "WRONG $1"; exit 1; }
}
export -f fault
{ echo none; sed -n 's/^    ("\([a-z]*\)", "[a-z]*\.rs", .*/\1/p' "$kit/hooks.py" | grep -v '^join$'; } | xargs -P "$JOBS" -I{} bash -c 'fault {}'
