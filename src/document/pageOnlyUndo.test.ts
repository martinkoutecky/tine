// "Page only" undo picks the newest step that touches the page in view, so it can
// reach a step whose block a newer step, on another page, has since taken. A block
// is on one page: such a step waits, and the message names the page to go to first.
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../interface/backend";
import { copyBlockOutline } from "../actions/clipboard";
import {
  buildClipboardPayload, clearClipboardPayload, deleteBlock, installHistoryRouteContextAdapter, loadFeed,
  moveBlocksRelative, loadedPage, pasteClipboardPayload, peekClipboardPayload, redo, resetStore, setRaw,
  toggleUndoRedoMode, undo,
} from "./index";
import { historyPageOnlyMode } from "./history";
import { doc } from "./model";
import { initParser } from "../text/parse";
import { setGraphMeta } from "../graphSession";
import { setToasts, toasts } from "../toasts";
import { bindTestHost } from "./host/wiring.test.support";
import { transferInProgress } from "./host/wiring";
import { installDiskHost } from "../diskHost.test.support";
import type { BlockDto, PageDto } from "../types";

const MOVED = "11111111-1111-4111-8111-111111111111";
const HOST = "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa";
const STAY = "22222222-2222-4222-8222-222222222222";
const block = (id: string, raw: string): BlockDto => ({ id, raw, collapsed: false, children: [] });
const page = (name: string, blocks: BlockDto[]): PageDto => ({
  id: `pages/${name}.md`, rev: "r0", name, kind: "page", title: name, pre_block: null, blocks, format: "md",
} as PageDto);

let route = "Source";
const on = (name: string) => { route = name; };
/** Each root's first line, with the page its node names when that is another page. */
const texts = (name: string) => loadedPage(name)!.roots.map((id) => {
  const node = doc.byId[id];
  return node.page === name ? node.raw.split("\n")[0] : `${node.raw.split("\n")[0]} (of ${node.page})`;
});

beforeAll(() => initParser());
beforeEach(async () => {
  route = "Source";
  setToasts([]);
  vi.spyOn(backend(), "writeRich").mockResolvedValue();
  vi.spyOn(backend(), "resolveBlocks").mockImplementation(async (ids) => ids.map(() => null));
  installHistoryRouteContextAdapter({
    capture: () => ({ paneId: "main", page: route, route: { kind: "page", name: route } }), restore: () => true,
  });
  const pages = [
    page("Source", [block(STAY, "stay"), block(MOVED, `moved\nid:: ${MOVED}`)]),
    page("Target", [block(HOST, "host")]),
  ];
  loadFeed(pages);
  setGraphMeta({ root: "/graph" } as never);
  const files = new Map(pages.map((each) => [each.name, structuredClone(each)]));
  let rev = 0;
  installDiskHost(await bindTestHost(), {
    read: (_kind, name) => files.get(name) ?? null,
    write: (key, dto) => {
      files.set(dto.name, { ...dto, id: key, rev: `w${++rev}` } as PageDto);
      return `w${rev}`;
    },
  });
  toggleUndoRedoMode();
  expect(historyPageOnlyMode()).toBe(true);
});
afterEach(() => {
  if (historyPageOnlyMode()) toggleUndoRedoMode();
  installHistoryRouteContextAdapter({ capture: () => null, restore: () => false });
  clearClipboardPayload();
  resetStore();
  setGraphMeta(null);
  setToasts([]);
  vi.restoreAllMocks();
});

async function cutToTarget() {
  await copyBlockOutline("cut", "- moved", buildClipboardPayload([MOVED])!);
  deleteBlock(MOVED);
  await pasteClipboardPayload(HOST, peekClipboardPayload()!);
  expect([texts("Source"), texts("Target")]).toEqual([["stay"], ["host", "moved"]]);
}

it("undoing a cut waits for the paste on the other page, and names that page", async () => {
  await cutToTarget();
  expect(undo()).toBe(false);
  expect(toasts().at(-1)?.message).toBe("A newer step on “Target” has to be undone first. Go to that page and undo it there.");
  expect([texts("Source"), texts("Target")]).toEqual([["stay"], ["host", "moved"]]);
  // The block is Target's alone: typing in it goes there.
  setRaw(MOVED, `typed\nid:: ${MOVED}`);
  expect(texts("Target")).toEqual(["host", "typed"]);
});

it("following the message brings the block back, and redo runs in its own order", async () => {
  await cutToTarget();
  undo();
  on("Target"); undo();
  on("Source"); undo();
  expect([texts("Source"), texts("Target")]).toEqual([["stay", "moved"], ["host"]]);
  on("Target"); redo();
  expect(toasts().at(-1)?.message).toBe("A newer step on “Source” has to be redone first. Go to that page and redo it there.");
  expect([texts("Source"), texts("Target")]).toEqual([["stay", "moved"], ["host"]]);
  on("Source"); redo();
  on("Target"); redo();
  expect([texts("Source"), texts("Target")]).toEqual([["stay"], ["host", "moved"]]);
});

it("undoing a move waits for newer typing on its other page, so the typing is kept", async () => {
  await moveBlocksRelative([MOVED], HOST, "after");
  await vi.waitFor(() => expect(transferInProgress()).toBe(false));
  setRaw(STAY, "stay typed");
  on("Target"); undo();
  expect([texts("Source"), texts("Target")]).toEqual([["stay typed"], ["host", "moved"]]);
  expect(toasts().at(-1)?.message).toContain("“Source”");
  on("Source"); undo();
  on("Target"); undo();
  expect([texts("Source"), texts("Target")]).toEqual([["stay", "moved"], ["host"]]);
});
