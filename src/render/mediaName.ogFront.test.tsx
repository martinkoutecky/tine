import { AudioOverlay } from "../components/AudioOverlay";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { AstBody } from "./body";
import { backend } from "../interface/backend";
import { audioPlayer, setAudioPlayer } from "../ui";

afterEach(() => { vi.restoreAllMocks(); setAudioPlayer(null); document.body.innerHTML = ""; });

it.each(["100%", "voice%20memo", "a".repeat(500)])("renders media name %s and opens its expanded player (OG-B-FRONT)", async name => {
  vi.spyOn(backend(), "streamAsset").mockResolvedValue("stream://fixture");
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <AstBody raw={`![voice](../assets/${name}.mp3)`} />, root);
  try {
    await vi.waitFor(() => expect(root.querySelector(".media-audio-widen")).not.toBeNull());
    root.querySelector<HTMLButtonElement>(".media-audio-widen")!.click();
    expect(audioPlayer()?.name).toBe(name === "voice%20memo" ? "voice memo.mp3" : `${name}.mp3`);
  } finally { dispose(); }
});

it("expands the same dropped audio asset", async () => {
  const name = "song#1_1700000000000_0.mp3";
  const stream = vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://track");
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <><AstBody raw={`![](../assets/${name})`} /><AudioOverlay /></>, root);
  try {
    await vi.waitFor(() => expect(root.querySelector(".media-audio-widen")).not.toBeNull());
    root.querySelector<HTMLButtonElement>(".media-audio-widen")!.click();
    await vi.waitFor(() => expect(stream.mock.calls).toEqual([[name], [name]]));
  } finally { dispose(); }
});
