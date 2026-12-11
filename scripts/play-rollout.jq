# The track update play-admin.yml commits for `rollout` and `halt` (tested by scripts/test-store-admin.mjs), and
# the one place that decides which releases the update keeps. Input: the track as Play returns it. Arguments: $vc
# the release's version code, $action rollout|halt, $pct 1..100. Only the named release changes, except that a
# release completed at 100% replaces the track's earlier completed release. Tine ships one bundle per release, so
# a track with a multi-bundle release is left to the Play Console (completing could drop a bundle still serving
# some devices), and so is a named release Play returns with country targeting. Completing retires the earlier
# completed release, as the Console's completion does. That is safe only while each new bundle serves every
# device an older one did: every Play bundle so far is arm64 with minSdk 24 and no required device feature, and
# scripts/test-store-admin.mjs pins those inputs, so a release that changes them is completed in the Console.
def mine: (.versionCodes // []) | index($vc);
def code: (.versionCodes // []) | map(tonumber) | max // 0;
if ([.releases[]? | select(mine)] | length) != 1 then error("the track has no single release with version code \($vc)") else . end |
if any(.releases[]; (.versionCodes // []) | length > 1) then error("a release on this track has several bundles; change it in the Play Console") else . end |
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
  .releases as $all |
  .releases |= map(if mine then
    (if .status == "halted" and .userFraction == null
        and ($all | any(.[]; .status == "inProgress" and code > ($vc | tonumber)))
     then error("release \($vc) was completed before it was halted and a newer rollout has started; Play resumes it only to 100%")
     elif (.status == "inProgress" or .status == "halted" or .status == "draft")
     then .status = "inProgress" | .userFraction = (($pct | tonumber) / 100)
     else error("release \($vc) is \(.status); a staged percentage applies only to a draft, staged or halted release") end)
  else . end)
end
