// The styles that the user has written for this graph, in `logseq/custom.css`, or for this device (chapter 17): as they stand there, over all of Tine's, whose
// sheets lie in a layer (`ui/one-layer.ts`). Its rules hold for the page itself, where names are set (`ui/public-names.ts`), and in the
// columns with the notes; nothing else of the window is changed by them but through the names. What they may fetch says the app's own rule (`app/tauri.conf.json`): nothing from the web.
import { fileUrl } from "../channel";
import type { OwnStyles } from "../channel";
import { say } from "../speech";
import type { Window } from "../surface";
import type { Frame } from "./frame";
import type { Notices } from "./notices";
import { marksSelection } from "./wears";

let own: OwnStyles | null = null;

/** In all windows, until Tine is started again. */
export function switchesOwn(frame: Frame): void {
  const are_off = !own?.are_off;
  const are_some = own !== null && (own.text !== null || own.of_device !== null);
  if (are_some) frame.core.tell({ OwnStyles: { are_off } });
  frame.tell(say(!are_some ? "styles.none" : are_off ? "styles.off" : "styles.on"), "withAPress");
}

/** What its rules may be for: the page itself, and the columns. It adds no weight, so among each other they count as he wrote them. */
const IN_THE_NOTES = ":where(html, body, .column, .column *)";

/** Each of these selectors, as the web view writes them, is to mean only such an element: that is said of its last one, before what is drawn with it (`::before`). */
function inTheNotes(selectors: string): string {
  let said = "", depth = 0, isQuoted = false, isSaid = false;
  for (let at = 0; at < selectors.length; at++) {
    let sign = selectors[at]!;
    if (sign === "\\") sign += selectors[++at] ?? "";
    else if (sign === '"') isQuoted = !isQuoted;
    else if (!isQuoted) {
      if (sign === "(" || sign === "[") depth++;
      if (sign === ")" || sign === "]") depth--;
      const isDrawn = sign === ":" && selectors[at + 1] === ":", isNext = sign === ",";
      if (!depth && !isSaid && (isDrawn || isNext)) said += IN_THE_NOTES;
      if (!depth && (isDrawn || isNext)) isSaid = isDrawn;
    }
    said += sign;
  }
  return isSaid ? said : said + IN_THE_NOTES;
}

const NO_FONTS: readonly string[] = ["", "inherit", "initial", "unset", "revert", "revert-layer"];
/** He names fonts for letters; emoji are drawn by Tine's pictures before them, as everywhere (`ui/public-names.ts`). */
function keepsEmoji(style: CSSStyleDeclaration): void {
  const fonts = style.fontFamily;
  if (!NO_FONTS.includes(fonts)) style.setProperty("font-family", `"Twemoji", ${fonts}`, style.getPropertyPriority("font-family"));
}

function staysInTheNotes(held: CSSStyleSheet | CSSGroupingRule | CSSStyleRule): void {
  for (let n = held.cssRules.length - 1; n >= 0; n--) {
    const rule = held.cssRules[n];
    if (rule instanceof CSSStyleRule) {
      rule.selectorText = inTheNotes(rule.selectorText);
      if (!rule.selectorText.includes(":where(html")) held.deleteRule(n); // it wasn't understood
    }
    if (rule instanceof CSSStyleRule) keepsEmoji(rule.style);
    if (rule instanceof CSSStyleRule || rule instanceof CSSGroupingRule) staysInTheNotes(rule);
  }
}

function sheetOf(text: string): CSSStyleSheet {
  const sheet = new CSSStyleSheet({ baseURL: fileUrl("") }); // from the graph's folder, as in a note (`../assets/…`, `assets/…`)
  sheet.replaceSync(text);
  staysInTheNotes(sheet);
  return sheet;
}

/** Who has none has no sheet either. */
let worn: readonly CSSStyleSheet[] = [];

export function wearsOwn(styles: OwnStyles, window: Window, notices: Notices, opensThem: () => void): void {
  own = styles;
  // the device's in a layer over Tine's own, so the graph's are stronger whatever they say
  const texts = styles.are_off ? [] : [styles.of_device === null ? null : `@layer of-device {${styles.of_device}\n}`, styles.text].filter((one) => one !== null);
  if (texts.length || worn.length) {
    const back = window.keepsInSight();
    const sheets = texts.map(sheetOf);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets.filter((one) => !worn.includes(one)), ...sheets];
    worn = sheets;
    marksSelection();
    back();
  }
  const { trouble } = styles;
  if (trouble === null) notices.away("styles");
  else notices.put("styles", trouble === "CutOff" ? say(styles.text === null ? "styles.cutOffAll" : "styles.cutOff") : say(styles.text === null ? "styles.unreadAll" : "styles.unread", { why: trouble === "NotUtf8" ? say("styles.notUtf8") : trouble.Unread }), { kind: "CannotRead" });
  if (styles.lies_typed) notices.put("styles-typed", say("styles.typed"), { button: { says: say("styles.write.look"), does: opensThem } });
  if (styles.are_new) notices.put("styles-new", say("styles.new"));
  if (styles.name_the_web) notices.put("styles-web", say("styles.web"));
}
