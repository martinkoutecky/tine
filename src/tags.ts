import { parserReady } from "./render/parse";
import { is_bare_tag, tag_token } from "./render/wasm/lsdoc_wasm.js";

/** True while the parser can read a bare tag extended from this prefix.
 * The picker accepts a lone `#` and punctuation that can become internal. */
export function isBareTagPrefix(value: string): boolean {
  return parserReady() ? is_bare_tag(value, true) : value === "";
}

export function isBareTagName(pageName: string): boolean {
  return parserReady() && is_bare_tag(pageName, false);
}

export function tagRef(pageName: string): string {
  return parserReady() ? tag_token(pageName) : `#[[${pageName}]]`;
}
