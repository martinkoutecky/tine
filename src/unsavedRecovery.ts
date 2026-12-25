// Whether the unsaved-changes recovery panel is open (GH #540). A leaf module on
// purpose: the save engine opens the panel from a failure toast, so this must not
// import the document store. The panel belongs to the graph it was opened for; a
// graph switch closes it by retiring that binding.
import { createSignal } from "solid-js";
import { captureBinding, clearOnBindingInvalidated, bindingCurrent, type Binding } from "./binding";
import { MAIN_WINDOW_ID } from "./windowRealm";

const [openFor, setOpenFor] = createSignal<{ binding: Binding; window: string } | null>(null);
/** Whether the panel is open in the window `windowId` (the main one by default). */
export const unsavedRecoveryOpen = (windowId: string = MAIN_WINDOW_ID): boolean => {
  const open = openFor();
  return open !== null && open.window === windowId && bindingCurrent(open.binding);
};
export const openUnsavedRecovery = (windowId: string = MAIN_WINDOW_ID): void => {
  setOpenFor({ binding: captureBinding(), window: windowId });
};
export const closeUnsavedRecovery = (): void => { setOpenFor(null); };
clearOnBindingInvalidated(closeUnsavedRecovery);
