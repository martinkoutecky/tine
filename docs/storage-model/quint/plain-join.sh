#!/bin/bash
# Checks plain-join.qnt: the rule holds in random runs, and fails with each part of it taken out.
#   npm ci && ./plain-join.sh        SAMPLES=n runs a start, SEED=n, JOBS=n at once, QUINT=path of quint
cd "$(dirname "$0")" || exit 1
export QUINT=${QUINT:-./node_modules/.bin/quint} SAMPLES=${SAMPLES:-1500} SEED=${SEED:-7}
one() { # module, start, what is asked, holds|fails
  local out got
  out=$("$QUINT" run plain-join.qnt --main "$1" --init "$2" --invariant "$3" --backend typescript \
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
  for start in init halfWay staleReader sectionBack halfShown; do echo "real $start safe holds"; done
  # A half-written text as a side of the join.
  for start in init halfShown; do echo "takesHalf $start halfIsNoSide fails"; done
  # A window that names the host's version with its own older text, as Tine did before.
  echo "oldWindow init named_ fails"
  for broken in oldWindow takesAny forgets guessesAll remakesAll; do echo "$broken init safe fails"; done
  for start in halfWay staleReader; do echo "noWait $start safe fails"; done
  echo "noProof sectionBack safe fails"
  # A host with two windows: the rule is for one.
  echo "twoWindows halfShown safe fails"
  # These say "this never happens": they must fail, or the runs reach too little to show anything.
  for never in neverHalfSent neverTypedOn; do echo "real halfShown $never fails"; done
  echo "real halfWay neverClosedWaiting fails"
} | xargs -P "${JOBS:-4}" -L 1 bash -c 'one "$@"' one || exit 1
for module in real twoWindows; do
  "$QUINT" test plain-join.qnt --main $module --backend typescript --match 'Test$' || exit 1
done
