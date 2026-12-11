import { createMemo, Show } from "solid-js";
import { createFoldedOpenRoots } from "../commentIndex";
import { useSeenThread } from "../../seen/SeenHeader";
import { commentMarginHidden } from "../commentMarginPref";
import { t } from "../../i18n";

export function CommentBelowChip(props: { id: string; collapsed: boolean; expand: () => void }) {
  return <Show when={props.collapsed && !commentMarginHidden()}><FoldedCommentBelowChip {...props} /></Show>;
}

function FoldedCommentBelowChip(props: Parameters<typeof CommentBelowChip>[0]) {
  const roots = createFoldedOpenRoots(() => props.id);
  const count = createMemo(() => roots().length);
  const seenChanged = useSeenThread();
  const changed = createMemo(() => roots().filter(seenChanged).length);
  return <Show when={count() > 0}>
    <button type="button" class="comment-below-chip" classList={{ "comment-below-changed": changed() > 0 }}
      aria-label={changed() > 0 ? t("comment-below-changed-expand", { count: count(), changed: changed() }) : t("comment-below-expand", { count: count() })}
      onMouseDown={e => e.stopPropagation()} onClick={e => { e.stopPropagation(); props.expand(); }}>
      {changed() > 0 ? t("comment-below-changed", { count: count(), changed: changed() }) : t("comment-below", { count: count() })}</button>
  </Show>;
}
