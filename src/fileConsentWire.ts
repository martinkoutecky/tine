// The outside-file Ask on the wire (tine#985). No runtime imports: the backend decodes
// it, and the consent driver (which imports the prompt, which imports the
// binding, which imports the backend) must not sit in the backend's import graph.
import type { Commands } from "./interface/ipc.gen";

/** Why a `file:` call is made: the native side's own list (`outside_file::Purpose`). It answers
 * the first `link` call with an Ask when the target is not proven inside the graph. */
export type FilePurpose = NonNullable<Commands["open_graph_file"]["args"]["purpose"]>;
/** A note link's `file:` call: its purpose, the click's binding generation and,
 * on an agreed Quick Capture call, the native show its Ask named. */
export interface FileLinkCall { purpose: FilePurpose; bindingGeneration: number; show?: number }

/** The exact native token: `file-consent:` and serde_json's object with sorted
 * keys. The string pattern admits only valid JSON escapes, so parsing it
 * cannot throw. */
const WIRE = /^file-consent:\{"display":("(?:[^"\\\u0000-\u001f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*"),"lossy":(true|false),"show":(null|[0-9]{1,15})\}$/;

/** The native Ask: nothing was opened or read; `display` names the file.
 * `show` is the Quick Capture show native admitted the gesture in. */
export class FileConsentAsk extends Error {
  constructor(readonly display: string, readonly lossy: boolean, readonly show?: number) {
    super("file-consent");
  }
}

/** Decode the Ask wire token, or null for any other error. O(message length);
 * like `errorFamily`, only the exact token is recognized. */
export function fileConsentAsk(error: unknown): FileConsentAsk | null {
  const wire = WIRE.exec(error instanceof Error ? error.message : String(error));
  return wire
    ? new FileConsentAsk(JSON.parse(wire[1]) as string, wire[2] === "true", wire[3] === "null" ? undefined : Number(wire[3]))
    : null;
}
