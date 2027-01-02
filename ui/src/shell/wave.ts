// The wave form of a whole recording: for each point across, the lowest and the highest sample there.

type Read = (samples: number, sampleAt: (i: number) => number, from: number, of: number) => void;

/** Fails if the file can't be read, or is too large to be read at once and is no plain WAV. */
export async function drawWave(address: string, canvas: HTMLCanvasElement, signal: AbortSignal): Promise<void> {
  const { width, height } = canvas;
  const pen = canvas.getContext("2d")!;
  pen.fillStyle = getComputedStyle(canvas).color;
  const low = new Float32Array(width);
  const high = new Float32Array(width);
  const reads: Read = (samples, sampleAt, from, of) => {
    for (let i = 0; i < samples; i++) {
      const [x, v] = [Math.floor(((from + i) * width) / of), sampleAt(i)];
      if (v < low[x]!) low[x] = v;
      if (v > high[x]!) high[x] = v;
    }
    const last = Math.min(width, Math.ceil(((from + samples) * width) / of));
    for (let x = Math.floor((from * width) / of); x < last; x++) {
      pen.fillRect(x, ((1 - high[x]!) * height) / 2, 1, Math.max(1, ((high[x]! - low[x]!) * height) / 2));
    }
  };
  if (!(await readWav(address, reads, signal))) await readAny(address, reads, signal);
}

/** Of any kind that the web view knows: read whole, as `tine-file:` gives it, and decoded at a rate at which an hour takes 43 MB. */
async function readAny(address: string, reads: Read, signal: AbortSignal): Promise<void> {
  const response = await fetch(address, { signal });
  if (!response.ok) throw new Error(String(response.status));
  const sound = await new OfflineAudioContext(1, 1, 3000).decodeAudioData(await response.arrayBuffer());
  signal.throwIfAborted();
  const samples = sound.getChannelData(0);
  reads(samples.length, (i) => samples[i]!, 0, samples.length);
}

/** One of plain samples, of 8 or 16 bits, is read piece by piece, however long it is; false: it is something else. */
async function readWav(address: string, reads: Read, signal: AbortSignal): Promise<boolean> {
  const part = async (from: number, length: number): Promise<DataView> => {
    const response = await fetch(address, { headers: { Range: `bytes=${from}-${from + length - 1}` }, signal });
    if (response.status !== 206) throw new Error("range");
    return new DataView(await response.arrayBuffer());
  };
  const header = await part(0, 65536);
  if (header.byteLength < 12 || header.getUint32(0) !== 0x52494646 || header.getUint32(8) !== 0x57415645) return false;
  let bytes = 0;
  for (let at = 12; at + 8 <= header.byteLength; ) {
    const tag = header.getUint32(at);
    const length = header.getUint32(at + 4, true);
    at += 8;
    if (tag === 0x666d7420 && at + 16 <= header.byteLength && header.getUint16(at, true) === 1) bytes = header.getUint16(at + 14, true) / 8;
    if (tag === 0x64617461 && (bytes === 1 || bytes === 2)) {
      for (let offset = 0; offset < length; ) {
        const data = await part(at + offset, Math.min(256 * 1024, length - offset));
        if (data.byteLength < bytes) break; // it ends before it says
        const sampleAt = bytes === 1 ? (i: number) => data.getUint8(i) / 128 - 1 : (i: number) => data.getInt16(2 * i, true) / 32768;
        reads(Math.floor(data.byteLength / bytes), sampleAt, offset / bytes, length / bytes);
        offset += data.byteLength;
      }
      return true;
    }
    at += length + (length % 2);
  }
  return false;
}
