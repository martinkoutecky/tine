// Files from another program are dragged over the window (chapter 03): a line shows where they would come, a word that they can't
// come here. WebKitGTK tells the page of the drag, but gives what is dropped to the app (`ToWindow::Dropped`).
import type { Incoming } from "../channel";
import type { Bar, Point } from "./glass";

/** A column, as whoever drags files over it sees it. */
export interface Taker {
  signOfDrop(at: Point): Bar | null;
  /** Near its upper or lower edge the column moves on. */
  scrollAt(at: Point): boolean;
}

/** WebKitGTK says "text/uri-list" of files. */
const bringsFiles = (e: DragEvent): boolean => e.dataTransfer?.types.some((type) => type === "Files" || type === "text/uri-list") ?? false;

/** `nowhere`: what is said where there is no page. The web view itself never gets such a drop: it would open the file in Tine's place. */
export function hearDrops(under: (at: Point) => Taker | null, nowhere: () => string, land: (files: readonly Incoming[], at: Point) => void): void {
  const line = document.createElement("div");
  line.className = "drop-line";
  const word = document.createElement("div");
  word.className = "drop-word";
  let at: Point | null = null;
  let hasLeft = false;
  let frame = 0;

  const look = (): boolean => {
    const box = at && under(at)?.signOfDrop(at);
    line.hidden = !box;
    word.hidden = !!box;
    if (box) Object.assign(line.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`, margin: "0" });
    else if (at) Object.assign(word.style, { left: `${Math.max(0, Math.min(at.clientX, innerWidth - word.offsetWidth - 24))}px`, top: `${Math.min(at.clientY, innerHeight - 60)}px` });
    return !!box;
  };
  const end = (): void => {
    cancelAnimationFrame(frame);
    at = null;
    line.remove();
    word.remove();
  };
  // rows also come and go under a mouse that stands still
  const again = (): void => {
    if (hasLeft || !at) return end(); // from one element to the next it leaves too, and is over that at once
    frame = requestAnimationFrame(again);
    under(at)?.scrollAt(at);
    look();
  };
  const over = (e: DragEvent): void => {
    if (!bringsFiles(e)) return;
    stop(e);
    const isNew = !at;
    [at, hasLeft] = [{ clientX: e.clientX, clientY: e.clientY }, false];
    if (isNew) {
      word.textContent = nowhere();
      document.body.append(line, word);
      frame = requestAnimationFrame(again);
    }
    const isPlace = look();
    if (e.dataTransfer) e.dataTransfer.dropEffect = isPlace ? "copy" : "none";
  };
  const drop = (e: DragEvent): void => {
    if (!bringsFiles(e)) return;
    stop(e);
    end();
    land([...(e.dataTransfer?.files ?? [])], e);
  };
  const stop = (e: Event): void => {
    e.preventDefault();
    e.stopPropagation();
  };
  window.addEventListener("dragenter", over, true);
  window.addEventListener("dragover", over, true);
  window.addEventListener("dragleave", () => (hasLeft = true), true);
  window.addEventListener("drop", drop, true);
  window.addEventListener("mousemove", () => at && end(), true); // it was let go where nobody saw it
}
