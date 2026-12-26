// Window facade over the page host's commands, and its page-mail event.
import type { Backend } from "../../interface";
import type { OwedPage, PublishedNeed, PublishedWait, UnsavedPage } from "../../interface/ipc.gen";

/** The host's "this request carries no current version" (`binding.rs` `STALE`):
 * input sent on it brings the text it was typed on, or is refused; it never
 * writes over text it did not see. Host versions start at 1. */
export const STALE_VERSION = 0;

/** The commands the client issues (P1 supplies them as Tauri commands). Every
 * mutating command carries the session and a request id above the host's
 * admitted watermark; a resolved `PageRefusal` means "not admitted". A rejected
 * `page_*` promise also means not admitted (no slot, no host), or the host
 * panicked; a request id is never reused. */
export interface HostPort {
  windowReloaded: Backend["pageWindowReloaded"];
  open: Backend["pageOpen"];
  submit: Backend["pageSubmit"];
  move: Backend["pageMove"];
  discard: Backend["pageDiscard"];
  answerTaken: Backend["pageAnswerTaken"];
  close: Backend["pageClose"];
  // The publication queries are the session's (REVIEW-3b-P1 F1): a result never
  // vouches for another session's pages.
  /** Make these keys' saves due now (a scheduling hint; no answer). */
  saveNow: Backend["pageSaveNow"];
  /** Actual own-publication evidence once every entry is indexed at ≥ its version;
   * a clean read or released key may have no own-publication evidence. The
   * refused files on a terminal notice for needed keys; false, a refusal naming none,
   * once the session is not current, the host is down, or the call failed; null
   * when one bounded wait (≤ 5 s) passed first: the client asks again. */
  /** `departure`: the window is leaving this graph for another (tine#1041). The
   * host then sets aside each need whose page no window has worked on and whose exact
   * draft the next launch recovers; the revisions say nothing about those. */
  waitPublished(session: number, needs: readonly PublishedNeed[], departure: boolean): Promise<PublishedWait | null>;
  /** Publication debt; `paths` (graph-relative files) filters through the host's
   * page identity, null lists all. Bounded by held pages; no filesystem scan.
   * False when there is no answer (the session is not current, or the read
   * failed): the debt is unknown, and every barrier fails on it. */
  owed(session: number, paths: readonly string[] | null): Promise<OwedPage[] | false>;
  /** Pages the host holds whose text is not on disk yet; false when the session
   * is not current, timed out, or the call failed. */
  unsaved(session: number): Promise<UnsavedPage[] | false>;
}
