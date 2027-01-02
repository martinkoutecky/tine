// Runs only in player.html. No channel imports. The native side accepts only integer seconds.
const host = window as Window & { playerSource?: string; youtube?: boolean; seek?: (seconds: number) => void };
if (host.playerSource && window === top) {
  const frame = document.createElement("iframe");
  const url = new URL(host.playerSource);
  const local = url.protocol === "http:" && url.hostname === "127.0.0.1";
  if (url.protocol !== "https:" && !local) throw new Error("https");
  frame.sandbox.add("allow-scripts");
  frame.referrerPolicy = "no-referrer";
  if (host.youtube || ["https://player.vimeo.com", "https://www.loom.com", "https://player.bilibili.com"].includes(url.origin)) {
    frame.sandbox.add("allow-same-origin");
    frame.referrerPolicy = "strict-origin";
  }
  if (host.youtube) {
    url.searchParams.set("origin", location.origin); // whom it tells how it plays
    const send = (event: string, func?: string, args?: readonly (string | number | boolean)[]): void =>
      frame.contentWindow?.postMessage(JSON.stringify({ event, func, args, id: "player" }), url.origin);
    frame.onload = () => {
      send("listening");
      send("command", "addEventListener", ["onStateChange"]);
    };
    host.seek = (seconds) => send("command", "seekTo", [seconds, true]);
    let seconds = 0;
    let playing = false;
    window.addEventListener("message", (e: MessageEvent<string>) => {
      if (e.source !== frame.contentWindow || e.origin !== url.origin || typeof e.data !== "string") return;
      // Two numbers of a foreign site's message: read by their names, whatever else stands in it.
      const number = (name: string): number | undefined => {
        const found = new RegExp(`"${name}"\\s*:\\s*(-?\\d+(?:\\.\\d+)?)`).exec(e.data)?.[1];
        return found === undefined ? undefined : Number(found);
      };
      const state = /"event"\s*:\s*"onStateChange"/.test(e.data) ? number("info") : number("playerState");
      const at = number("currentTime");
      if (state === undefined && at === undefined) return;
      if (at !== undefined) seconds = Math.floor(at);
      document.title = (state === 1 && !playing ? "play:" : "time:") + seconds;
      if (state !== undefined) playing = state === 1;
    });
  }
  frame.src = url.href;
  document.body.append(frame);
}
export {};
