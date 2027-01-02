import { Channel, invoke } from "@tauri-apps/api/core";
import type { ReaderBounds } from "./generated/types";

let next = 0;
export interface Playing {
  place(bounds: ReaderBounds | null): void;
  seek(seconds: number): void;
  close(): void;
}

export function play(address: string, bounds: ReaderBounds, report: (played: boolean, seconds: number) => void, failed: () => void): Playing {
  const number = ++next;
  const time = new Channel<[boolean, number]>();
  time.onmessage = ([played, seconds]) => report(played, seconds);
  let ready = invoke<void>("player_open", { number, bounds, address, time });
  void ready.catch(failed);
  const change = (bounds: ReaderBounds | null, seek: number | null, close: boolean): void => {
    ready = ready.then(() => invoke<void>("player_change", { number, bounds, seek, close })).catch(() => {});
  };
  return {
    place: (bounds) => change(bounds, null, false),
    seek: (seconds) => change(null, seconds, false),
    close: () => change(null, null, true),
  };
}

/** One unpredictable name per displayed version, retired even when opening overtakes closing. */
export function mediaRoute(address: string, take: (source: string) => void): () => void {
  const key = Array.from(crypto.getRandomValues(new Uint8Array(24)), (n) => n.toString(16).padStart(2, "0")).join("");
  let live = true;
  const source = invoke<string>("media_route", { key, address }).catch(() => address);
  void source.then((url) => { if (live) take(url); });
  return () => {
    live = false;
    void source.then((url) => url === address ? undefined : invoke<void>("media_route", { key, address: null })).catch(() => {});
  };
}
