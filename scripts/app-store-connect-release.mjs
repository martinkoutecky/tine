#!/usr/bin/env node

// App Store (not TestFlight) administration through the App Store Connect API, always for the
// released app (the `release` identity of src-tauri/app-identity.json, whichever ship a branch selects):
//   inspect           the newest iOS versions: state, release type, build, phased release
//   submit            create or reuse the version APP_STORE_VERSION, attach build BUILD_NUMBER,
//                     set WHATS_NEW, manual release with a 7-day phased release, submit for review.
//                     A version Apple rejected is answered in App Store Connect, where its submission lives.
//   release           release APP_STORE_VERSION once Apple approved it (Pending Developer Release)
//   phased-pause | phased-resume | phased-complete
//                     pause, resume or finish APP_STORE_VERSION's phased release
// Every command checks the state it needs before its first write and refuses otherwise; the one
// exception is a new version, whose localizations exist only once `submit` has created it. Each accepted
// write is logged as it happens, so a later failure never hides a change the store already took; a request
// whose answer was lost may still have been taken. Rerunning the same command with the same inputs is the recovery:
// each one reaches the same state or refuses before its first write.
// Tested with a stubbed API by scripts/test-store-admin.mjs.

import { appendFile } from "node:fs/promises";
import { IDENTITIES } from "./lib/app-identity.mjs";
import { app, query, request } from "./lib/app-store-connect.mjs";

const command = process.argv[2] || "inspect";
const wantedVersion = process.env.APP_STORE_VERSION || "";
const wantedBuild = process.env.BUILD_NUMBER || "";
const whatsNew = process.env.WHATS_NEW || "";

// Apple renamed appStoreState to appVersionState; read whichever the API returns.
const stateOf = (version) =>
  version.attributes.appVersionState || version.attributes.appStoreState || "UNKNOWN";
// A version is released (one of these states) or unfinished (any other state, unknown ones included).
// `submit` prepares a version only in an editable state; READY_FOR_REVIEW means added to a review submission
// that was not sent yet. A version Apple rejected is answered in App Store Connect, where its original
// submission lives; submit refuses it.
const RELEASED = new Set([
  "READY_FOR_SALE", "READY_FOR_DISTRIBUTION", "REPLACED_WITH_NEW_VERSION",
  "REMOVED_FROM_SALE", "DEVELOPER_REMOVED_FROM_SALE",
]);
const EDITABLE = new Set(["PREPARE_FOR_SUBMISSION", "READY_FOR_REVIEW", "DEVELOPER_REJECTED"]);

// A list a decision rests on is read whole, or the decision is refused.
async function whole(path, params) {
  const response = await request("GET", `${path}?${query(params)}`);
  if (response.links?.next) throw new Error(`${path} has more than one page; cannot decide from part of it`);
  return response.data;
}

const accepted = (what) => console.log(`accepted: ${what}`);

async function versions(appId, { versionString, report = false } = {}) {
  const params = {
    "filter[platform]": "IOS",
    include: "build,appStoreVersionPhasedRelease",
    limit: "200",
  };
  if (versionString) params["filter[versionString]"] = versionString;
  const response = await request("GET", `/apps/${appId}/appStoreVersions?${query(params)}`);
  // A decision needs every version; the closing report shows what one page holds and never fails a write.
  if (response.links?.next && !report) throw new Error("more than 200 App Store versions; cannot read them in one page");
  const included = new Map(
    (response.included || []).map((item) => [`${item.type}/${item.id}`, item]),
  );
  const related = (version, name) => {
    const ref = version.relationships?.[name]?.data;
    return ref ? included.get(`${ref.type}/${ref.id}`) || null : null;
  };
  return response.data
    .map((version) => ({
      version,
      build: related(version, "build"),
      phased: related(version, "appStoreVersionPhasedRelease"),
    }))
    .sort((a, b) =>
      String(b.version.attributes.createdDate).localeCompare(String(a.version.attributes.createdDate)),
    );
}

function summary(rows) {
  return rows.map(({ version, build, phased }) => ({
    id: version.id,
    versionString: version.attributes.versionString,
    state: stateOf(version),
    releaseType: version.attributes.releaseType,
    createdDate: version.attributes.createdDate,
    build: build ? build.attributes.version : null,
    phasedRelease: phased
      ? {
          state: phased.attributes.phasedReleaseState,
          currentDayNumber: phased.attributes.currentDayNumber,
          startDate: phased.attributes.startDate,
        }
      : null,
  }));
}

async function report(appId, note) {
  const rows = summary((await versions(appId, { report: true })).slice(0, 5));
  console.log(JSON.stringify(rows, null, 2));
  if (process.env.GITHUB_STEP_SUMMARY) {
    const lines = [
      `## App Store: ${note}`,
      "",
      "| Version | State | Release | Build | Phased release |",
      "|---|---|---|---|---|",
      ...rows.map(
        (row) =>
          `| ${row.versionString} | ${row.state} | ${row.releaseType} | ${row.build ?? ""} | ${
            row.phasedRelease
              ? `${row.phasedRelease.state}${row.phasedRelease.currentDayNumber ? `, day ${row.phasedRelease.currentDayNumber}` : ""}`
              : ""
          } |`,
      ),
      "",
    ];
    await appendFile(process.env.GITHUB_STEP_SUMMARY, lines.join("\n"));
  }
}

function needVersion() {
  if (!wantedVersion) throw new Error("APP_STORE_VERSION is required, e.g. 0.9.3");
}

async function find(appId) {
  needVersion();
  const row = (await versions(appId, { versionString: wantedVersion })).find(
    (item) => item.version.attributes.versionString === wantedVersion,
  );
  if (!row) throw new Error(`no iOS App Store version ${wantedVersion}`);
  return row;
}

async function release(appId) {
  const { version, phased: phase } = await find(appId);
  if (stateOf(version) !== "PENDING_DEVELOPER_RELEASE") {
    throw new Error(
      `version ${wantedVersion} is ${stateOf(version)}; only PENDING_DEVELOPER_RELEASE can be released`,
    );
  }
  if (!phase) {
    throw new Error(`version ${wantedVersion} has no phased release; release it in App Store Connect if it should go to every user at once`);
  }
  await request("POST", "/appStoreVersionReleaseRequests", {
    data: {
      type: "appStoreVersionReleaseRequests",
      relationships: { appStoreVersion: { data: { type: "appStoreVersions", id: version.id } } },
    },
  });
  accepted(`release of ${wantedVersion}`);
}

async function phased(appId, target) {
  const { phased: current } = await find(appId);
  if (!current) throw new Error(`version ${wantedVersion} has no phased release`);
  const from = current.attributes.phasedReleaseState;
  const allowed = { PAUSED: ["ACTIVE"], ACTIVE: ["PAUSED"], COMPLETE: ["ACTIVE", "PAUSED"] }[target];
  if (!allowed.includes(from)) {
    throw new Error(`phased release of ${wantedVersion} is ${from}; cannot set it to ${target}`);
  }
  await request("PATCH", `/appStoreVersionPhasedReleases/${current.id}`, {
    data: {
      type: "appStoreVersionPhasedReleases",
      id: current.id,
      attributes: { phasedReleaseState: target },
    },
  });
  accepted(`phased release of ${wantedVersion}: ${from} -> ${target}`);
}

// The release notes go to the app's primary language and to every locale whose notes are empty. A locale
// with its own text keeps it (text cannot tell a translation from a copy); the job lists each one it keeps.
async function notesTargets(versionId, primaryLocale) {
  const localizations = await whole(`/appStoreVersions/${versionId}/appStoreVersionLocalizations`, {
    "fields[appStoreVersionLocalizations]": "locale,whatsNew",
    limit: "200",
  });
  if (!localizations.some((item) => item.attributes.locale === primaryLocale)) {
    throw new Error(`version ${wantedVersion} has no ${primaryLocale} localization (the app's primary language)`);
  }
  const target = (item) => item.attributes.locale === primaryLocale || !item.attributes.whatsNew;
  return { targets: localizations.filter(target), kept: localizations.filter((item) => !target(item)) };
}

// The items of a review submission other than this version (null: not created yet).
async function otherItems(submissionId, versionId) {
  const items = await whole(`/reviewSubmissions/${submissionId}/items`, { include: "appStoreVersion", limit: "200" });
  return {
    items,
    others: items.filter((item) => !versionId || item.relationships?.appStoreVersion?.data?.id !== versionId),
  };
}

async function submit(appId, primaryLocale) {
  needVersion();
  if (!wantedBuild) throw new Error("BUILD_NUMBER is required, e.g. 0.9.3.59");
  if (!whatsNew.trim()) throw new Error("WHATS_NEW is required: the release notes users see");

  // Every check comes before the first write.
  const builds = await whole("/builds", {
    "filter[app]": appId,
    "filter[version]": wantedBuild,
    "filter[preReleaseVersion.platform]": "IOS",
    "filter[preReleaseVersion.version]": wantedVersion,
    "fields[builds]": "version,processingState,expired,buildAudienceType",
    limit: "5",
  });
  const build = builds.find((item) => item.attributes.version === wantedBuild);
  if (!build) throw new Error(`no iOS build ${wantedBuild} in the ${wantedVersion} train`);
  if (build.attributes.processingState !== "VALID" || build.attributes.expired) {
    throw new Error(`build ${wantedBuild} is ${build.attributes.processingState}${build.attributes.expired ? ", expired" : ""}`);
  }
  if (build.attributes.buildAudienceType !== "APP_STORE_ELIGIBLE") {
    throw new Error(`build ${wantedBuild} is ${build.attributes.buildAudienceType || "of unknown audience"}, not APP_STORE_ELIGIBLE`);
  }

  // An update follows a released version, and only once every other version is released: Apple allows one
  // unfinished version at a time, and a first version goes through App Store Connect.
  const rows = await versions(appId);
  if (!rows.some((row) => RELEASED.has(stateOf(row.version)))) {
    throw new Error("the app has no released iOS version; send the first version through App Store Connect");
  }
  const unfinished = rows.find(
    (row) => row.version.attributes.versionString !== wantedVersion && !RELEASED.has(stateOf(row.version)),
  );
  if (unfinished) {
    throw new Error(
      `version ${unfinished.version.attributes.versionString} is still ${stateOf(unfinished.version)}; release or remove it first`,
    );
  }
  const existing = rows.find((row) => row.version.attributes.versionString === wantedVersion);
  if (existing && !EDITABLE.has(stateOf(existing.version))) {
    throw new Error(`version ${wantedVersion} is already ${stateOf(existing.version)}`);
  }

  // An unsent review submission is reused, but only when it holds nothing but this version: Apple
  // reviews a submission's items as one group. A submission already sent, or one Apple answered with
  // unresolved issues, is handled in App Store Connect.
  const open = await whole("/reviewSubmissions", {
    "filter[app]": appId,
    "filter[platform]": "IOS",
    "filter[state]": "READY_FOR_REVIEW,WAITING_FOR_REVIEW,IN_REVIEW,UNRESOLVED_ISSUES",
    limit: "200",
  });
  const busy = open.find((item) => item.attributes?.state !== "READY_FOR_REVIEW");
  if (busy) {
    throw new Error(`review submission ${busy.id} is ${busy.attributes?.state}; answer it in App Store Connect first`);
  }
  if (open.length > 1) throw new Error(`${open.length} unsent review submissions; keep one in App Store Connect`);
  let items = [];
  if (open[0]) {
    const found = await otherItems(open[0].id, existing?.version.id);
    items = found.items;
    const others = found.others;
    if (others.length) {
      throw new Error(
        `review submission ${open[0].id} already holds ${others.length} other item(s); submit or remove them in App Store Connect first`,
      );
    }
  }

  let notes = existing ? await notesTargets(existing.version.id, primaryLocale) : null;

  let version = existing?.version;
  if (version) {
    if (version.attributes.releaseType !== "MANUAL") {
      await request("PATCH", `/appStoreVersions/${version.id}`, {
        data: { type: "appStoreVersions", id: version.id, attributes: { releaseType: "MANUAL" } },
      });
      accepted(`version ${wantedVersion}: manual release`);
    }
  } else {
    version = (
      await request("POST", "/appStoreVersions", {
        data: {
          type: "appStoreVersions",
          attributes: { platform: "IOS", versionString: wantedVersion, releaseType: "MANUAL" },
          relationships: { app: { data: { type: "apps", id: appId } } },
        },
      })
    ).data;
    accepted(`version ${wantedVersion} created (manual release)`);
    notes = await notesTargets(version.id, primaryLocale);
  }

  await request("PATCH", `/appStoreVersions/${version.id}/relationships/build`, {
    data: { type: "builds", id: build.id },
  });
  accepted(`build ${wantedBuild} attached`);

  for (const localization of notes.kept) {
    console.log(`kept: ${localization.attributes.locale} release notes: ${JSON.stringify(localization.attributes.whatsNew)}`);
  }
  for (const localization of notes.targets) {
    await request("PATCH", `/appStoreVersionLocalizations/${localization.id}`, {
      data: {
        type: "appStoreVersionLocalizations",
        id: localization.id,
        attributes: { whatsNew },
      },
    });
    accepted(`release notes for ${localization.attributes.locale}`);
  }

  if (!existing?.phased) {
    await request("POST", "/appStoreVersionPhasedReleases", {
      data: {
        type: "appStoreVersionPhasedReleases",
        attributes: { phasedReleaseState: "INACTIVE" },
        relationships: { appStoreVersion: { data: { type: "appStoreVersions", id: version.id } } },
      },
    });
    accepted("7-day phased release");
  }

  const submission =
    open[0] ||
    (
      await request("POST", "/reviewSubmissions", {
        data: {
          type: "reviewSubmissions",
          attributes: { platform: "IOS" },
          relationships: { app: { data: { type: "apps", id: appId } } },
        },
      })
    ).data;
  if (!open[0]) accepted(`review submission ${submission.id} created`);
  if (!items.length) {
    await request("POST", "/reviewSubmissionItems", {
      data: {
        type: "reviewSubmissionItems",
        relationships: {
          reviewSubmission: { data: { type: "reviewSubmissions", id: submission.id } },
          appStoreVersion: { data: { type: "appStoreVersions", id: version.id } },
        },
      },
    });
    accepted(`version ${wantedVersion} added to review submission ${submission.id}`);
  }
  // Apple submits whatever the submission holds, so check it again right before sending it.
  const last = await otherItems(submission.id, version.id);
  if (last.others.length || last.items.length !== 1) {
    throw new Error(`review submission ${submission.id} no longer holds just version ${wantedVersion}; not submitted`);
  }
  await request("PATCH", `/reviewSubmissions/${submission.id}`, {
    data: { type: "reviewSubmissions", id: submission.id, attributes: { submitted: true } },
  });
  accepted(`submitted for review`);
}

const appResource = await app(IDENTITIES.release.identifier);
switch (command) {
  case "inspect":
    break;
  case "submit":
    await submit(appResource.id, appResource.attributes.primaryLocale);
    break;
  case "release":
    await release(appResource.id);
    break;
  case "phased-pause":
    await phased(appResource.id, "PAUSED");
    break;
  case "phased-resume":
    await phased(appResource.id, "ACTIVE");
    break;
  case "phased-complete":
    await phased(appResource.id, "COMPLETE");
    break;
  default:
    throw new Error(`unknown command ${command}`);
}
// The closing table never fails a command that already succeeded; for `inspect` it is the command.
try {
  await report(appResource.id, `${command}${wantedVersion ? ` ${wantedVersion}` : ""}`);
} catch (error) {
  if (command === "inspect") throw error;
  console.log(`report unavailable: ${error.message}`);
}
