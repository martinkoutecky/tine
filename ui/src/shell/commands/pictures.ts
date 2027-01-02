// What is done with a picture in a text (chapter 03): that of the menu, or the one at whose link the cursor stands.
import type { Act } from "../../surface";
import { editPicture } from "../drawings";
import { copyPicture, openLarge, removePicture } from "../pictures";
import type { Command, OfPictures } from "./command";

const wide = (width: number | null): Act => ({ what: (on) => on?.picture ? { Resize: { letters: on.picture.part.letters, width } } : null });

const PARTS = [25, 50, 75, 100] as const;
export const SIZES: readonly OfPictures[] = [...PARTS.map((n) => `picture/width-${n}` as const), "picture/width-own"];

export const pictures: readonly Command[] = [
  { name: "picture/large", keys: [], opens: openLarge },
  { name: "picture/edit", keys: [], now: (_, on) => (on?.picture?.drawing ? {} : null), opens: editPicture },
  { name: "picture/copy", keys: [], opens: copyPicture },
  ...PARTS.map((n): Command => ({ name: `picture/width-${n}`, keys: [], act: wide(n) })),
  { name: "picture/width-own", keys: [], act: wide(null) },
  { name: "picture/remove", keys: [], opens: removePicture },
];
