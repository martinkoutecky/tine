import { localTarget, mediaSource } from "../names";
import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import * as wasm from "../interface/wasm/lsdoc_wasm";
import { AstBody } from "./body";
import { AudioOverlay } from "../components/AudioOverlay";
import { setAudioPlayer } from "../ui";

afterEach(() => { setAudioPlayer(null); document.body.innerHTML = ""; vi.restoreAllMocks(); vi.unstubAllGlobals(); });

it.each(["inline-audio", "inline-video", "overlay"])("%s fallback uses the shared wasm MIME answer", async surface => {
  const blobs: Blob[] = [];
  vi.stubGlobal("URL", { createObjectURL: (blob: Blob) => { blobs.push(blob); return "blob:fallback"; }, revokeObjectURL: vi.fn() });
  const shared = surface === "inline-video" ? "video/fixture-shared-answer" : "audio/fixture-shared-answer";
  const mime = vi.spyOn(wasm, "mime_from_path").mockReturnValue(shared);
  vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://stream");
  vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
  const root = document.createElement("div"); document.body.append(root);
  const ext = surface === "inline-video" ? "mkv" : "mp3";
  const url = `../assets/nested/track.${ext}`;
  if (surface === "overlay") setAudioPlayer({ source: mediaSource(localTarget({ text: url }, "md-embed").route), name: "Track" });
  const dispose = render(() => surface === "overlay" ? <AudioOverlay /> : <AstBody raw={`![Track](${url})`} />, root);
  try {
    await vi.waitFor(() => expect(document.querySelector("audio, video")?.getAttribute("src")).toBe("asset://stream"));
    document.querySelector("audio, video")!.dispatchEvent(new Event("error"));
    await vi.waitFor(() => expect(blobs).toHaveLength(1));
    expect(blobs[0].type).toBe(shared);
    expect(mime).toHaveBeenCalledWith(`nested/track.${ext}`);
  } finally { dispose(); }
});
