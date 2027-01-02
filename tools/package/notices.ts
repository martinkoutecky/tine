// The notices of the libraries that are built into the program: what each asks to go along with every copy.
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, relative } from "node:path";

const top = join(import.meta.dirname, "../..");
const NOTICE = /^(licen[cs]e|copying|notice|copyright|unlicense)/i;
const IS_CODE = /\.(rs|js|mjs|ts|json|py|sh|toml)$/i;

interface Library {
  readonly name: string;
  readonly folder: string;
  readonly licence: string;
}

/** Every notice in the library's folder, also of what it has taken in from others. */
function noticesIn(folder: string): string[] {
  const files = readdirSync(folder, { recursive: true, withFileTypes: true }).filter((file) => file.isFile());
  const inside = files.map((file) => relative(folder, join(file.parentPath, file.name)));
  const own = inside.filter((path) => !/(^|[\\/])(node_modules|tests?|examples|fuzz)[\\/]/.test(path));
  return own.filter((path) => NOTICE.test(path.split(/[\\/]/).pop()!) && !IS_CODE.test(path)).sort();
}

interface Metadata {
  readonly packages: readonly { id: string; name: string; version: string; license: string | null; manifest_path: string; source: string | null }[];
  readonly resolve: { readonly nodes: readonly { id: string; deps: readonly { pkg: string; dep_kinds: readonly { kind: string | null }[] }[] }[] };
}

/** What is built into this crate of ours for this target, and comes from elsewhere. */
function crates(root: string, target: string): Library[] {
  const args = ["metadata", "--format-version", "1", "--locked", "--filter-platform", target];
  const said = spawnSync("cargo", args, { cwd: top, encoding: "utf8", maxBuffer: 2 ** 28 });
  if (said.status !== 0) throw new Error(`cargo metadata: ${said.stderr}`);
  const { packages, resolve } = JSON.parse(said.stdout) as Metadata;
  const by = new Map(packages.map((one) => [one.id, one]));
  const nodes = new Map(resolve.nodes.map((node) => [node.id, node]));
  const seen = new Set<string>();
  const queue = [packages.find((one) => one.name === root && one.source === null)!.id];
  for (let id = queue.pop(); id !== undefined; id = queue.pop()) {
    if (seen.has(id)) continue;
    seen.add(id);
    for (const dep of nodes.get(id)!.deps) if (dep.dep_kinds.some(({ kind }) => kind === null)) queue.push(dep.pkg);
  }
  const ours = [...seen].map((id) => by.get(id)!).filter((one) => one.source !== null);
  return ours.map((one) => ({ name: `${one.name} ${one.version}`, folder: join(one.manifest_path, ".."), licence: one.license ?? "see below" }));
}

/** What the window brings along. */
function modules(): Library[] {
  type Lock = { packages: Record<string, { version: string; license?: string; dev?: boolean; optional?: boolean }> };
  const { packages } = JSON.parse(readFileSync(join(top, "package-lock.json"), "utf8")) as Lock;
  const built = Object.entries(packages).filter(([path, one]) => path && !one.dev && !one.optional && existsSync(join(top, path)));
  return built.map(([path, one]) => ({
    name: `${path.split("node_modules/").pop()} ${one.version}`, folder: join(top, path), licence: one.license ?? "see below",
  }));
}

const OWN = `Tine Next. Copyright (C) 2026 Martin Koutecký.
Licence: GNU AGPL-3.0-only, in the file LICENSE beside this one.
Parts of the look come from Logseq (https://github.com/logseq/logseq), © its authors, AGPL-3.0. Tine is not affiliated with Logseq.
`;

/** One text for all of them; equal notices stand once. */
export function notices(target: string): string {
  const mac = target === "universal-apple-darwin" ? ["aarch64-apple-darwin", "x86_64-apple-darwin"] : [target];
  const all = [...mac.flatMap((one) => crates("tine", one)), ...crates("near", "wasm32-unknown-unknown"), ...modules()];
  const libraries = [...new Map(all.map((one) => [one.name, one])).values()].sort((a, b) => (a.name < b.name ? -1 : 1));
  const texts = new Map<string, string[]>();
  const without: string[] = [];
  for (const { name, folder, licence } of libraries) {
    // the letters that this one speaks of are not those of pdf.js here (ui/pdf-fonts), and their own notice stands in licences/fonts.txt
    const found = noticesIn(folder).filter((path) => !path.endsWith("LICENSE_LIBERATION"));
    if (!found.length) without.push(`${name} (${licence})`);
    for (const path of found) {
      const text = readFileSync(join(folder, path), "utf8").replaceAll("\r\n", "\n").trim();
      const named = `${name} (${licence})${/[\\/]/.test(path) ? `, ${path.replaceAll("\\", "/")}` : ""}`;
      texts.set(text, [...(texts.get(text) ?? []), named]);
    }
  }
  const line = "=".repeat(78);
  const parts = [...texts].map(([text, names]) => `${line}\n${[...new Set(names)].join("\n")}\n\n${text}\n`);
  const head = `${OWN}\nTine Next is built with the libraries named here. Each is followed by the notice that it asks to go along.\nTheir source: https://crates.io/crates/NAME for those in Rust, https://www.npmjs.com/package/NAME for the others; none is changed but pdf.js.\n`;
  const bare = `${line}\nThese bring no text of their own, only the name of their licence, whose words stand above:\n${without.join("\n")}\n`;
  return [head, ...parts, ...(without.length ? [bare] : [])].join("\n");
}
