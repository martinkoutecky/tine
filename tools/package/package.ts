// Makes of the built program the files that somebody downloads. Called by `node tools/clean/build.ts --packages`; compiles nothing.
//   Linux     one file that starts as it is (AppImage), .deb, .rpm
//   Windows   an installer that needs no administrator, and the same as a folder to unpack (.zip)
//   macOS     the finished app, not signed, and beside it the list of its programs and its entitlements: whoever has the keys signs it and
//             makes the .dmg
// What those who download read is DOWNLOAD.md and, for Windows, WINDOWS.md. They lie in `packages` beside the program. What the packages say of Tine stands in app/tauri.conf.json, "bundle"; packing itself is
// Tauri's. The sizes of the icon: npx tauri icon app/icons/icon.svg -o SOME-FOLDER, and from there the six that the settings name.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, closeSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, openSync, readdirSync, readFileSync, readSync, symlinkSync, writeFileSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { notices } from "./notices.ts";

const top = join(import.meta.dirname, "../..");
const config = JSON.parse(readFileSync(join(top, "app/tauri.conf.json"), "utf8")) as { productName: string; identifier: string; mainBinaryName: string };

function run(program: string, args: readonly string[], more: { cwd?: string; env?: NodeJS.ProcessEnv } = {}): void {
  const done = spawnSync(program, args, { cwd: top, stdio: "inherit", ...more });
  if (done.status !== 0) throw new Error(`failed: ${program} ${args.join(" ")}${done.error ? `: ${done.error.message}` : ""}`);
}

/** The version in Cargo.toml, which Tauri takes for the packages too. */
function version(): string {
  const workspace = readFileSync(join(top, "Cargo.toml"), "utf8").split("[workspace.package]")[1];
  return /^version = "(.+)"$/m.exec(workspace ?? "")![1]!;
}

/** What the program says of itself is the number on its files. One for another system can't be asked. */
function isOfThisVersion(program: string): void {
  const said = spawnSync(program, ["--version"], { encoding: "utf8" });
  if (said.error) return console.log(`package: NOT CHECKED, as it doesn't run here: that ${basename(program)} says version ${version()}`);
  const own = said.stdout.trim().split(" ")[1] ?? "";
  if (own.split(/[+,]/)[0] !== version()) throw new Error(`the program says "${said.stdout.trim()}", the files would say ${version()}`);
}

/** The newest glibc it asks for, as `2.36`. */
function glibc(program: string): string {
  const found = [...readFileSync(program, "latin1").matchAll(/GLIBC_2\.(\d+)/g)].map((match) => Number(match[1]));
  return `2.${Math.max(...found)}`;
}

/** Tauri's packer, on the program as it lies there. What is made beside the build is handed in here, as every build would ask for it. */
function tauri(program: string, target: string, kinds: readonly string[], bundle: object, more: object = {}): string {
  const isOfTarget = basename(dirname(dirname(program))) === target;
  const settings = JSON.stringify({ ...more, bundle: { active: true, ...bundle } });
  const isDebug = basename(dirname(program)) === "debug"; // for a trial: it is there much sooner than a release
  const how = ["--ci", "--no-sign", "--no-binary-patching", "--bundles", kinds.join(","), "--config", settings];
  const env = { ...process.env, CARGO_TARGET_DIR: dirname(dirname(isOfTarget ? dirname(program) : program)) };
  run(process.execPath, [join(top, "node_modules/@tauri-apps/cli/tauri.js"), "bundle", ...how, ...(isDebug ? ["--debug"] : []), ...(isOfTarget ? ["--target", target] : [])], { env });
  return join(dirname(program), "bundle");
}

const only = (folder: string, end: string): string => {
  const found = readdirSync(folder).filter((name) => name.endsWith(end));
  if (found.length !== 1) throw new Error(`${folder}: one *${end} expected, found ${found.length}`);
  return join(folder, found[0]!);
};

/** From elsewhere, and exactly these bytes. */
async function fetched(url: string, sha256: string, into: string): Promise<string> {
  const file = join(into, basename(url));
  const bytes = Buffer.from(await (await fetch(url)).arrayBuffer());
  const has = createHash("sha256").update(bytes).digest("hex");
  if (has !== sha256) throw new Error(`${url}: not the file that is expected (sha256 ${has})`);
  writeFileSync(file, bytes);
  chmodSync(file, 0o755);
  return file;
}

/** Tine Next takes nothing from an installed Tine (Q27): no kind of file, no link, no name but its own. Read from what was made. */
function takesNothing(file: string, has: readonly string[], lacks: readonly string[]): void {
  const text = readFileSync(file, "utf8");
  for (const own of has) if (!text.includes(own)) throw new Error(`${file}: \`${own}\` is missing`);
  for (const taken of lacks) if (text.includes(taken)) throw new Error(`${file}: has \`${taken}\``);
}

const APPIMAGE = "https://github.com/AppImage";
const MACHINE: Record<string, { runtime: string } | undefined> = {
  x86_64: { runtime: "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d" },
  aarch64: { runtime: "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444" },
};

/** The files of the .deb with a start script of ours. Tauri's own AppImage brings the WebKitGTK and GTK of the building computer: older,
 *  six times as large, without input methods and sound, and at odds with newer graphics drivers (world.md, "AppImage"). */
async function appImage(files: string, machine: string, needs: string, work: string, out: string): Promise<void> {
  const folder = join(work, "AppDir");
  cpSync(files, folder, { recursive: true });
  writeFileSync(join(folder, "AppRun"), readFileSync(join(import.meta.dirname, "AppRun"), "utf8").replaceAll("@GLIBC@", needs));
  chmodSync(join(folder, "AppRun"), 0o755);
  copyFileSync(join(folder, "usr/share/applications", `${config.mainBinaryName}.desktop`), join(folder, `${config.mainBinaryName}.desktop`));
  copyFileSync(join(top, "app/icons/icon.png"), join(folder, `${config.mainBinaryName}.png`));
  symlinkSync(`${config.mainBinaryName}.png`, join(folder, ".DirIcon"));
  // the tool is x86_64's own, the start of the file the target's
  const tool = await fetched(`${APPIMAGE}/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage`, "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0", work);
  const runtime = await fetched(`${APPIMAGE}/type2-runtime/releases/download/20251108/runtime-${machine}`, MACHINE[machine]!.runtime, work);
  run(tool, ["--appimage-extract-and-run", "--no-appstream", "--runtime-file", runtime, folder, out], { env: { ...process.env, ARCH: machine } });
}

async function linux(program: string, target: string, out: string, name: string, work: string, resources: object): Promise<void> {
  const needs = glibc(program);
  const machine = target.split("-")[0]!;
  const depends = { deb: [`libc6 (>= ${needs})`], rpm: [`libc.so.6(GLIBC_${needs})(64bit)`] };
  const own = (JSON.parse(readFileSync(join(top, "app/tauri.conf.json"), "utf8")) as { bundle: { linux: { deb: { depends: string[] } } } }).bundle;
  // Under Wayland a window finds its picture only by an entry whose file has the program's name, and Tauri names it by the product's
  const desktopTemplate = join(import.meta.dirname, "entry.desktop");
  const bundles = tauri(program, target, ["deb", "rpm"], {
    resources, linux: { deb: { desktopTemplate, depends: [...own.linux.deb.depends, ...depends.deb] }, rpm: { desktopTemplate, depends: depends.rpm } },
  }, { productName: config.mainBinaryName });
  const deb = only(join(bundles, "deb"), ".deb");
  copyFileSync(deb, join(out, `${name}.deb`));
  const files = join(deb.slice(0, -".deb".length), "data");
  takesNothing(join(files, `usr/share/applications/${config.mainBinaryName}.desktop`), [`Name=${config.productName}`, `Exec=${config.mainBinaryName}\n`], ["MimeType"]);
  copyFileSync(only(join(bundles, "rpm"), ".rpm"), join(out, `${name}.rpm`));
  await appImage(files, machine, needs, work, join(out, `${name}.AppImage`));
}

function windows(program: string, target: string, out: string, name: string, work: string, resources: Record<string, string>): void {
  const bundles = tauri(program, target, ["nsis"], { resources });
  copyFileSync(only(join(bundles, "nsis"), ".exe"), join(out, `${name}-setup.exe`));
  const script = join(dirname(program), "nsis", target.startsWith("aarch64") ? "arm64" : "x64", "installer.nsi");
  takesNothing(script, [`"${config.identifier}"`, `"${config.productName}"`], ["Software\\Classes", "APP_ASSOCIATE"]);
  const folder = join(work, config.productName);
  mkdirSync(folder);
  copyFileSync(program, join(folder, basename(program)));
  for (const [from, to] of Object.entries(resources)) cpSync(from, join(folder, to), { recursive: true });
  // Windows' own tar writes a .zip when the name says so
  if (process.platform === "win32") run(join(process.env.SystemRoot!, "System32/tar.exe"), ["-a", "-c", "-f", join(out, `${name}.zip`), "-C", work, config.productName]);
  else run("python3", ["-m", "zipfile", "-c", join(out, `${name}.zip`), folder]);
}

/** Of a file that macOS runs or loads, for one kind of Mac or for both, the first four bytes are one of these. */
const PROGRAMS = new Set(["cffaedfe", "cafebabe"]);

function mac(program: string, target: string, out: string, name: string, resources: object): void {
  const app = join(tauri(program, target, ["app"], { resources }), "macos", `${config.productName}.app`);
  takesNothing(join(app, "Contents/Info.plist"), [`<string>${config.identifier}</string>`], ["CFBundleURLTypes", "CFBundleDocumentTypes"]);
  const isProgram = (path: string): boolean => {
    const head = Buffer.alloc(4);
    const file = openSync(path, "r");
    readSync(file, head, 0, 4, 0);
    closeSync(file);
    return PROGRAMS.has(head.toString("hex"));
  };
  const files = readdirSync(app, { recursive: true, withFileTypes: true }).filter((file) => file.isFile());
  const programs = files.map((file) => join(file.parentPath, file.name)).filter(isProgram);
  writeFileSync(join(out, `${name}-programs.txt`), `${programs.map((path) => relative(dirname(app), path)).join("\n")}\n`);
  copyFileSync(join(top, "app/entitlements.plist"), join(out, `${name}-entitlements.plist`));
  run("ditto", [app, join(out, basename(app))]);
}

/** `target`: the compiler's name for the system; universal-apple-darwin for both kinds of Mac. */
export async function pack({ program, target }: { program: string; target: string }): Promise<void> {
  isOfThisVersion(program);
  const out = join(dirname(program), "packages");
  mkdirSync(out, { recursive: true });
  const work = mkdtempSync(join(out, ".work-"));
  const third = join(work, "THIRD-PARTY.txt");
  writeFileSync(third, notices(target));
  const resources = { [join(top, "LICENSE")]: "licences/LICENSE", [join(top, "licences")]: "licences", [third]: "licences/THIRD-PARTY.txt" };
  const [machine, system] = [target.split("-")[0]!, /linux|windows|darwin/.exec(target)?.[0]];
  const name = `${config.mainBinaryName}-${version()}-${system === "darwin" ? "macos" : system}-${machine.replace("aarch64", "arm64")}`;
  if (system === "linux") await linux(program, target, out, name, work, resources);
  else if (system === "windows") windows(program, target, out, name, work, resources);
  else if (system === "darwin") mac(program, target, out, name, resources);
  else throw new Error(`no packages for ${target}`);
  for (const file of readdirSync(out).filter((file) => !file.startsWith("."))) console.log(`package: ${file}`);
  console.log(`the packages: ${out}`);
}

if (import.meta.main) {
  const [given, target] = process.argv.slice(2);
  const program = given && resolve(given);
  if (!program || !target || !existsSync(program)) throw new Error("package.ts PROGRAM TARGET (a release; else: node tools/clean/build.ts --packages)");
  await pack({ program, target });
}
