/** Native URL transport over the ordinary leased backend command/event door.
 * Costs and failures are those of deep_links.rs. Browser/export backends omit
 * this surface, so they cannot manufacture graph identities. The share inbox
 * (ADR 0073, share_inbox.rs) rides on the same door: it exists only where the
 * native app does. The share inbox loop hands its items to the document
 * owner to append. */
import type { TypedCall } from "./interface";
import { invokeNativeShowKeyboard, listenNativeInboxChanged, nativeLinkCommands, type CurrentPageRequest, type Commands, type WindowEvents } from "./interface/ipc.gen";
import type { WriteOwner } from "./owned";
export class ShareReceipt {
  #show: () => void;
  constructor(show: () => void) { this.#show = show; }
  static async open(receipt: ShareReceipt) { receipt.#show(); }
}
type ShareAppend =
  | { kind: "written"; message: "share-ingest-captured"; receipt: ShareReceipt; reveal: boolean }
  | { kind: "pending"; message: "share-ingest-shared-item-retry" | null }
  | { kind: "refused"; message: null };

type ShareIntakeItem = Commands["share_inbox_list"]["result"]["items"][number]["intake"];
export interface ShareInboxListing {
  items: ShareIntakeItem[];
  rejected: number;
  appendToDay(ordinal: number | null, id: string, content: ShareIntakeItem["content"]): Promise<ShareAppend>;
}

interface NativeShareInbox {
  list(owner: WriteOwner): Promise<ShareInboxListing>;
  /** The native producers' "an item arrived" signal (mobile only). */
  subscribe(cb: () => void): Promise<() => void>;
}
type LinkCommands = ReturnType<typeof nativeLinkCommands>;
export interface NativeTineLinks extends Omit<LinkCommands, "identity" | "currentPageAnswer">, Partial<Pick<LinkCommands, "currentPageAnswer">> {
  identity(path?: string): Promise<string>;
  subscribe(cb: () => void): Promise<() => void>;
  onCurrentPageRequest?(cb: (request: CurrentPageRequest) => void): Promise<() => void>;
  inbox?: NativeShareInbox;
  /** Android: show the keyboard for the input a route just focused (the OS
   * shows it only for a tapped focus). Rejects off Android. */
  showKeyboard?(): Promise<void>;
}
export function nativeTineLinks(
  call: TypedCall,
  subscribe: NativeTineLinks["subscribe"],
  list: (call: TypedCall, owner: WriteOwner) => Promise<ShareInboxListing>,
): NativeTineLinks {
  return {
    ...nativeLinkCommands(call),
    subscribe,
    onCurrentPageRequest: async (cb) => {
      const { listen }: WindowEvents = await import("@tauri-apps/api/event");
      return listen("owner-current-page-request", (event) => cb(event.payload));
    },
    showKeyboard: invokeNativeShowKeyboard,
    inbox: {
      list: owner => list(call, owner),
      subscribe: listenNativeInboxChanged,
    },
  };
}
