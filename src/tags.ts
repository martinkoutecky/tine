import { parserReady } from "./render/parse";
import { is_bare_tag, tag_token } from "./render/wasm/lsdoc_wasm.js";

/** True while a user-entered prefix can still use the writer's bare spelling.
 * Empty is valid here because a lone `#` opens the tag picker. A trailing `.`
 * can become internal once the user types another character. */
export function isBareTagPrefix(value: string): boolean {
  return parserReady() ? is_bare_tag(value, true) : value === "";
}

export function isBareTagName(pageName: string): boolean {
  return parserReady() && is_bare_tag(pageName, false);
}

export function tagRef(pageName: string): string {
  return parserReady() ? tag_token(pageName) : `#[[${pageName}]]`;
}
