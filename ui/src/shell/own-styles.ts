// The styles that the user has written for this graph, in `logseq/custom.css` (chapter 17): as they stand there, over all of Tine's, whose
// sheets lie in a layer (`ui/one-layer.ts`). What they may fetch says the app's own rule (`app/tauri.conf.json`): nothing from the web.
import { fileUrl } from "../channel";
import type { OwnStyles } from "../channel";
import { say } from "../speech";
import type { Window } from "../surface";
import type { Frame } from "./frame";
import type { Notices } from "./notices";

let own: OwnStyles | null = null;

/** In all windows, until Tine is started again. */
export function switchesOwn(frame: Frame): void {
  const are_off = !own?.are_off;
  if (own?.text != null) frame.core.tell({ OwnStyles: { are_off } });
  frame.tell(say(own?.text == null ? "styles.none" : are_off ? "styles.off" : "styles.on"), "withAPress");
}

/** Who has none has no sheet either. */
let worn: CSSStyleSheet | null = null;

export function wearsOwn(styles: OwnStyles, window: Window, notices: Notices): void {
  own = styles;
  const text = styles.are_off ? null : styles.text;
  if (text !== null || worn) {
    const back = window.keepsInSight();
    const sheet = text === null ? null : new CSSStyleSheet({ baseURL: fileUrl("") }); // from the graph's folder, as in a note (`../assets/…`, `assets/…`)
    sheet?.replaceSync(text!);
    document.adoptedStyleSheets = [...document.adoptedStyleSheets.filter((one) => one !== worn), ...(sheet ? [sheet] : [])];
    worn = sheet;
    back();
  }
  const { trouble } = styles;
  if (trouble === null) notices.away("styles");
  else notices.put("styles", trouble === "CutOff" ? say(styles.text === null ? "styles.cutOffAll" : "styles.cutOff") : say(styles.text === null ? "styles.unreadAll" : "styles.unread", { why: trouble.Unread }), { kind: "CannotRead" });
  if (styles.are_new) notices.put("styles-new", say("styles.new"));
  if (styles.name_the_web) notices.put("styles-web", say("styles.web"));
}
