import type { PaneRouter, open } from "./navigation";
import type { Route } from "./routeTypes";
import type { Backend } from "./backend";
import { backend } from "./backend";

export type PublishedPermalinkTarget =
  | { kind: "page"; page: string }
  | { kind: "block"; block: string };

/** In a quick share viewer, the key is the part of the fragment
 *  the reader never changes. Permalinks are written and read after it. */
let sharePrefix: string | null = null;

/** Set by the snapshot loader once a share opened; null outside share mode. */
export function setQuickSharePrefix(prefix: string | null): void {
  sharePrefix = prefix;
}

/** The fragment as the public permalink grammar sees it: a share's own
 *  prefix removed, so `#<prefix>/page/x` reads as `#/page/x`. */
function permalinkPart(hash: string): string {
  if (sharePrefix === null) return hash;
  const own = `#${sharePrefix}`;
  return hash === own ? "" : hash.startsWith(`${own}/`) ? `#${hash.slice(own.length)}` : "";
}

const PAGE_PREFIX = "#/page/";
const BLOCK_PREFIX = "#/block/";

function decodeSegment(value: string): string | null {
  try {
    const decoded = decodeURIComponent(value);
    return decoded.length > 0 ? decoded : null;
  } catch {
    return null;
  }
}

/** Stable, static-host-safe fragment for a published page or block. */
export function publishedPermalinkHash(target: PublishedPermalinkTarget): string {
  return target.kind === "page"
    ? `${PAGE_PREFIX}${encodeURIComponent(target.page)}`
    : `${BLOCK_PREFIX}${encodeURIComponent(target.block)}`;
}

/** Parse only the public permalink grammar. */
export function parsePublishedPermalinkHash(hash: string): PublishedPermalinkTarget | null {
  const match = hash.startsWith(PAGE_PREFIX)
    ? { kind: "page" as const, encoded: hash.slice(PAGE_PREFIX.length) }
    : hash.startsWith(BLOCK_PREFIX)
      ? { kind: "block" as const, encoded: hash.slice(BLOCK_PREFIX.length) }
      : null;
  if (!match || match.encoded.includes("/")) return null;
  const decoded = decodeSegment(match.encoded);
  if (!decoded) return null;
  return match.kind === "page"
    ? { kind: "page", page: decoded }
    : { kind: "block", block: decoded };
}

export type OpenPublishedPermalinkResult =
  | { status: "ignored" | "invalid" | "missing" }
  | { status: "opened"; target: PublishedPermalinkTarget; route: Route };

/** Apply a public fragment after graph open. Page links use the core's
 *  inventory routing, and block links use its indexed UUID resolution. */
export async function openPublishedPermalink(
  hash: string,
  router: PaneRouter,
  reads: Pick<Backend, "resolveBlock">,
  go: typeof open,
  current: () => boolean,
): Promise<OpenPublishedPermalinkResult> {
  hash = permalinkPart(hash);
  if (!hash) return { status: "ignored" };
  const target = parsePublishedPermalinkHash(hash);
  if (!target) return { status: "invalid" };
  if (target.kind === "block") {
    const group = await reads.resolveBlock(target.block);
    if (!current()) return { status: "ignored" };
    if (!group) return { status: "missing" };
    go({ name: group.page, pageKind: group.kind, path: group.path, block: target.block }, "here", { router, show: "in-page" });
  } else {
    const [{ publishedName }, { filePage }] = await Promise.all([import("./nameIndex"), import("./routeTypes")]);
    const answer = await publishedName(target.page);
    if (!current()) return { status: "ignored" };
    const file = answer.kind === "existing" || answer.kind === "alias" ? answer.destination : null;
    if (!file) return { status: "missing" };
    go(filePage(file.title, file.kind, file.path), "here", { router });
  }
  return { status: "opened", target, route: router.route() };
}

/** `undefined` means the workspace is ambiguous and the existing address must
 *  stay untouched. `null` means it is unambiguous but is not showing a page. */
export async function publishedPermalinkForWorkspace(
  paneCount: number,
  tabCount: number,
  route: Route,
  revealedBlock?: string,
  reads: Pick<Backend, "publishedJournalSpelling"> = backend(),
): Promise<PublishedPermalinkTarget | null | undefined> {
  if (paneCount !== 1 || tabCount !== 1) return undefined;
  if (route.kind !== "page") return null;
  const block = route.block ?? revealedBlock;
  if (block) return { kind: "block", block };
  const daySpelling = route.pageKind === "journal" && route.path
    ? await reads.publishedJournalSpelling?.(route.path, route.day)
    : undefined;
  return { kind: "page", page: daySpelling ?? route.name };
}

/** Replace the displayed fragment without adding a browser-history entry. */
export function replacePublishedPermalink(
  target: PublishedPermalinkTarget | null,
  browser: Pick<Window, "location" | "history"> = window,
): void {
  const permalink = target ? publishedPermalinkHash(target) : "";
  const nextHash = sharePrefix === null ? permalink : `#${sharePrefix}${permalink.slice(1)}`;
  if (browser.location.hash === nextHash) return;
  const url = new URL(browser.location.href);
  url.hash = nextHash ? nextHash.slice(1) : "";
  browser.history.replaceState(browser.history.state, "", url.href);
}
