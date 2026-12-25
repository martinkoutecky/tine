import { localTarget, mediaSource } from "../names";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { audioPlayer, setAudioPlayer } from "../ui";
import { AudioOverlay } from "./AudioOverlay";
import { installKeybindings } from "../actions/keybindings";
import { clearTransientLayersForTest, dismissTopTransient, registerTransientLayer } from "../actions/transientLayers";
import { setToasts, toasts } from "../toasts";

afterEach(() => {
  clearTransientLayersForTest();
  setAudioPlayer(null);
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  setToasts([]);
});

describe("AudioOverlay resource lifecycle", () => {
  it("uses inline asset path decoding for both streaming and fallback", async () => {
    const stream = vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://track.mp3");
    const read = vi.spyOn(backend(), "readAsset").mockResolvedValue(new Uint8Array([1]));
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
    vi.stubGlobal("URL", { createObjectURL: () => "blob:test", revokeObjectURL: vi.fn() });
    const host = document.createElement("div"); document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    try {
      setAudioPlayer({ source: mediaSource(localTarget({ text: "..\\ASSETS\\nested\\track.mp3" }, "md-embed").route), name: "Track" });
      await vi.waitFor(() => expect(stream).toHaveBeenCalledWith("nested/track.mp3"));
      document.querySelector("audio")!.dispatchEvent(new Event("error"));
      await vi.waitFor(() => expect(read).toHaveBeenCalledWith("nested/track.mp3", 64 * 1024 * 1024));
    } finally { dispose(); host.remove(); }
  });
  it("reports a rejected play request without exposing its detail", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://track.mp3");
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
    vi.spyOn(HTMLMediaElement.prototype, "play").mockRejectedValue(new Error("private graph path"));
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    try {
      setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/track.mp3" }, "md-embed").route), name: "Track" });
      await vi.waitFor(() => expect(document.querySelector(".audio-play")).not.toBeNull());
      (document.querySelector(".audio-play") as HTMLButtonElement).click();
      await vi.waitFor(() => expect(toasts().some((toast) => toast.message === "Couldn't play this audio file.")).toBe(true));
      expect(toasts().map((toast) => toast.message).join(" ")).not.toContain("private graph path");
    } finally {
      dispose();
      host.remove();
    }
  });

  it("reports a failed current Blob fallback", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://broken.mp3");
    vi.spyOn(backend(), "readAsset").mockRejectedValue(new Error("private media path"));
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    try {
      setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/broken.mp3" }, "md-embed").route), name: "Broken" });
      await vi.waitFor(() => expect(document.querySelector("audio")).not.toBeNull());
      document.querySelector("audio")!.dispatchEvent(new Event("error"));
      await vi.waitFor(() => expect(toasts().some((toast) => toast.message === "Couldn't load this audio file.")).toBe(true));
      expect(toasts().map((toast) => toast.message).join(" ")).not.toContain("private media path");
    } finally {
      dispose();
      host.remove();
    }
  });
  it("uses the streaming scrubber without fetching and decoding the whole track", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://long.mp3");
    const fetchWholeTrack = vi.fn();
    vi.stubGlobal("fetch", fetchWholeTrack);
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});

    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/long.mp3" }, "md-embed").route), name: "Long recording" });
    await vi.waitFor(() => expect(document.querySelector("audio")).not.toBeNull());
    await Promise.resolve();

    expect(fetchWholeTrack).not.toHaveBeenCalled();
    dispose();
    host.remove();
  });

  it("cancels a queued Blob fallback and releases it when the panel closes", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://broken.mp3");
    let resolveRead!: (bytes: Uint8Array) => void;
    const read = vi.spyOn(backend(), "readAsset").mockReturnValue(
      new Promise<Uint8Array>((resolve) => { resolveRead = resolve; })
    );
    const createObjectURL = vi.fn(() => "blob:late-audio");
    const revokeObjectURL = vi.fn();
    vi.stubGlobal("URL", { createObjectURL, revokeObjectURL });
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});

    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/broken.mp3" }, "md-embed").route), name: "Broken recording" });
    await vi.waitFor(() => expect(document.querySelector("audio")).not.toBeNull());
    document.querySelector("audio")!.dispatchEvent(new Event("error"));
    await vi.waitFor(() => expect(read).toHaveBeenCalledTimes(1));
    expect(read).toHaveBeenCalledWith("broken.mp3", 64 * 1024 * 1024);
    expect(createObjectURL).not.toHaveBeenCalled();

    (document.querySelector(".audio-close") as HTMLButtonElement).click();
    expect(audioPlayer()).toBeNull();
    expect(createObjectURL).not.toHaveBeenCalled();
    resolveRead(new Uint8Array([1, 2, 3]));
    await Promise.resolve();
    await Promise.resolve();
    expect(createObjectURL).not.toHaveBeenCalled();
    expect(revokeObjectURL).not.toHaveBeenCalled();
    dispose();
    host.remove();
  });

  it("owns one Escape/Back rung above a lower transient only while expanded", async () => {
    vi.spyOn(backend(), "streamAsset").mockResolvedValue("asset://owned.mp3");
    vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => {});
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => <AudioOverlay />, host);
    const uninstall = installKeybindings();
    const lowerRoot = document.createElement("button");
    document.body.append(lowerRoot);
    let lowerDismissals = 0;
    const unregisterLower = registerTransientLayer({
      id: "audio-lower",
      root: () => lowerRoot,
      dismiss: () => { lowerDismissals += 1; return true; },
    });
    try {
      setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/owned.mp3" }, "md-embed").route), name: "Owned recording" });
      await vi.waitFor(() => expect(document.querySelector(".audio-overlay")).not.toBeNull());
      const event = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
      document.querySelector(".audio-overlay")!.dispatchEvent(event);
      await Promise.resolve();
      expect(event.defaultPrevented).toBe(true);
      expect(audioPlayer()).toBeNull();
      expect(lowerDismissals).toBe(0);

      setAudioPlayer({ source: mediaSource(localTarget({ text: "../assets/owned.mp3" }, "md-embed").route), name: "Owned recording" });
      await vi.waitFor(() => expect(document.querySelector(".audio-overlay")).not.toBeNull());
      expect(dismissTopTransient("back")).toBe(true);
      await Promise.resolve();
      expect(audioPlayer()).toBeNull();
      expect(lowerDismissals).toBe(0);

      expect(dismissTopTransient("escape")).toBe(true);
      expect(lowerDismissals).toBe(1);
    } finally {
      unregisterLower();
      uninstall();
      dispose();
      host.remove();
    }
  });
});
