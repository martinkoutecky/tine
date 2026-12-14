import { current } from "../../navigation";
import { activeDocument } from "../../windowRealm";

export function focusZoomPane(paneId = current().paneId): void {
  const doc = activeDocument();
  const input = doc.createElement("input");
  input.dataset.paneId = paneId;
  doc.body.append(input);
  input.focus();
  input.remove();
}
