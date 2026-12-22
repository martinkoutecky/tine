import { tag_for } from "./interface/wasm/lsdoc_wasm.js";

/** How a tag naming a page is written, `#name` or `#[[name]]`: the core's one rule, which a
 * page rename follows too (`tine_text::tags::tag_for`). O(name). */
export { tag_for as tagRef } from "./interface/wasm/lsdoc_wasm.js";

export const isBareTagName = (name: string): boolean => tag_for(name) === `#${name}`;

/** Whether `value` can be inside one bare tag still being typed: a lone `#` opens the picker, and
 * what may not begin or end a name (`+`, `.`, `;`) may stand in it. */
export const isBareTagPrefix = (value: string): boolean => isBareTagName(`a${value}a`);
