import { activeWindow, isElementTag, requestFrame } from "../windowRealm";
import { recordDiagnostic } from "../debug";
import type { EditorFocusMissed } from "../interface/ipc.gen";
import type { installEditEffects } from "../document";

/** GH #939: at most one `editor_focus_missed` record per this many ms. A
 * stuck state misses on every edit request until it clears; one record per
 * episode tells the causes apart, and the bound keeps a repeating miss from
 * evicting older events out of the recorder's shared 1 MiB ring. */
export const EDITOR_FOCUS_MISS_INTERVAL_MS = 5 * 60_000;
let editorFocusMissAt = -Infinity;
// Counts edit requests only: `endEdit` (e.g. a blur after a focus thief) must
// not cancel the pending check the way it bumps `editIntentRevision`.
let editRequest = 0;

const FOCUS_TAGS = new Set<string>(["textarea", "input", "button", "select", "iframe", "a", "div", "span", "body"]);

/** The block whose editor `el` is (a textarea editor or a CodeMirror one), else null. */
function blockEditorId(el: Element | null): string | null {
  if (isElementTag(el, "textarea") && el.classList.contains("block-editor")) {
    return el.closest("[data-block-id]")?.getAttribute("data-block-id") ?? "";
  }
  return el?.getAttribute("data-cm6-editor") ?? null;
}

/** GH #939: one frame after an edit request, record (content-free) why no
 * editor of `id` holds focus. A newer request supersedes this check. Cost on
 * the normal path: one frame callback and one look at the focused element;
 * the mounted editors are scanned only on a miss. */
export const checkEditorFocus: Parameters<typeof installEditEffects>[0] = (id, entry, guard, targets) => {
  const request = ++editRequest;
  if (performance.now() - editorFocusMissAt < EDITOR_FOCUS_MISS_INTERVAL_MS) return;
  const win = activeWindow();
  const doc = win.document;
  // Node unit tests run without a DOM, or with a stub document.
  if (typeof doc?.hasFocus !== "function") return;
  requestFrame(win, () => {
    if (request !== editRequest) return;
    const documentHasFocus = doc.hasFocus();
    const active = doc.activeElement;
    const activeBlock = blockEditorId(active);
    if (guard === "none" && documentHasFocus && activeBlock === id) return;
    let targetMounted = false;
    let targetFocused = false;
    for (const target of targets) {
      if (target.blockId !== id) continue;
      targetMounted = true;
      if (target.focused?.()) targetFocused = true;
    }
    if (guard === "none" && documentHasFocus && targetFocused) return;
    editorFocusMissAt = performance.now();
    const tag = active?.localName ?? "none";
    void recordDiagnostic("editor_focus_missed", { editorFocus: {
      entry,
      documentHasFocus,
      guard,
      targetMounted,
      activeTag: tag === "none" || FOCUS_TAGS.has(tag) ? tag as EditorFocusMissed["activeTag"] : "other",
      activeIsBlockEditor: activeBlock !== null,
    } });
  });
};
