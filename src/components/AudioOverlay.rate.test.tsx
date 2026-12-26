import { localTarget, mediaSource } from "../names";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { setAudioPlayer } from "../ui";
import { AudioOverlay } from "./AudioOverlay";
import { clearTransientLayersForTest } from "../actions/transientLayers";

// The speed the player names is the speed it plays.
afterEach(() => { clearTransientLayersForTest(); setAudioPlayer(null); vi.restoreAllMocks(); });

const open = (name: string) =>
  setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/track.mp3" }, "md-embed").route), name });

describe("expanded audio player speed", () => {
  it("plays at the speed its list names after closing and opening again", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://track.mp3");
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
    vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue();
    const host = document.createElement("div"); document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    try {
      open("One");
      await vi.waitFor(() => expect(document.querySelector("audio")).not.toBeNull());
      const select = () => document.querySelector<HTMLSelectElement>(".audio-rate")!;
      select().value = "1.5";
      select().dispatchEvent(new Event("change", { bubbles: true }));
      expect(document.querySelector("audio")!.playbackRate).toBe(1.5); // control: same opening
      setAudioPlayer(null);
      await vi.waitFor(() => expect(document.querySelector("audio")).toBeNull());
      open("Two");
      await vi.waitFor(() => expect(document.querySelector("audio")).not.toBeNull());
      expect(select().value).toBe("1.5"); // what it says
      expect(document.querySelector("audio")!.playbackRate).toBe(1.5); // what it plays
      // A change of recording in the open player reloads the element, which then plays its default rate.
      open("Three");
      expect(document.querySelector("audio")!.defaultPlaybackRate).toBe(1.5);
    } finally { dispose(); host.remove(); }
  });
});
