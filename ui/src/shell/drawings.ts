// Drawings that can still be edited in their own program: begun, handed to it, and what to do if there is none (chapter 03).
import { type Core, type DrawingKind, graphs } from "../channel";
import { say } from "../speech";
import type { Aim, Column } from "../surface";
import { nameOfFile } from "./asset";
import empty from "./empty.drawio.svg?raw";
import type { Frame } from "./frame";
import type { Notices } from "./notices";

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

/** `program`: the one he has chosen, which did not start. Once he chooses another, the drawing opens in that. */
export function drawingNotOpened(file: string, kind: DrawingKind, program: string | null, notices: Notices, core: Core): void {
  const matter = `drawing ${file}`;
  const choose = async (): Promise<void> => {
    const chosen = await graphs.chooseProgram(say(kind === "Drawio" ? "setting.drawioProgram" : "setting.excalidrawProgram"), say("graphs.browseChoose"), say("dialog.cancel"));
    if (chosen === null) return;
    notices.away(matter);
    core.tell({ SetDevice: kind === "Drawio" ? { DrawioProgram: chosen } : { ExcalidrawProgram: chosen } });
    core.tell({ EditDrawing: file });
  };
  const text = program ? say("notice.drawingNotOpened.failed", { program, name: nameOfFile(file) }) : say(kind === "Drawio" ? "notice.drawingNotOpened.Drawio" : "notice.drawingNotOpened.Excalidraw");
  notices.put(matter, text, { button: { says: say("notice.chooseProgram"), does: choose }, other: { says: say("settings.showFolder"), does: () => core.tell({ ShowAsset: file }) } });
}
