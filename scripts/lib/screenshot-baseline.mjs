import { execFileSync } from "node:child_process";
import { existsSync } from "node:fs";
import path from "node:path";
import { normalizePath } from "vite";

/** Load selected historical source files at their working-tree Vite IDs. */
export function screenshotBaseline(revision, files) {
  const root = process.cwd();
  const replacements = new Map();
  if (revision) {
    for (const [file] of files) {
      if (!existsSync(path.join(root, file))) throw new Error(`Missing baseline target: ${file}`);
    }
    const paths = [...new Set(files.flat())];
    const present = new Set(execFileSync("git", ["ls-tree", "-r", "--name-only", revision, "--", ...paths],
      { cwd: root, encoding: "utf8" }).trimEnd().split("\n"));
    for (const [file, previous = file] of files) {
      const historical = present.has(file) ? file : previous;
      const source = execFileSync("git", ["show", `${revision}:${historical}`],
        { cwd: root, encoding: "utf8", maxBuffer: 4 * 1024 * 1024 });
      replacements.set(normalizePath(path.resolve(root, file)), { source, historical: normalizePath(path.resolve(root, historical)) });
    }
  }
  return {
    name: "screenshot-baseline",
    enforce: "pre",
    load(id) {
      return replacements.get(id.split("?")[0])?.source;
    },
    async resolveId(source, importer) {
      const historical = replacements.get(importer)?.historical;
      if (!historical || historical === importer || !source.startsWith(".")) return;
      // Old sibling imports may point to a component that stayed in the old directory.
      return await this.resolve(source, historical, { skipSelf: true })
        ?? await this.resolve(source, importer, { skipSelf: true });
    },
  };
}
