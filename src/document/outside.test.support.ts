import { activatePageInstance, recordOutline } from "./instance";

let versions = 0;
/** A test that writes new nodes under old keys stands for a page read from
 * outside: give the page the new instance and outline such an install gives it. */
export function replacedOutside(name = "Source"): void {
  recordOutline(name, `outside ${++versions}`, false);
  activatePageInstance(name);
}
