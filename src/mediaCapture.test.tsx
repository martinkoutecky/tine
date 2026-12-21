import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Blob as NodeBlob } from "node:buffer";
import { DESKTOP_RECORDING_MAX_BYTES } from "./interface/wasm/lsdoc_wasm_bytes";
import {
  cancelDesktopVoiceRecording,
  desktopVoiceRecordingActive,
  startDesktopVoiceRecording,
  stopDesktopVoiceRecording,
} from "./mediaCapture";

class FakeRecorder {
  static instances: FakeRecorder[] = [];
  state: RecordingState = "inactive";
  mimeType = "audio/webm";
  ondataavailable: ((event: BlobEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  onstop: ((event: Event) => void) | null = null;

  constructor(_stream: MediaStream) {
    FakeRecorder.instances.push(this);
  }

  start(): void {
    this.state = "recording";
  }

  stop(): void {
    if (this.state === "inactive") throw new Error("already stopped");
    this.state = "inactive";
    queueMicrotask(() => this.onstop?.(new Event("stop")));
  }

  emitClaimedBytes(size: number, bytes = new Uint8Array([1])): void {
    const data = new Blob([bytes], { type: this.mimeType });
    Object.defineProperty(data, "size", { value: size });
    this.ondataavailable?.({ data } as BlobEvent);
  }
}

describe("desktop voice-recording ownership and bounds", () => {
  let trackStopped = false;
  let getUserMedia: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    trackStopped = false;
    FakeRecorder.instances = [];
    getUserMedia = vi.fn(async () => ({
      getTracks: () => [{ stop: () => { trackStopped = true; } }],
    } as unknown as MediaStream));
    Object.defineProperty(navigator, "mediaDevices", {
      configurable: true,
      value: { getUserMedia },
    });
    vi.stubGlobal("MediaRecorder", FakeRecorder);
  });

  afterEach(() => {
    cancelDesktopVoiceRecording();
    vi.unstubAllGlobals();
  });

  it("reserves one physical recorder and releases it when its editor unmounts", async () => {
    const callbacks = { complete: vi.fn(), error: vi.fn() };
    const owner = Symbol("owner");
    expect(await startDesktopVoiceRecording(owner, callbacks)).toBe("started");
    expect(await startDesktopVoiceRecording(Symbol("other"), callbacks)).toBe("busy");
    expect(getUserMedia).toHaveBeenCalledTimes(1);
    expect(FakeRecorder.instances).toHaveLength(1);

    expect(cancelDesktopVoiceRecording(owner)).toBe(true);
    expect(trackStopped).toBe(true);
    expect(desktopVoiceRecordingActive()).toBe(false);
  });

  it("stops before retaining a chunk that would exceed the encoded-byte cap", async () => {
    const complete = vi.fn();
    const error = vi.fn();
    expect(await startDesktopVoiceRecording(Symbol("bounded"), { complete, error })).toBe("started");
    const recorder = FakeRecorder.instances[0];
    recorder.emitClaimedBytes(DESKTOP_RECORDING_MAX_BYTES - 1);
    recorder.emitClaimedBytes(2);

    await vi.waitFor(() => expect(complete).toHaveBeenCalledTimes(1));
    expect(complete.mock.calls[0][0].byteLength).toBeLessThanOrEqual(DESKTOP_RECORDING_MAX_BYTES);
    expect(complete.mock.calls[0][2]).toBe(true);
    expect(error).not.toHaveBeenCalled();
    expect(trackStopped).toBe(true);
    expect(desktopVoiceRecordingActive()).toBe(false);
  });

  it.each([-1, 0, 1])("admits recording bytes at the generated limit %+d", async (delta) => {
    vi.stubGlobal("Blob", NodeBlob);
    const complete = vi.fn();
    const error = vi.fn();
    await startDesktopVoiceRecording(Symbol("boundary"), { complete, error });
    const recorder = FakeRecorder.instances[0];
    const bytes = new Uint8Array([3, 7]);
    recorder.emitClaimedBytes(DESKTOP_RECORDING_MAX_BYTES + delta, bytes);
    expect(recorder.state).toBe(delta < 0 ? "recording" : "inactive");
    if (delta < 0) stopDesktopVoiceRecording();

    await vi.waitFor(() => expect(desktopVoiceRecordingActive()).toBe(false));
    if (delta > 0) {
      expect(complete).not.toHaveBeenCalled();
    } else {
      await vi.waitFor(() => expect(complete).toHaveBeenCalledOnce());
      const [recorded, mime, limited] = complete.mock.calls[0];
      expect(recorded.byteLength).toBe(bytes.byteLength);
      expect(recorded[0]).toBe(3);
      expect(recorded[recorded.length - 1]).toBe(7);
      expect(mime).toBe(recorder.mimeType);
      expect(limited).toBe(delta === 0);
    }
    expect(error).not.toHaveBeenCalled();
    expect(trackStopped).toBe(true);
  });

  it("assembles a real recording of exactly the generated limit", async () => {
    vi.stubGlobal("Blob", NodeBlob);
    const complete = vi.fn();
    const error = vi.fn();
    await startDesktopVoiceRecording(Symbol("full-size"), { complete, error });
    const recorder = FakeRecorder.instances[0];
    const bytes = new Uint8Array(DESKTOP_RECORDING_MAX_BYTES);
    bytes[0] = 3;
    bytes[bytes.length - 1] = 7;
    recorder.ondataavailable?.({ data: new Blob([bytes], { type: recorder.mimeType }) } as BlobEvent);
    expect(recorder.state).toBe("inactive");

    await vi.waitFor(() => expect(complete).toHaveBeenCalledOnce());
    const [recorded, , limited] = complete.mock.calls[0];
    expect(recorded.byteLength).toBe(DESKTOP_RECORDING_MAX_BYTES);
    expect(recorded[0]).toBe(3);
    expect(recorded[recorded.length - 1]).toBe(7);
    expect(limited).toBe(true);
    expect(error).not.toHaveBeenCalled();
  });
});
