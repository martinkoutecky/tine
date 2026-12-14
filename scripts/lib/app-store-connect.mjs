// App Store Connect API access shared by the TestFlight and App Store administration scripts.
// Credentials come from APPLE_API_KEY, APPLE_API_ISSUER and APPLE_API_PRIVATE_KEY (an App Manager key).

import { createPrivateKey, sign } from "node:crypto";
import { IDENTITY, IDENTITIES, iosIdentity } from "./app-identity.mjs";

export const API = "https://api.appstoreconnect.apple.com/v1";
export const bundleId = process.env.APP_BUNDLE_ID || IDENTITY.identifier;

export function required(name) {
  const value = process.env[name];
  if (!value) throw new Error(`missing required environment variable ${name}`);
  return value;
}

function base64url(value) {
  return Buffer.from(value).toString("base64url");
}

function token() {
  const now = Math.floor(Date.now() / 1000);
  const header = base64url(
    JSON.stringify({
      alg: "ES256",
      kid: required("APPLE_API_KEY"),
      typ: "JWT",
    }),
  );
  const payload = base64url(
    JSON.stringify({
      iss: required("APPLE_API_ISSUER"),
      iat: now,
      exp: now + 15 * 60,
      aud: "appstoreconnect-v1",
    }),
  );
  const input = `${header}.${payload}`;
  const signature = sign("sha256", Buffer.from(input), {
    key: createPrivateKey(required("APPLE_API_PRIVATE_KEY")),
    dsaEncoding: "ieee-p1363",
  }).toString("base64url");
  return `${input}.${signature}`;
}

export async function request(method, path, body) {
  const response = await fetch(`${API}${path}`, {
    method,
    headers: {
      Authorization: `Bearer ${token()}`,
      ...(body ? { "Content-Type": "application/json" } : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
  const text = await response.text();
  let parsed;
  try {
    parsed = text ? JSON.parse(text) : null;
  } catch {
    parsed = { raw: text };
  }
  if (!response.ok) {
    const details =
      parsed?.errors?.map((error) => ({
        status: error.status,
        code: error.code,
        title: error.title,
        detail: error.detail,
      })) ?? parsed;
    throw new Error(
      `${method} ${path} failed (${response.status}): ${JSON.stringify(details)}`,
    );
  }
  return parsed;
}

export function query(params) {
  return new URLSearchParams(params).toString();
}

// A list a decision rests on is read whole, or the decision is refused: the one rule for every caller.
export async function whole(path, params) {
  const response = await request("GET", `${path}?${query(params)}`);
  if (response.links?.next) throw new Error(`${path} has more than one page; cannot decide from part of it`);
  return response;
}

export async function app(wanted = bundleId) {
  const response = await whole("/apps", {
    "filter[bundleId]": wanted,
    "fields[apps]": "name,bundleId,primaryLocale",
    limit: "200",
  });
  // The filter also matches longer bundle ids (page.tine.Tine finds page.tine.TineBeta), so keep the exact one.
  const matches = response.data.filter((candidate) => candidate.attributes?.bundleId === wanted);
  if (matches.length !== 1) {
    throw new Error(
      `expected one App Store Connect app for ${wanted}, found ${matches.length}`,
    );
  }
  const identity = Object.values(IDENTITIES).find((value) => value.identifier === wanted);
  if (identity && matches[0].id !== iosIdentity(identity).appStoreAppleId) {
    throw new Error("App Store Connect app ID disagrees with app-identity.json");
  }
  return matches[0];
}

export async function list(path, params) {
  return (await request("GET", `${path}?${query(params)}`)).data;
}
