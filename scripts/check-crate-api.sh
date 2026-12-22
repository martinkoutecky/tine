#!/usr/bin/env bash
# Interface checks for the Rust crates: scripts/check-crate-api.sh [--bless]
#
# 1. Public interface. The public items of every workspace crate under crates/ except those in NOT_CHECKED, as
#    text (cargo-public-api over the rustdoc JSON), must equal crates/<crate>/public-api.txt. A change fails
#    with the diff. If the change is meant, rerun with --bless and commit the updated file. A new crate is
#    checked from its first run: --bless writes its file.
# 2. Raw material. scripts/arch/api-rules.tsv names the types and accessors an owner crate keeps to itself;
#    no other crate's interface may show them, except the exact lines in scripts/arch/api-allow.tsv (the
#    existing debt, which may only shrink). --bless still runs this step. A re-export line carries its
#    target (`pub use <path> -> <target>`, scripts/arch/reexports.py), so a rule sees what it re-exports;
#    the rules cannot see a `pub extern crate`, the items inside a re-exported module, crate or glob of
#    another crate, a target printed as `?`, or which target is whose when two re-exports print at one path.
# 3. Bans. clippy.toml lists items that only their owner may call or name. The crates in BAN_CRATES are
#    checked against it (an owner crate is left out). An owner module inside a checked crate carries
#    #![allow(clippy::disallowed_methods, clippy::disallowed_types)] and is listed in
#    scripts/arch/ban-owners.txt: no other file may allow or expect these lints or their groups. A
#    clippy.toml path that names nothing is an error, not a warning.
#
# Tools: the pinned Rust toolchain (scripts/env.sh) and cargo-public-api $CPA_VERSION, the release that reads
# the rustdoc JSON format that toolchain writes (format 57, rustc 1.96). Install it into the toolchain once:
#   source scripts/env.sh && cargo install cargo-public-api@0.52.0 --locked
# On a toolchain bump: install the cargo-public-api release that reads the new rustdoc JSON format, set
# CPA_VERSION to it, and rerun with --bless (the printed form of some items can change).
#
# Rustdoc JSON is unstable output; RUSTC_BOOTSTRAP=1 unlocks it on the stable toolchain. Cargo fingerprints
# that variable, so the script builds in its own target dir (CRATE_CHECK_TARGET_DIR, default
# target/crate-checks) instead of making the normal build rebuild its dependencies.

# Not checked: lsdoc-wasm, wasm32 only; its interface is the JavaScript one the window loads, which the
# committed lsdoc WASM contract checks.
NOT_CHECKED=(lsdoc-wasm)
BAN_CRATES=(tine-index tine-pagehost tine-query tine-graph-features tine-interface tine-ops tine-render)
CPA_VERSION=0.52.0

ROOT=$(cd "$(dirname "$0")/.." && pwd)
# shellcheck source=/dev/null
source "$ROOT/scripts/env.sh"
set -euo pipefail
ARCH=$ROOT/scripts/arch
cd "$ROOT"
bless=
case ${1:-} in --bless) bless=1 ;; "") ;; *) echo "usage: $0 [--bless]" >&2; exit 2 ;; esac

found=$(cargo-public-api --version 2>/dev/null || true)
if [ "$found" != "cargo-public-api $CPA_VERSION" ]; then
  echo "need cargo-public-api $CPA_VERSION (found: ${found:-none})." >&2
  echo "install: source scripts/env.sh && cargo install cargo-public-api@$CPA_VERSION --locked" >&2
  exit 2
fi

CRATES=()
while IFS= read -r crate; do CRATES+=("$crate"); done < <(cargo metadata -q --no-deps --format-version 1 |
  python3 -I -c 'import json, os, sys
m = json.load(sys.stdin)
skip = set(sys.argv[1:])
for p in m["packages"]:
    d = os.path.relpath(os.path.dirname(p["manifest_path"]), m["workspace_root"])
    if p["id"] in m["workspace_members"] and d.startswith("crates/") and p["name"] not in skip:
        print(p["name"])' "${NOT_CHECKED[@]}")
[ "${#CRATES[@]}" -gt 0 ] || { echo "no workspace crates under crates/" >&2; exit 2; }

export RUSTC_BOOTSTRAP=1
export CARGO_TARGET_DIR=${CRATE_CHECK_TARGET_DIR:-$ROOT/target/crate-checks}
out=$CARGO_TARGET_DIR/checks
mkdir -p "$out"
status=0

snapshots=()
for crate in "${CRATES[@]}"; do
  if ! cargo rustdoc -q -p "$crate" --lib -- -Z unstable-options --output-format json 2>"$out/rustdoc.log"; then
    cat "$out/rustdoc.log" >&2
    exit 1
  fi
  json=$CARGO_TARGET_DIR/doc/${crate//-/_}.json
  cargo-public-api public-api --rustdoc-json "$json" -ss | python3 -I "$ARCH/reexports.py" "$json" >"$out/$crate.txt"
  want=crates/$crate/public-api.txt
  if [ -n "$bless" ]; then
    cp "$out/$crate.txt" "$want"
  elif ! diff -u "$want" "$out/$crate.txt"; then
    echo "The public interface of $crate changed (diff above). If that is meant: $0 --bless, and commit $want."
    status=1
  fi
  snapshots+=("$crate=$out/$crate.txt")
done
python3 -I "$ARCH/api_rules.py" "$ARCH/api-rules.tsv" "$ARCH/api-allow.tsv" "${snapshots[@]}" || status=1

packages=()
for crate in "${BAN_CRATES[@]}"; do packages+=(-p "$crate"); done
if ! cargo clippy -q --no-deps "${packages[@]}" --lib -- \
    -A clippy::all -D clippy::disallowed_methods -D clippy::disallowed_types 2>"$out/clippy.log"; then
  cat "$out/clippy.log"
  echo "A banned item (clippy.toml) is used outside its owner; ask the owner for the answer instead."
  status=1
fi
if grep -q "does not refer to a reachable" "$out/clippy.log"; then
  grep -A3 "does not refer to a reachable" "$out/clippy.log"
  echo "clippy.toml names a path that does not exist; correct the entry."
  status=1
fi

# Whole files (grep -z), so an attribute spread over lines or with a comment before its `(` counts too.
lints='(allow|expect)(\s|//[^\n]*|/\*(?s:.*?)\*/)*\([^)]*clippy::(all|style|disallowed_methods|disallowed_types)\b'
owners=$(grep -v '^#' "$ARCH/ban-owners.txt" | grep . || true)
strays=$(git ls-files -z -co --exclude-standard -- '*.rs' | xargs -0 -r grep -lzP "$lints" |
  grep -vxF -e "${owners:-//}" || true)
if [ -n "$strays" ]; then
  echo "$strays"
  echo "Only the owner files in scripts/arch/ban-owners.txt may allow the ban lints (listed above)."
  status=1
fi

[ "$status" -eq 0 ] && echo "crate checks: ok"
exit "$status"
