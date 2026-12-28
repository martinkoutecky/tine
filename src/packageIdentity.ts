import { parsePluginGrammar } from "./plugins/grammar.mjs";

/** Plugin/theme manifest identity syntax, shared by local manifests and the signed
 * registry. Pure, O(value length), no I/O; false lets each caller retain its own
 * error wording. Storage path admission is a separate native policy: it allows
 * trailing hyphens in IDs. A version names a folder there, so it is at most 64
 * characters and its prerelease neither starts nor ends with a dot.
 */
const VERSION = /^(?=.{1,64}$)(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(?:-(?!\.)[0-9A-Za-z.-]*[0-9A-Za-z-])?$/;
export const isPackageId = (value: string): boolean => parsePluginGrammar(value, "packageId") !== null;
export const isPackageVersion = (value: string): boolean => VERSION.test(value);
