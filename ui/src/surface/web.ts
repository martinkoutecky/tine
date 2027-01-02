// What a web page has put on the clipboard, read without running or loading anything: a document made by DOMParser has no
// window. Of it only words and their form go on (chapter 02: nothing pasted ever runs).
import type { Web, WebForm } from "../channel";

const FORMS: { readonly [name: string]: WebForm } = {
  A: "Link", B: "Bold", BLOCKQUOTE: "Quote", BR: "Break", CODE: "Code", DD: "Paragraph", DEL: "Strike", DT: "Paragraph", EM: "Italic",
  H1: { Heading: 1 }, H2: { Heading: 2 }, H3: { Heading: 3 }, H4: { Heading: 4 }, H5: { Heading: 5 }, H6: { Heading: 6 },
  HR: "Paragraph", I: "Italic", IMG: "Picture", KBD: "Code", LI: "Point", MARK: "Highlight", MENU: "List", OL: "Numbered", P: "Paragraph",
  PRE: "CodeBlock", S: "Strike", SAMP: "Code", STRIKE: "Strike", STRONG: "Bold", TABLE: "Table", TD: "Cell", TH: "Cell", TR: "Row", UL: "List",
}; // prettier-ignore
const BLOCKS = new Set("ADDRESS ARTICLE ASIDE CAPTION DETAILS DIV DL FIELDSET FIGCAPTION FIGURE FOOTER FORM HEADER MAIN NAV SECTION SUMMARY TBODY TFOOT THEAD".split(" "));
const NO_WORDS = new Set("AUDIO BUTTON CANVAS EMBED HEAD IFRAME INPUT LINK META NOSCRIPT OBJECT SCRIPT SELECT STYLE SVG TEMPLATE TEXTAREA TITLE VIDEO".split(" "));
/** What lies deeper is only words. */
const DEEPEST = 200;
const LARGEST = 8_000_000;

/** null: another program's plain text says it better. */
export function webOf(html: string): Web[] | null {
  if (!html || html.length > LARGEST) return null;
  const { body } = new DOMParser().parseFromString(html, "text/html");
  // An editor of code or plain text: its lines are the form, and the colours are no words' form.
  const first = body.firstElementChild;
  if (first instanceof Object && (first as HTMLElement).style?.whiteSpace === "pre" && first.nodeName !== "PRE") return null;
  return insideOf(body, 0);
}

function insideOf(node: Node, depth: number): Web[] {
  if (depth > DEEPEST) return [{ Text: node.textContent ?? "" }];
  return [...node.childNodes].flatMap((child) => {
    if (child.nodeType === Node.TEXT_NODE) return [{ Text: child.nodeValue ?? "" }];
    return child.nodeType === Node.ELEMENT_NODE ? partOf(child as HTMLElement, depth + 1) : [];
  });
}

function partOf(element: HTMLElement, depth: number): Web[] {
  const name = element.nodeName.toUpperCase();
  const { style } = element;
  if (NO_WORDS.has(name) || element.hidden || style?.display === "none") return [];
  const form = name === "IMG" ? "Picture" : (FORMS[name] ?? (BLOCKS.has(name) ? "Paragraph" : null));
  const inside = name === "IMG" ? [{ Text: element.getAttribute("alt") ?? "" }] : insideOf(element, depth);
  const part = (form: WebForm, inside: Web[], about = ""): Web => ({ Part: { form, about, inside } });
  if (form !== null && form !== "Bold" && form !== "Italic") return [part(form, inside, aboutOf(element, form))];
  // Word processors say it by style, and some put all they copy into a <b> that isn't bold.
  const weight = style?.fontWeight ? (Number(style.fontWeight) || (style.fontWeight === "normal" ? 400 : 700)) : form === "Bold" ? 700 : 400;
  const isItalic = style?.fontStyle ? style.fontStyle !== "normal" : form === "Italic";
  const isBold = weight >= 600;
  if (!isBold && !isItalic) return inside;
  if (inside.some(isBlock)) return inside; // a sign ends in the block in which it begins
  const italic = isItalic ? [part("Italic", inside)] : inside;
  return isBold ? [part("Bold", italic)] : italic;
}

const WITHIN_WORDS = new Set<WebForm>(["Break", "Code", "Bold", "Italic", "Strike", "Highlight", "Link", "Picture"]);
const isBlock = (web: Web): boolean => "Part" in web && (!WITHIN_WORDS.has(web.Part.form) || web.Part.inside.some(isBlock));

function aboutOf(element: HTMLElement, form: WebForm): string {
  if (form === "Link") return element.getAttribute("href") ?? "";
  if (form === "Picture") return element.getAttribute("src") ?? "";
  if (form !== "CodeBlock") return "";
  const classes = `${element.className} ${element.querySelector("code")?.className ?? ""} ${element.parentElement?.className ?? ""}`;
  return /\b(?:language|lang|highlight-source)-([\w+#.-]+)/.exec(classes)?.[1] ?? "";
}
