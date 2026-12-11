import { current } from "../../navigation";
import { activeDocument } from "../../windowRealm";

export function focusZoomPane(pane: "notes" | "pdf"): void {
  const doc = activeDocument();
  const input = doc.createElement("input");
  input.dataset.paneId = pane === "pdf" ? pane : current().paneId;
  doc.body.append(input);
  input.focus();
  input.remove();
}
