import { readdirSync, readFileSync } from "node:fs";
import { expect, it } from "vitest";

const source = (path: string) => readFileSync(
  process.env.OG_SOURCE_DIR ? `${process.env.OG_SOURCE_DIR}/${path}` : path, "utf8",
);

// GH #835: Quick Capture's narrow asset writes. The capture window has no
// GraphContext (by design), so these resolve the bound capture graph through
// capture_asset_slot instead; the same fail-closed generation rule applies.
const captureCommands = ["capture_import_asset", "capture_save_asset"];
const commands = [
  "copy_asset_file_to_clipboard",
  "edit_asset_external", "empty_asset_trash", "import_asset", "import_native_capture",
  "open_asset", "open_pdf", "rollback_pdf_area_image", "save_asset", "save_pdf_area_image", "trash_asset",
  "write_highlights",
];

it("all asset writes and OS handoffs require an intent-time binding generation", () => {
  const backend = source("src/interface/backend.ts");
  // Every Tauri command file, not just commands.rs: a command split into its own
  // module (pdf_crop_rollback.rs) must not escape the binding rule.
  const rustDir = process.env.OG_SOURCE_DIR ? `${process.env.OG_SOURCE_DIR}/src-tauri/src` : "src-tauri/src";
  const generated = source("src/interface/ipc.gen.ts");
  const commandsBlock = generated.split("export interface Commands {\n")[1]!.split("\n}\n")[0]!;
  const registeredNames = [...commandsBlock.matchAll(/^  (\w+):/gm)].map((match) => match[1]);
  const rustSources = readdirSync(rustDir).filter((file) => file.endsWith(".rs"))
    .map((file) => source(`src-tauri/src/${file}`));
  const commandBodies: [string, string][] = [];
  for (const name of registeredNames) {
    const re = new RegExp(`^pub\\(crate\\) (?:async )?fn ${name}\\s*[<(]`, "m");
    for (const text of rustSources) {
      const match = re.exec(text);
      if (!match) continue;
      const open = text.indexOf("{", match.index);
      for (let i = open, depth = 0; open >= 0 && i < text.length; i++) {
        if (text[i] === "{") depth++;
        else if (text[i] === "}" && --depth === 0) {
          commandBodies.push([name, text.slice(match.index, i + 1)]);
          break;
        }
      }
      break;
    }
  }
  const assetCommands = commandBodies.filter(([name, body]) =>
    /asset|pdf|highlight|^import_native_capture$/.test(name)
    || /tine_ops::(?:pdf_graph|assets)::|import_asset_from_path|asset_handoff_target/.test(body))
    .map(([name]) => name).filter((name) =>
      // approve_external_assets runs before a graph is bound: it names its root explicitly.
      !/^(?:read_|stream_|list_|asset_trash_stats|detect_|approve_external_assets$)/.test(name));
  expect(assetCommands.sort()).toEqual([...commands, ...captureCommands].sort());
  const typedBlock = generated.split("export type ByHandCommand")[0];
  for (const name of [...commands, ...captureCommands]) {
    const typeArgument = new RegExp(`^  ${name}:`, "m").test(typedBlock) ? "" : "<[^>]+>";
    expect(backend, `${name} must use the fail-closed assetCall boundary`).toMatch(
      new RegExp(`this\\.assetCall${typeArgument}\\("${name}"`),
    );
  }
  for (const name of captureCommands) {
    const body = commandBodies.find(([cmd]) => cmd === name)?.[1];
    expect(body, `${name} must resolve only the bound capture graph`).toMatch(
      /capture_asset_slot\(&state, window\.label\(\), binding_generation\)\?/,
    );
    expect(body, `${name} must not take generic graph access`).not.toMatch(/GraphContext|slot_for_context/);
  }
  for (const name of commands) {
    const body = commandBodies.find(([cmd]) => cmd === name)?.[1];
    expect(body, `${name} must use GraphContext's stale-binding refusal`).toMatch(/state: GraphContext<'_>/);
    expect(body).toMatch(/slot_for_context\(&state\)\?/);
  }
  expect(backend).toMatch(/bindingGeneration <= 0/);
});
