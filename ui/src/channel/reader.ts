// Bridge between the notes window and isolated PDF reader child webviews (17, H11; design/24-pdf.md).
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { FromReader, ReaderBounds, ReaderEvent, ToReader } from "./generated/types";

export interface ReaderHost {
  onEvent(take: (event: ReaderEvent) => void): Promise<void>;
  open(id: string, bounds: ReaderBounds, behind?: string): Promise<void>;
  place(id: string, bounds: ReaderBounds): Promise<void>;
  visible(id: string, shown: boolean): Promise<void>;
  uncover(id: string, replace?: string): Promise<void>;
  close(id: string): Promise<void>;
  /** `turn`: the count of these wishes, as one call can overtake another. */
  focus(id: string | null, turn: number): Promise<void>;
  /** The page has the keyboard, and none of its readers. */
  pageHasKeyboard(): Promise<void>;
  send(id: string, message: ToReader): Promise<void>;
  memory(id: string): Promise<number>;
}

/** Converts a relative path + `?version` (such as `.outside/out-1?123-456`) into a `tine-file://` URL. */
export function fileUrl(pathWithVersion: string): string {
  if (/^(tine-file:|https?:\/\/tine-file\.localhost\/)/i.test(pathWithVersion)) return pathWithVersion;
  const split = pathWithVersion.indexOf("?");
  if (split < 0) return convertFileSrc(pathWithVersion, "tine-file");
  return `${convertFileSrc(pathWithVersion.slice(0, split), "tine-file")}${pathWithVersion.slice(split)}`;
}

export const readerHost: ReaderHost = {
  onEvent(take) {
    const stream = new Channel<ReaderEvent>(take);
    return invoke<void>("reader_events", { stream });
  },
  open: (id, bounds, behind) => invoke<void>("reader_open", { id, bounds, behind: behind ?? null }),
  place: (id, bounds) => invoke<void>("reader_place", { id, bounds }),
  visible: (id, shown) => invoke<void>("reader_visible", { id, shown }),
  uncover: (id, replace) => invoke<void>("reader_uncover", { id, replace: replace ?? null }),
  close: (id) => invoke<void>("reader_close", { id }),
  focus: (id, turn) => invoke<void>("reader_focus", { id, turn }),
  pageHasKeyboard: () => invoke<void>("page_has_keyboard"),
  send: (id, message) => invoke<void>("reader_send", { id, message }),
  memory: (id) => invoke<number>("reader_memory", { id }).catch(() => 0),
};

/** Used ONLY by `ui/pdf.html`: receives `ToReader` messages and returns a sender for `FromReader`. */
export function connectReader(onMessage: (message: ToReader) => void): (message: FromReader) => void {
  const send = (message: FromReader): void => {
    void invoke<void>("from_reader", { message }).catch(() => undefined);
  };
  const stream = new Channel<ToReader>(onMessage);
  void invoke<void>("reader_ready", { stream }).catch(() => undefined);
  return send;
}
