// Shared state + helpers for the capture controls (camera / voice memo).
// Recording is a single app-wide state (one mic). The editor that starts one
// says how it ends; anything may ask for that with `stopVoiceMemo`. While it
// runs a pinned notice with a Stop button shows, because the editor that began
// it, and the editing dock with its mic, may be gone (GH #1127).
import { createSignal } from "solid-js";
import { msg, type Msg } from "./i18n";
import { dismissToast, pushToast } from "./toasts";
import { DESKTOP_RECORDING_MAX_BYTES } from "./interface/wasm/lsdoc_wasm_bytes";

/** True while a voice-memo recording is in progress (drives the mic button's
 *  stop icon + pulsing state in the toolbar). */
const [isRecordingAudio, setRecordingAudio] = createSignal(false);
export { isRecordingAudio };

let running: { stop: () => void; notice: number } | null = null;

/** A recording is now running: `stop` ends it and keeps what it captured. */
export function recordingStarted(message: Msg, stop: () => void): void {
  const notice = pushToast(message, "info", {
    pinned: true,
    action: { label: msg("mobile-keyboard-toolbar-stop-recording"), run: stopVoiceMemo },
  });
  running = { stop, notice };
  setRecordingAudio(true);
}

/** The recording is over (stopped, cancelled or failed): drop its notice. */
export function recordingEnded(): void {
  const ended = running;
  running = null;
  if (ended) dismissToast(ended.notice);
  setRecordingAudio(false);
}

/** Stop the running recording, if any, from any control. True when there was one,
 * or the desktop recorder is still asking for its microphone: then a start
 * control must not start another. */
export function stopVoiceMemo(): boolean {
  const busy = running !== null || desktopSession !== null;
  const stop = running?.stop;
  recordingEnded();
  stop?.();
  return busy;
}

export const DESKTOP_RECORDING_MAX_MS = 30 * 60 * 1000;
const RECORDING_LIMIT_ERROR = `recording exceeded the ${DESKTOP_RECORDING_MAX_BYTES / 2 ** 20} MiB limit`;

type DesktopRecordingCallbacks = {
  complete: (bytes: Uint8Array, mime: string, limited: boolean) => void | Promise<void>;
  error: (message: string) => void;
};

type DesktopRecordingSession = {
  owner: symbol;
  callbacks: DesktopRecordingCallbacks;
  stream?: MediaStream;
  recorder?: MediaRecorder;
  chunks: Blob[];
  bytes: number;
  cancelled: boolean;
  limited: boolean;
  timer?: number;
  /** Settles once the captured audio has been handed to `complete`. */
  done: Promise<void>;
  settle: () => void;
};

let desktopSession: DesktopRecordingSession | null = null;

function stopTracks(session: DesktopRecordingSession): void {
  session.stream?.getTracks().forEach((track) => track.stop());
  session.stream = undefined;
}

function clearSession(session: DesktopRecordingSession): void {
  if (session.timer !== undefined) window.clearTimeout(session.timer);
  session.timer = undefined;
  stopTracks(session);
  if (desktopSession === session) {
    desktopSession = null;
    recordingEnded();
  }
}

async function finishDesktopRecording(session: DesktopRecordingSession): Promise<void> {
  const chunks = session.chunks;
  session.chunks = [];
  clearSession(session);
  if (session.cancelled) return session.settle();
  try {
    const blob = new Blob(chunks, { type: session.recorder?.mimeType ?? "" });
    if (blob.size > DESKTOP_RECORDING_MAX_BYTES) throw new Error(RECORDING_LIMIT_ERROR);
    const bytes = new Uint8Array(await blob.arrayBuffer());
    if (bytes.byteLength > DESKTOP_RECORDING_MAX_BYTES) throw new Error(RECORDING_LIMIT_ERROR);
    if (bytes.byteLength) {
      await session.callbacks.complete(bytes, blob.type, session.limited);
    }
  } catch (error) {
    session.callbacks.error(String(error));
  }
  session.settle();
}

export async function startDesktopVoiceRecording(
  owner: symbol,
  callbacks: DesktopRecordingCallbacks
): Promise<"started" | "busy"> {
  if (desktopSession) return "busy";
  if (!navigator.mediaDevices?.getUserMedia || typeof MediaRecorder === "undefined") {
    throw new Error("Mic capture isn’t available here");
  }
  // Reserve ownership before awaiting permission so two editors cannot race two
  // getUserMedia prompts into concurrent physical recorders.
  let settle = () => {};
  const done = new Promise<void>((resolve) => { settle = resolve; });
  const session: DesktopRecordingSession = {
    done,
    settle,
    owner,
    callbacks,
    chunks: [],
    bytes: 0,
    cancelled: false,
    limited: false,
  };
  desktopSession = session;
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    if (desktopSession !== session || session.cancelled) {
      stream.getTracks().forEach((track) => track.stop());
      return "busy";
    }
    session.stream = stream;
    const recorder = new MediaRecorder(stream);
    session.recorder = recorder;
    recorder.ondataavailable = (event) => {
      if (session.cancelled || !event.data?.size) return;
      if (session.bytes + event.data.size > DESKTOP_RECORDING_MAX_BYTES) {
        session.limited = true;
        if (recorder.state !== "inactive") recorder.stop();
        return;
      }
      session.bytes += event.data.size;
      session.chunks.push(event.data);
      if (session.bytes >= DESKTOP_RECORDING_MAX_BYTES && recorder.state !== "inactive") {
        session.limited = true;
        recorder.stop();
      }
    };
    recorder.onerror = () => {
      callbacks.error("MediaRecorder failed");
      cancelDesktopVoiceRecording(owner);
    };
    recorder.onstop = () => void finishDesktopRecording(session);
    recorder.start(1000);
    session.timer = window.setTimeout(() => {
      session.limited = true;
      if (recorder.state !== "inactive") recorder.stop();
    }, DESKTOP_RECORDING_MAX_MS);
    recordingStarted(msg("editor-block-recording-run-record-again-to-stop"), () => { stopDesktopVoiceRecording(); });
    return "started";
  } catch (error) {
    session.cancelled = true;
    clearSession(session);
    throw error;
  }
}

export function stopDesktopVoiceRecording(owner?: symbol): boolean {
  const session = desktopSession;
  const recorder = session?.recorder;
  if (!session || !recorder || (owner !== undefined && session.owner !== owner)) return false;
  if (recorder.state !== "inactive") recorder.stop();
  return true;
}

export function cancelDesktopVoiceRecording(owner?: symbol): boolean {
  const session = desktopSession;
  if (!session || (owner !== undefined && session.owner !== owner)) return false;
  session.cancelled = true;
  if (session.timer !== undefined) window.clearTimeout(session.timer);
  const recorder = session.recorder;
  if (recorder) {
    recorder.ondataavailable = null;
    recorder.onerror = null;
    recorder.onstop = null;
    if (recorder.state !== "inactive") {
      try {
        recorder.stop();
      } catch {
        // Tracks are authoritative cleanup even if the backend rejects stop().
      }
    }
  }
  session.chunks = [];
  session.bytes = 0;
  clearSession(session);
  session.settle();
  return true;
}

/** End a desktop recording and wait until its audio is saved and linked: for
 *  the moment before the graph it was started in goes away. */
export async function finishDesktopVoiceRecording(): Promise<void> {
  const session = desktopSession;
  if (!session) return;
  if (session.recorder) stopVoiceMemo();
  else cancelDesktopVoiceRecording();
  await session.done;
}
