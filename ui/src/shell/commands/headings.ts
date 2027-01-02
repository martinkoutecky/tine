// Headings of a level or by depth, a block's colour (chapter 03), and the way it is read (chapter 18); how they look is drawn by `glass`.
import type { Direction, Heading } from "../../channel";
import type { Act } from "../../surface";
import type { Command, OfBlocks } from "./command";
import { NAMES } from "./format";

const heading = (to: Heading | null): Act => ({ ofWhole: true, what: (on) => on && { SetHeading: { page: on.page, blocks: [...on.blocks], heading: to } } });
const colour = (to: string | null): Act => ({ ofWhole: true, what: (on) => on && { SetColour: { page: on.page, blocks: [...on.blocks], colour: to } } });
const direction = (to: Direction | null): Act => ({ ofWhole: true, what: (on) => on && { SetDirection: { page: on.page, blocks: [...on.blocks], direction: to } } });

export const HEADINGS: readonly OfBlocks[] = ([1, 2, 3, 4, 5, 6] as const).map((n) => `editor/heading-${n}` as const);
export const COLOURS: readonly OfBlocks[] = ["editor/colour-none", ...NAMES.map((c) => `editor/colour-${c}` as const)];

export const headings: readonly Command[] = [
  ...HEADINGS.map((name, i): Command => ({ name, keys: [], act: heading({ Level: i + 1 }) })),
  { name: "editor/heading-auto", keys: [], act: heading("Auto") },
  { name: "editor/heading-none", keys: [], act: heading(null) },
  ...NAMES.map((c): Command => ({ name: `editor/colour-${c}`, keys: [], act: colour(c) })),
  { name: "editor/colour-none", keys: [], act: colour(null) },
  { name: "editor/direction-by-words", keys: [], act: direction(null) },
  { name: "editor/direction-from-left", keys: [], act: direction("LeftToRight") },
  { name: "editor/direction-from-right", keys: [], act: direction("RightToLeft") },
];
