// Hard limits for hostile PDFs, WebKit ImageDecoder shim, range transport, and typed failure reasons (design/24-pdf.md).
import * as pdfjs from "pdfjs-dist";

/** Each page has a box of its own in the page of the reader: so many are shown, and a line says so. */
export const MAX_PAGES = 10_000;
/** The longest edge of a page in CSS pixels, however large it is on paper. */
export const MAX_EDGE = 8_192;
/** A larger picture is drawn smaller (ui/large-pictures.ts). This is A4 at 600 dpi (35M px), in full 160 MB. */
export const MAX_IMAGE_SIZE = 40_000_000;
/** 16M pixels = 64 MB RGBA maximum backing canvas per page. */
export const MAX_CANVAS_PIXELS = 16_777_216;
export const MAX_CANVAS_DIM = 4_096;
export const CHUNK_SIZE = 65_536;
export const MAX_OUTLINE_DEPTH = 64;
export const MAX_OUTLINE_ITEMS = 10_000;
/** pdf.js counts places in a file in 32 bits. It is read in parts, so its size costs nothing. */
export const MAX_FILE_BYTES: number = 2 ** 31 - 1;
export const MIN_ZOOM = 0.25;
export const MAX_ZOOM = 5.0;

/** Closed set of PDF failure reasons; every member has a key `pdf.reason.<kind>` in `words/en/pdf.txt`. */
export type PdfReason =
  | "missing"
  | "outsideNotAllowed"
  | "attachmentsNotAllowed"
  | "locked"
  | "wrongPassword"
  | "damaged"
  | "empty"
  | "changed"
  | "unsupported"
  | "crashed"
  | "tooLarge";

/** Feature check for what pdf.js 6.5 needs, without sniffing user-agent versions. */
export function isEngineSupported(): boolean {
  return typeof Worker === "function" && typeof ReadableStream === "function" && typeof WebAssembly === "object";
}

/** WebKitGTK lacks `ImageDecoder`; shim JPEG decoding onto `createImageBitmap` (pdf-trial addition 1). */
export function installImageDecoderShim(): void {
  if ("ImageDecoder" in window || typeof createImageBitmap !== "function") return;
  class ImageDecoderShim {
    private blob: Blob | null;
    static async isTypeSupported(type: string): Promise<boolean> {
      return type === "image/jpeg";
    }
    constructor({ data, type }: { readonly data: BufferSource; readonly type: string }) {
      this.blob = new Blob([data], { type });
    }
    async decode(): Promise<{ readonly image: ImageBitmap }> {
      if (!this.blob) throw new Error("closed");
      return { image: await createImageBitmap(this.blob, { colorSpaceConversion: "none" }) };
    }
    close(): void {
      this.blob = null;
    }
  }
  Object.defineProperty(window, "ImageDecoder", { value: ImageDecoderShim, configurable: true, writable: true });
}

/** Error raised when a range request gets 404 because the underlying PDF changed or vanished on disk. */
export class FileChangedError extends Error {
  constructor() {
    super("changed");
  }
}

/**
 * Fetches 64 KB byte ranges from Tine's `tine-file://` door (pdf.js only uses range requests on http(s)).
 * Notifies `onChanged` when the versioned URL returns 404 so an open PDF fails cleanly instead of hanging.
 */
export class RangeParts extends pdfjs.PDFDataRangeTransport {
  private readonly url: string;
  private readonly controller = new AbortController();
  private readonly onChanged: () => void;
  private changed = false;

  constructor(length: number, initial: Uint8Array, url: string, onChanged: () => void) {
    super(length, initial);
    this.url = url;
    this.onChanged = onChanged;
  }

  override requestDataRange(begin: number, end: number): void {
    void this.fetchPart(begin, end);
  }

  private async fetchPart(begin: number, end: number): Promise<void> {
    if (this.controller.signal.aborted || this.changed) return;
    try {
      const res = await fetch(this.url, {
        headers: { Range: `bytes=${begin}-${Math.max(begin, end - 1)}` },
        signal: this.controller.signal,
      });
      if (res.status === 404) {
        if (!this.changed) {
          this.changed = true;
          this.onChanged();
        }
        return;
      }
      if (!res.ok) return;
      const buf = await res.arrayBuffer();
      if (!this.controller.signal.aborted) {
        this.onDataRange(begin, new Uint8Array(buf));
      }
    } catch {
      // Aborted on close/reload.
    }
  }

  override abort(): void {
    this.controller.abort();
  }
}

export interface InitialRange {
  readonly length: number;
  readonly bytes: Uint8Array;
}

/** Fetches the initial range of a PDF to learn its exact total size before starting pdf.js. */
export async function probeRange(url: string, signal: AbortSignal): Promise<{ readonly ok: InitialRange } | { readonly reason: PdfReason }> {
  let res: Response;
  try {
    res = await fetch(url, { headers: { Range: `bytes=0-${CHUNK_SIZE - 1}` }, signal });
  } catch {
    return { reason: "missing" };
  }
  if (res.status === 404) return { reason: "missing" };
  if (res.status === 416) return { reason: "damaged" };
  if (!res.ok) return { reason: "damaged" };
  const rangeHeader = res.headers.get("content-range");
  const bytes = new Uint8Array(await res.arrayBuffer());
  let length = bytes.byteLength;
  if (rangeHeader) {
    const slash = rangeHeader.lastIndexOf("/");
    if (slash >= 0) {
      const parsed = Number(rangeHeader.slice(slash + 1));
      if (Number.isFinite(parsed) && parsed >= 0) length = parsed;
    }
  }
  if (length === 0 || bytes.byteLength === 0) return { reason: "damaged" };
  if (length > MAX_FILE_BYTES) return { reason: "tooLarge" };
  return { ok: { length, bytes } };
}

interface CodedError extends Error {
  readonly code?: number;
}

/** Maps a pdf.js rejection into a closed `PdfReason` key. */
export function reasonOfError(err: Error | null): PdfReason {
  if (err instanceof FileChangedError) return "changed";
  if (err instanceof pdfjs.PasswordException) {
    const code = (err as CodedError).code;
    return code === pdfjs.PasswordResponses.INCORRECT_PASSWORD ? "wrongPassword" : "locked";
  }
  if (err instanceof pdfjs.InvalidPDFException) return "damaged";
  return "damaged";
}
