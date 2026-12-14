# The track update play-admin.yml commits for `rollout` and `halt` (tested by scripts/test-store-admin.mjs), and
# the one place that decides which releases the update keeps. Input: the track as Play returns it. Arguments: $vc
# the release's version code, $action rollout|halt, $pct 1..100, $retire the completed version codes a completion
# retires ("1,2", or "-" for none; given only when completing, and required then). Only the named release changes, except that a
# release completed at 100% replaces the track's earlier completed release. Tine ships one bundle per release, so
# a track with a multi-bundle release is left to the Play Console (completing could drop a bundle still serving
# some devices), and so is a named release Play returns with country targeting. Completing retires the earlier
# completed release (as Google's API guide completes a stage). That retirement is the operator's decision, made with the
# Play Console's device comparison for the release (which also lets its creator keep the earlier bundle, making
# the release multi-bundle, refused here): a completion names exactly the codes it retires, and anything else on
# the track is refused. The workflow compares no device coverage itself.
def mine: (.versionCodes // []) | index($vc);
def code: (.versionCodes // []) | map(tonumber) | max // 0;
def completing: $action == "rollout" and ($pct | tonumber) == 100;
if completing and ($retire | test("^(-|[0-9]{1,10}(,[0-9]{1,10})*)$") | not)
then error("completing needs retire: the completed version codes it retires, comma-separated, or - for none") else . end |
if (completing | not) and $retire != "" then error("retire applies only to completing (percent 100)") else . end |
if ([.releases[]? | select(mine)] | length) != 1 then error("the track has no single release with version code \($vc)") else . end |
if any(.releases[]; (.versionCodes // []) | length > 1) then error("a release on this track has several bundles; change it in the Play Console") else . end |
if any(.releases[]; mine and .countryTargeting != null) then error("release \($vc) is country-targeted; change it in the Play Console") else . end |
if $action == "halt" then
  .releases |= map(if mine then
    (if .status == "inProgress" then .status = "halted"
     else error("release \($vc) is \(.status), not a staged rollout") end)
  else . end)
elif completing then
  ($vc | tonumber) as $n |
  if any(.releases[]; .status == "completed" and (mine | not) and code > $n)
  then error("a newer release than \($vc) is already completed") else . end |
  ([.releases[] | select(.status == "completed" and (mine | not)) | .versionCodes[] | tonumber] | sort) as $old |
  (if $retire == "-" then [] else $retire | split(",") | map(tonumber) end | sort) as $named |
  # A rerun after a commit whose answer was lost finds the release already completed and nothing left to retire.
  if $old != $named and (($old == [] and any(.releases[]; mine and .status == "completed")) | not)
  then error("completing \($vc) retires \(if $old == [] then "nothing (retire: -)" else "version code(s) \($old | map(tostring) | join(","))" end), not what retire names; name exactly those, once the Play Console's device comparison for this release has been reviewed")
  else . end |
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
