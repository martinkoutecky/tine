import type { Formatting } from "../../channel";
import type { Command, CommandName, OnText } from "./command";

/** On the selected letters; with none, at the cursor. */
const how = (formatting: Formatting): OnText["act"] => ({
  what: (on) => {
    const spot = on?.at?.spot;
    return spot ? { Format: { at: spot, letters: on.part?.letters ?? null, how: formatting } } : null;
  },
});

/** Logseq's colours, of words and of blocks. */
export const NAMES = ["yellow", "red", "pink", "green", "blue", "purple", "gray"] as const;
export const TEXT_COLOURS: readonly CommandName[] = [...NAMES.map((c) => `editor/text-colour-${c}` as const), "editor/text-colour-none"];

/** How words look (chapter 02, Typing). The bar at a selection has the same. */
export const format: readonly Command[] = [
  { name: "editor/bold", keys: ["mod+b"], act: how("Bold") },
  { name: "editor/code", keys: [], act: how("Code") },
  { name: "editor/highlight", keys: ["mod+shift+h"], act: how("Highlight") },
  { name: "editor/insert-link", keys: ["mod+l"], act: how({ Link: null }) },
  { name: "editor/italics", keys: ["mod+i"], act: how("Italic") },
  { name: "editor/strike-through", keys: ["mod+shift+s"], act: how("Strike") },
  ...NAMES.map((c): Command => ({ name: `editor/text-colour-${c}`, keys: [], act: how({ Colour: c }) })),
  { name: "editor/text-colour-none", keys: [], act: how({ Colour: null }) },
];
