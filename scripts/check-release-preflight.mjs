#!/usr/bin/env node

// Cheap release metadata guard. Run on ordinary/manual CI and again before a
// tagged release creates its draft, so a mistyped tag or partial version bump
// cannot start publishing platform artifacts.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { spawnSync } from "node:child_process";

import { releaseVersion, releaseChannel, releaseTag, packagingProblems } from "./release-policy.mjs";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const readJson = (relative) => JSON.parse(fs.readFileSync(path.join(root, relative), "utf8"));
const tauri = readJson("src-tauri/tauri.conf.json");
const pkg = readJson("package.json");
const pkgLock = readJson("package-lock.json");
const cargo = fs.readFileSync(path.join(root, "Cargo.toml"), "utf8");
const cargoLock = fs.readFileSync(path.join(root, "Cargo.lock"), "utf8");
const changelog = fs.readFileSync(path.join(root, "CHANGELOG.md"), "utf8");

const cargoVersion = cargo.match(/^version = "([^"]+)"$/m)?.[1];
const lockedWorkspaceVersions = new Map(
  cargoLock
    .split(/\n\[\[package\]\]\n/)
    .slice(1)
    .map((block) => [
      block.match(/^name = "([^"]+)"$/m)?.[1],
      block.match(/^version = "([^"]+)"$/m)?.[1],
    ])
    .filter(([name]) => name === "tine" || name === "tine-index")
);
const versions = new Map([
  ["src-tauri/tauri.conf.json", tauri.version],
  ["package.json", pkg.version],
  ["package-lock.json", pkgLock.version],
  ["package-lock.json root package", pkgLock.packages?.[""]?.version],
  ["Cargo.toml workspace", cargoVersion],
  ["Cargo.lock tine", lockedWorkspaceVersions.get("tine")],
  ["Cargo.lock tine-index", lockedWorkspaceVersions.get("tine-index")],
]);
const expected = tauri.version;
const problems = [];

// Structure and the immutable pin only: currency against GitHub's latest
// release is the full-CI gate's job ("Performance baseline policy is
// current"), which every release candidate needs green on its exact SHA.
const benchPreviousRef = JSON.parse(fs.readFileSync(path.join(root, "scripts", "bench-policy.json"), "utf8")).previousRelease?.ref ?? "";
const benchPolicy = spawnSync(process.execPath, [path.join(root, "scripts", "check-bench-policy.mjs"), "--expected-previous", benchPreviousRef], {
  encoding: "utf8",
  env: process.env,
});
if (benchPolicy.status !== 0) {
  problems.push(`check-bench-policy.mjs failed:\n${benchPolicy.stderr || benchPolicy.stdout}`);
}

for (const [source, version] of versions) {
  if (version !== expected) problems.push(`${source} has ${version ?? "no version"}; expected ${expected}`);
}

try {
  releaseVersion(expected);
  releaseChannel(tauri);
  const identity = readJson("src-tauri/app-identity.json");
  problems.push(...packagingProblems(tauri, identity.ship));
} catch (error) {
  problems.push(error.message);
}

// Between cuts develop already carries the next version (PROCEDURES channel model,
// D-20261020-BZ7), which has no dated heading yet. A development check
// (TINE_PREFLIGHT_DEVELOPMENT=1, never on a tag) accepts that while the
// changelog still has its [Unreleased] section; the release workflow does not
// set it for a publishing dispatch, so a tag always needs the dated heading.
// An undated development version (release.yml: an unpublished dispatch build)
// also skips the release readiness checks below: it publishes no release.
const developmentTree = process.env.TINE_PREFLIGHT_DEVELOPMENT === "1"
  && !process.env.GITHUB_REF?.startsWith("refs/tags/")
  && /^## \[Unreleased\]$/m.test(changelog);
const dated = new RegExp(`^## \\[${expected.replaceAll(".", "\\.")}\\] - \\d{4}-\\d{2}-\\d{2}$`, "m").test(changelog);
if (!developmentTree && !dated) {
  problems.push(`CHANGELOG.md has no dated [${expected}] release heading`);
}

if (process.env.GITHUB_REF?.startsWith("refs/tags/")) {
  const tag = process.env.GITHUB_REF.slice("refs/tags/".length);
  if (tag !== releaseTag(tauri)) problems.push(`tag ${tag} is not this build's release tag ${releaseTag(tauri)}`);
}

if (process.env.REQUIRE_RELEASE_READINESS === "1") {
  for (const [script, args = []] of [
    ["check-regression-catalog.mjs"],
    ...(developmentTree && !dated ? [] : [["check-release-readiness.mjs"]]),
    // No demo check: website/demo is master's (build-guide-demo.mjs header).
  ]) {
    const result = spawnSync(process.execPath, [path.join(root, "scripts", script), ...args], { encoding: "utf8" });
    if (result.status !== 0) problems.push(`${script} failed:\n${result.stderr || result.stdout}`);
  }
}

if (problems.length) {
  console.error(`Release preflight failed (${problems.length} problem(s)):`);
  for (const problem of problems) console.error(`  ${problem}`);
  process.exit(1);
}

console.log(`Release preflight OK: v${expected}, Android code ${tauri.bundle.android.versionCode}.`);
