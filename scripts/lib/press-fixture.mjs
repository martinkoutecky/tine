// The app's own blocks and editors over the browser mock, on a page the caller fills. With `ref`, the source files that
// commit holds are served instead of the working tree's (fail-before).
import { execFileSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";
import { freePort } from "./press-browsers.mjs";

const root = fileURLToPath(new URL("../../", import.meta.url));
const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 32 * 1024 * 1024 });

const modules = {
  // A module of its own: imports run in order, and some modules ask for the backend as they load.
  "press-backend.ts": `
import { installBackend } from "/src/interface/backend.ts";
import { browserMockBackend, loadBrowserMock } from "/src/backends/browserMock.ts";
const mock = browserMockBackend();
installBackend(() => mock, async () => []);
await loadBrowserMock();
window.mock = mock;`,
  "press-fixture.tsx": `
import "./press-backend.ts";
import { createSignal, For } from "solid-js";
import { delegateEvents, DelegatedEvents, render } from "solid-js/web";
import { registerWindow } from "/src/windowRealm.ts";
import "/src/styles/theme.css"; import "/src/styles/ls-shim.css"; import "/src/styles/app.css"; import "katex/dist/katex.min.css";
import { initParser } from "/src/text/parse.ts";
import { loadSingle } from "/src/document/workingSet.ts";
import "/src/shell/installRenderSlots.ts";
import { Block } from "/src/render/index.ts";
import { openRenderedSelectionInEditor } from "/src/render/renderedSelectionDelete.ts";
import { RefBlocks } from "/src/render/RefBlocks.tsx";
const { mock } = window;
import * as actions from "/src/actions/index.ts";
import { installKeybindings } from "/src/actions/keybindings.ts";
import { topSelected, clearSelection } from "/src/actions/selection.ts";
import { endEdit, editingId, startEditing } from "/src/document/editorController.ts";
import { node, insertOutlineBefore, pageRoots, resetStore, setRaw } from "/src/document/index.ts";
import { registerYoutubePlayer } from "/src/youtubePlayer.ts";
import { graphMeta, setGraphMeta } from "/src/graphSession.ts";
import { refreshPageIndex, resetPageIndex } from "/src/pageIndex.ts";
import { preloadCm6Editor } from "/src/editor/EditorGate.tsx";
import { drawingOf } from "/src/render/pressedPlace.ts";
import * as press from "/src/editor/cm6Press.ts";
import { setCm6EditorEnabled } from "/src/editor/cm6Setting.ts";
await initParser();
// The backend knows the blocks on the page by their uuid.
mock.resolveBlocks = async ids => ids.map(id => node(id) ? { page: "Press " + page, kind: "page", path: "pages/press.md", format: "md", stamp: "1", blocks: [{ id, raw: node(id).raw, collapsed: false, children: [], properties: [["id", id]], ...drawn[id] }] } : null);
await preloadCm6Editor();
actions.installBlockSelectionDrag?.(); // an older commit leaves it to the caller
const [ids, setIds] = createSignal([]), [copies, setCopies] = createSignal([]);
const inventory = mock.pageInventory;
let page = 0, drawn = {}, removeKeys;
window.T = {
  show(blocks, facets = {}, format = "md") {
    window.T.close();
    setIds([]); setCopies([]);
    resetStore();
    const name = "Press " + ++page;
    drawn = facets;
    const dto = (id, raw, kids = []) => ({ id, raw, collapsed: false, children: kids, properties: [], ...facets[id] });
    loadSingle({ id: "pages/press.md", name, title: name, kind: "page", pre_block: null, format,
      blocks: Object.entries(blocks).map(([id, raw]) => typeof raw === "string" ? dto(id, raw) : dto(id, raw[0], raw.slice(1).map((row, r) => dto(id + "r" + r, row[0], row.slice(1).map((cell, c) => dto(id + "r" + r + "c" + c, cell)))))) });
    setIds(Object.keys(blocks));
    document.querySelector("main").scrollTop = 0;
  },
  /** Draws these blocks also as a reference does before its own block is loaded; a press there opens the block below. */
  copy: ids => setCopies(ids.map(id => ({ id, raw: node(id).raw, collapsed: false, children: [], properties: [] }))),
  /** Pages with one block each, which the backend knows. */
  pages: names => { const read = mock.getPage.bind(mock); mock.getPage = async (name, ...rest) => { const own = names.find(n => n.toLowerCase() === name.toLowerCase());
    return own ? { name: own, title: own, kind: "page", id: "pages/" + own + ".md", pre_block: null, format: "md", stamp: "1", blocks: [{ id: "on " + own, raw: "On " + own, collapsed: false, children: [], properties: [] }] } : read(name, ...rest); }; },
  /** The page names the graph has; none given: the mock's own. */
  names: async names => {
    const entry = name => ({ key: name.toLowerCase(), name, is_journal: false, day: null, target: { kind: "existing", id: "pages/" + name.replaceAll("/", "___") + ".md", others: [] },
      ...(name.includes("/") && { parent: { name: name.slice(0, name.lastIndexOf("/")), kind: "page" } }) });
    mock.pageInventory = names ? async () => ({ rev: "1", answer: { entries: names.map(entry), unreadable: [] } }) : inventory;
    resetPageIndex(); await refreshPageIndex();
  },
  macros: macros => setGraphMeta({ ...graphMeta(), macros }),
  /** Another window of the app that draws one block, as workspaceWindows.ts makes them: one script, another document. */
  second(id) {
    const win = window.open("", "", "popup,width=760,height=400");
    for (const sheet of document.querySelectorAll("style, link[rel=stylesheet]")) win.document.head.append(sheet.cloneNode(true));
    win.document.documentElement.dataset.theme = "light";
    registerWindow("second", win);
    delegateEvents([...DelegatedEvents], win.document);
    render(() => <Block id={id} />, win.document.body);
  },
  /** The range the pointer has passed over; an older commit has it as the selection. */
  range: view => press.rangeUnderWay?.(view.state) ?? view.state.selection.main,
  /** A finished block and its drawing, asked both ways. */
  drawing(id, format) { const content = document.querySelector('[data-block-id="' + id + '"] .block-content'), raw = node(id).raw; return { content, raw, ...drawingOf(content, raw, format) }; },
  /** The text changes in another pane. */
  write: (id, raw) => setRaw(id, raw),
  texts: () => pageRoots("Press " + page).map(id => node(id).raw),
  /** A YouTube player at 42 seconds, before the blocks, and the app's keys with those a person has changed. */
  player(keys = {}) {
    removeKeys?.(); removeKeys = installKeybindings(keys);
    if (!document.getElementById("video")) {
      const video = document.createElement("iframe");
      video.id = "video"; video.src = "about:blank#youtube.com"; video.style.display = "none";
      document.body.prepend(video);
    }
    registerYoutubePlayer("video", { seekTo() {}, getCurrentTime: () => 42 });
  },
  openSelection: () => openRenderedSelectionInEditor(() => {}),
  engine: setCm6EditorEnabled, close: () => { endEdit("page-navigation"); clearSelection(); },
  selected: () => [...topSelected()], editing: editingId, raw: id => node(id)?.raw, start: startEditing, insertBefore: insertOutlineBefore,
};
render(() => <main class="main-content" style="height:100vh;overflow:auto;padding:0;margin:0"><div style="padding:0 12px 60vh"><RefBlocks blocks={copies()} sourceFormat="md" onPress={(block, open) => window.addEventListener("mouseup", () => setTimeout(() => open(document.querySelector('.ls-block:not(.ref-block)[data-block-id="' + block.id + '"]'))), { once: true })} /><For each={ids()}>{id => <Block id={id} />}</For></div></main>, document.getElementById("root"));
// The first formula loads the typesetter, and its block is blank until then.
window.T.show({ formula: "$x$" });
while (!document.querySelector(".katex")) await new Promise(done => setTimeout(done, 20));
window.ready = true;`,
};
const picture = '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="60"><rect width="120" height="60" fill="teal"/></svg>';

export async function serve(ref) {
  const changed = new Set(ref ? git("diff", "--name-only", ref, "--", "src").split("\n").filter(Boolean) : []);
  const server = await createServer({
    root, configFile: path.join(root, "vite.config.ts"), mode: "mock", logLevel: "error", cacheDir: path.join(root, "node_modules/.vite-press"),
    server: { host: "127.0.0.1", port: await freePort(), hmr: false, watch: null },
    plugins: [{
      name: "press-fixture", enforce: "pre",
      resolveId: id => modules[path.basename(id)] ? path.join(root, path.basename(id)) : undefined,
      load(id) {
        const file = path.relative(root, id.split("?")[0]).replaceAll(path.sep, "/");
        if (modules[file]) return modules[file];
        if (changed.has(file)) return git("show", `${ref}:${file}`);
      },
      configureServer(server) {
        server.middlewares.use(async (request, response, next) => {
          if (request.url === "/press.svg") {
            response.setHeader("content-type", "image/svg+xml");
            response.setHeader("cache-control", "max-age=600");
            return response.end(picture);
          }
          if (!["/press", "/press?plain"].includes(request.url)) return next();
          response.setHeader("content-type", "text/html");
          response.end(await server.transformIndexHtml("/press", '<!doctype html><html data-theme="light"><body style="margin:0"><div id="root"></div>' + (request.url === "/press" ? "" : "<script>delete window.Highlight; delete Intl.Segmenter</script>") + '<script type="module" src="/press-fixture.tsx"></script></body></html>'));
        });
      },
    }],
  });
  await server.listen();
  const { port } = server.httpServer.address();
  return { url: `http://127.0.0.1:${port}/press`, app: `http://127.0.0.1:${port}/`, picture: `http://127.0.0.1:${port}/press.svg`, close: () => server.close() };
}
