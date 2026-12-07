import { msg } from "../i18n";
import { createSignal } from "solid-js";
import { backend } from "../backend";
import { filePref, readFileString } from "../prefs";
import { loadPreference, seedPreference, writePreference } from "../preferenceWrites";

// "Your name" (margin dialogue, D-20261017-LD1): the name a comment or reply you
// write carries as `tine.author::`, so a graph shared through git shows who wrote
// what. A device preference in tine-settings.json (generic app_string backend),
// never in the graph. Unset: no `tine.author::` is written and your own comments
// render as "you", as before. A comment whose `tine.author::` equals the name is
// yours and renders as "you" too.

const SETTING = filePref("comment_author_name");
const MAX_LENGTH = 80;

const [nameSig, setNameSig] = createSignal(SETTING.defaultValue);
// False until the device settings have answered, so "no name yet" is not mistaken
// for "no name set" (commentNamePrompt.ts asks only once this is true).
const [loadedSig, setLoadedSig] = createSignal(false);

/** Reactive: whether the name has been read from the device settings. */
export const commentNameLoaded = loadedSig;

/** Reactive: the configured name, `""` when unset. */
export const commentAuthorName = nameSig;

/** A name as it is stored and written: one line, single spaces, trimmed, at most
 * 80 characters. Pure. */
export function normalizeAuthorName(value: string): string {
  return value.replace(/\s+/g, " ").trim().slice(0, MAX_LENGTH).trim();
}

/** True when `author` (a block's `tine.author::` value) is the configured name, compared
 * ignoring case. False when no name is set. Reactive. */
export function isOwnAuthor(author: string): boolean {
  const own = nameSig();
  return own !== "" && authorKey(author) === own.toLowerCase();
}

/** One person's one key: the name as `normalizeAuthorName` writes it, compared ignoring case. Two blocks are by
 * the same author, join a run and share a tint exactly when their keys are equal. Pure. */
export function authorKey(author: string): string {
  return normalizeAuthorName(author).toLowerCase();
}

/** How many author tints the stylesheet defines (`.author-tint-0` …, comments.css). */
export const AUTHOR_TINTS = 8;

/** The tint of a comment written by `author` (someone other than you): stable for
 * a name across sessions and devices, ignoring case and spacing, so each person in
 * a shared graph keeps one colour. Pure. */
export function authorTint(author: string): number {
  let h = 0;
  for (const ch of authorKey(author)) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  return h % AUTHOR_TINTS;
}

/** Apply now and persist; a failed save rolls back and toasts (writePreference). */
export function setCommentAuthorName(value: string): void {
  setLoadedSig(true);
  writePreference(nameSig, setNameSig, normalizeAuthorName(value), (next) => backend().setAppString(SETTING.key, next), msg("toast-save-comment-author-failed"));
}

/** Load the name at startup; a read failure toasts and leaves it unset. */
export function initCommentIdentity(): void {
  loadPreference(nameSig, (v) => { setNameSig(v); setLoadedSig(true); }, () => readFileString(backend(), SETTING), (v) => normalizeAuthorName(v), "comment author name");
}

/** Test seam: set the name without persisting. */
export function resetCommentAuthorNameForTests(value = "", loaded = true): void {
  setNameSig(value);
  setLoadedSig(loaded);
  seedPreference(nameSig);
}

