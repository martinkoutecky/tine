import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { endEdit } from "../document/editorController";
import { initParser } from "../text/parse";
import { resetStore, node } from "../document";
import { loadSingle } from "../document/workingSet";
import type { PageDto, PageRead } from "../types";
import { applySidebarSession, setRightSidebar } from "../ui";
import { RightSidebar } from "../shell/RightSidebar";
import { mainPaneRouter, resetTabsToJournals } from "../navigation/router";
import { resetPaneLayoutToSingle } from "../navigation/panes";
import { runGlobalCommand, installKeybindings } from "../actions/keybindings";
import { PageView } from "./Page";
import { editorIn } from "../tests/editorDriver";
import { editingId } from "../document";

beforeAll(async () => { await initParser(); });
afterEach(() => {
  endEdit("page-navigation");
  setRightSidebar([]);
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetStore();
  document.body.innerHTML = "";
  localStorage.clear();
  resetTabsToJournals();
  vi.restoreAllMocks();
});

type Format = "md" | "org";
const foldedRaw = (format: Format) => format === "md" ? "root text\ncollapsed:: true" : "root text\n:PROPERTIES:\n:collapsed: true\n:END:";

const pageOf = (format: Format, folded: boolean): PageDto => ({
  name: "Fold probe", kind: "page", title: "Fold probe", pre_block: null, format,
  blocks: [
    { id: "r", raw: folded ? foldedRaw(format) : "root text", collapsed: folded, children: [
      { id: "c", raw: "child", collapsed: false, children: [] },
    ] },
    { id: "o", raw: "other block", collapsed: false, children: [] },
  ],
} as PageDto);

function mocks(dto: PageDto) {
  vi.spyOn(backend(), "getBacklinks").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [] });
  vi.spyOn(backend(), "getBlockRefCounts").mockResolvedValue({ rev: "0", answer: {} });
  vi.spyOn(backend(), "getPage").mockResolvedValue(dto as PageRead);
}
const tick = async () => { for (let i = 0; i < 5; i++) await Promise.resolve(); await new Promise((r) => setTimeout(r, 0)); };

async function sidebar(dto: PageDto, cards = 1) {
  loadSingle(dto);
  mocks(dto);
  applySidebarSession({ rightSidebar: true, rightSidebarItems: Array.from({ length: cards }, () => ({ kind: "block" as const, uuid: "r", page: dto.name, pageKind: "page" as const })) });
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <RightSidebar />, root);
  await tick();
  return { root, dispose };
}
async function zoom(dto: PageDto) {
  resetPaneLayoutToSingle();
  loadSingle(dto);
  mocks(dto);
  mainPaneRouter.replaceActiveRoute({ kind: "page", name: dto.name, pageKind: "page", block: "r" } as never);
  const root = document.createElement("div");
  document.body.appendChild(root);
  const dispose = render(() => <PageView />, root);
  await tick();
  return { root, dispose };
}
const childShown = (within: ParentNode) => !!within.querySelector('[data-block-id="c"]');
const arrow = (within: ParentNode) => within.querySelector<HTMLElement>('[data-block-id="r"] .collapse-toggle')!;

for (const [surface, mount] of [["sidebar card", sidebar], ["zoom", zoom]] as const) {
  describe(`the top block of a ${surface}`, () => {
    for (const format of ["md", "org"] as const) for (const startFolded of [false, true]) {
      it(`opens showing its children and folds there only (${format}, folded on its page: ${startFolded})`, async () => {
        const { root, dispose } = await mount(pageOf(format, startFolded));
        const raw = node("r").raw;
        try {
          expect(childShown(root)).toBe(true);
          arrow(root).click(); await tick();
          expect(childShown(root)).toBe(false);
          expect(node("r").raw).toBe(raw);
          expect(node("r").collapsed).toBe(startFolded);
          arrow(root).click(); await tick();
          expect(childShown(root)).toBe(true);
          expect(node("r").raw).toBe(raw);
          expect(node("r").collapsed).toBe(startFolded);
        } finally { dispose(); }
      });
    }
  });
}

describe("fold commands on a view root", () => {
  for (const command of ["editor/collapse-children", "editor/set-depth-0"]) {
    it(`${command} folds the card's root and writes nothing`, async () => {
      installKeybindings();
      const { root, dispose } = await sidebar(pageOf("md", false));
      try {
        root.querySelector<HTMLElement>('[data-block-id="r"] .block-content')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
        window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
        await tick();
        runGlobalCommand(command);
        await tick();
        expect(childShown(root)).toBe(false);
        expect(node("r").raw).toBe("root text");
      } finally { dispose(); }
    });
  }
});

it("Enter in a folded card root makes a child, opens the root and writes no fold", async () => {
  const { root, dispose } = await sidebar(pageOf("md", false));
  try {
    arrow(root).click(); await tick();
    root.querySelector<HTMLElement>('[data-block-id="r"] .block-content')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    await tick();
    const editor = editorIn(root);
    editor.select(editor.value().length);
    editor.keydown({ key: "Enter" });
    await tick();
    expect(childShown(root)).toBe(true);
    expect(node("r").children).toHaveLength(2);
    expect(node("r").raw).toBe("root text");
  } finally { dispose(); }
});

for (const how of ["New block after subtree", "Insert child"]) {
  it(`${how} in a folded card root opens it there and leaves the page's fold`, async () => {
    installKeybindings();
    const { root, dispose } = await sidebar(pageOf("md", true));
    try {
      arrow(root).click(); await tick();
      expect(childShown(root)).toBe(false);
      root.querySelector<HTMLElement>('[data-block-id="r"] .block-content')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
      window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
      await tick();
      if (how === "Insert child") runGlobalCommand("editor/insert-child-block");
      else editorIn(root).keydown({ key: "Enter", altKey: true });
      await tick();
      expect(childShown(root)).toBe(true);
      expect(node("r").children).toHaveLength(2);
      expect(node(editingId()!).parent).toBe("r");
      expect(node("r").raw).toBe(foldedRaw("md"));
    } finally { dispose(); }
  });
}

it("arrow keys skip the rows of a folded card root", async () => {
  const { root, dispose } = await sidebar(pageOf("md", false));
  try {
    arrow(root).click(); await tick();
    root.querySelector<HTMLElement>('[data-block-id="r"] .block-content')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    await tick();
    const editor = editorIn(root);
    editor.select(editor.value().length);
    editor.keydown({ key: "ArrowDown" });
    await tick();
    expect(childShown(root)).toBe(false);
    expect(editingId()).toBe("r");
  } finally { dispose(); }
});

it("Mod+Up in the card root folds it in the card only", async () => {
  const { root, dispose } = await sidebar(pageOf("md", false));
  try {
    root.querySelector<HTMLElement>('[data-block-id="r"] .block-content')!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    window.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    await tick();
    editorIn(root).keydown({ key: "ArrowUp", ctrlKey: true });
    await tick();
    expect(childShown(root)).toBe(false);
    expect(node("r").raw).toBe("root text");
  } finally { dispose(); }
});

it("two cards of one block fold independently, and leaving a zoom forgets its fold", async () => {
  const two = await sidebar(pageOf("md", false), 2);
  try {
    const [a, b] = [...two.root.querySelectorAll<HTMLElement>(".rs-item")];
    arrow(a).click(); await tick();
    expect([childShown(a), childShown(b)]).toEqual([false, true]);
  } finally { two.dispose(); }
  setRightSidebar([]);
  resetStore();
  document.body.innerHTML = "";
  const z = await zoom(pageOf("md", false));
  try {
    arrow(z.root).click(); await tick();
    expect(childShown(z.root)).toBe(false);
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Fold probe", pageKind: "page" });
    await tick();
    mainPaneRouter.replaceActiveRoute({ kind: "page", name: "Fold probe", pageKind: "page", block: "r" } as never);
    await tick();
    expect(childShown(z.root)).toBe(true);
  } finally { z.dispose(); }
});
