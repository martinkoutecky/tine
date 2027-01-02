// A file of the graph in a text: what it is called, and what stands in its place when it can't be shown.
import { createEffect, createRoot } from "solid-js";
import { say } from "../speech";
import { askForFolder, notAllowed } from "./attachments";
import "./asset.css";

export const nameOfFile = (file: string): string => file.slice(file.lastIndexOf("/") + 1);

/** The press goes into no text, which would take the button away. */
function askButton(): HTMLElement {
  const button = document.createElement("button");
  button.textContent = say("slot.notAllowed");
  button.addEventListener("mousedown", (e) => (e.preventDefault(), e.stopPropagation()));
  button.addEventListener("click", askForFolder);
  return button;
}

/** `name`: what the text calls it. With what ends it. */
export function showsMissing(file: string, name: string): readonly [HTMLElement, () => void] {
  const missing = document.createElement("span");
  missing.className = "missing";
  const end = createRoot((end) => {
    createEffect(() => {
      const folder = file.startsWith("assets/") ? notAllowed() : null;
      missing.title = folder ? say("slot.whyNotAllowed", { folder }) : say("slot.missing", { file });
      missing.replaceChildren(name || nameOfFile(file), ...(folder ? [askButton()] : []));
    });
    return end;
  });
  return [missing, end];
}
