import { defineConfig, normalizePath, type Plugin, type UserConfig } from "vite";
import solid from "vite-plugin-solid";
import { fileURLToPath } from "node:url";
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import fsp from "node:fs/promises";
import path from "node:path";
import type { IncomingMessage, ServerResponse } from "node:http";
import { PUBLISHED_META_NAME, QUICK_SHARE_GENERATION, QUICK_SHARE_SNAPSHOT, WASM_B64 } from "./src/interface/wasm/lsdoc_wasm_bytes";
import { pdfjsAssets } from "./scripts/vite-pdfjs-assets";

// Build timestamp, shown in Settings so it's easy to confirm the running binary is
// the latest (vs. a stale Syncthing copy). Wall-clock by default, so "Built" tracks
// the ACTUAL build moment — a re-deploy of the same commit, or a stale synced copy,
// can no longer masquerade as fresh. Reproducible builds (F-Droid) set
// SOURCE_DATE_EPOCH to the commit unix time; when present we pin to it so the bundle
// stays byte-identical across machines. (We used to fall back to the *commit* time
// even for local builds, which froze "Built" between commits even as you rebuilt.)
function reproBuildTime(): string {
  const epoch = process.env.SOURCE_DATE_EPOCH;
  return epoch ? new Date(Number(epoch) * 1000).toISOString() : new Date().toISOString();
}
const BUILD_TIME = reproBuildTime();

// Short commit the bundle was built from — shown in About so an issue reporter
// can name the exact build. Empty string if git isn't available (e.g. a source
// tarball build); the About tab hides the row when it's empty.
function gitCommit(): string {
  try {
    return execSync("git rev-parse --short HEAD", { encoding: "utf8" }).trim();
  } catch {
    return "";
  }
}
const GIT_COMMIT = process.env.TINE_BUILD_COMMIT ?? gitCommit();

// The @twemoji/svg package holds one <codepoint>.svg per emoji at its root.
const twemojiDir = fileURLToPath(new URL("./node_modules/@twemoji/svg", import.meta.url));

// Emoji are rendered as Twemoji SVG <img>s (render/emoji.tsx), NOT a color-emoji
// font (WebKitGTK paints those blank). This plugin serves the SVGs at
// `/twemoji/<codepoint>.svg` in dev/preview and copies them into `dist/twemoji/`
// at build, so the bundled Tauri app (and `vite preview`) can load them offline.
function twemojiAssets(): Plugin {
  const serve = (req: IncomingMessage, res: ServerResponse, next: () => void) => {
    const url = req.url || "";
    if (url.startsWith("/twemoji/")) {
      const name = path.basename(url.split("?")[0]);
      const file = path.join(twemojiDir, name);
      if (name.endsWith(".svg") && fs.existsSync(file)) {
        res.setHeader("Content-Type", "image/svg+xml");
        res.setHeader("Cache-Control", "max-age=31536000, immutable");
        fs.createReadStream(file).pipe(res);
        return;
      }
    }
    next();
  };
  return {
    name: "twemoji-assets",
    configureServer(server) {
      server.middlewares.use(serve);
    },
    configurePreviewServer(server) {
      server.middlewares.use(serve);
    },
    async writeBundle() {
      const dest = fileURLToPath(new URL("./dist/twemoji", import.meta.url));
      await fsp.mkdir(dest, { recursive: true });
      const files = (await fsp.readdir(twemojiDir)).filter((f) => f.endsWith(".svg"));
      await Promise.all(
        files.map((f) => fsp.copyFile(path.join(twemojiDir, f), path.join(dest, f)))
      );
    },
  };
}

/** Builds that carry the browser mock (`src/browserMock.ts`, BROWSER_MOCK_BUILD). */
const MOCK_MODES = new Set(["development", "test", "mock"]);

/** The loading rule for the browser core and the browser mock (ADR 0081).
 * `src/browserCore.ts` is the one module that imports the core chunk, and it
 * has exactly two importers: the publication worker and, in a build that
 * carries the mock, the mock's graph (`src/mockGraph.ts`). Each build has at
 * most one core chunk under assets/, reached only by that loader's dynamic
 * import. A build without the mock (the desktop app, the quick-share viewer)
 * contains neither the mock nor the core in its main bundle. */
function browserCoreAssets(inWorker: boolean, mode: string): Plugin {
  const src = normalizePath(fileURLToPath(new URL("./src/", import.meta.url)));
  const coreDir = `${src}interface/wasm-core/`;
  const loader = `${src}interface/browserCore.ts`;
  const mockEntry = `${src}backends/mock.ts`;
  const importer = inWorker ? `${src}backends/publishedGraph.worker.ts` : MOCK_MODES.has(mode) ? `${src}backends/mockGraph.ts` : null;
  const isMock = (id: string) => id.startsWith(`${src}backends/mock`) || id.startsWith(`${src}mock`);
  return {
    name: "browser-core-assets",
    apply: "build",
    generateBundle(_, bundle) {
      const chunks = Object.values(bundle).filter((file) => file.type === "chunk");
      const coreChunks = chunks.filter((chunk) => chunk.moduleIds.some((id) => id.startsWith(coreDir)));
      if (!inWorker && !importer && chunks.some((chunk) => chunk.moduleIds.some(isMock))) {
        this.error(`A ${mode} build must not contain the browser mock (src/backends/mock*)`);
      }
      // Modules the bundle emits (rollup's graph also lists tree-shaken ones).
      const emitted = new Set(chunks.flatMap((chunk) => chunk.moduleIds));
      const importers = (this.getModuleInfo(loader)?.importers ?? []).filter((id) => emitted.has(id));
      if (importers.some((id) => id !== importer)) {
        this.error(`src/interface/browserCore.ts may only be imported by ${importer ? importer.slice(src.length) : "nothing"} here, not by `
          + importers.filter((id) => id !== importer).map((id) => id.slice(src.length)).join(", "));
      }
      const owner = chunks.find((chunk) => chunk.moduleIds.includes(loader));
      if (!owner || !importer) {
        if (coreChunks.length) this.error(`A ${mode} ${inWorker ? "worker" : "main"} bundle must not contain the browser core`);
        return;
      }
      const [core] = coreChunks;
      if (coreChunks.length !== 1 ||
          !["lsdoc_wasm.js", "lsdoc_wasm_bytes.ts"].every((name) => core.moduleIds.includes(coreDir + name)) ||
          !core.fileName.startsWith("assets/") ||
          !owner.dynamicImports.includes(core.fileName) ||
          chunks.some((chunk) => chunk.imports.includes(core.fileName)) ||
          chunks.some((chunk) => chunk !== owner && chunk.dynamicImports.includes(core.fileName))) {
        this.error(`Expected one lazy browser core chunk under assets/, loaded only by src/interface/browserCore.ts for ${importer.slice(src.length)}`);
      }
      if (!inWorker) {
        // The mock itself loads lazily too: no entry and no static import reaches it.
        const mock = chunks.find((chunk) => chunk.moduleIds.includes(mockEntry));
        if (!mock || mock.isEntry || chunks.some((chunk) => chunk.imports.includes(mock.fileName))) {
          this.error("Expected the browser mock (src/backends/mock.ts) in a chunk reached only by a dynamic import");
        }
      }
    },
  };
}

// Pages serves the viewer entry as its site-wide 404. Keep Vite's app assets
// inert until the document's own route check, without a bootstrap request.
function quickShareRoute(): Plugin {
  return {
    name: "quick-share-route",
    apply: "build",
    transformIndexHtml: { order: "post", handler(html) {
      const assets = /^  (?:<script type="module"[^>]*><\/script>|<link rel="(?:stylesheet|modulepreload)"[^>]*>)\n/gm;
      const tags = Array.from(html.matchAll(assets), match => match[0]).join("");
      const script = html.match(/<script id="viewer-route">([\s\S]*?)<\/script>/)![1].replace(/\r\n?/g, "\n");
      const page = html.replace(assets, "").replace("</head>", `<template id="viewer-assets">\n${tags}</template>\n</head>`)
        .replace("%PUBLISHED_META_NAME%", PUBLISHED_META_NAME).replace("%QUICK_SHARE_SNAPSHOT%", QUICK_SHARE_SNAPSHOT)
        .replace("sha256-viewer-route", `sha256-${createHash("sha256").update(script).digest("base64")}`);
      const unfilled = page.match(/%[A-Z_]+%/);
      if (unfilled) throw new Error(`quick-share.html: nothing fills ${unfilled[0]}`);
      return page;
    } },
  };
}

// Tauri expects a fixed port and serves the built assets from dist/.
export default defineConfig(({ mode }): UserConfig => {
const viewer = mode === "quick-share";
const parser = mode === "production" ? Buffer.from(WASM_B64, "base64") : null;
const digest = parser && createHash("sha256").update(parser).digest();
const wasm = digest && { name: "parser-" + digest.toString("hex") + ".wasm", integrity: "sha256-" + digest.toString("base64") };
const outDir = viewer ? "artifacts/quick-share-viewer/build" : "dist";
return {
  publicDir: viewer ? false : "public",
  base: viewer ? `/s/${QUICK_SHARE_GENERATION}/` : "./",
  // Published readers use native emoji (editableEmoji.ts); the viewer needs
  // neither the desktop SVG bundle nor its root-relative development server.
  plugins: [solid(), parser && wasm && { name: "parser-asset", buildStart() {
    this.emitFile({ type: "asset", fileName: "assets/" + wasm.name, source: parser });
  } }, browserCoreAssets(false, mode),
    ...(viewer ? [quickShareRoute()] : [twemojiAssets(), pdfjsAssets()])],
  worker: { format: "es", plugins: () => [browserCoreAssets(true, mode)] },
  // Upstream's legacy build supplies recent JS API polyfills to existing
  // WebKitGTK/Android WebViews. Main and worker use the same shared policy.
  resolve: { alias: [{ find: /^pdfjs-dist$/, replacement: fileURLToPath(new URL("./node_modules/pdfjs-dist/legacy/build/pdf.mjs", import.meta.url)) }] },
  define: {
    __TINE_PARSER__: JSON.stringify(wasm),
    __BUILD_TIME__: JSON.stringify(BUILD_TIME),
    __GIT_COMMIT__: JSON.stringify(GIT_COMMIT),
    // The network-backed community plugin/theme registry. Disabled when the
    // build sets TINE_COMMUNITY_REGISTRY=0 — the F-Droid recipe does this so the
    // published build never fetches executable plugin code at runtime (F-Droid
    // inclusion policy). Local sideloading is unaffected. Default: enabled.
    __TINE_COMMUNITY_REGISTRY__: JSON.stringify(!viewer && process.env.TINE_COMMUNITY_REGISTRY !== "0"),
  },
  clearScreen: false,
  server: {
    port: 5181,
    strictPort: true,
    // Build output and toolchains are not sources. Rust `target/` holds tens of
    // thousands of directories per worktree; watching them exhausts inotify
    // (ENOSPC) and kills the dev server / vite-node. Guard:
    // src/viteWatchIgnore.guard.test.ts.
    watch: {
      ignored: ["**/target/**", "**/artifacts/**", "**/.toolchain/**", "**/.cargo/**", "**/dist/**"],
    },
  },
  build: {
    target: "esnext",
    // pdf.js 6 ships nested CSS without transpiling it. Keep glyph positioning
    // and selection styles usable on Tine's iOS 15.4 / macOS 12.3 WebViews.
    cssTarget: "safari15.4",
    outDir,
    emptyOutDir: true,
    // Keep even small KaTeX fonts as hashed files: the viewer's font-src is self-only.
    assetsInlineLimit: viewer ? 0 : 4096,
    rollupOptions: {
      // Two HTML entries: the main app and the standalone quick-capture window.
      input: viewer ? { viewer: fileURLToPath(new URL("./quick-share.html", import.meta.url)) } : {
        main: fileURLToPath(new URL("./index.html", import.meta.url)),
        capture: fileURLToPath(new URL("./capture.html", import.meta.url)),
      },
    },
  },
};
});
