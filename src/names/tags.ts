import { tag_member_key, tag_members } from "../render/wasm/lsdoc_wasm.js";
import { visibleTagsOf } from "../render/parse";
import type { Block } from "../render/ast";

type VisibleTag = ReturnType<typeof visibleTagsOf>[number];

export interface TagMembers {
  readonly list: readonly string[];
  has(tag: string): boolean;
}

const foldTrimmed = (trimmed: string): string => (trimmed ? tag_member_key(trimmed) : "");

/** Fold a JS-trimmed tag spelling for facet/sheet membership via `tine_text::tags::fold`.
 *  Distinct from page identity: lowercase only, no NFC normalization or slash stripping. */
export function tagMemberKey(tag: string): string {
  return foldTrimmed(tag.trim());
}

/** Deduplicate parsed visible tag candidates in one batch, preserving JS trim and first spelling. */
export function tagsFromVisible(visible: readonly VisibleTag[]): string[] {
  if (visible.length === 0) return [];
  return tag_members(visible.map(([name]) => name.trim()));
}

/** Ordered unique visible tag members for parsed AST blocks (`names.tags`). */
export function tags(blocks: Block[]): TagMembers {
  const list = tagsFromVisible(visibleTagsOf(blocks));
  let folded: Set<string> | null = null;
  return {
    list,
    has(tag: string): boolean {
      if (list.length === 0) return false;
      if (!folded) folded = new Set(list.map((t) => foldTrimmed(t.trim())));
      return folded.has(foldTrimmed(tag.trim()));
    },
  };
}

/** Whether a tag member list contains `tag` under `tine_text::tags::fold` (JS-trimmed). */
export function hasTagMember(list: readonly string[], tag: string): boolean {
  if (list.length === 0) return false;
  const key = tagMemberKey(tag);
  return list.some((t) => foldTrimmed(t.trim()) === key);
}
