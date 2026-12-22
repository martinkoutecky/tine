import { createSignal, onCleanup } from "solid-js";
import { t } from "../i18n";
import { backend } from "../interface";
import { node, seenPageSnapshot } from "../document";
import { touchPrimary } from "../inputCapability";
import { bindingIdentity } from "../binding";
import { graphOwner, readOwned } from "../owned";
import { dbg } from "../debug";
import { reportUiFailure } from "../uiFailure";
import { nodeAtPath } from "./marks";
import type { Changed as BlockLastChanged } from "../interface/ipc.gen";
import "../styles/bulletHistory.css";

let reportedBinding: string | null = null;
/** A failed history read is shown once per graph binding (GH #980): hovering
 * the next bullet repeats the same cause, so the later failures only go to the
 * opt-in debug log. Absent history (no git, no repository, an untracked page)
 * is not a failure and never arrives here. O(1). */
export function reportBlockHistoryFailure(error: unknown): void {
  const binding = bindingIdentity();
  if (reportedBinding === binding) { dbg(`block-history (already reported): ${String(error)}`); return; }
  reportedBinding = binding;
  reportUiFailure("block-history", error);
}

/** How long the pointer rests on a bullet before its box opens. */
const BULLET_PAUSE_MS = 500;

/** Add git history to an existing bullet title, in live and fallback rows.
 * The box opens once the pointer has rested on the bullet: one page snapshot/IPC
 * then, none while passing over, no reads during render. A fallback without a
 * loaded current source shows no date rather than dating a DTO copy. */
export function createBulletHistory(id: () => string | null, help: () => string) {
  // Only the hover's conditional tooltip reads the date. Resting bullets keep
  // just their hover signal; allocate the answer signal when the box opens.
  let changed: ReturnType<typeof createSignal<BlockLastChanged | null>> | undefined;
  const [visible, setVisible] = createSignal(false);
  let sequence = 0;
  let pause: ReturnType<typeof setTimeout> | undefined;
  const cancel = () => { clearTimeout(pause); sequence++; };
  onCleanup(cancel);
  const open = () => {
    changed ??= createSignal<BlockLastChanged | null>(null);
    const setChanged = changed[1];
    setChanged(null);
    setVisible(true);
    const token = ++sequence;
    const sourceId = id();
    const source = sourceId ? node(sourceId) : null;
    const snapshot = source && seenPageSnapshot(source.page);
    if (!sourceId || !source || !snapshot) { setChanged({ kind: "unknown" }); return; }
    const raw = source.raw;
    const page = source.page;
    const owner = graphOwner(() => token === sequence && snapshot.sameOutline() && id() === sourceId && node(sourceId)?.raw === raw && node(sourceId)?.page === page);
    void readOwned(owner, backend().getPageLastChanged(snapshot.path, snapshot.text)).then(answer => {
      if (answer.kind === "stale") return;
      const at = answer.value.find(row => nodeAtPath(snapshot.roots, row.block_path)?.id === sourceId);
      setChanged(at?.changed ?? { kind: "unknown" });
    }, error => { if (owner()) reportBlockHistoryFailure(error); });
  };
  const enter = () => {
    if (touchPrimary()) return;
    cancel();
    pause = setTimeout(open, BULLET_PAUSE_MS);
  };
  const text = () => {
    const date = changed?.[0]();
    if (!date || date.kind === "unknown") return help();
    const info = date.kind === "committed" ? t("block-last-changed-date", { date: new Date(date.time * 1000).toLocaleString() })
      : date.kind === "uncommitted" ? t("block-last-changed-uncommitted") : t("block-last-changed-limit");
    return `${info}\n${help()}`;
  };
  return { text, visible: () => visible() && !touchPrimary(), nativeTitle: () => touchPrimary() ? help() : undefined,
    enter, leave: () => { cancel(); setVisible(false); } };
}
