import { highlight_page_asset, highlight_page_name } from "../interface/wasm/lsdoc_wasm.js";

/** Compose the PDF highlight annotation page name from a sanitized asset key
 *  via `tine_names::HighlightName::from_asset`. */
export function highlight(assetKey: string): string {
  return highlight_page_name(assetKey);
}

/** Asset key / display title for a highlight page, else the original page name. */
export function highlightAssetOrName(pageName: string): string {
  return highlight_page_asset(pageName) ?? pageName;
}
