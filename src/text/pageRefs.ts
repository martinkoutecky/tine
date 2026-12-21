import { reference_target_name } from "../interface/wasm/lsdoc_wasm.js";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import type { GraphConfig } from "../types";

let legacyFileNames = GRAPH_CONFIG_DEFAULTS.file_name_format === "legacy";

export function setFileNameFormat(format: GraphConfig["file_name_format"] = GRAPH_CONFIG_DEFAULTS.file_name_format): void {
  legacyFileNames = format === "legacy";
}

/** Codec used by link targets; decoded-name caches depend on this as well as syntax. */
export function fileNameFormat(): "legacy" | "triple-lowbar" {
  return legacyFileNames ? "legacy" : "triple-lowbar";
}

/** The page an accepted link target names, by the native policy
 *  (`block_regions::reference_target_name`, filename candidates): an Org
 *  `[[file:…]]` link names the linked file's page, decoded with the graph's
 *  file-name format as the store names that file. O(target). */
export function linkTargetName(kind: string, value: string, label: string, org: boolean): string | undefined {
  return reference_target_name(kind, value, label, org, true, legacyFileNames);
}
