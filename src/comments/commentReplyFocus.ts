import { graphScopedSignal } from "../binding";

// A request survives the editor closing and the wide column mounting. Consumers
// use their own realm's textarea and the originating surface when one is known.
const [replyFocusRequest, setReplyFocusRequest] = graphScopedSignal<{ id: string; surface: string | null; preventScroll?: boolean; reveal?: boolean; show?: boolean }>();
export { replyFocusRequest };
/** `reveal`: an explicit reply (Comment on a passage that has a thread) expands a folded
 *  thread to reach its reply box; review navigation focuses the folded card instead. */
export function focusCommentReply(id: string, surface: string | null, preventScroll = false, reveal = false): void { setReplyFocusRequest({ id, surface, preventScroll, reveal }); }
/** Open thread `id` where `surface` shows it (every surface: null) and leave the caret where it is; the popup of any other
 *  thread closes. The mounted views answer at once. */
export function showCommentThread(id: string, surface: string | null): void { setReplyFocusRequest({ id, surface, preventScroll: true, show: true }); setReplyFocusRequest(null); }
export function consumeReplyFocus(): void { setReplyFocusRequest(null); }
