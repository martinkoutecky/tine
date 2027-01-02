// Files from elsewhere on this computer: chosen, or dropped (chapter 03). What becomes of them is the column's (`attach`).
import type { Aim, Column } from "../surface";

/** The system asks which; they go where the user was when it was opened. */
export function chooseFiles(column: Column, aim: Aim): boolean {
  const place = column.transfer.placeForFiles(aim);
  if (!place) return false;
  const input = document.createElement("input");
  input.type = "file";
  input.multiple = true;
  input.hidden = true;
  input.onchange = () => {
    input.remove();
    column.transfer.attach([...(input.files ?? [])], place);
  };
  input.oncancel = () => input.remove();
  document.body.append(input); // else the web view may throw it away while the system's window is open
  input.click();
  return true;
}

/** Else the web view goes to a file or an address that is dropped beside the text, and Tine is gone from the window. */
export function nothingOpensByADrop(): void {
  for (const type of ["dragover", "drop"]) {
    document.addEventListener(type, (e) => {
      if (!(e.target instanceof HTMLInputElement)) e.preventDefault();
    });
  }
}
