import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { Block } from "./BlockView";
import { backend } from "../interface/backend";
import type { Changed as BlockLastChanged } from "../interface/ipc.gen";
import { node, setRaw, insertSiblingAfterSubtree } from "../document";
import { t } from "../i18n";
import { RefBlocks } from "./RefBlocks";

beforeAll(() => initParser());
beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); vi.restoreAllMocks(); resetStore(); document.body.innerHTML = ""; });
const tooltipText = (bullet: HTMLElement) => document.querySelector('[role="tooltip"]')?.textContent ?? "";
const hover = (bullet: HTMLElement) => bullet.dispatchEvent(new MouseEvent("mouseenter"));
const leave = (bullet: HTMLElement) => bullet.dispatchEvent(new MouseEvent("mouseleave"));
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

/** One block, live or as a reference row, with the history read spied on. */
function mountBullet(row: "block" | "reference", changed?: BlockLastChanged) {
  const spy = vi.spyOn(backend(), "getPageLastChanged");
  if (changed) spy.mockResolvedValue([{ block_path: [0], changed }]);
  loadSingle({ name: "History", title: "History", kind: "page", id: "pages/History.md", format: "md", pre_block: null,
    blocks: [{ id: "a", raw: "A note", collapsed: false, children: [] }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => row === "block" ? <Block id="a" />
    : <RefBlocks readAt={readNow().readAt} blocks={[{ id: "a", raw: "DTO excerpt", collapsed: false, children: [] }]}
      page="History" pageKind="page" path="pages/History.md" />, host);
  const help = row === "block"
    ? t("editor-block-click-to-zoom-shift-click-sidebar-ctrl-cmd-click-or-middle-click-new-tab-alt-click-other-pane-drag-to-move")
    : t("macro-ref-blocks-shift-click-sidebar-ctrl-cmd-click-or-middle-click-new");
  return { read: spy, help, dispose, bullet: host.querySelector<HTMLElement>(".bullet-container")! };
}

const rows = ["block", "reference"] as const;

it.each(rows)("the box over a %s bullet opens after the pointer has rested 500 ms", async row => {
  const { read, bullet, dispose } = mountBullet(row);
  try {
    hover(bullet);
    await wait(499);
    expect(bullet.querySelector('[role="tooltip"]')).toBeNull();
    expect(read).not.toHaveBeenCalled();
    await wait(1);
    expect(document.querySelector('[role="tooltip"]')).not.toBeNull();
    expect(read).toHaveBeenCalledOnce();
    expect(bullet.title).toBe(""); // one visible tooltip, without a second native popup
  } finally { dispose(); }
});

it.each(rows)("leaving a %s bullet before the pause ends shows nothing and reads nothing", async row => {
  const { read, bullet, dispose } = mountBullet(row);
  try {
    hover(bullet);
    await wait(300);
    leave(bullet);
    await wait(1000);
    expect(bullet.querySelector('[role="tooltip"]')).toBeNull();
    expect(read).not.toHaveBeenCalled();
  } finally { dispose(); }
});

it.each(rows)("a %s row that goes away during the pause reads nothing", async row => {
  const { read, bullet, dispose } = mountBullet(row);
  hover(bullet);
  await wait(300);
  dispose();
  await wait(1000);
  expect(read).not.toHaveBeenCalled();
});

it.each(rows)("GH #831: a %s bullet in a non-git graph shows the click hints alone", async row => {
  const { bullet, help, dispose } = mountBullet(row);
  try {
    hover(bullet);
    await wait(500);
    expect(tooltipText(bullet)).toBe(help);
  } finally { dispose(); }
});

it.each<[BlockLastChanged, string]>([
  [{ kind: "committed", time: 1_700_086_400 }, `Last changed ${new Date(1_700_086_400_000).toLocaleString()}`],
  [{ kind: "uncommitted" }, "Changed, not yet committed"],
  [{ kind: "history_limit" }, "Unknown — history limit reached"],
])("GH #831: a hovered source block displays %j", async (changed, expected) => {
  const { read, bullet, help, dispose } = mountBullet("block", changed);
  try {
    expect(read).not.toHaveBeenCalled();
    expect(bullet.querySelector('[role="tooltip"]')).toBeNull();
    hover(bullet);
    await wait(500);
    expect(tooltipText(bullet)).toBe(`${expected}\n${help}`);
    expect(read).toHaveBeenCalledOnce();
    expect(read.mock.calls[0][0]).toBe("pages/History.md");
    expect(read.mock.calls[0][1]).toContain("A note");
    expect(document.querySelectorAll('[role="tooltip"]')).toHaveLength(1);
    leave(bullet);
    expect(bullet.querySelector('[role="tooltip"]')).toBeNull();
  } finally { dispose(); }
});

it.each(["text", "outline", "reload"])("drops a date if its source changed during the read (%s)", async change => {
  let finish!: (value: { block_path: number[]; changed: BlockLastChanged }[]) => void;
  vi.spyOn(backend(), "getPageLastChanged").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  loadSingle({ name: "History", title: "History", kind: "page", id: "pages/History.md", format: "md", pre_block: null,
    blocks: [{ id: "a", raw: "A note", collapsed: false, children: [] }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <Block id="a" />, host);
  try {
    const bullet = host.querySelector<HTMLElement>(".bullet-container")!;
    hover(bullet);
    await wait(500); // the read is out
    if (change === "text") {
      setRaw("a", "A newer note");
      expect(node("a").raw).toBe("A newer note");
    } else if (change === "outline") {
      expect(insertSiblingAfterSubtree("a", () => {})).toBeTruthy();
    } else {
      loadSingle({ name: "History", title: "History", kind: "page", id: "pages/History.md", format: "md", pre_block: null,
        blocks: [{ id: "a", raw: "A note", collapsed: false, children: [] },
          { id: "b", raw: "An externally added block", collapsed: false, children: [] }] });
    }
    finish([{ block_path: [0], changed: { kind: "committed", time: 100 } }]);
    await wait(0);
    expect(tooltipText(bullet)).not.toContain("Last changed");
  } finally { dispose(); }
});

it.each([false, true])("fallback reference bullets date a current source only (loaded=%s)", async loaded => {
  const read = vi.spyOn(backend(), "getPageLastChanged").mockResolvedValue([{ block_path: [0], changed: { kind: "committed", time: 100 } }]);
  if (loaded) loadSingle({ name: "History", title: "History", kind: "page", id: "pages/History.md", format: "md", pre_block: null,
    blocks: [{ id: "a", raw: "Current source", collapsed: false, children: [] }] });
  const host = document.createElement("div"); document.body.append(host);
  const dispose = render(() => <RefBlocks readAt={readNow().readAt} blocks={[{ id: "a", raw: "DTO excerpt", collapsed: false, children: [] }]}
    page="History" pageKind="page" path="pages/History.md" />, host);
  try {
    expect(read).not.toHaveBeenCalled();
    const bullet = host.querySelector<HTMLElement>(".bullet-container")!;
    hover(bullet);
    await wait(500);
    if (loaded) {
      expect(tooltipText(bullet)).toContain("Last changed");
      expect(read.mock.calls[0][1]).toContain("Current source");
    } else {
      expect(tooltipText(bullet)).toBe(t("macro-ref-blocks-shift-click-sidebar-ctrl-cmd-click-or-middle-click-new"));
      expect(read).not.toHaveBeenCalled();
    }
  } finally { dispose(); }
});

it("touch input keeps the existing bullet gestures without fetching dates", async () => {
  vi.spyOn(window, "matchMedia").mockImplementation(query => ({ matches: query === "(pointer: coarse)",
    media: query, onchange: null, addListener() {}, removeListener() {}, dispatchEvent() { return true; },
    addEventListener() {}, removeEventListener() {} } as MediaQueryList));
  const { read, bullet, dispose } = mountBullet("block");
  try {
    hover(bullet);
    await wait(1000);
    expect(read).not.toHaveBeenCalled();
    expect(bullet.title).toContain("drag to move");
    expect(bullet.querySelector('[role="tooltip"]')).toBeNull();
  } finally { dispose(); }
});
