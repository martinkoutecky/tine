# The track update play-admin.yml commits for `rollout` and `halt` (tested by scripts/test-store-admin.mjs).
# Input: the track as Play returns it. Arguments: $vc the release's version code, $action rollout|halt,
# $pct 1..100. Only the named release changes, except that a release completed at 100% replaces the track's
# earlier completed release. Tine's releases carry no country targeting; one that does is refused, so a halt
# and resume can never widen its audience.
def mine: (.versionCodes // []) | index($vc);
def code: (.versionCodes // []) | map(tonumber) | max // 0;
if any(.releases[]; mine and .countryTargeting != null) then error("release \($vc) is country-targeted; change it in the Play Console") else . end |
if $action == "halt" then
  .releases |= map(if mine then
    (if .status == "inProgress" then .status = "halted"
     else error("release \($vc) is \(.status), not a staged rollout") end)
  else . end)
elif ($pct | tonumber) == 100 then
  ($vc | tonumber) as $n |
  if any(.releases[]; .status == "completed" and (mine | not) and code > $n)
  then error("a newer release than \($vc) is already completed") else . end |
  .releases |= map(if mine then .status = "completed" | del(.userFraction)
                   elif .status == "completed" then empty
                   else . end)
else
  .releases |= map(if mine then
    (if (.status == "inProgress" or .status == "halted" or .status == "draft")
     then .status = "inProgress" | .userFraction = (($pct | tonumber) / 100)
     else error("release \($vc) is \(.status); a staged percentage applies only to a draft, staged or halted release") end)
  else . end)
end
