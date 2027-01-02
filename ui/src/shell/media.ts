// Sound and video of the graph, played where their link stands (03).
import type { Core, Size } from "../channel";
import { mediaRoute } from "../channel";
import { say } from "../speech";
import { nameOfFile, showsMissing } from "./asset";
import { panel as newPanel, type Player } from "./playing";
import { drawWave } from "./wave";
import "./media.css";

export function button(text: string, press: () => void): HTMLButtonElement {
  const b = document.createElement("button");
  b.textContent = text;
  b.tabIndex = -1;
  b.onmousedown = (e) => e.preventDefault();
  b.onclick = press;
  return b;
}

/** The wave form, jumps and speed, below the controls. Answers with what ends them. */
function larger(sound: HTMLMediaElement, panel: HTMLElement, address: string): () => void {
  const wave = document.createElement("canvas");
  wave.width = 800;
  wave.height = 140;
  const speed = document.createElement("select");
  speed.ariaLabel = say("media.speed");
  for (const n of [0.5, 0.75, 1, 1.25, 1.5, 2]) speed.add(new Option(`${n}×`, String(n), false, n === sound.playbackRate));
  speed.onchange = () => (sound.playbackRate = Number(speed.value));
  const jump = (n: number): void => void (sound.currentTime = Math.max(0, sound.currentTime + n));
  const controls = document.createElement("span");
  controls.hidden = true;
  controls.append(wave, button("−5 s", () => jump(-5)), speed, button("+5 s", () => jump(5)));
  const scan = new AbortController();
  let isRead = false;
  const toggle = button(say("media.large"), () => {
    controls.hidden = !controls.hidden;
    panel.classList.toggle("expanded", !controls.hidden);
    toggle.textContent = say(controls.hidden ? "media.large" : "media.small");
    if (isRead) return;
    isRead = true;
    // one too large to be read stays without; it plays all the same
    void drawWave(address, wave, scan.signal).catch(() => wave.remove());
  });
  wave.onclick = (e) => void (sound.currentTime = (sound.duration * e.offsetX) / wave.clientWidth);
  panel.append(controls, toggle);
  return () => scan.abort();
}

/** Where he was in a recording and how fast, by its file: it goes on from there when its row comes back, or the file has changed.
 *  In this window, until it is closed. */
const left = new Map<string, { readonly time: number; readonly rate: number }>();

export interface Recording extends Player {
  /** A film in the size that its text says. */
  fit(size: Size): void;
}

export function recording(core: Core, file: string, video: boolean): Recording {
  const panel = newPanel();
  const system = button(say("media.system"), () => core.tell({ PlayFile: file }));
  let size: Size = "Own";
  let media: HTMLMediaElement | null = null;
  let clear = (): void => {};
  const fit = (next: Size): void => {
    size = next;
    if (!media || !video) return;
    media.className = size === "Own" ? "" : "sized";
    media.removeAttribute("style");
    if (size !== "Own" && "High" in size) media.style.height = `${size.High}px`;
  };
  const plays = (): boolean => !!media && !media.paused && !media.ended;
  const unwatch = core.file(file, (address) => {
    const goesOn = plays();
    clear();
    if (address === null) {
      const [missing, end] = showsMissing(file, "");
      clear = end;
      return panel.replaceChildren(missing);
    }
    const now = (media = document.createElement(video ? "video" : "audio"));
    now.controls = true;
    now.tabIndex = -1;
    now.preload = "metadata";
    now.crossOrigin = "anonymous";
    now.onloadedmetadata = () => {
      const was = left.get(file);
      if (was && was.time < now.duration) now.currentTime = was.time;
      if (was) now.playbackRate = was.rate;
      if (goesOn) void now.play().catch(() => {});
    };
    fit(size);
    panel.replaceChildren(now);
    const close = video ? () => {} : larger(now, panel, address);
    panel.append(system);
    // whether it can be played the element says, not the name of the file
    now.onerror = () => {
      media = null;
      close();
      panel.classList.remove("expanded");
      panel.replaceChildren(nameOfFile(file), " ", system);
    };
    const retire = mediaRoute(address, (url) => (now.src = url));
    clear = () => {
      if (media && (now.currentTime || now.playbackRate !== 1)) left.set(file, { time: now.ended ? 0 : now.currentTime, rate: now.playbackRate });
      media = null;
      now.onerror = null;
      now.pause();
      now.removeAttribute("src");
      now.load();
      close();
      panel.classList.remove("expanded");
      retire();
    };
  });
  return {
    panel,
    name: nameOfFile(file),
    plays,
    stop: () => media?.pause(),
    fit,
    end: () => {
      unwatch();
      clear();
    },
  };
}
