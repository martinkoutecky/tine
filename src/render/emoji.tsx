// Windows/Apple use the same native emoji face as editable controls (#458).
// Other platforms retain bundled Twemoji SVGs: WebKitGTK can paint color fonts
// blank or crash. SVGs are copied to dist/twemoji at build (vite.config.ts).

import { For, type JSX } from "solid-js";
import emojiRegex from "emoji-regex";
import { usesNativeEmojiDisplay } from "../editableEmoji";

// Twemoji filename rule (its `grabTheRightIcon`): codepoints joined by '-', with
// the U+FE0F variation selector dropped UNLESS the sequence is a ZWJ (U+200D)
// sequence.
export function twemojiName(emoji: string): string {
  const hasZwj = emoji.indexOf("‍") >= 0;
  const cps: string[] = [];
  for (const ch of emoji) {
    const cp = ch.codePointAt(0)!;
    if (!hasZwj && cp === 0xfe0f) continue;
    cps.push(cp.toString(16));
  }
  return cps.join("-");
}

const RE = emojiRegex();
// Coarse "might contain an emoji" guard so plain Latin/Han prose skips the precise
// (slower) scan. No false negatives over the emoji ranges (a few CJK-punctuation
// false positives just cost an extra scan).
const HINT = /[‼-㊙️⃣]|[\u{1f000}-\u{1faff}]/u;

export type EmojiPart = { t: "text"; v: string } | { t: "emoji"; v: string };

/** Split a string into plain-text and emoji runs (pure; unit-testable). */
export function emojiSplit(text: string): EmojiPart[] {
  if (!text || !HINT.test(text)) return [{ t: "text", v: text }];
  const out: EmojiPart[] = [];
  RE.lastIndex = 0;
  let last = 0;
  let m: RegExpExecArray | null;
  while ((m = RE.exec(text))) {
    if (m.index > last) out.push({ t: "text", v: text.slice(last, m.index) });
    out.push({ t: "emoji", v: m[0] });
    last = m.index + m[0].length;
  }
  if (last < text.length) out.push({ t: "text", v: text.slice(last) });
  return out.length ? out : [{ t: "text", v: text }];
}

/** One emoji sequence as the installed platform policy draws it. */
function drawEmoji(emoji: string): HTMLElement {
  if (usesNativeEmojiDisplay()) {
    const span = document.createElement("span");
    span.className = "emoji-native";
    span.textContent = emoji;
    return span;
  }
  const img = document.createElement("img");
  img.className = "emoji";
  img.draggable = false;
  img.alt = emoji;
  img.src = `/twemoji/${twemojiName(emoji)}.svg`;
  img.addEventListener("error", () => {
    // No bundled SVG (a very new emoji) → fall back to the raw glyph.
    const span = document.createElement("span");
    span.textContent = emoji;
    img.replaceWith(span);
  });
  return img;
}

/** Where the emoji of a text are and how each is drawn, for an editor that draws over its buffer. */
export function emojiRuns(text: string): { from: number; to: number; emoji: string; draw(): HTMLElement }[] {
  let from = 0;
  return emojiSplit(text).flatMap(part => {
    const start = from, to = from += part.v.length;
    return part.t === "emoji" ? [{ from: start, to, emoji: part.v, draw: () => drawEmoji(part.v) }] : [];
  });
}

/** The text of a DOM selection with each drawn emoji as its characters: Selection.toString() leaves images out.
 *  Without one in the selection it is the browser's own answer. O(selection). */
export function selectionText(selection: Selection | null): string {
  if (!selection?.rangeCount) return "";
  const picked = selection.getRangeAt(0).cloneContents();
  if (!picked.querySelector("img.emoji")) return selection.toString();
  let text = "";
  const read = (node: Node) => {
    if (node.nodeType === Node.TEXT_NODE) { text += node.nodeValue; return; }
    const element = node as Element;
    if (element.matches?.("img.emoji")) { text += element.getAttribute("alt"); return; }
    if (element.matches?.("br, div, p, li, tr, pre, blockquote, h1, h2, h3, h4, h5, h6") && text && !text.endsWith("\n")) text += "\n";
    node.childNodes.forEach(read);
  };
  read(picked);
  return text;
}

/** Keep complete emoji sequences together, using the installed platform policy. */
export function EmojiText(props: { text: string }): JSX.Element {
  return <For each={emojiSplit(props.text)}>{(p) => p.t === "text" ? <>{p.v}</> : drawEmoji(p.v)}</For>;
}
