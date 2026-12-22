import { afterEach, expect, it, vi } from "vitest";
import { For } from "solid-js";
import { installBlockEditorLifecycle, mount } from "./tests/blockEditorTestkit";
import { editorIn } from "./tests/editorDriver";
import { Block } from "./render/BlockView";
import { doc, loadedPage } from "./document/model";
import { endEdit, startEditing } from "./document/editorController";
import { loadRoutedPage } from "./document/workingSet";
import { bindTestHost } from "./document/host/wiring.test.support";
import { installDiskHost } from "./diskHost.test.support";
import { loadBrowserCore } from "./interface/browserCore";
import { backend } from "./interface/backend";
import { blockPickItems, acceptBlockRefPick } from "./editor/blockRefPick";
import { deleteSelection, selectionMarkdown, topSelected } from "./actions/selection";
import type { PageRead } from "./types";

installBlockEditorLifecycle();
afterEach(() => { endEdit("blur"); vi.useRealTimers(); vi.restoreAllMocks(); });
const tick = (ms: number) => vi.advanceTimersByTimeAsync(ms);
const roots = () => loadedPage("Note")!.roots;
const texts = () => roots().map(id => doc.byId[id].raw);

async function split(org: boolean, delay = 0) {
  const { BrowserGraph } = await loadBrowserCore();
  const path = org ? "pages/Note.org" : "pages/Note.md";
  const bytes = org ? "* alpha\n* beta\n* gamma\n" : "- alpha\n- beta\n- gamma\n";
  const graph = new BrowserGraph([path], [new TextEncoder().encode(bytes)], '{"editable":true}');
  const read = (): PageRead => ({ ...JSON.parse(graph.get_page_by_path_json(path)).page, rev: String(graph.version(path)) });
  const first = read();
  if (!org) {
    first.blocks.reverse();
    graph.submit_page_json(path, JSON.stringify(first), graph.version(path));
  }
  vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"] });
  vi.spyOn(document, "hasFocus").mockReturnValue(true);
  vi.spyOn(backend(), "getPage").mockImplementation(async () => read());
  loadRoutedPage(read());
  const host = await bindTestHost();
  const files: string[] = [];
  let exact = false;
  installDiskHost({ ...host, deliver(mail) {
    if (!mail.answer?.took || !mail.page || exact) return host.deliver(mail);
    const dto = read();
    setTimeout(() => host.deliver({ ...mail, page: { ...mail.page!, text: { kind: "page", dto } } }), delay);
  } }, { read, write(key, dto) {
    const { written } = JSON.parse(graph.submit_page_json(key, JSON.stringify(dto), graph.version(key)));
    files.push(written.text);
    exact = written.exact;
    return read().rev!;
  } });
  const [, beta, gamma] = roots();
  startEditing(beta, 4);
  const { root, dispose } = mount(() => <For each={roots()}>{id => <Block id={id} />}</For>);
  await tick(1);
  editorIn(root).input(org ? "beta\n* nested" : "beta\n- nested");
  if (org) startEditing(gamma, 5);
  await tick(413);
  return { root, graph, files, read, close() { dispose(); graph.free(); } };
}

it.each([0, 100])("Escape selects gamma or nothing, never the new Org sibling (delay %i)", async delay => {
  const { root, files, close } = await split(true, delay);
  try {
    expect(editorIn(root).value()).toBe("gamma");
    editorIn(root).keydown({ key: "Escape", bubbles: true, cancelable: true });
    if (delay) expect(selectionMarkdown()).toContain("gamma");
    await tick(delay + 2);
    expect(texts()).toEqual(["alpha", "beta", "nested", "gamma"]);
    // The selected block keeps its selection under the key its own save gave it.
    expect.soft(topSelected().map(id => doc.byId[id].raw)).toEqual(delay ? ["gamma"] : []);
    deleteSelection();
    await tick(420);
    expect(texts()).toEqual(delay ? ["alpha", "beta", "nested"] : ["alpha", "beta", "nested", "gamma"]);
    expect(files[0]).toBe("* alpha\n* beta\n* nested\n* gamma\n");
    expect(files.slice(1)).toEqual(delay ? ["* alpha\n* beta\n* nested\n"] : []);
  } finally { close(); }
});

it("a published block reference or embed pick cannot stamp an old slot", async () => {
  const { graph, files, read, close } = await split(false);
  try {
    expect(texts()).toEqual(["gamma", "beta\n- nested", "alpha"]);
    const items = blockPickItems(JSON.parse(graph.search_json("gamma", 5)), roots()[1]);
    const pick = items.find(item => item.label === "gamma")!.blockRef!;
    const insert = vi.fn();
    const choose = () => acceptBlockRefPick(pick, { intended: () => true, current: () => true,
      triggerOpen: () => true, sourcePage: () => "Note", insert });
    choose();
    await tick(450);
    expect.soft(texts()).toEqual(["gamma", "beta\n- nested", "alpha"]);
    expect.soft(insert).not.toHaveBeenCalled();
    expect(files).toEqual(["- gamma\n- beta\n  - nested\n- alpha\n"]);
    endEdit("blur");
    await tick(4);
    expect(roots()[0]).toBe(read().blocks[0].id);
    expect(roots()[0]).toBe(pick.uuid);
    choose();
    await tick(450);
    expect(insert).toHaveBeenCalledOnce();
    expect(read().blocks[0].raw).toContain(insert.mock.calls[0][0].slice(2, -2));
    expect(read().blocks[2].raw).toBe("alpha");
  } finally { close(); }
});
