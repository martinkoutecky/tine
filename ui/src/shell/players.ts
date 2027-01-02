import { createEffect, createRoot, onCleanup } from "solid-js";
import { play, type Playing } from "../channel";
import { say } from "../speech";
import { isUnder } from "./parts";
import { measure, whenMoved } from "./placement";
import { button } from "./media";
import { follow, panel as newPanel, type Player } from "./playing";
import "./media.css";

interface Site {
  readonly name: string;
  /** The player alone. */
  readonly url: string;
  /** What one opens in a browser. */
  readonly page: string;
}

/** `90`, `90s`, `1m30s`: where a shared address begins. */
function secondsOf(said: string | null): number {
  const [, hours, minutes, seconds] = /^(?:(\d+)h)?(?:(\d+)m)?(?:(\d+)s?)?$/.exec(said ?? "") ?? [];
  return Number(hours ?? 0) * 3600 + Number(minutes ?? 0) * 60 + Number(seconds ?? 0);
}

function decoded(name: string): string {
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

function provider(site: string, source: string): Site | null {
  let id: string | null = source;
  let begins = 0;
  let key = "";
  if (/^https?:\/\//i.test(source)) {
    if (/\s/.test(source) || !URL.canParse(source)) return null;
    const url = new URL(source);
    if (url.username || url.password) return null;
    if (site === "recording") return { name: decoded(url.pathname.split("/").pop()!), url: url.href, page: url.href };
    if (site === "iframe") return url.protocol === "https:" ? { name: url.host, url: url.href, page: url.href } : null;
    begins = secondsOf(url.searchParams.get("t") ?? url.searchParams.get("start"));
    const [first, second, third] = url.pathname.slice(1).split("/");
    switch (url.hostname.replace(/^(www|m)\./, "")) {
      case "youtu.be": site = "youtube"; id = first ?? null; break;
      case "youtube-nocookie.com":
      case "youtube.com":
        site = "youtube";
        id = first === "watch" ? url.searchParams.get("v") : ["embed", "shorts", "live"].includes(first!) ? second ?? null : null;
        break;
      case "vimeo.com":
      case "player.vimeo.com":
        site = "vimeo";
        id = (first === "video" ? second : first) ?? null;
        key = url.searchParams.get("h") ?? (first === "video" ? third : second) ?? ""; // of one that isn't listed
        break;
      case "loom.com": site = "loom"; id = first === "share" || first === "embed" ? second ?? null : null; break;
      case "bilibili.com": site = "bilibili"; id = first === "video" ? second ?? null : null; break;
      default: return null;
    }
  }
  if (!id || !/^[\w-]+$/.test(id)) return null;
  const is = (name: string, url: string, page: string): Site => ({ name, url, page: source === id ? page : source });
  switch (site) {
    case "video":
    case "youtube": return is("YouTube", `https://www.youtube.com/embed/${id}?enablejsapi=1${begins ? `&start=${begins}` : ""}`, `https://www.youtube.com/watch?v=${id}`);
    case "vimeo": return /^\d+$/.test(id) ? is("Vimeo", `https://player.vimeo.com/video/${id}${/^\w+$/.test(key) ? `?h=${key}` : ""}`, `https://vimeo.com/${id}`) : null;
    case "loom": return is("Loom", `https://www.loom.com/embed/${id}`, `https://www.loom.com/share/${id}`);
    case "bilibili": return is("Bilibili", `https://player.bilibili.com/player.html?${/^BV/i.test(id) ? `bvid=${id}` : `aid=${id.replace(/^av/i, "")}`}`, `https://www.bilibili.com/video/${/^\d/.test(id) ? "av" : ""}${id}`);
    default: return null;
  }
}

export function asVideo(text: string): string | null {
  const link = text.trim();
  return /^https?:\/\//i.test(link) && !/[{},]/.test(link) && provider("video", link) ? `{{video ${link}}}` : null;
}

let last: { playing: Playing; seconds: number } | null = null;
export function moment(): number | null { return last?.seconds ?? null; }

export function drawMoment(seconds: number, box: HTMLElement, isHigh: (pixels: number) => void): () => void {
  const panel = newPanel();
  panel.classList.add("moment");
  const clock = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, seconds % 60].map((n) => String(n).padStart(2, "0"));
  const jump = button((seconds < 3600 ? clock.slice(1) : clock).join(":").replace(/^0/, ""), () => {
    if (last) last.playing.seek(seconds);
    else jump.title = say("media.none");
  });
  panel.append(jump);
  box.replaceChildren(panel);
  return follow(panel, isHigh);
}

/** A player of another site, `source` in its text. Until it is pressed only the site's name stands there, and nothing is fetched. */
export function remote(site: string, source: string, written: string, browse: (url: string) => void): Player {
  const found = provider(site, source);
  const panel = newPanel();
  if (!found) {
    panel.textContent = written;
    return { panel, name: "", plays: () => false, stop: () => {}, end: () => {} };
  }
  const screen = document.createElement("span");
  screen.className = "screen";
  let close: (() => void) | null = null;
  const end = (): void => {
    close?.();
    close = null;
  };
  const stop = (): void => (end(), screen.replaceChildren(start));
  const start = button("▶ " + found.name, () => {
    const bounds = measure(screen);
    if (!bounds) return;
    screen.replaceChildren();
    const playing = play(found.url, bounds, (played, seconds) => {
      if (!close) return;
      if (played) last = { playing, seconds };
      else if (last?.playing === playing) last.seconds = seconds;
    }, stop);
    const dispose = createRoot((dispose) => {
      createEffect(() => {
        let unwatch = (): void => {};
        const sync = (): void => {
          unwatch();
          const at = measure(screen);
          const isHidden = isUnder(at && { left: at.x, top: at.y, right: at.x + at.width, bottom: at.y + at.height });
          playing.place(isHidden ? null : at); // it would lie over that
          unwatch = whenMoved(screen, sync);
        };
        sync();
        const watch = new ResizeObserver(sync);
        watch.observe(screen);
        window.addEventListener("resize", sync);
        onCleanup(() => {
          unwatch();
          watch.disconnect();
          window.removeEventListener("resize", sync);
        });
      });
      return dispose;
    });
    close = () => {
      dispose();
      if (last?.playing === playing) last = null;
      playing.close();
    };
  });
  screen.append(start);
  panel.append(screen, button(say("media.browser"), () => browse(found.page)));
  // Only YouTube says whether it plays: of the others each that was pressed stays. A page in a frame is no recording.
  return { panel, name: found.name, plays: () => close !== null && site !== "iframe", stop, end };
}
