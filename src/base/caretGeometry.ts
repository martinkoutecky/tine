import { bodyOf, createRangeIn } from "../windowRealm";

const COPY_PROPS = [
  "boxSizing",
  "width",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "fontFamily",
  "fontSize",
  "fontWeight",
  "fontStyle",
  "fontVariant",
  "letterSpacing",
  "lineHeight",
  "textTransform",
  "textIndent",
  "wordSpacing",
  "tabSize",
  "direction",
  "textAlign",
  "whiteSpace",
  "wordBreak",
  "overflowWrap",
  "fontKerning",
  "fontFeatureSettings",
  "fontVariationSettings",
] as const;

function camelToKebab(s: string): string {
  return s.replace(/[A-Z]/g, (m) => "-" + m.toLowerCase());
}

export function buildMirror(ta: HTMLTextAreaElement): HTMLDivElement {
  const div = document.createElement("div");
  const cs = getComputedStyle(ta);
  for (const p of COPY_PROPS) (div.style as unknown as Record<string, string>)[p] = cs.getPropertyValue(camelToKebab(p));
  div.style.position = "absolute";
  div.style.top = "0";
  div.style.left = "-9999px";
  div.style.visibility = "hidden";
  if (ta.wrap === "off") {
    div.style.whiteSpace = "pre";
    div.style.overflowWrap = "normal";
  }
  return div;
}

/** Return one content-coordinate point for each UTF-16 caret offset, including
 *  end-of-text, using the textarea's value, computed styles and browser layout.
 *  The drag caller maps its pointer to these points after swapping in the editor.
 *  Cost O(value length) Range measurements in one shared style mirror; returns
 *  null when layout or a required caret rectangle is unavailable. */
export function textareaCaretPoints(ta: HTMLTextAreaElement): Array<{ x: number; y: number }> | null {
  if (typeof document === "undefined") return null;
  const div = buildMirror(ta);
  // Keep shaping and word-break opportunities identical to the textarea.
  // A zero-width marker between every character permits wrapping inside words
  // and progressively displaces the drag endpoint on subsequent visual rows.
  const text = document.createTextNode(ta.value + "\u200b");
  div.appendChild(text);
  bodyOf(ta).appendChild(div); // measure in the textarea's own window (P1)
  try {
    const points: Array<{ x: number; y: number }> = [];
    if (!div.offsetHeight) return null;
    const origin = div.getBoundingClientRect();
    const range = createRangeIn(ta);
    for (let offset = 0; offset <= ta.value.length; offset++) {
      range.setStart(text, offset);
      range.collapse(true);
      const rects = range.getClientRects();
      const rect = rects[rects.length - 1];
      if (!rect) return null;
      points.push({ x: rect.left - origin.left, y: rect.top - origin.top });
    }
    return points;
  } finally {
    div.remove();
  }
}
