import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { COMMAND_POLICY } from "./interface/ipc.gen";

function rustFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry => {
    const file = `${dir}/${entry.name}`;
    return entry.isDirectory() ? rustFiles(file) : file.endsWith(".rs") ? [file] : [];
  });
}

function findAsyncCommandBody(name: string): string | undefined {
  const signature = new RegExp(`^[ \\t]*(?:pub(?:\\([^)]+\\))? )?async fn ${name}\\s*[<(]`, "m");
  for (const file of rustFiles("src-tauri/src")) {
    const source = readFileSync(file, "utf8");
    const match = signature.exec(source);
    if (!match) continue;
    const open = source.indexOf("{", match.index);
    for (let i = open, depth = 0; open >= 0 && i < source.length; i++) {
      if (source[i] === "{") depth++;
      else if (source[i] === "}" && --depth === 0) return source.slice(match.index, i + 1);
    }
  }
  return undefined;
}

describe("L7s4-03 native read dispatch", () => {
  it.each(["read_asset", "read_external_pdf", "read_local_image", "read_text_file", "read_journal_file", "sync_conflict_diff"])("dispatches %s through the blocking pool", name => {
    const body = findAsyncCommandBody(name);
    expect(body).toBeDefined();
    expect(body).toMatch(/off_ui\(|spawn_blocking\(/);
  });
  it("requires review for every new synchronous command", () => {
    expect([...COMMAND_POLICY.sync].sort()).toMatchSnapshot();
  });
});
