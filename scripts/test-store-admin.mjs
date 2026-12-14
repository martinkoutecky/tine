#!/usr/bin/env node
// Store administration fixtures: the Play rollout transform (scripts/play-rollout.jq) and the App Store
// release script (scripts/app-store-connect-release.mjs) against a stubbed App Store Connect API. Nothing
// here contacts a store. Each App Store case pins the exact request sequence, so a refusal is proven to
// come before the first write.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { IDENTITIES, iosIdentity } from "./lib/app-identity.mjs";

const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), "..");

// --- Play: the track update play-admin.yml commits --------------------------------------------------
const track = {
  track: "production",
  releases: [
    { name: "0.9.3", status: "inProgress", versionCodes: ["9003"], userFraction: 0.2 },
    { name: "0.8.4", status: "completed", versionCodes: ["8004"] },
    { name: "0.9.4", status: "draft", versionCodes: ["9004"] },
  ],
};
function rollout(vc, action, pct, input = track, retire = "") {
  const r = spawnSync("jq", ["-c", "--arg", "vc", vc, "--arg", "action", action, "--arg", "pct", String(pct), "--arg", "retire", retire,
    "-f", path.join(root, "scripts/play-rollout.jq")], { input: JSON.stringify(input), encoding: "utf8" });
  return r.status === 0 ? JSON.parse(r.stdout) : { error: r.stderr };
}
const byCode = (t) => Object.fromEntries(t.releases.map((r) => [r.versionCodes[0], r]));

let t = byCode(rollout("9003", "rollout", 50));
assert.equal(t["9003"].userFraction, 0.5);
assert.equal(t["9003"].status, "inProgress");
assert.equal(t["8004"].status, "completed", "users outside a staged rollout keep the completed release");
assert.equal(t["9004"].status, "draft");

t = byCode(rollout("9003", "rollout", 100, track, "8004"));
assert.equal(t["9003"].status, "completed");
assert.equal(t["9003"].userFraction, undefined);
assert.equal(t["8004"], undefined, "a completed release replaces the earlier completed one");
assert.equal(t["9004"].status, "draft", "completing one release leaves a draft alone");
assert.match(rollout("9003", "rollout", 100).error, /completing needs retire/);
assert.match(rollout("9003", "rollout", 100, track, "8004;x").error, /completing needs retire/);
assert.match(rollout("9003", "rollout", 50, track, "8004").error, /retire applies only to completing/);
assert.match(rollout("9003", "halt", 0, track, "-").error, /retire applies only to completing/);
assert.match(rollout("9003", "rollout", 100, track, "-").error, /retires version code\(s\) 8004, not what retire names/,
  "a completion retires an earlier release only when the dispatch names it");
assert.match(rollout("9003", "rollout", 100, track, "8000").error, /not what retire names/);
const firstRelease = structuredClone(track);
firstRelease.releases.splice(1, 1);
assert.match(rollout("9003", "rollout", 100, firstRelease, "8004").error, /retires nothing \(retire: -\)/);
assert.equal(byCode(rollout("9003", "rollout", 100, firstRelease, "-"))["9003"].status, "completed");
const alreadyDone = { ...track, releases: [{ ...track.releases[0], status: "completed", userFraction: undefined }, track.releases[2]] };
assert.equal(byCode(rollout("9003", "rollout", 100, alreadyDone, "8004"))["9003"].status, "completed",
  "rerunning a completion whose answer was lost reaches the same track");
assert.deepEqual(rollout("9003", "rollout", 100, alreadyDone, "-"), JSON.parse(JSON.stringify(alreadyDone)),
  "that rerun leaves the track unchanged, so the workflow commits nothing");

t = byCode(rollout("9003", "halt", 0));
assert.equal(t["9003"].status, "halted");
assert.equal(t["8004"].status, "completed");

assert.match(rollout("8004", "rollout", 50).error, /is completed/);
assert.match(rollout("8004", "halt", 0).error, /not a staged rollout/);
const targeted = structuredClone(track);
targeted.releases[0].countryTargeting = { countries: ["CZ"], includeRestOfWorld: false };
assert.match(rollout("9003", "halt", 0, targeted).error, /country-targeted/, "a halt and resume must not widen an audience");
assert.match(rollout("9999", "rollout", 50).error, /no single release/);
const multi = structuredClone(track);
multi.releases[1].versionCodes = ["8000", "8004"];
assert.match(rollout("9003", "rollout", 100, multi, "8000,8004").error, /several bundles/, "completing must not drop a bundle still serving devices");
const wasCompleted = structuredClone(track);
wasCompleted.releases[1].status = "halted";
assert.match(rollout("8004", "rollout", 40, wasCompleted).error, /resumes it only to 100%/,
  "a halted completed release resumes only to 100% once a newer rollout has started");
const haltedAlone = structuredClone(wasCompleted);
haltedAlone.releases[0].status = "draft";
assert.equal(byCode(rollout("8004", "rollout", 40, haltedAlone))["8004"].userFraction, 0.4,
  "with no newer rollout, a halted completed release may resume partly");
const newer = structuredClone(track);
newer.releases[2].status = "completed";
assert.match(rollout("9003", "rollout", 100, newer, "8004,9004").error, /newer release/, "completing must never replace a newer release");

// --- Play and Microsoft Store: credentials never reach a command line or an artifact ------------------
for (const file of ["play-admin.yml", "ms-store-admin.yml"]) {
  const text = fs.readFileSync(path.join(root, ".github/workflows", file), "utf8");
  assert.doesNotMatch(text, /-H "Authorization/, `${file}: the bearer must reach curl through a header file`);
  assert.doesNotMatch(text, /client_secret=\$/, `${file}: the client secret must reach curl through a file`);
}
const play = fs.readFileSync(path.join(root, ".github/workflows/play-admin.yml"), "utf8");
assert.match(play, /:commit\?changesInReviewBehavior=ERROR_IF_IN_REVIEW"/, "a commit never cancels a review in progress");
assert.match(play, /--arg retire "\$RETIRE" -f scripts\/play-rollout\.jq/, "the dispatch's retire input reaches the transform as given");
assert.doesNotMatch(play, /\$RETIRE" =~|-n "\$RETIRE"/, "the transform alone decides what retire must be");
assert.match(play, /'\. == \$before\[0\]' track-new\.json >\/dev\/null; then\n[^\n]*nothing committed"; exit 0/,
  "an unchanged track is never committed");
assert.match(play, /^concurrency:\n  group: [\w-]+\n  cancel-in-progress: false$/m, "two runs never hold Play edits at once");
assert.match(fs.readFileSync(path.join(root, ".github/workflows/ms-store-admin.yml"), "utf8"),
  /certificationReports \/\/ \[\]\) \| length/, "certification report URLs may be signed: keep only their count");

// --- App Store ------------------------------------------------------------------------------------
const release = IDENTITIES.release;
const appId = iosIdentity(release).appStoreAppleId;
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "store-admin-"));
const stub = path.join(dir, "stub.mjs");
fs.writeFileSync(stub, `
import { generateKeyPairSync } from "node:crypto";
import { writeFileSync } from "node:fs";
const { privateKey } = generateKeyPairSync("ec", { namedCurve: "prime256v1" });
process.env.APPLE_API_PRIVATE_KEY = privateKey.export({ type: "pkcs8", format: "pem" });
process.env.APPLE_API_KEY = "SYNTHETIC";
process.env.APPLE_API_ISSUER = "synthetic-issuer";
const s = JSON.parse(process.env.STUB);
const calls = [];
process.on("exit", () => writeFileSync(process.env.CALLS, JSON.stringify(calls)));
const ok = (data, extra = {}) => new Response(JSON.stringify({ data, ...extra }));
globalThis.fetch = async (url, options) => {
  const u = new URL(url); const m = options.method; const p = u.pathname.replace("/v1", "");
  calls.push(m + " " + p);
  if (p === "/apps") {
    if (u.searchParams.get("filter[bundleId]") !== ${JSON.stringify(release.identifier)}) throw new Error("not the released app");
    return ok([{ id: ${JSON.stringify(appId)}, attributes: { bundleId: ${JSON.stringify(release.identifier)}, primaryLocale: s.primaryLocale || "en-US" } }],
      s.appsPaged ? { links: { next: "https://api.appstoreconnect.apple.com/v1/apps?cursor=2" } } : {});
  }
  if (p.endsWith("/appStoreVersions") && m === "GET" && s.versionsDown && calls.length > s.versionsDown)
    return new Response(JSON.stringify({ errors: [{ status: "503" }] }), { status: 503 });
  if (p.endsWith("/appStoreVersions") && m === "GET") {
    const want = u.searchParams.get("filter[versionString]");
    const rows = s.versions.filter((v) => !want || v.versionString === want);
    return ok(rows.map((v) => ({ id: "v-" + v.versionString, type: "appStoreVersions",
      attributes: { versionString: v.versionString, appVersionState: v.state, releaseType: "MANUAL", createdDate: v.created },
      relationships: v.phase ? { appStoreVersionPhasedRelease: { data: { type: "appStoreVersionPhasedReleases", id: "p-" + v.versionString } } } : {} })),
      { included: s.versions.filter((v) => v.phase).map((v) => ({ type: "appStoreVersionPhasedReleases", id: "p-" + v.versionString, attributes: { phasedReleaseState: v.phase } })) });
  }
  if (p === "/builds") return ok(s.builds || []);
  if (p === "/appStoreVersions" && m === "POST") return ok({ id: "v-new", attributes: {} });
  if (p.endsWith("/appStoreVersionLocalizations")) return ok(s.localizations || [
    { id: "l-en", attributes: { locale: "en-US", whatsNew: null } },
    { id: "l-zh", attributes: { locale: "zh-Hans", whatsNew: "已翻译" } },
  ]);
  if (p === "/reviewSubmissions" && m === "GET") {
    // Apple returns only the states the request names.
    const state = s.open === true ? "READY_FOR_REVIEW" : s.open;
    const named = (u.searchParams.get("filter[state]") || "").split(",");
    return ok(s.open && named.includes(state) ? [{ id: "rs-open", attributes: { state } }] : [],
    s.paged ? { links: { next: "https://api.appstoreconnect.apple.com/v1/reviewSubmissions?cursor=2" } } : {});
  }
  if (p === "/reviewSubmissions" && m === "POST") return ok({ id: "rs-new" });
  if (p.endsWith("/items")) {
    const id = p.split("/")[2];
    if ((s.itemsBy || {})[id]) return ok(s.itemsBy[id]);
    // A created submission holds what was added to it.
    return ok(id === "rs-new" && calls.includes("POST /reviewSubmissionItems")
      ? [{ relationships: { appStoreVersion: { data: { id: calls.includes("POST /appStoreVersions") ? "v-new" : "v-0.9.4" } } } }]
      : s.items || []);
  }
  return ok({ id: "ok" });
};
`);
function asc(command, stub_, env = {}) {
  const callsFile = path.join(dir, "calls.json");
  fs.rmSync(callsFile, { force: true });
  const r = spawnSync(process.execPath, ["--import", stub, path.join(root, "scripts/app-store-connect-release.mjs"), command], {
    env: { ...process.env, STUB: JSON.stringify(stub_), CALLS: callsFile, GITHUB_STEP_SUMMARY: "", ...env },
    encoding: "utf8",
  });
  return { status: r.status, stdout: r.stdout, stderr: r.stderr, calls: JSON.parse(fs.readFileSync(callsFile, "utf8")) };
}
const reads = (n) => [`GET /apps`, ...Array(n).fill(`GET /apps/${appId}/appStoreVersions`)];
const live = { versionString: "0.9.3", state: "READY_FOR_DISTRIBUTION", created: "2026-11-27", phase: "ACTIVE" };

let r = asc("inspect", { versions: [live] });
assert.equal(r.status, 0, r.stderr);
assert.deepEqual(r.calls, reads(1));

r = asc("release", { versions: [{ ...live, state: "PENDING_DEVELOPER_RELEASE", phase: "INACTIVE" }] }, { APP_STORE_VERSION: "0.9.3" });
assert.equal(r.status, 0, r.stderr);
assert.deepEqual(r.calls, [...reads(1), "POST /appStoreVersionReleaseRequests", `GET /apps/${appId}/appStoreVersions`]);

r = asc("inspect", { versions: [live], versionsDown: 1 });
assert.notEqual(r.status, 0, "inspect fails when it cannot read");
r = asc("release", { versions: [{ ...live, state: "PENDING_DEVELOPER_RELEASE", phase: "INACTIVE" }], versionsDown: 3 }, { APP_STORE_VERSION: "0.9.3" });
assert.equal(r.status, 0, "a release Apple accepted is not failed by its closing table");
assert.match(r.stdout, /accepted: release of 0\.9\.3[\s\S]*report unavailable/);

r = asc("release", { versions: [live] }, { APP_STORE_VERSION: "0.9.3" });
assert.notEqual(r.status, 0);
assert.match(r.stderr, /only PENDING_DEVELOPER_RELEASE/);
assert.deepEqual(r.calls, reads(1), "a refused release writes nothing");

r = asc("phased-pause", { versions: [live] }, { APP_STORE_VERSION: "0.9.3" });
assert.equal(r.status, 0, r.stderr);
assert.deepEqual(r.calls, [...reads(1), "PATCH /appStoreVersionPhasedReleases/p-0.9.3", `GET /apps/${appId}/appStoreVersions`]);

r = asc("phased-pause", { versions: [{ ...live, phase: "INACTIVE" }] }, { APP_STORE_VERSION: "0.9.3" });
assert.notEqual(r.status, 0);
assert.deepEqual(r.calls, reads(1));

for (const [command, from, ok] of [["phased-resume", "PAUSED", true], ["phased-resume", "ACTIVE", false],
  ["phased-complete", "ACTIVE", true], ["phased-complete", "PAUSED", true], ["phased-complete", "COMPLETE", false]]) {
  r = asc(command, { versions: [{ ...live, phase: from }] }, { APP_STORE_VERSION: "0.9.3" });
  assert.equal(r.status === 0, ok, `${command} from ${from}: ${r.stderr}`);
  assert.deepEqual(r.calls, ok ? [...reads(1), "PATCH /appStoreVersionPhasedReleases/p-0.9.3", `GET /apps/${appId}/appStoreVersions`] : reads(1));
}

r = asc("release", { versions: [{ ...live, state: "PENDING_DEVELOPER_RELEASE", phase: null }] }, { APP_STORE_VERSION: "0.9.3" });
assert.notEqual(r.status, 0);
assert.match(r.stderr, /no phased release/);
assert.deepEqual(r.calls, reads(1), "a release without its 7-day phase is refused before the write");


const build = [{ id: "b-60", attributes: { version: "0.9.4.60", processingState: "VALID", expired: false, buildAudienceType: "APP_STORE_ELIGIBLE" } }];
const submitEnv = { APP_STORE_VERSION: "0.9.4", BUILD_NUMBER: "0.9.4.60", WHATS_NEW: "Fixes." };
r = asc("submit", { versions: [live], builds: build }, submitEnv);
assert.equal(r.status, 0, r.stderr);
assert.deepEqual(r.calls, [
  "GET /apps", "GET /builds", `GET /apps/${appId}/appStoreVersions`, "GET /reviewSubmissions",
  "POST /appStoreVersions", "GET /appStoreVersions/v-new/appStoreVersionLocalizations",
  "PATCH /appStoreVersions/v-new/relationships/build", "PATCH /appStoreVersionLocalizations/l-en",
  "POST /appStoreVersionPhasedReleases", "POST /reviewSubmissions", "POST /reviewSubmissionItems",
  "GET /reviewSubmissions/rs-new/items", "PATCH /reviewSubmissions/rs-new", `GET /apps/${appId}/appStoreVersions`,
], "submit: one write per step; a translated locale keeps its release notes");
assert.match(r.stdout, /kept: zh-Hans release notes/);
assert.doesNotMatch(r.stdout, /已翻译/, "the job log names a kept locale, never its unpublished text");

r = asc("submit", { versions: [live], builds: build, appsPaged: true }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /\/apps has more than one page/, "the app itself is found in a whole list");
assert.deepEqual(r.calls, ["GET /apps"]);

r = asc("submit", { versions: [live], builds: build, open: true,
  items: [{ relationships: { appStoreVersion: { data: { id: "v-other" } } } }] }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /other item/);
assert.deepEqual(r.calls, ["GET /apps", "GET /builds", `GET /apps/${appId}/appStoreVersions`, "GET /reviewSubmissions",
  "GET /reviewSubmissions/rs-open/items"], "an unrelated item in the open submission is refused before any write");

r = asc("submit", { versions: [live, { versionString: "0.9.5", state: "PREPARE_FOR_SUBMISSION", created: "2026-12-01" }], builds: build }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /0\.9\.5 is still PREPARE_FOR_SUBMISSION/);

r = asc("submit", { versions: [live, { versionString: "0.9.3.1", state: "PENDING_DEVELOPER_RELEASE", created: "2026-12-01" }], builds: build }, submitEnv);
assert.match(r.stderr, /0\.9\.3\.1 is still PENDING_DEVELOPER_RELEASE/, "an update waits until the approved version is released");
assert.ok(!r.calls.some((c) => !c.startsWith("GET")));

r = asc("submit", { versions: [], builds: build }, submitEnv);
assert.match(r.stderr, /no released iOS version/, "a first version goes through App Store Connect");
assert.ok(!r.calls.some((c) => !c.startsWith("GET")));

r = asc("submit", { versions: [live], builds: build, paged: true }, submitEnv);
assert.match(r.stderr, /more than one page/, "a decision never rests on part of a list");
assert.ok(!r.calls.some((c) => !c.startsWith("GET")));

r = asc("submit", { versions: [live], builds: build,
  itemsBy: { "rs-new": [{ relationships: { appStoreVersion: { data: { id: "v-other" } } } }] } }, submitEnv);
assert.match(r.stderr, /no longer holds just version 0\.9\.4; not submitted/, "an item added meanwhile is never sent along");
assert.ok(!r.calls.includes("PATCH /reviewSubmissions/rs-new"));

r = asc("submit", { versions: [live], builds: build, itemsBy: { "rs-new": [] } }, submitEnv);
assert.match(r.stderr, /no longer holds just version/, "an emptied submission is never sent");
assert.ok(!r.calls.includes("PATCH /reviewSubmissions/rs-new"));

r = asc("submit", { versions: [live, { versionString: "0.9.4", state: "REJECTED", created: "2026-12-02" }], builds: build }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /0\.9\.4 is already REJECTED/, "a rejected version is answered in App Store Connect");
assert.ok(!r.calls.some((c) => !c.startsWith("GET")), "and nothing is written");

// An existing draft: the notes are planned before any write. The primary language is en-GB; en-US holds
// a translation, fr the same text as the primary (a copy or a translation: text cannot tell), de nothing.
const draft = { versionString: "0.9.4", state: "PREPARE_FOR_SUBMISSION", created: "2026-12-02" };
const locales = [
  { id: "l-gb", attributes: { locale: "en-GB", whatsNew: "Old." } },
  { id: "l-us", attributes: { locale: "en-US", whatsNew: "US translation" } },
  { id: "l-fr", attributes: { locale: "fr-FR", whatsNew: "Old." } },
  { id: "l-de", attributes: { locale: "de-DE", whatsNew: "" } },
];
r = asc("submit", { versions: [live, draft], builds: build, primaryLocale: "en-GB", localizations: locales }, submitEnv);
assert.equal(r.status, 0, r.stderr);
assert.deepEqual(r.calls, [
  "GET /apps", "GET /builds", `GET /apps/${appId}/appStoreVersions`, "GET /reviewSubmissions",
  "GET /appStoreVersions/v-0.9.4/appStoreVersionLocalizations",
  "PATCH /appStoreVersions/v-0.9.4/relationships/build",
  "PATCH /appStoreVersionLocalizations/l-gb", "PATCH /appStoreVersionLocalizations/l-de",
  "POST /appStoreVersionPhasedReleases", "POST /reviewSubmissions", "POST /reviewSubmissionItems",
  "GET /reviewSubmissions/rs-new/items", "PATCH /reviewSubmissions/rs-new", `GET /apps/${appId}/appStoreVersions`,
], "notes go to the primary language and to empty locales; any locale with its own text keeps it");

r = asc("submit", { versions: [live, draft], builds: build, primaryLocale: "en-GB",
  localizations: locales.filter((l) => l.id !== "l-gb") }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /no en-GB localization/);
assert.ok(!r.calls.some((c) => !c.startsWith("GET")), "a draft without its primary localization is refused before any write");

r = asc("submit", { versions: [live, draft], builds: build, open: "UNRESOLVED_ISSUES" }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /UNRESOLVED_ISSUES; answer it in App Store Connect/);
assert.ok(!r.calls.some((c) => !c.startsWith("GET")), "a submission Apple answered is left to App Store Connect");

for (const state of ["CANCELING", "COMPLETING"]) {
  r = asc("submit", { versions: [live, draft], builds: build, open: state }, submitEnv);
  assert.notEqual(r.status, 0);
  assert.match(r.stderr, new RegExp(`${state}; answer it in App Store Connect`));
  assert.ok(!r.calls.some((c) => !c.startsWith("GET")), `a submission still ${state} is left to App Store Connect`);
}

r = asc("submit", { versions: [live], builds: [{ ...build[0], attributes: { ...build[0].attributes, buildAudienceType: "INTERNAL_ONLY" } }] }, submitEnv);
assert.notEqual(r.status, 0);
assert.match(r.stderr, /INTERNAL_ONLY, not APP_STORE_ELIGIBLE/);
assert.deepEqual(r.calls, ["GET /apps", "GET /builds"]);

r = asc("submit", { versions: [live], builds: [] }, submitEnv);
assert.notEqual(r.status, 0);
assert.deepEqual(r.calls, ["GET /apps", "GET /builds"]);

fs.rmSync(dir, { recursive: true, force: true });
console.log("Store administration fixtures passed.");
