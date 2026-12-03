import { parserReady } from "./render/parse";
import { tag_token } from "./render/wasm/lsdoc_wasm.js";

const TAG_HARD_STOP = /[\s#,!?'":[\]]/;
const TAG_TRAILING_DELIM = /[.;]$/;

/** True while a user-entered bare-tag prefix can still become one lsdoc tag.
 * Empty is valid here because a lone `#` opens the tag picker. Trailing `.` and
 * `;` remain possible internal characters until the user finishes the name. */
export function isBareTagPrefix(value: string): boolean {
  return !TAG_HARD_STOP.test(value);
}

export function isBareTagName(pageName: string): boolean {
  return !!pageName && isBareTagPrefix(pageName) && !TAG_TRAILING_DELIM.test(pageName);
}

export function tagRef(pageName: string): string {
  return parserReady() ? tag_token(pageName) : `#[[${pageName}]]`;
}
