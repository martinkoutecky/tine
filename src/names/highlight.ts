import { highlight_page_asset, highlight_page_name } from "../render/wasm/lsdoc_wasm.js";

declare const highlightBrand: unique symbol;

export interface HighlightName {
  readonly [highlightBrand]: true;
  readonly pageName: string;
  readonly asset: string;
}

/** Compose the PDF highlight annotation page name from a sanitized asset key
 *  via `tine_names::HighlightName::from_asset` (`names.highlight`). */
export function highlight(assetKey: string): HighlightName {
  return {
    pageName: highlight_page_name(assetKey),
    asset: assetKey,
  } as HighlightName;
}

/** Recognize an existing `hls__` highlight page name via `tine_names::HighlightName::parse`. */
export function parseHighlight(pageName: string): HighlightName | null {
  const asset = highlight_page_asset(pageName);
  if (asset === undefined) return null;
  return { pageName, asset } as HighlightName;
}

/** Asset key / display title for a highlight page, else the original page name. */
export function highlightAssetOrName(pageName: string): string {
  return highlight_page_asset(pageName) ?? pageName;
}
