// Single window door to `tine_names::link`: route classification, scheme
// policy, local file resolution, external/relative PDF routing, raw HTML local
// image classification, browser handoff, media HTTP policy, and published
// asset URLs. All rules run in Rust through Wasm; this module only brands
// `AssetName` and passes browser URL-parser facts where needed.
import { installLinkSchemePolicy } from "../prefs/state";
import {
  link_anchor_route,
  link_browser_handoff,
  link_has_web_prefix,
  link_media_http_allowed,
  link_preview_resource,
  link_refused_scheme,
  link_scheme_name,
  link_scheme_prefix_bytes,
  local_target_json,
} from "../interface/wasm/lsdoc_wasm.js";
import type { Url } from "../text/ast";

declare const assetNameBrand: unique symbol;
/** A name under the graph's `assets/` folder ("" is the folder itself). Only
 * this module makes one; a cast elsewhere defeats the single owner. */
export type AssetName = string & { readonly [assetNameBrand]: true };

/** Where the destination was written. */
export type LocalTargetOrigin =
  | "md-link" | "md-embed" | "org-link" | "org-bare" | "img-macro" | "html-resource" | "page-icon";

export type LocalRoute =
  | { kind: "page_ref"; name: string }
  | { kind: "block_ref"; id: string }
  | { kind: "web"; path: string; url: string }
  | { kind: "mail" }
  | { kind: "app_scheme"; scheme: string }
  | { kind: "refused" }
  | { kind: "fragment"; href: string }
  | { kind: "attachment"; name: AssetName }
  | { kind: "graph_file"; path: string }
  | { kind: "outside_file"; path: string; reason: "absolute" | "escapes" }
  | { kind: "drive"; path: string }
  | { kind: "file_url"; url: string }
  | { kind: "page_relative"; path: string }
  | { kind: "refused_malformed" };

export type LocalPdf =
  | { kind: "asset_reader"; name: AssetName; label: string; page?: number }
  | { kind: "outside_reader"; path?: string; fallback: AssetName; label?: string; page?: number }
  | { kind: "outside_reader"; path?: string; fallback: null; label?: string; page?: number };

export type MediaSource = { asset: AssetName; web?: never } | { web: string; asset?: never } | null;

export interface LocalTarget {
  dest: string;
  decision: AnchorDecision;
  route: LocalRoute;
  pdf: LocalPdf | null;
}

/** The parser's link node's `url` (with optional source `full` slice), or the
 * text of a macro argument, raw HTML attribute or page icon value. */
export type LocalDestination = { url: Url; full?: string } | { text: string };

export type LocalFileRoute = Extract<LocalRoute, { kind: "graph_file" | "outside_file" | "drive" }>;

export type AnchorDecision = "relative" | "web" | "mail" | "file" | "drive" | "defer" | "drop";

/** Host-owned marker for an anchor activated by the checked opener. */
export const DEFERRED_HREF = "data-tine-href";

const NATIVE_SCHEMES = ["file", "tine"];
const ROUTES: readonly AnchorDecision[] = ["relative", "web", "mail", "file", "drive", "defer", "drop"];
const PREVIEWS = ["local-candidate", "browser", "drop"] as const;
const URL_TYPES: readonly string[] = ["", "page_ref", "block_ref", "search", "file", "embed_data", "complex"];
const ORIGINS: readonly LocalTargetOrigin[] = [
  "md-link", "md-embed", "org-link", "org-bare", "img-macro", "html-resource", "page-icon",
];

let prefixBytes: number | undefined;
function head(dest: string): string {
  prefixBytes ??= link_scheme_prefix_bytes();
  return dest.length > prefixBytes ? dest.slice(0, prefixBytes) : dest;
}

/** What a picture or player loads for `route`; null: nothing. */
export function routeSource(route: LocalRoute): MediaSource {
  return route.kind === "attachment" ? { asset: route.name } : route.kind === "web" ? { web: route.url } : null;
}

/** Format a parsed `Url` (and optional source `full` slice) through
 * `tine_names::link::link_destination`. Pure, O(bytes). */
export function linkDestination(url: Url, full?: string): string {
  if (url.type !== "complex") return url.v;
  return local_target_json(9, full ?? "", url.protocol ?? undefined, url.link ?? undefined, 0);
}

/** Classify a destination through `tine_names::link::classify_in`. Pure, O(bytes). */
export function localTarget(destination: LocalDestination, origin: LocalTargetOrigin, root?: string): LocalTarget {
  const at = ORIGINS.indexOf(origin);
  const r = root || undefined;
  const json = "text" in destination
    ? local_target_json(0, destination.text, r, undefined, at)
    : destination.url.type === "complex"
      ? local_target_json(
          URL_TYPES.indexOf("complex"), destination.full ?? "", destination.url.protocol ?? undefined,
          destination.url.link ?? undefined, at,
        )
      : local_target_json(URL_TYPES.indexOf(destination.url.type), destination.url.v, r, undefined, at);
  const answer = JSON.parse(json) as LocalTarget | null;
  if (answer === null) throw new Error(`local target: unreadable destination for ${origin}`);
  return answer;
}

/** What a picture or player loads for the written destination `text`; null: nothing. Pure, O(bytes). */
export function mediaSource(text: string, origin: LocalTargetOrigin): MediaSource {
  return routeSource(localTarget({ text }, origin).route);
}

/** Bind a parsed icon node to its physical owner. */
export function iconName(url: Extract<Url, { type: "search" | "file" | "page_ref" }>, page: string): AssetName | null {
  const mode = url.type === "file" ? 8 : 7;
  const name = local_target_json(mode, url.v, undefined, page, ORIGINS.indexOf("page-icon"));
  if (typeof name !== "string" || name === "null") throw new Error("invalid icon request");
  return (name || null) as AssetName | null;
}

/** The lowercased URL scheme for consent, reserving single letters for drives. */
export function linkScheme(dest: string): string | null { return link_scheme_name(head(dest)) ?? null; }
export function rememberableLinkScheme(scheme: string): boolean { return linkScheme(`${scheme}:`) === scheme && anchorDecision(`${scheme}:`) === "defer" && !NATIVE_SCHEMES.includes(scheme); }
installLinkSchemePolicy(rememberableLinkScheme);
/** What opening the link `dest` takes: `file` asks about the file, `ask` needs consent for `scheme`, `open` goes straight
 *  to the opener, `refused` is never opened (`scheme`: which code- or content-carrying one, null for no valid target). */
export function linkOpening(dest: string): { kind: "file" | "open" } | { kind: "ask"; scheme: string } | { kind: "refused"; scheme: string | null } {
  const decision = anchorDecision(dest), scheme = linkScheme(dest);
  if (scheme && link_refused_scheme(scheme)) return { kind: "refused", scheme };
  if (decision === "drop") return { kind: "refused", scheme: null };
  if (scheme === "file") return { kind: "file" };
  return scheme && rememberableLinkScheme(scheme) ? { kind: "ask", scheme } : { kind: "open" };
}
export function anchorDecision(dest: string): AnchorDecision { return ROUTES[link_anchor_route(head(dest))]; }
export function isSchemeLess(decision: AnchorDecision): boolean { return decision === "relative" || decision === "drive"; }
export function anchorKeepsHref(decision: AnchorDecision): boolean { return decision === "relative" || decision === "web" || decision === "mail"; }
export function previewResourceDecision(dest: string): "local-candidate" | "browser" | "drop" { return PREVIEWS[link_preview_resource(head(dest))]; }
export function assetDestination(name: string): string { return local_target_json(11, name, undefined, undefined, 0); }
export function webUrlPrefix(dest: string): boolean { return link_has_web_prefix(dest); }

/** Media-macro HTTP(S) URL admission: browser supplies URL parse facts, Rust decides. */
export function mediaHttpUrl(value: string): string | undefined {
  let parsed: URL | undefined;
  try {
    parsed = new URL(value);
  } catch { /* invalid URL */ }
  if (!parsed) return undefined;
  return link_media_http_allowed(value, parsed.protocol, Boolean(parsed.hostname)) ? value : undefined;
}

/** Browser handoff gate: browser supplies URL-base facts, Rust decides policy. */
export function verifyBrowserHandoff(dest: string, confirmedScheme: string | undefined, base: string): void {
  let sameOrigin = false;
  let validUrl = false;
  let resolvedHref: string | undefined;
  if (anchorDecision(dest) === "relative") {
    try {
      const here = new URL(base);
      const there = new URL(dest, here);
      sameOrigin = there.protocol === here.protocol && there.host === here.host;
      resolvedHref = there.href;
    } catch { /* invalid URL */ }
  } else {
    try {
      new URL(dest);
      validUrl = true;
    } catch { /* invalid URL */ }
  }
  const error = link_browser_handoff(dest, confirmedScheme, sameOrigin, resolvedHref, validUrl);
  if (error) throw new Error(error);
}

/** Raw-HTML local `<img>` filesystem path via `tine_names::link::classify(..., HtmlResource)`. */
export function rawHtmlLocalImagePath(src: string): string | null {
  const { route } = localTarget({ text: src }, "html-resource");
  return route.kind === "drive" || route.kind === "outside_file" ? route.path : null;
}

/** Resolve a local file route against a graph root (owned in Rust). */
export const resolveFileTarget = (route: LocalFileRoute, root: string): string =>
  local_target_json(
    13,
    route.path,
    route.kind === "graph_file" ? "graph" : route.kind === "drive" ? "drive" : route.reason,
    root,
    0,
  );

/** Turn a resolved local/UNC path into a `file:` URL (owned in Rust). */
export const filePathUrl = (path: string): string => local_target_json(10, path, undefined, undefined, 0);

/** Whether a PDF viewer filename routes through the outside-file reader. */
export const isExternalPdf = (filename: string): boolean =>
  anchorDecision(filename) === "file" && !/^\s/.test(filename);

/** Published browser asset URL (`../assets/<encoded>`), owned in Rust. */
export const publishedAssetUrl = (name: string): string | null =>
  local_target_json(12, name, undefined, undefined, 0) || null;
