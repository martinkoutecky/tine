#!/usr/bin/env bash
# The tests of each crate by itself, so that one that does not compile here does not keep the others from running.
set -u
red=""
for c in $(cargo metadata --no-deps --format-version 1 | node -p 'JSON.parse(require("fs").readFileSync(0)).packages.map(p => p.name).filter(n => n != "tine" && n != "conformance").join(" ")'); do
  echo "===== $c"
  if ! cargo test -q --no-run -p "$c"; then red="$red $c:does-not-compile"; continue; fi
  node .github/limit.mjs 25 cargo test --no-fail-fast -p "$c"; e=$?  # one that never ends would keep all after it from running
  [ "$e" = 0 ] || { [ "$e" = 124 ] && red="$red $c:never-ends" || red="$red $c:red"; }
done
echo "===== ${red:-all green}"
[ -z "$red" ]
