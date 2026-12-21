import { startRecorder } from "../debug";
import { platformKind } from "../nativeChrome";

export function initDebug() {
  return startRecorder(platformKind, () => import("../editor/imeTrace").then(trace => trace.recordImeTrace()),
    () => void import("../ui").then(ui => ui.openSettings("diagnostics")));
}
