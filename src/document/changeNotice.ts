/** Working-set, history, reset and input notices fired by the document where it applies a change. */
export type DocumentChange =
  | { readonly kind: "rows"; readonly rows: readonly string[] }
  | { readonly kind: "all-rows" } | { readonly kind: "reset" } | { readonly kind: "input"; readonly page: string };
const listeners: ((change: DocumentChange) => void)[] = [];
export function onDocumentChange(listener: (change: DocumentChange) => void): () => void {
  listeners.push(listener);
  return () => { const i = listeners.indexOf(listener); if (i >= 0) listeners.splice(i, 1); };
}
export function notifyDocumentChange(change: DocumentChange): void { for (const listener of [...listeners]) listener(change); }
