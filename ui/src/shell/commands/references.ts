import { copyText, type InItsPlace } from "../../channel";
import { idAsWritten } from "../../surface";
import type { Frame, How } from "../frame";
import { openPlaces } from "../places";
import type { Column, Reference } from "../../surface";
import type { Do } from "../do";
import type { Command, OfReference } from "./command";

const go = (how: How) => (_: Frame, __: Column, it: Reference, all: Do) => void all.follow({ block: it.id }, how);
const turn = (name: OfReference, into: InItsPlace, keys: readonly string[] = []): Command => ({ name, keys, writes: true, reference: (_, column, it) => column.turn(it, into) });

/** From where the block with the cursor is referred to; false: it has no `id::`, so from nowhere. */
function showPlaces(frame: Frame, column: Column): boolean {
  const aim = column.aims.now();
  const of = aim.on && { section: aim.on.section, block: aim.on.blocks[0]! };
  const id = of && column.inRow.idOf(of);
  if (id) openPlaces(frame, column, of, id, column.aims.boxOf(aim));
  return !!id;
}

/** What is done with a reference to a block; the block itself stays as it is (chapter 04). */
export const references: readonly Command[] = [
  // for the link at the cursor, whatever it is, there are commands already (`going.ts`): these are for the menu
  { name: "reference/open", keys: [], unlisted: true, reference: go("here") },
  { name: "reference/open-behind", keys: [], unlisted: true, reference: go("tab") },
  { name: "reference/open-beside", keys: [], unlisted: true, reference: go("split") },
  { name: "reference/open-aside", keys: [], unlisted: true, reference: go("panel") },
  { name: "reference/copy", keys: [], reference: (_, __, it) => copyText(`((${idAsWritten(it.id)}))`) },
  { name: "reference/label", keys: [], writes: true, reference: (_, column, it) => (it.isNamed ? false : column.turn(it, "Label")) },
  turn("editor/replace-block-reference-at-point", "Words", ["mod+shift+r"]),
  turn("reference/embed", "Embed"),
  turn("reference/remove", "Nothing"),
  { name: "go/unlinked-references", keys: [], run: (frame, { column }) => frame.toUnlinked(column) },
  { name: "editor/references-of-block", keys: [], run: (frame, { column }) => showPlaces(frame, column) },
];
