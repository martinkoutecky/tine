// Drawings that can still be edited in their own program: begun, handed to it, and what to do if there is none (chapter 03).
import { type Core, type DrawingKind, graphs } from "../channel";
import { say } from "../speech";
import type { Aim, Column } from "../surface";
import empty from "./empty.drawio.svg?raw";
import type { Frame } from "./frame";

export function editPicture(_: Column, { on }: Aim, frame: Frame): boolean {
  if (!on?.picture?.drawing) return false;
  frame.core.tell({ EditDrawing: on.picture.file });
  return true;
}

/** By its own id no two are the same file to the store. */
const emptyDrawing = (): File => new File([empty.replace("ITS-OWN", crypto.randomUUID())], "drawing.drawio.svg");

export function insertDrawing(column: Column, aim: Aim, frame: Frame): boolean {
  const place = column.transfer.placeForFiles(aim);
  if (!place) return false;
  column.transfer.attach([emptyDrawing()], place, (file) => frame.core.tell({ EditDrawing: file }));
  return true;
}

/** He chooses the program for drawings of this kind, and this one opens in it. False: he has chosen none. */
export async function chooseProgram(core: Core, file: string, kind: DrawingKind): Promise<boolean> {
  const chosen = await graphs.chooseProgram(say(kind === "Drawio" ? "setting.drawioProgram" : "setting.excalidrawProgram"), say("graphs.browseChoose"), say("dialog.cancel"));
  if (chosen === null) return false;
  core.tell({ SetDevice: kind === "Drawio" ? { DrawioProgram: chosen } : { ExcalidrawProgram: chosen } });
  core.tell({ EditDrawing: file });
  return true;
}
