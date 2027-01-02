// node tools/clean/copy.ts FOLDER: copies what tools/clean/files.txt lists, as it stands in this tree, into a new folder. Ours: it asks Git.
import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";

const top = join(import.meta.dirname, "../..");
const to = process.argv[2];
if (!to || existsSync(to)) {
  console.error("copy.ts FOLDER: a folder that is not there yet");
  process.exit(2);
}
const lines = readFileSync(join(import.meta.dirname, "files.txt"), "utf8").split("\n").filter((l) => l && !l.startsWith("#"));
const isUnder = (file: string, of: readonly string[]): boolean => of.some((l) => file === l || file.startsWith(`${l}/`));
const wanted = lines.filter((l) => !l.startsWith("!"));
const not = lines.filter((l) => l.startsWith("!")).map((l) => l.slice(1));
const git = spawnSync("git", ["-C", top, "ls-files", "-coz", "--exclude-standard"], { encoding: "utf8", maxBuffer: 1 << 28 });
if (git.status !== 0) throw new Error(git.stderr);
const files = [...new Set(git.stdout.split("\0"))].filter((f) => f && existsSync(join(top, f)) && isUnder(f, wanted) && !isUnder(f, not));
const missing = [...wanted, ...not].filter((l) => !existsSync(join(top, l)));
if (missing.length) {
  console.error(`in files.txt, but not here: ${missing.join(", ")}`);
  process.exit(1);
}
for (const file of files) {
  mkdirSync(dirname(join(to, file)), { recursive: true });
  cpSync(join(top, file), join(to, file), { verbatimSymlinks: true });
}
console.log(`${files.length} files in ${to}`);
