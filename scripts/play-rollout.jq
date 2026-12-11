# The track update play-admin.yml commits for `rollout` and `halt` (tested by scripts/test-store-admin.mjs).
# Input: the track as Play returns it. Arguments: $vc the release's version code, $action rollout|halt,
# $pct 1..100. Only the named release changes, except that a release completed at 100% replaces the track's
# earlier completed release. Country targeting exists only on a staged (inProgress) release.
def mine: (.versionCodes // []) | index($vc);
if $action == "halt" then
  .releases |= map(if mine then
    (if .status == "inProgress" then .status = "halted" | del(.countryTargeting)
     else error("release \($vc) is \(.status), not a staged rollout") end)
  else . end)
elif ($pct | tonumber) == 100 then
  .releases |= map(if mine then .status = "completed" | del(.userFraction) | del(.countryTargeting)
                   elif .status == "completed" then empty
                   else . end)
else
  .releases |= map(if mine then
    (if (.status == "inProgress" or .status == "halted" or .status == "draft")
     then .status = "inProgress" | .userFraction = (($pct | tonumber) / 100)
     else error("release \($vc) is \(.status); a staged percentage applies only to a draft, staged or halted release") end)
  else . end)
end
