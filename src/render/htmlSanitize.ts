import policy from "../../fixtures/html-sanitize-policy.json";
import DOMPurify from "dompurify";
import {
  DEFERRED_HREF,
  anchorDecision,
  anchorKeepsHref,
  previewResourceDecision,
  rawHtmlLocalImagePath,
  webUrlPrefix,
} from "../names";
import { color_only_styles } from "../interface/wasm/lsdoc_wasm.js";

// The raw-HTML render policy — the single allowlist that both render surfaces
// apply to raw inline/block HTML embedded in a Markdown/Org block (D-20261218-SAN).
//
// WHY a policy and not a parse: lsdoc emits `inline_html`/`raw_html` nodes with
// the source bytes VERBATIM (byte-parity with mldoc — mldoc doesn't sanitize
// either). Sanitizing is a *render-layer* safety decision, so it lives at each
// render boundary, NOT in the parser. Tine keeps two engines (DOMPurify in the
// app, ammonia in the Rust static export), but BOTH read the one table in
// `fixtures/html-sanitize-policy.json`: shared `tags`, `genericAttributes`,
// `tagAttributes`, `styleProperties`, and `schemes`, plus `export` fields
// (`linkRel`, `denyDataAttributes`, and `snippet`, the wider list for an
// `@@html: ...@@` snippet, which the app does not draw) for static publication.
// `fixtures/html-sanitize-cases.json` checks their shared safety outcomes.
//
// Four intentional browser-only engine differences live in `rawHtmlPresentation`
// below rather than in separate policy tables:
// 1. Sandboxed HTTP(S) `<iframe>` fast-path when `allowIframe` is true (export strips raw `<iframe>`).
// 2. Opt-in local-file `<img>` IPC blob swap (export never reads the author's local disk).
// 3. Colour-only `style` pre-extracted via `colorOnlyStyles` and reattached after `IN_PLACE`
//    DOMPurify, whereas ammonia filters `style` inline via `attribute_filter`.
// 4. Non-direct `a[href]` schemes deferred to `data-tine-href` consent handoff, whereas
//    export emits `<a href>` directly with `export.linkRel`.
//
// Threat model: notes aren't self-authored (Syncthing sync, import, paste,
// shared graphs), and in Tauri an injected `onerror=`/`<script>` can call Tine's
// IPC to read/write the whole graph or exfiltrate via `fetch`; the export
// re-publishes raw HTML as served content. So: allowlist tags + per-tag attrs,
// drop all event handlers, `aria-*`, `data-*`, and (all but colour declarations
// of) `style`, and build DOMPurify's URI rule from the policy's scheme lists.

/** Tags that survive sanitization — inline text formatting plus a small set of
 *  containers, tables, links, images, and native playback elements (shared table).
 *  Deliberately excludes `<iframe>`, `<script>`, `<object>`, `<embed>`, forms,
 *  and anything executable. (The app renders a sandboxed-https `<iframe>` via a
 *  SEPARATE path in `renderRawHtml`, layered above this allowlist.) */
export const RAW_HTML_TAGS = policy.tags;

const TAG_ATTRIBUTES: Readonly<Record<string, readonly string[]>> = policy.tagAttributes;
const SCHEME_PREFIX = [...policy.schemes.web, ...policy.schemes.contact]
  .map((s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
  .join("|");
const ALLOWED_URI_REGEXP = new RegExp(`^(?:(?:${SCHEME_PREFIX}):|[^a-z]|[a-z+.\\-]+(?:[^a-z+.\\-:]|$))`, "i");
const ALLOW_TAG_ATTR = (attr: string, tag: string): boolean =>
  Object.hasOwn(TAG_ATTRIBUTES, tag) && TAG_ATTRIBUTES[tag].includes(attr);

// --- Local-file `<img>` support (opt-in; see localFileSettings + ADR 0019) ---
// The sanitizer strips a `file:`/absolute-path `src`, so a raw-HTML `<img>` pointing
// at a local file loses its src. When the user has opted in, the app matches the
// sanitized `<img>` elements (in document order) back to these scanned paths and
// swaps in a blob URL read over the gated IPC. The paths are projected from the same inert DOM used for sanitizing.

// --- Colour-only `style` (GH #243) ---
// OG's DOMPurify default keeps `style` on hiccup/raw HTML, which is how Logseq users
// write `[:span {:style "color: red"} "x"]`. Tine keeps only colour declarations, so a
// shared note can recolor text but never position, resize, hide or fetch anything.
// The rule is the export sanitizer's (`color_only_style` in tine-names' html_sanitize,
// through wasm), so the app and a published page keep the same declarations.

/** The colour declarations each `style` value keeps ("" if none), in order: one
 *  wasm call for all of them, equal values computed once. Values travel as one
 *  string plus UTF-16 lengths (no separator an attribute value could contain).
 *  O(total bytes). */
export function colorOnlyStyles(values: readonly string[]): string[] {
  if (values.length === 0) return [];
  const slot = new Map<string, number>();
  const unique: string[] = [];
  const index = values.map((value) => {
    let i = slot.get(value);
    if (i === undefined) slot.set(value, (i = unique.push(value) - 1));
    return i;
  });
  const lengths = Uint32Array.from(unique, (value) => value.length);
  const keptLengths = new Uint32Array(unique.length);
  const joined = color_only_styles(unique.join(""), lengths, keptLengths);
  const kept: string[] = [];
  let at = 0;
  for (const n of keptLengths) kept.push(joined.slice(at, (at += n)));
  return index.map((i) => kept[i]);
}

/** Keep, defer or drop a sanitized anchor's href according to the scheme policy. */
function deferAnchorHref(anchor: Element): void {
  const dest = anchor.getAttribute("href");
  if (dest === null) return;
  const decision = anchorDecision(dest);
  if (anchorKeepsHref(decision)) return;
  anchor.removeAttribute("href");
  if (decision === "drop") return;
  anchor.setAttribute(DEFERRED_HREF, dest);
  anchor.setAttribute("role", "link");
  anchor.setAttribute("tabindex", "0");
}

export interface HtmlIframe { src: string; width?: string; height?: string }
export interface HtmlPresentation { html: string; localImages: (string | null)[]; iframe: HtmlIframe | null }

/** Raw HTML presentation owner: parse once in an inert DOM, optionally select
 * the sandboxed HTTP(S) iframe, otherwise sanitize in place against the shared
 * per-tag attribute and scheme table (`fixtures/html-sanitize-policy.json`).
 * Local image paths align with surviving sanitized images, including removed
 * ancestor subtrees. O(fragment bytes/nodes); no IPC, fetching, shared hooks or
 * retained DOM cache.
 */
export function rawHtmlPresentation(text: string, allowIframe = false): HtmlPresentation {
  const root = document.implementation.createHTMLDocument("").createElement("div");
  root.innerHTML = text;
  const frame = allowIframe ? root.querySelector("iframe") : null;
  const src = frame?.getAttribute("src");
  if (frame && src && webUrlPrefix(src)) {
    const dimension = (name: "width" | "height") => {
      const attr = frame.getAttribute(name)?.trim();
      const style = frame.style.getPropertyValue(name);
      // Inline CSS overrides HTML presentation attributes, as in a browser.
      // Numeric HTML dimensions are pixels, never unitless CSS lengths.
      if (/^\d+(?:\.\d+)?(?:px|%)$/i.test(style)) return style;
      if (!attr || !/^\d+(?:\.\d+)?(?:px|%)?$/i.test(attr)) return undefined;
      return /^\d+(?:\.\d+)?$/.test(attr) ? `${attr}px` : attr;
    };
    return { html: "", localImages: [], iframe: { src, width: dimension("width"), height: dimension("height") } };
  }
  const paths = new WeakMap<Element, string>();
  for (const element of root.querySelectorAll("[src], [poster]")) {
    for (const attr of ["src", "poster"] as const) {
      const value = element.getAttribute(attr);
      if (value === null) continue;
      const decision = previewResourceDecision(value);
      if (decision === "drop") element.removeAttribute(attr);
      if (decision === "local-candidate" && attr === "src" && element.localName === "img") {
        const path = rawHtmlLocalImagePath(value);
        if (path !== null) paths.set(element, path);
      }
    }
  }
  // DOMPurify runs IN_PLACE, so surviving elements keep identity: capture the colour
  // declarations first and put them back on whatever survives.
  const colors = new Map<Element, string>();
  const styled = [...root.querySelectorAll("[style]")];
  colorOnlyStyles(styled.map((element) => element.getAttribute("style") ?? "")).forEach((kept, i) => {
    if (kept) colors.set(styled[i], kept);
  });
  DOMPurify.sanitize(root, {
    ALLOWED_TAGS: RAW_HTML_TAGS,
    ALLOWED_ATTR: policy.genericAttributes,
    ADD_ATTR: ALLOW_TAG_ATTR,
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    ALLOWED_URI_REGEXP,
    IN_PLACE: true,
  });
  for (const anchor of root.querySelectorAll("a[href]")) deferAnchorHref(anchor);
  for (const [element, kept] of colors) if (root.contains(element)) element.setAttribute("style", kept);
  return { html: root.innerHTML, localImages: [...root.querySelectorAll("img")].map((image) => paths.get(image) ?? null), iframe: null };
}
