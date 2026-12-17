// Single window door to `tine_names::link`: route classification, scheme
// policy, local file resolution, external/relative PDF routing, raw HTML local
// image classification, browser handoff, media HTTP policy, and published
// asset URLs. All rules run in Rust through Wasm; this module only brands
// `AssetName` and passes browser URL-parser facts where needed.
import schemes from "../../src-tauri/external-link-schemes.json";
import {
  link_anchor_route,
  link_asset_destination,
  link_browser_handoff,
  link_external_pdf_path,
  link_file_path_url,
  link_file_target,
  link_has_web_prefix,
  link_media_http_allowed,
  link_preview_resource,
  link_published_asset_url,
  link_relative_pdf_url,
  link_resolve_file,
  link_scheme_name,
  link_scheme_prefix_bytes,
  local_target_json,
} from "../render/wasm/lsdoc_wasm.js";
import type { Url } from "../render/ast";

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
  | { kind: "outside_reader"; fallback: AssetName; label: string; page?: number }
  | { kind: "outside_reader"; fallback: null };

export type MediaSource = { asset: AssetName; web?: never } | { web: string; asset?: never } | null;

export interface LocalTarget {
  route: LocalRoute;
  pdf: LocalPdf | null;
}

/** The parser's link node's `url`, or the text of a macro argument, raw HTML
 * attribute or page icon value. */
export type LocalDestination = { url: Url } | { text: string };

export type FileLinkTarget =
  | { kind: "graph"; path: string }
  | { kind: "outside"; reason: "absolute" | "escapes"; path: string };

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

export function mediaSource(route: LocalRoute): MediaSource {
  return route.kind === "attachment" ? { asset: route.name } : route.kind === "web" ? { web: route.url } : null;
}

/** Classify a destination through `tine_names::link::classify`. Pure, O(bytes). */
export function localTarget(destination: LocalDestination, origin: LocalTargetOrigin): LocalTarget {
  const at = ORIGINS.indexOf(origin);
  const json = "text" in destination
    ? local_target_json(0, destination.text, undefined, undefined, at)
    : destination.url.type === "complex"
      ? local_target_json(URL_TYPES.indexOf("complex"), "", destination.url.protocol, destination.url.link, at)
      : local_target_json(URL_TYPES.indexOf(destination.url.type), destination.url.v, undefined, undefined, at);
  const answer = JSON.parse(json) as LocalTarget | null;
  if (answer === null) throw new Error(`local target: unreadable destination for ${origin}`);
  return answer;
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
export function refusedLinkScheme(scheme: string): boolean { return schemes.refused.includes(scheme); }
export function rememberableLinkScheme(scheme: string): boolean { return linkScheme(`${scheme}:`) === scheme && anchorDecision(`${scheme}:`) === "defer" && !NATIVE_SCHEMES.includes(scheme); }
export function anchorDecision(dest: string): AnchorDecision { return ROUTES[link_anchor_route(head(dest))]; }
export function isSchemeLess(decision: AnchorDecision): boolean { return decision === "relative" || decision === "drive"; }
export function anchorKeepsHref(decision: AnchorDecision): boolean { return decision === "relative" || decision === "web" || decision === "mail"; }
export function previewResourceDecision(dest: string): "local-candidate" | "browser" | "drop" { return PREVIEWS[link_preview_resource(head(dest))]; }
export function assetDestination(name: string): string { return link_asset_destination(name); }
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

/** Classify a graph-relative or outside local file link (owned in Rust). */
export function classifyFileLink(dest: string): FileLinkTarget | null {
  const raw = link_file_target(dest);
  if (!raw) return null;
  const path = raw.slice(1);
  if (raw[0] === "g") return { kind: "graph", path };
  return { kind: "outside", reason: raw[0] === "a" ? "absolute" : "escapes", path };
}

/** Resolve a local file target against a graph root (owned in Rust). */
export const resolveFileTarget = (target: FileLinkTarget, root: string): string =>
  link_resolve_file(target.kind === "graph" ? "graph" : target.reason, target.path, root);

/** Turn a resolved local/UNC path into a `file:` URL (owned in Rust). */
export const filePathUrl = (path: string): string => link_file_path_url(path);

/** Classify an absolute `file://` PDF URL (owned in Rust). */
export function classifyExternalPdf(dest: string): { kind: "pdf"; path: string } | { kind: "other" } {
  const path = link_external_pdf_path(dest);
  return path ? { kind: "pdf", path } : { kind: "other" };
}

/** Resolve a relative PDF file target into an absolute `file:` URL (owned in Rust). */
export const resolveRelativePdfUrl = (dest: string, target: FileLinkTarget, root: string): string | null =>
  link_relative_pdf_url(dest, target.kind === "outside" && target.reason === "absolute", target.path, root) ?? null;

/** Whether a PDF viewer filename routes through the outside-file reader. */
export const isExternalPdf = (filename: string): boolean =>
  anchorDecision(filename) === "file" && !/^\s/.test(filename);

/** Published browser asset URL (`../assets/<encoded>`), owned in Rust. */
export const publishedAssetUrl = (name: string): string | null => link_published_asset_url(name) ?? null;
