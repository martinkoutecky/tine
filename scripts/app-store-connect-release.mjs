#!/usr/bin/env node

// App Store (not TestFlight) administration through the App Store Connect API:
//   inspect           the newest iOS versions: state, release type, build, phased release
//   submit            create or reuse the version APP_STORE_VERSION, attach build BUILD_NUMBER,
//                     set WHATS_NEW, manual release with a 7-day phased release, submit for review
//   release           release APP_STORE_VERSION once Apple approved it (Pending Developer Release)
//   phased-pause | phased-resume | phased-complete
//                     pause, resume or finish APP_STORE_VERSION's phased release
// Every command prints the resulting state; a command that finds the store in another state than
// it needs refuses and changes nothing.

import { appendFile } from "node:fs/promises";
import { app, list, query, request } from "./lib/app-store-connect.mjs";

const command = process.argv[2] || "inspect";
const wantedVersion = process.env.APP_STORE_VERSION || "";
const wantedBuild = process.env.BUILD_NUMBER || "";
const whatsNew = process.env.WHATS_NEW || "";

// Apple renamed appStoreState to appVersionState; read whichever the API returns.
const stateOf = (version) =>
  version.attributes.appVersionState || version.attributes.appStoreState || "UNKNOWN";
const EDITABLE = new Set([
  "PREPARE_FOR_SUBMISSION",
  "DEVELOPER_REJECTED",
  "REJECTED",
  "METADATA_REJECTED",
  "INVALID_BINARY",
]);

async function versions(appId) {
  const response = await request(
    "GET",
    `/apps/${appId}/appStoreVersions?${query({
      "filter[platform]": "IOS",
      include: "build,appStoreVersionPhasedRelease",
      limit: "10",
    })}`,
  );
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
  const rows = summary(await versions(appId));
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
  const row = (await versions(appId)).find(
    (item) => item.version.attributes.versionString === wantedVersion,
  );
  if (!row) throw new Error(`no iOS App Store version ${wantedVersion}`);
  return row;
}

async function release(appId) {
  const { version } = await find(appId);
  if (stateOf(version) !== "PENDING_DEVELOPER_RELEASE") {
    throw new Error(
      `version ${wantedVersion} is ${stateOf(version)}; only PENDING_DEVELOPER_RELEASE can be released`,
    );
  }
  await request("POST", "/appStoreVersionReleaseRequests", {
    data: {
      type: "appStoreVersionReleaseRequests",
      relationships: { appStoreVersion: { data: { type: "appStoreVersions", id: version.id } } },
    },
  });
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
}

async function submit(appId) {
  needVersion();
  if (!wantedBuild) throw new Error("BUILD_NUMBER is required, e.g. 0.9.3.59");
  if (!whatsNew.trim()) throw new Error("WHATS_NEW is required: the release notes users see");

  const builds = await list("/builds", {
    "filter[app]": appId,
    "filter[version]": wantedBuild,
    "fields[builds]": "version,processingState,expired",
    limit: "5",
  });
  const build = builds.find((item) => item.attributes.version === wantedBuild);
  if (!build) throw new Error(`no uploaded build ${wantedBuild}`);
  if (build.attributes.processingState !== "VALID" || build.attributes.expired) {
    throw new Error(`build ${wantedBuild} is ${build.attributes.processingState}${build.attributes.expired ? ", expired" : ""}`);
  }

  // Apple allows one editable version at a time; reuse it only when it is this version.
  const rows = await versions(appId);
  const editable = rows.find((row) => EDITABLE.has(stateOf(row.version)));
  if (editable && editable.version.attributes.versionString !== wantedVersion) {
    throw new Error(
      `version ${editable.version.attributes.versionString} is still editable (${stateOf(editable.version)}); finish or remove it first`,
    );
  }
  const existing = rows.find((row) => row.version.attributes.versionString === wantedVersion);
  if (existing && !EDITABLE.has(stateOf(existing.version))) {
    throw new Error(`version ${wantedVersion} is already ${stateOf(existing.version)}`);
  }

  let version = existing?.version;
  if (version) {
    await request("PATCH", `/appStoreVersions/${version.id}`, {
      data: { type: "appStoreVersions", id: version.id, attributes: { releaseType: "MANUAL" } },
    });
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
  }

  await request("PATCH", `/appStoreVersions/${version.id}/relationships/build`, {
    data: { type: "builds", id: build.id },
  });

  const localizations = await list(`/appStoreVersions/${version.id}/appStoreVersionLocalizations`, {
    "fields[appStoreVersionLocalizations]": "locale,whatsNew",
    limit: "50",
  });
  if (!localizations.length) throw new Error(`version ${wantedVersion} has no localizations`);
  for (const localization of localizations) {
    await request("PATCH", `/appStoreVersionLocalizations/${localization.id}`, {
      data: {
        type: "appStoreVersionLocalizations",
        id: localization.id,
        attributes: { whatsNew },
      },
    });
  }

  if (!existing?.phased) {
    await request("POST", "/appStoreVersionPhasedReleases", {
      data: {
        type: "appStoreVersionPhasedReleases",
        attributes: { phasedReleaseState: "INACTIVE" },
        relationships: { appStoreVersion: { data: { type: "appStoreVersions", id: version.id } } },
      },
    });
  }

  // An unsubmitted review submission is reused; Apple refuses a second one.
  const open = await list("/reviewSubmissions", {
    "filter[app]": appId,
    "filter[platform]": "IOS",
    "filter[state]": "READY_FOR_REVIEW",
    limit: "5",
  });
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
  const items = await list(`/reviewSubmissions/${submission.id}/items`, {
    include: "appStoreVersion",
    limit: "20",
  });
  const hasItem = items.some((item) => item.relationships?.appStoreVersion?.data?.id === version.id);
  if (!hasItem) {
    await request("POST", "/reviewSubmissionItems", {
      data: {
        type: "reviewSubmissionItems",
        relationships: {
          reviewSubmission: { data: { type: "reviewSubmissions", id: submission.id } },
          appStoreVersion: { data: { type: "appStoreVersions", id: version.id } },
        },
      },
    });
  }
  await request("PATCH", `/reviewSubmissions/${submission.id}`, {
    data: { type: "reviewSubmissions", id: submission.id, attributes: { submitted: true } },
  });
}

const appResource = await app();
switch (command) {
  case "inspect":
    break;
  case "submit":
    await submit(appResource.id);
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
await report(appResource.id, `${command}${wantedVersion ? ` ${wantedVersion}` : ""}`);
