import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("GH #630 sends an unresolved folder as a typed status through the existing Rust DTO", () => {
  const plugin = readFileSync(new URL("../src-tauri/gen/android/app/src/main/java/page/tine/app/GraphFolderPickerPlugin.kt", import.meta.url), "utf8");
  const unresolved = plugin.slice(plugin.indexOf("if (path.isNullOrEmpty())"), plugin.indexOf('ret.put("status", "picked")'));
  expect(unresolved).toContain('ret.put("status", "local-folder-required")');
  expect(unresolved).toContain("invoke.resolve(ret)");
  expect(unresolved).not.toContain("invoke.reject");
  const bridge = readFileSync(new URL("../src-tauri/src/android_folder_picker.rs", import.meta.url), "utf8");
  expect(bridge).toContain("status: String");
  expect(bridge).toContain("run_mobile_plugin");
});

it("asks for file access before anything else on every supported Android version", () => {
  const plugin = readFileSync(new URL("../src-tauri/gen/android/app/src/main/java/page/tine/app/GraphFolderPickerPlugin.kt", import.meta.url), "utf8");
  const allowed = plugin.slice(plugin.indexOf("private fun fileAccessAllowed()"));
  expect(allowed.slice(0, allowed.indexOf("\n  }"))).toMatch(/isExternalStorageManager\(\)[\s\S]*getPermissionState\(STORAGE\)/);
  // Every command goes through the question, and only an allowed one proceeds.
  expect(plugin.match(/@Command\s+fun \w+\(invoke: Invoke\)[^\n]*/g)).toEqual([
    "@Command\n  fun pickGraphFolder(invoke: Invoke) = withFileAccess(invoke)",
    "@Command\n  fun requestGraphParent(invoke: Invoke) = withFileAccess(invoke)",
  ]);
  expect(plugin).toMatch(/private fun proceed\(invoke: Invoke\) \{\s+if \(!fileAccessAllowed\(\)\) \{\s+resolveStatus\(invoke, "permission-needed"\)/);
  expect(plugin).toContain("Manifest.permission.WRITE_EXTERNAL_STORAGE");
  expect(plugin).toContain('requestPermissionForAlias(STORAGE, invoke, "storagePermissionResult")');
});

it("says which file access was refused, since Android 10 and older have no All files access", () => {
  const plugin = readFileSync(new URL("../src-tauri/gen/android/app/src/main/java/page/tine/app/GraphFolderPickerPlugin.kt", import.meta.url), "utf8");
  const status = plugin.slice(plugin.indexOf("private fun resolveStatus("));
  expect(status.slice(0, status.indexOf("\n  }"))).toContain('ret.put("ordinary_permission", Build.VERSION.SDK_INT < Build.VERSION_CODES.R)');
  const bridge = readFileSync(new URL("../src-tauri/src/android_folder_picker.rs", import.meta.url), "utf8");
  expect(bridge).toContain("ordinary_permission: answer.ordinary_permission");
});

it("asks Android to offer keeping the app's data when Tine is uninstalled", () => {
  const manifest = readFileSync(new URL("../src-tauri/gen/android/app/src/main/AndroidManifest.xml", import.meta.url), "utf8");
  const application = manifest.slice(manifest.indexOf("<application"), manifest.indexOf("<activity"));
  expect(application).toContain('android:hasFragileUserData="true"');
});

it("shows notices above the Welcome screen and the new-graph dialog", () => {
  const read = (sheet: string) => readFileSync(new URL(`./styles/${sheet}.css`, import.meta.url), "utf8");
  const layer = (name?: string) => Number(read("floating").match(new RegExp(`${name}: (\\d+)`))?.[1]);
  const above = layer(read("app").match(/\.toast-stack \{[^}]*?z-index: var\((--[a-z-]+)\)/)?.[1]);
  expect(above).toBeGreaterThan(layer(read("pdf-workspace").match(/\.welcome-overlay \{[^}]*?z-index: var\((--[a-z-]+)\)/)?.[1]));
  expect(above).toBeGreaterThan(layer(read("floating").match(/\.floating-veil \{[^}]*?z-index: var\((--[a-z-]+)\)/)?.[1]));
});
