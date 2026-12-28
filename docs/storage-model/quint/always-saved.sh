#!/bin/bash
# Checks always-saved.qnt: the rule holds in random runs, and fails with each part of it taken out.
#   npm ci && ./always-saved.sh        about a minute with four cores; SAMPLES=n runs, SEED=n, QUINT=path of quint
cd "$(dirname "$0")" || exit 1
export QUINT=${QUINT:-./node_modules/.bin/quint} SAMPLES=${SAMPLES:-1500} SEED=${SEED:-1}
one() { # module, start, what must hold (or must fail), holds|fails
  local out
  out=$("$QUINT" run always-saved.qnt --main "$1" --init "$2" --invariant "$3" --backend typescript \
    --max-steps 60 --max-samples "$SAMPLES" --seed "$SEED" 2>&1)
  case "$out" in
    *"[violation]"*) got=fails ;;
    *"[ok]"*) got=holds ;;
    *) got="did not run: $(tail -c 300 <<<"$out")" ;;
  esac
  [ "$got" = "$4" ] && echo "ok      $3 $got in $1 from $2" || { echo "WRONG   $3 in $1 from $2: $got"; exit 1; }
}
export -f one
{
  for start in init halfWay staleReader sectionBack; do echo "real $start safe holds"; done
  # A window that names the host's version with its own older text, as Tine did before.
  for said in named_ typedIsThere wroteIsThere; do echo "oldWindow init $said fails"; done
  echo "takesAny halfWay typedIsThere fails
forgets staleReader typedIsThere fails
guessesAll init removedIsGone fails
remakesAll init wroteIsThere fails
noWait init wroteIsThere fails
noProof sectionBack wroteIsThere fails"
  # These say "this never happens": they must fail, or the runs reach too little to show anything.
  for never in notQuietAfterMuch neverRemade neverToldBack neverAtOnce neverTypedOn; do echo "real init $never fails"; done
} | xargs -P "${JOBS:-4}" -L 1 bash -c 'one "$@"' one || exit 1
"$QUINT" test always-saved.qnt --main real --backend typescript --match 'Test$'
