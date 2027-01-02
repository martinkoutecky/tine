import { cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { relative, resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";
import solid from "vite-plugin-solid";
import { drawLargePictures } from "./large-pictures";
import { oneLayer } from "./one-layer";
import { ownNames } from "./own-names";
import { publicNames } from "./public-names";

/** All engines of spec/19 read woff2: the other forms of KaTeX's letters would only make the app larger. */
const onlyWoff2 = (css: string): string => css.replace(/,url\([^)]*\)\s*format\("(woff|truetype)"\)/g, "");
const woff2Only: Plugin = {
  name: "woff2-only",
  enforce: "pre",
  transform: (code, id) => (id.endsWith("katex.min.css") ? onlyWoff2(code) : null),
};

/**
 * Patches pdf.js 6.5.438's worker so ChunkedStream stores fetched ranges in a Map and evicts the oldest chunks unused
 * for 5 s once held bytes exceed 48 MB (design/24-pdf.md). Fails the build if pdf.js's worker text changed.
 */
function sparseWorker(source: string): string {
  const put = (old: string, next: string): void => {
    const parts = source.split(old);
    if (parts.length !== 2) throw new Error(`pdf-worker patch: expected 1 occurrence, found ${parts.length - 1}: ${old.slice(0, 80)}`);
    source = parts[0] + next + parts[1];
  };
  const a = source.indexOf("class ChunkedStream extends Stream {");
  const b = source.indexOf("  nextEmptyChunk(beginChunk) {", a);
  const c = source.indexOf("  makeSubStream(start, length, dict = null) {", b);
  const d = source.indexOf("  hasChunk(chunk) {", b);
  const g = source.indexOf("  getByte() {", d);
  const e = source.indexOf("class ChunkedStreamManager {");
  if ([a, b, c, d, g, e].some((i) => i < 0)) throw new Error("pdf-worker patch: ChunkedStream layout changed in pdfjs-dist");

  const head = `class ChunkedStream extends Stream {
  progressiveDataLength = 0;
  _parts = new Map();
  _touched = new Map();
  _held = { bytes: 0, limit: 48e6, keepAll: false };
  constructor(length, chunkSize, manager) {
    super(new Uint8Array(0), 0, length, null);
    this.chunkSize = chunkSize;
    this.numBytes = length;
    this.numChunks = Math.ceil(length / chunkSize);
    this.manager = manager;
  }
  getMissingChunks() {
    const chunks = [];
    for (let chunk = 0, n = this.numChunks; chunk < n; ++chunk) {
      if (!this._parts.has(chunk)) chunks.push(chunk);
    }
    return chunks;
  }
  get numChunksLoaded() { return this._parts.size; }
  get isDataLoaded() { return this.numChunksLoaded === this.numChunks; }
  _touch(chunk) { this._touched.delete(chunk); this._touched.set(chunk, Date.now()); }
  onReceiveData(begin, data) {
    const chunkSize = this.chunkSize, end = begin + data.byteLength;
    if (begin % chunkSize !== 0) throw new Error(\`Bad begin offset: \${begin}\`);
    if (end % chunkSize !== 0 && end !== this.numBytes) throw new Error(\`Bad end offset: \${end}\`);
    for (let at = begin; at < end; at += chunkSize) {
      const chunk = at / chunkSize;
      if (!this._parts.has(chunk)) {
        const part = new Uint8Array(data.slice(at - begin, at - begin + chunkSize));
        this._parts.set(chunk, part);
        this._held.bytes += part.length;
      }
      this._touch(chunk);
    }
  }
  onReceiveProgressiveData(data) {
    const n = data.byteLength === this.numBytes ? data.byteLength : data.byteLength - data.byteLength % this.chunkSize;
    if (n && !this._begun) this.onReceiveData(0, data.slice(0, n));
    this._begun = true;
  }
  forget() {
    const held = this._held, old = Date.now() - 5000;
    if (held.keepAll) return;
    for (const [chunk, at] of this._touched) {
      if (held.bytes <= held.limit || at > old) return;
      held.bytes -= this._parts.get(chunk).length;
      this._parts.delete(chunk);
      this._touched.delete(chunk);
    }
  }
  ensureByte(pos) {
    const chunk = Math.floor(pos / this.chunkSize);
    if (chunk < this.numChunks && !this._parts.has(chunk)) throw new MissingDataException(pos, pos + 1);
  }
  ensureRange(begin, end) {
    if (begin >= end) return;
    const first = Math.floor(begin / this.chunkSize), last = Math.min(Math.floor((end - 1) / this.chunkSize) + 1, this.numChunks);
    for (let chunk = first; chunk < last; ++chunk) {
      if (!this._parts.has(chunk)) throw new MissingDataException(begin, end);
    }
    for (let chunk = first; chunk < last; ++chunk) this._touch(chunk);
  }
`;
  const rest = `  getByte() {
    const pos = this.pos;
    if (pos >= this.end) return -1;
    const chunk = Math.floor(pos / this.chunkSize);
    if (chunk !== this._chunk) {
      this.ensureByte(pos);
      this._part = this._parts.get(chunk);
      this._chunk = chunk;
    }
    this.pos++;
    return this._part[pos - chunk * this.chunkSize];
  }
  getBytes(length) {
    const pos = this.pos, end = !length ? this.end : Math.min(pos + length, this.end), bytes = this.getByteRange(pos, end);
    this.pos = end;
    return bytes;
  }
  getByteRange(begin, end) {
    begin = Math.max(begin, 0);
    end = Math.min(end, this.end);
    if (begin >= end) return new Uint8Array(0);
    this.ensureRange(begin, end);
    const size = this.chunkSize, first = Math.floor(begin / size), last = Math.floor((end - 1) / size);
    if (first === last) return this._parts.get(first).subarray(begin - first * size, end - first * size);
    const out = new Uint8Array(end - begin);
    for (let chunk = first; chunk <= last; ++chunk) {
      const at = chunk * size, from = Math.max(begin - at, 0);
      out.set(this._parts.get(chunk).subarray(from, Math.min(end - at, size)), at + from - begin);
    }
    return out;
  }
  clone() {
    return this.makeSubStream(this.start, this.length, this.dict?.clone());
  }
`;
  source = source.slice(0, a) + head + source.slice(b, g) + rest + source.slice(c);
  const e2 = source.indexOf("class ChunkedStreamManager {");
  source = source.slice(0, a) + source.slice(a, e2).replaceAll("this._loadedChunks.has(", "this._parts.has(") + source.slice(e2);
  if (source.includes("_loadedChunks")) throw new Error("pdf-worker patch: leftover _loadedChunks reference");
  put(
    "  requestAllChunks(noFetch = false) {\n",
    "  requestAllChunks(noFetch = false) {\n    if (this.stream.numBytes <= this.stream._held.limit) this.stream._held.keepAll = true;\n",
  );
  put(
    "    for (const requestId of loadedRequests) {\n      const capability",
    "    if (!this._requestsByChunk.size) stream.forget();\n    for (const requestId of loadedRequests) {\n      const capability",
  );
  put("new Uint8Array(stream.bytes.buffer, stream.start, stream.end - stream.start)", "stream.getByteRange(stream.start, stream.end)");
  drawLargePictures(put);
  return source;
}

/** Ships pdf.js's offline decoders, fonts, cmaps, ICCs and sparse worker into dist/pdf/. */
const pdfAssets: Plugin = {
  name: "pdf-assets",
  closeBundle() {
    const pkg = resolve(import.meta.dirname, "../node_modules/pdfjs-dist");
    const out = resolve(import.meta.dirname, "dist/pdf");
    mkdirSync(out, { recursive: true });
    for (const folder of ["wasm", "cmaps", "standard_fonts", "iccs"]) {
      cpSync(resolve(pkg, folder), resolve(out, folder), { recursive: true });
    }
    // pdf.js brings Liberation Sans 1, which is under the GPL 2 alone and so can't go with Tine; this is version 2.1.5, under the OFL
    cpSync(resolve(import.meta.dirname, "pdf-fonts"), resolve(out, "standard_fonts"), { recursive: true });
    const worker = readFileSync(resolve(pkg, "legacy/build/pdf.worker.mjs"), "utf8");
    writeFileSync(resolve(out, "pdf.worker.sparse.mjs"), sparseWorker(worker));
  },
};

/** KaTeX as a script that runs in a page from disk, too, for the plain pages of a published site (crates/facts/src/formulas.js). */
const formulas: Plugin = {
  name: "formulas",
  closeBundle() {
    const from = resolve(import.meta.dirname, "../node_modules/katex/dist");
    const to = resolve(import.meta.dirname, "dist/formulas");
    const read = (file: string): string => readFileSync(resolve(from, file), "utf8");
    mkdirSync(to, { recursive: true });
    writeFileSync(resolve(to, "formulas.js"), `${read("katex.min.js")}\n${read("contrib/mhchem.min.js")}`);
    writeFileSync(resolve(to, "formulas.css"), onlyWoff2(read("katex.min.css")));
    cpSync(resolve(from, "fonts"), resolve(to, "fonts"), { recursive: true, filter: (file) => !/\.(woff|ttf)$/.test(file) });
  },
};

/** Which files a published site needs (`live.html` and all that it names), for `app/src/publish.rs`: one in a line. */
const filesOfLive: Plugin = {
  name: "files-of-live",
  closeBundle() {
    const out = resolve(import.meta.dirname, "dist");
    const all = readdirSync(resolve(out, "assets")).map((name) => `assets/${name}`);
    const needed = new Set(["live.html"]);
    for (const file of needed) {
      if (!/\.(html|js|css)$/.test(file)) continue;
      const text = readFileSync(resolve(out, file), "utf8");
      for (const other of all) if (text.includes(other.slice("assets/".length))) needed.add(other);
    }
    const ofFormulas = readdirSync(resolve(out, "formulas"), { recursive: true, withFileTypes: true }).filter((one) => one.isFile());
    for (const one of ofFormulas) needed.add(relative(out, resolve(one.parentPath, one.name)));
    writeFileSync(resolve(out, "live.txt"), [...needed].join("\n"));
  },
};

export default defineConfig({
  root: import.meta.dirname,
  base: "./", // a published site lies anywhere on its host
  worker: { format: "es" },
  // pdf.js's modern build asks for Safari 26.2
  resolve: { alias: [
    { find: /^pdfjs-dist$/, replacement: "pdfjs-dist/legacy/build/pdf.mjs" },
    { find: /^pdfjs-dist\/web\/pdf_viewer\.mjs$/, replacement: "pdfjs-dist/legacy/web/pdf_viewer.mjs" },
  ] },
  plugins: [ownNames(resolve(import.meta.dirname, "..")), woff2Only, solid(), oneLayer, pdfAssets, formulas, filesOfLive],
  css: { postcss: { plugins: [publicNames()] } }, // after `@import`, so each sheet that takes in look.css has them
  // The oldest engines of spec/19: iOS 15.4 and macOS 12.3; the last web view for Android 7.
  build: {
    target: ["safari15.4", "chrome119"],
    assetsInlineLimit: 0,
    reportCompressedSize: false,
    rollupOptions: {
      input: {
        main: resolve(import.meta.dirname, "index.html"),
        choosing: resolve(import.meta.dirname, "choosing.html"),
        player: resolve(import.meta.dirname, "player.html"),
        pdf: resolve(import.meta.dirname, "pdf.html"),
        plugin: resolve(import.meta.dirname, "plugin.html"),
        live: resolve(import.meta.dirname, "live.html"),
      },
    },
  },
});
