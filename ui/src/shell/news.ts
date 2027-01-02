// Who hears what comes from the core and is not for the notes on the screen: a row for each, by its name there. What is new doesn't compile
// until somebody is named. A row does all that comes of it, in this order. What is only a notice has its row in `matters.ts`.
import type { Core, Device, PageName, Settings } from "../channel";
import type { HearsAround, Window } from "../surface";
import { takeOutside } from "./attachments";
import { hearBackups, hearShelves, hearWouldRestore } from "./backups";
import { firstWeekday } from "./calendar";
import type { Capture } from "./capture";
import type { Do } from "./do";
import type { Frame } from "./frame";
import { hearHistory } from "./history";
import type { KeptTexts } from "./kept";
import type { Notices } from "./notices";
import { hearEmptied, hearOldText, hearOldTexts } from "./older";
import { askToOpen } from "./outside";
import { wearsOwn } from "./own-styles";
import { clear, closeMenus } from "./parts";
import { takePlugins } from "./plugins";
import { takeCaptureKey } from "./settings/capture-key";
import { takeTray } from "./settings/tray";
import { stylesAreOther, stylesHeld, stylesWent } from "./styles-editor";
import { hearWent } from "./went";

/** All that a window has, once it stands. */
interface Parts {
  readonly core: Core;
  readonly frame: Frame;
  readonly window: Window;
  readonly all: Do;
  /** In the window for captures. */
  readonly box: Capture | null;
  readonly kept: KeptTexts;
  readonly recent: { readonly take: (pages: readonly PageName[]) => void };
  readonly takeDevice: (all: Device) => void;
  readonly takeSettings: (all: Settings) => void;
  /** Something in this window waits for him. */
  readonly mustBeSeen: () => boolean;
}

/** What is a notice has no second row here. */
interface Others {
  readonly hears: Omit<HearsAround["hears"], keyof Notices["hearings"]["hears"]>;
  readonly news: Omit<HearsAround["news"], keyof Notices["hearings"]["news"]>;
}
const others = (notices: Notices, its: () => Parts): Others => ({
  hears: {
    BoxShown: () => its().box?.shown(),
    CaptureKey: (now) => void takeCaptureKey(now),
    Tray: (now) => takeTray(now, notices),
    Hide: () => (its().mustBeSeen() ? notices.put("notHidden") : its().core.tell("MayBeHidden")),
    Git: (status) => hearHistory(its().all, status),
    Workspaces: (all) => its().frame.takeWorkspaces(all),
    Woken(one) {
      clear();
      its().recent.take(one.recent); // first: what is opened now is at home there
      its().frame.woken(one);
    },
    Recent: (pages) => its().recent.take(pages),
    WordsWent: hearWent,
    Device: (all) => its().takeDevice(all),
    OwnStyles(own) {
      wearsOwn(own, its().window, notices);
      stylesAreOther(own);
    },
    StylesHeld: stylesHeld,
    StylesWent: ([of, went]) => stylesWent(of, went),
    AskFirst: (address) => void askToOpen(its().frame, address),
    Attachments: (outside) => takeOutside(outside, notices),
    Plugins: takePlugins,
    Go([to, block]) {
      closeMenus(); // of what was shown before
      notices.away("OfLink");
      its().frame.go(to, "here", block === null ? null : { block, place: null });
    },
  },
  news: {
    Settings(all) {
      firstWeekday(all.first_weekday);
      its().takeSettings(all);
      its().frame.sectionsOfToday();
    },
    Renamed: ({ number, pages }) => its().frame.renamed(number, pages),
    StepsGone: (steps) => notices.stepsGone(steps),
    Unsaved: (pages) => notices.unsaved(pages),
    Kept: (texts) => its().kept.take(texts),
    Slip: (slip) => its().box?.hears(slip),
    Backups: hearBackups,
    Shelves: hearShelves,
    WouldRestore: hearWouldRestore,
    OldTexts: hearOldTexts,
    OldText: hearOldText,
    Emptied: (how) => hearEmptied(its().frame, how, (what) => notices.put("emptied", what)),
    Trash: (listed) => its().all.trash.listed(listed),
    FromTrash: (file) => its().all.trash.came(file),
  },
});

/** `its`: asked when something comes, as the window is made after this. */
export function whoHears(notices: Notices, its: () => Parts): HearsAround {
  const { hears, news } = others(notices, its);
  return { hears: { ...notices.hearings.hears, ...hears }, news: { ...notices.hearings.news, ...news } };
}
