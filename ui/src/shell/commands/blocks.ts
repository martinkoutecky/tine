import type { BlockId, Children, NewAt, PageId, Sorted, What } from "../../channel";
import { compareWords, say } from "../../speech";
import { type Act, type On, said, type Seeing } from "../../surface";
import type { Command, OnText } from "./command";

/** For commands that act on one block only. */
export const one = (on: On | null, make: (page: PageId, block: BlockId) => What, fits: (block: BlockId) => boolean = () => true): What | null => (on?.blocks.length === 1 && fits(on.blocks[0]!) ? make(on.page, on.blocks[0]!) : null);

/** With the cursor in a line of a list or in code, that line, or the selected ones; else the blocks. Which of the two it is, the act sees. */
const nest = (out: boolean): OnText["act"]["what"] => (on) => {
  if (!on) return null;
  const { page, at } = on;
  if (at) return { Nest: { spot: on.part?.at ?? at.spot, over: on.part?.letters ?? null, page, block: on.blocks[0]!, out } };
  return out ? { Outdent: { page, blocks: [...on.blocks] } } : { Indent: { page, blocks: [...on.blocks] } };
};
const put = (at: NewAt): Act => ({ ofWhole: true, what: (on) => on && { NewBlock: { page: on.page, blocks: [...on.blocks], at } } });
const shift = (down: boolean): Act => ({ ofWhole: true, what: (on, near) => on && { Shift: { page: on.page, blocks: [...on.blocks], down, day: near.dayBeside(on.section, down) } } });
const duplicate = (below: boolean): Act => ({ ofWhole: true, what: (on) => on && { Duplicate: { page: on.page, blocks: [...on.blocks], below } } });

/** With a cursor only the block it is in; of whole blocks all that is under them too. */
const unsign: Act["what"] = (on, near) => {
  const blocks = on ? near.signed(on.section, on.blocks).filter((b) => !on.at || on.blocks.includes(b)) : [];
  return on && blocks.length ? { Unsign: { page: on.page, blocks } } : null;
};

/** By name; those without one, as an empty block, come last. */
const byName = ({ page, under, children }: Children): Sorted => {
  const all = [...children].sort((a, b) => Number(!a.name) - Number(!b.name) || compareWords(a.name, b.name));
  return { page, under, blocks: all.map((child) => child.block) };
};
/** What is under an embed's first row belongs to the source, so this is not `ofWhole` (W14). */
const sort: Act = {
  what: (on, near) => {
    const lists = on ? near.children(on.section, on.blocks).filter((under) => under.children.length > 1) : [];
    return lists.length ? { Sort: { lists: lists.map(byName) } } : null;
  },
};

/** What is under it is a table or a grid from now on, or an outline again (09). */
const shown = (as: "Table" | "Grid" | null): Act => ({
  what: (on, near) => one(on, (page, block) => ({ SetAnswerLook: { page, block, of_pages: false, change: { View: as } } }), (block) => (as === null ? ["Table", "Grid"] : as === "Table" ? ["Outline", "Grid"] : ["Outline", "Table", "Answer"]).includes(near.shape(block) ?? "")),
});

/** With all that was seen under them; what somebody else has put there meanwhile stays. */
export const erase = (on: On, near: Seeing): What => {
  const blocks = near.seen(on.section, on.blocks);
  return { Delete: { page: on.page, blocks, unseen: near.hides(on.section, blocks) } };
};

/** What is done to whole blocks. */
export const blocks: readonly Command[] = [
  { name: "editor/indent", keys: ["tab"], act: { ofWhole: true, what: nest(false) } },
  { name: "editor/outdent", keys: ["shift+tab"], act: { ofWhole: true, what: nest(true) } },
  { name: "editor/move-block-up", keys: ["alt+shift+up"], act: shift(false) },
  { name: "editor/move-block-down", keys: ["alt+shift+down"], act: shift(true) },
  {
    name: "editor/move-to-page",
    keys: [],
    act: { ofWhole: true, what: (on) => (on?.under ? { MoveToEnd: { page: on.page, blocks: [...on.blocks], to: on.under.page } } : null) },
    now: (_, on) => (on?.under ? { words: say("block.toPage", { page: said(on.under.name) }) } : null),
  },
  { name: "editor/sort-children", keys: [], act: sort },
  { name: "editor/show-as-table", keys: [], act: shown("Table") },
  { name: "editor/show-as-grid", keys: [], act: shown("Grid") },
  { name: "editor/show-as-outline", keys: [], act: shown(null) },
  { name: "editor/number", keys: [], act: { ofWhole: true, what: (on) => on && { Number: { page: on.page, blocks: [...on.blocks], on: null } } } },
  { name: "editor/add-block-above", keys: [], act: put("Above") },
  { name: "editor/add-block-behind", keys: ["mod+shift+enter"], act: put("Behind") },
  { name: "editor/add-child", keys: [], act: put("Under") },
  { name: "editor/duplicate", keys: ["mod+d"], act: duplicate(true) },
  { name: "editor/duplicate-above", keys: [], act: duplicate(false) },
  { name: "editor/join-lines", keys: ["mod+shift+j"], act: { ofWhole: true, ofSeveral: true, what: (on) => on && { JoinLines: { page: on.page, blocks: [...on.blocks] } } } },
  { name: "editor/take-author-off", keys: [], act: { what: unsign } },
  { name: "editor/delete-selection", keys: [], act: { ofWhole: true, what: (on, near) => on && erase(on, near) } },
];
