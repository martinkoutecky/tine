import { graphScopedSignal } from "./binding";
import { backend } from "./interface";
import { bindingOwner, latestOwner, readOwned } from "./owned";
import type { Elsewhere, Orphan } from "./interface/ipc.gen";

export const [rootRecoveryOffers, setRootRecoveryOffers] = graphScopedSignal<Orphan[]>("binding");

/** Per-open notice state; Not now never writes a preference, the reminder's checkbox does (ElsewhereTexts.tsx). Native discovery
 * runs off the open path and reads only device namespaces and old root metadata. */
export async function refreshRootRecovery(): Promise<void> {
  setRootRecoveryOffers([]);
  const read = backend().orphanDrafts;
  if (!read) return;
  const owner = bindingOwner();
  try {
    const result = await readOwned(owner, read.call(backend()));
    if (result.kind === "current") setRootRecoveryOffers(result.value);
  } catch { console.warn("Could not inspect device-local graph drafts"); }
}

/** The graphs whose texts "Unsaved work" lists besides the open one's (src-tauri/src/root_identity_elsewhere.rs). */
export const [graphsElsewhere, setGraphsElsewhere] = graphScopedSignal<Elsewhere[]>("binding");

/** Whoever moves such texts asks again, and whoever shows how many there are, when it is
 * shown or its window is come back to. It reads which folders hold some, and no text. */
export async function refreshKeptElsewhere(): Promise<void> {
  const read = backend().keptElsewhere;
  if (!read) return;
  try {
    const result = await readOwned(latestOwner(refreshKeptElsewhere, "read", bindingOwner()), read.call(backend()));
    if (result.kind === "current") setGraphsElsewhere(result.value);
  } catch { console.warn("Could not inspect the kept texts of other graphs"); }
}
