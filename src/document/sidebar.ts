import type { PageLocation } from "./dayDestination";
interface Sidebar {
  pin(pages: Set<string>): void;
  capture(): () => void;
  /** Before a delete is sent; the answer drops the target's entries, once it is gone. */
  deleting(target: PageLocation, file: boolean): () => void;
  removeBlocks(ids: ReadonlySet<string>): void;
}
export let sidebar: Sidebar | undefined;
export function installSidebar(view: Sidebar) { sidebar = view; }
