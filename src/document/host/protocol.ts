// Window facade over the page host's commands, and its page-mail event.
import type { Backend } from "../../backendInterface";
import type { DiskToken, OwedPage, PublishedNeed, PublishedWait } from "../../ipc.gen";
import type { PageDto } from "../../types";

/** The host's "this request carries no current version" (`binding.rs` `STALE`):
 * input sent on it is admitted as stale and becomes a conflict, never a write
 * over text it did not see. Host versions start at 1. */
export const STALE_VERSION = 0;

export type MailText =
  /** Exactly the state the window submitted, or a notice-only mail. `rev` (P1)
   * names the buffer's bytes after a took answer, so the window's baseline can
   * advance with the text the host took (S5). */
  | { kind: "unchanged"; rev?: string }
  | { kind: "no-file" }
  | { kind: "page"; dto: PageDto }
  | { kind: "unreadable"; message: string };

export interface MailPage {
  /** The host version of the buffer. */
  version: number;
  conflict: boolean;
  risk: boolean;
  /** The last observed disk state (an observation; the DTO's `rev` names the buffer). */
  disk?: DiskToken | null;
  text: MailText;
}

/** Why an admitted request did not take its input (`page_host/mod.rs` `Refusal`). */
export type AnswerRefusal = "not-held" | "read-failed" | "stale" | "draft-failed";

export interface MailAnswer {
  id: number;
  /** The page version the answer leaves. */
  version: number;
  /** The request's input became the buffer. */
  took: boolean;
  outcome: { kind: "applied" } | { kind: "refused"; reason: AnswerRefusal };
}

export interface MailNotice {
  failures: number;
  saveError: boolean;
  /** The latest failed save's platform step, a fixed backend literal (never
   * a path, I-5), and its OS error code, when known (GH #538, Q-P2b-3). */
  operation: string | null;
  osError: number | null;
  draftError: boolean;
  /** A rename or delete reported as unconfirmed did not happen (Q2). */
  dropped: boolean;
  conflictReported: boolean;
  custodyError: boolean;
  indexError: boolean;
  observeError: boolean;
  twin?: string | null;
}

export interface PageMail {
  session: number;
  key: string;
  /** None once the host released the page. */
  page: MailPage | null;
  answer: MailAnswer | null;
  notice: MailNotice;
}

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
}
