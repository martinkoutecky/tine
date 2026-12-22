import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

it("the block-selection tips explain route departure and journal scrolling", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8");
  expect(page).toContain("Leaving a page clears its block or cell selection");
  expect(page).toContain("Scrolling between days in the Journals feed keeps the selection");
  expect(page).toContain("Click blank space in the main outline and press **Ctrl+A**");
  expect(page).toContain("The page gutter works too.");
  expect(page).toContain("each press selects only the live blocks in the clicked group");
  expect(page).toContain("Use **Copy / export** to include excerpts");
  expect(page).toContain("Copy keeps folded children nested.");
  expect(page).toContain("another click, or moving keyboard focus ends this selection");
  expect(page).toContain("Journal separators and query headers use regular text selection.");
  expect(page).toContain("the group you clicked has no live blocks yet");
});

it("the search tour teaches pointer and keyboard activation in the focused split", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/find-and-revisit.md", "utf8");
  expect(page).toContain("Click or tap a result to open it in the pane you were using");
  expect(page).toContain("click or tap a command, or highlight it and press **Enter**");
  expect(page).toContain("Search and Commands keep your focused split pane");
  expect(page).toContain("Open Search or Commands while editing, then type your search immediately");
  expect(page).toContain("phone with a hardware keyboard");
  expect(page).toContain("Picking a slash command or a `[[` page suggestion while editing also keeps that editor's split pane focused");
});

it("the guide teaches code Escape in both editors and pane surfaces", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8");
  expect(page).toContain("including the Markdown fences or Org source delimiters");
  expect(page).toContain("classic and CodeMirror editors, including split panes and the right sidebar");
  expect(page).toContain("source stays visible until you leave editing");
  expect(page).toContain("Press **Escape** again to select the block");
});

it("the code tour explains raw source entry on desktop and mobile", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/tips.md", "utf8");
  expect(page).toContain("To edit the language or add text before or after the code");
  expect(page).toContain("the whole bullet opens as source, including its fences");
  expect(page).toContain("These paths work on desktop and mobile");
  expect(page).toContain("skip the language list by tapping inside the code");
  expect(page).toContain("Typing continues at your caret");
  expect(page).toContain("click anywhere else in the bullet");
  expect(page).toContain("Moving the caret keeps source visible until you leave the bullet");
});

it("the canonical context tour teaches pinned ancestor navigation and selecting an embed host", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/keep-context-visible.md", "utf8");
  expect(page).toContain("Click a pinned ancestor to scroll back to its block");
  expect(page).toContain("desktop and mobile");
  expect(page).toContain("Select embedding block");
  expect(page).toContain("command starts without a key");
  expect(page).toContain("block and page embeds");
  expect(page).toContain("Page embeds keep their host bullet pinned");
  expect(page).toContain("Block embeds pin their single visible source-root bullet");
  expect(page).toContain("Linked References, split panes, and the right sidebar");
});

it("the context tour distinguishes top splits from tab-strip reordering", () => {
  const page = readFileSync("crates/tine-ops/src/guide/templates/keep-context-visible.md", "utf8");
  expect(page).toContain("To split above a pane, drag just below its tab strip");
  expect(page).toContain("nearest edge wins");
  expect(page).toContain("preview shows where the new pane will open");
  expect(page).toContain("centre appends the tab");
  expect(page).toContain("tab strip keeps its reorder behavior");
});
