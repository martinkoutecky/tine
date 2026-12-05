/** Native URL transport over the ordinary leased backend command/event door.
 * Costs and failures are those of deep_links.rs. Browser/export backends omit
 * this surface, so they cannot manufacture graph identities. The share inbox
 * (ADR 0073, share_inbox.rs) rides on the same door: it exists only where the
 * native app does. The share inbox loop hands its items to the document
 * owner to append. */
import type { TineLink } from "./deepLinks";
import type { LinkTarget, LinkDelivery } from "./deepLinkNavigation";
/** A live route snapshot, not a graph read. Mirrors owner/window.rs. */
export type CurrentPage =
  | { kind: "current-page"; name: string; url: string; block_url: string | null }
  | { kind: "no-current-page"; reason: "no-owner-endpoint" | "no-focused-window" | "not-page" | "journals" };
export interface CurrentPageRequest { id: number; binding_generation: number; graph_id: string }
export interface ShareInboxResource { path: string; name?: string | null; type?: string | null }
/** The document owner's durable record for an item (share_inbox.rs `Prepared`, ADR 0073):
 * the graph and frozen journal day it is bound to, its shaped Markdown (null
 * while its files are imported), the asset names imported for it, the day
 * file's revision recorded inside the admitted read just before the append,
 * and `written` once that append reached disk. */
export interface SharePrepared {
  graph: string;
  day: string;
  ordinal?: number;
  destination?: { path: string; proposed: boolean };
  markdown: string | null;
  assets: string[];
  armed: { before: string | null } | null;
  written: boolean;
}
/** Which OG share path an item follows: Android's legacy `SendIntent` result
 * (`handle-result`) or the iOS share-sheet payload (`handle-payload`). */
export type ShareSource = "android" | "ios";
export interface ShareInboxItem {
  id: string;
  source: ShareSource;
  created?: number | null;
  text?: string | null;
  title?: string | null;
  url?: string | null;
  resources: ShareInboxResource[];
  prepared?: SharePrepared | null;
}
export interface NativeShareInbox {
  list(): Promise<{ items: ShareInboxItem[]; rejected: number }>;
  prepare(id: string, prepared: SharePrepared): Promise<void>;
  commit(id: string): Promise<void>;
  /** The native producers' "an item arrived" signal (mobile only). */
  subscribe(cb: () => void): Promise<() => void>;
}
export interface NativeTineLinks {
  identity(path?: string): Promise<string>;
  scanKnownGraphs(request: TineLink): Promise<LinkTarget[]>;
  take(): Promise<LinkDelivery[]>;
  handoff(target: LinkTarget): Promise<boolean>;
  subscribe(cb: () => void): Promise<() => void>;
  onCurrentPageRequest?(cb: (request: CurrentPageRequest) => void): Promise<() => void>;
  currentPageAnswer?(id: number, page: CurrentPage, bindingGeneration: number): Promise<void>;
  inbox?: NativeShareInbox;
  /** Android: show the keyboard for the input a route just focused (the OS
   * shows it only for a tapped focus). Rejects off Android. */
  showKeyboard?(): Promise<void>;
}
export function nativeTineLinks(
  call: <T>(command: string, args?: Record<string, unknown>) => Promise<T>,
  subscribe: NativeTineLinks["subscribe"],
): NativeTineLinks {
  return {
    identity: (path) => call("graph_link_identity", { path }),
    scanKnownGraphs: (request) => call("scan_known_graphs_for_link", { request }),
    take: () => call("take_tine_links"),
    handoff: (target) => call("handoff_tine_link", { target }),
    subscribe,
    onCurrentPageRequest: async (cb) => {
      const { listen } = await import("@tauri-apps/api/event");
      return listen<CurrentPageRequest>("owner-current-page-request", (event) => cb(event.payload));
    },
    currentPageAnswer: (id, page, bindingGeneration) => call("owner_current_page_answer", { id, page, bindingGeneration }),
    showKeyboard: async () => {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("plugin:native-integrations|showKeyboard");
    },
    inbox: {
      list: () => call("share_inbox_list"),
      prepare: (id, prepared) => call("share_inbox_prepare", { id, prepared }),
      commit: (id) => call("share_inbox_commit", { id }),
      subscribe: async (cb) => {
        const { addPluginListener } = await import("@tauri-apps/api/core");
        const listener = await addPluginListener("native-integrations", "inboxChanged", () => cb());
        return () => { void listener.unregister(); };
      },
    },
  };
}
