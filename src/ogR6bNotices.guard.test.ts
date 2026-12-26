import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("I-12: crossing notices use the graph record, never the device boolean; imitate settings.rs", () => {
  const native = readFileSync("src-tauri/src/settings.rs", "utf8");
  const get = native.split("pub(crate) fn get_app_bool(")[1].split("pub(crate) fn device_bool")[0];
  const set = native.split("pub(crate) async fn set_app_bool(")[1].split("/// Generic device-local STRING")[0];
  expect(get).toContain("if key != file_prefs::QUERYCROSSINGNOTICEDISMISSED.key()");
  expect(get).toContain("slot_for_context(&state)");
  expect(set).toContain("if key == file_prefs::QUERYCROSSINGNOTICEDISMISSED.key()");
  expect(set).toContain("set_crossing_notice_at(&dir, &slot.key, value)");
  expect(set).toContain("slot_for_context(&state)?");
  const filePrefs = JSON.parse(readFileSync("src/prefs/settingsFile.json", "utf8")) as Record<string, unknown>;
  expect(filePrefs.queryCrossingNoticeDismissed).toEqual({ graph: false });
  const macro = readFileSync("src/query/QueryMacro.tsx", "utf8");
  expect(macro).toContain("crossingNoticePrimed === graphEpoch()");
  expect(macro).toContain("revisionOwner(crossingNoticePreference, revision, graphOwner())");
});
