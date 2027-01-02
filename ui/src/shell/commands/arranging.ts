import { isDark } from "../dark";
import { openBackups } from "../backups";
import { deletePage } from "../deleting";
import { diagnostics, recentErrors } from "../diagnostics";
import { copyExternalLink } from "../external-link";
import { isFavourite, toggleBlocks, toggleFavourite } from "../favourites";
import { isHome, toggleHome } from "../home";
import { openOlder } from "../older";
import { sendToPdf } from "../pdf-host";
import { chooseSplit } from "../choose-split";
import { switchesOwn } from "../own-styles";
import { writesStyles } from "../styles-editor";
import { openCommands } from "../palette";
import { renameLinked, renamePage } from "../renaming";
import { openSettings } from "../settings";
import { openTabs } from "../tabs";
import { chooseIcon } from "../page-icon";
import { said } from "../../surface";
import { say } from "../../speech";
import { copyText, type PageName } from "../../channel";
import { isMac } from "../keys";
import type { Command, Now, OnPage } from "./command";
import type { Do } from "../do";
import type { Frame } from "../frame";
import { isOnlyShown } from "../names";

/** On a Mac Cmd+Tab is the system's. */
const [NEXT, PREVIOUS]: readonly [readonly string[], readonly string[]] = isMac ? [["ctrl+tab", "mod+shift+]"], ["ctrl+shift+tab", "mod+shift+["]] : [["mod+tab"], ["mod+shift+tab"]];

/** What is written down must lead to the page tomorrow as well; if it can't, that is said. */
function hasOwnName(name: PageName, all: Do): boolean {
  if (!isOnlyShown(name)) return true;
  all.tell(say("page.sharesName"), "withAPress");
  return false;
}

const copies =
  (written: (name: string) => string): OnPage["page"] =>
  (_, name, all) =>
    !hasOwnName(name, all) ? undefined : copyText(written(said(name)));

const hasSeveral = (frame: Frame): Now => (frame.now.splits.length > 1 ? {} : null);
/** In a narrow window one split is seen, and nobody would see that there is another. */
const hasRoom = (frame: Frame): Now => (frame.narrow() ? { not: say("split.noRoom") } : {});
const hasOther = (frame: Frame): Now => hasSeveral(frame) ?? hasRoom(frame);

/** How the window is arranged. */
export const arranging: readonly Command[] = [
  { name: "command-palette/toggle", keys: ["mod+shift+p"], unlisted: true, run: (_, at, all) => openCommands(all, at) },
  { name: "page/copy-embed", keys: [], page: copies((name) => `{{embed [[${name}]]}}`) },
  { name: "page/copy-external-link", keys: [], page: (frame, name, all) => (hasOwnName(name, all) ? copyExternalLink(frame, { Page: name }) : false) },
  { name: "page/copy-link", keys: [], page: copies((name) => `[[${name}]]`) },
  { name: "page/delete", keys: [], page: deletePage },
  { name: "page/home", keys: [], unlisted: true, page: (frame, name, all) => isHome(frame, name) || hasOwnName(name, all) ? toggleHome(frame, name) : undefined, now: (frame, name) => (isHome(frame, name) ? { words: say("page.notHome") } : {}) },
  { name: "page/icon", keys: [], page: chooseIcon },
  { name: "page/older", keys: [], page: openOlder },
  { name: "page/open", keys: [], unlisted: true, now: (_, show) => (typeof show === "object" && "Block" in show ? { words: say("menu.zoom") } : {}), place: (frame, show) => frame.go(show) },
  { name: "page/open-behind", keys: [], unlisted: true, place: (frame, show) => frame.go(show, "tab") },
  { name: "page/open-beside", keys: [], unlisted: true, place: (frame, show) => frame.go(show, "split") },
  { name: "page/outside", keys: [], page: (frame, name) => frame.pageFile(name, false) },
  { name: "page/rename", keys: [], page: renamePage },
  { name: "page/show-file", keys: [], page: (frame, name) => frame.pageFile(name, true) },
  { name: "page/rename-linked", keys: [], run: renameLinked },
  { name: "page/trash", keys: [], run: (_, _at, all) => all.trash.open() },
  {
    name: "editor/toggle-favorite-block",
    keys: [],
    run(frame, { column }, _, aim = column.aims.now()) {
      if (!aim.whole || !column.aims.hasStill(aim)) return false;
      return toggleBlocks(frame, column, aim);
    },
  },
  { name: "command/toggle-favorite", keys: ["mod+shift+f"], page: (frame, name, all) => void ((isFavourite(frame, name) || hasOwnName(name, all)) && toggleFavourite(frame, name)), now: (frame, name) => ({ words: say(isFavourite(frame, name) ? "page.notFavourite" : "page.favourite") }) },
  { name: "sidebar/park-page", keys: [], place: (frame, show) => frame.go(show, "panel") },
  { name: "split/choose", keys: ["escape"], fixed: true, unlisted: true, run: (_, _at, all) => chooseSplit(all) },
  { name: "split/close", keys: [], tab: (frame, { split }) => frame.closeSplit(split), now: hasSeveral },
  { name: "split/down", keys: ["mod+shift+\\", "mod+shift+f6"], tab: (frame, { split }) => frame.divide(split, "down"), now: hasRoom },
  { name: "split/fill", keys: [], tab: (frame, { split }) => frame.fillWindow(split), now: (frame, { split }) => (hasSeveral(frame) && !frame.narrow() ? { on: frame.now.filled && frame.opensIn(split) } : null) },
  { name: "split/other", keys: ["f6"], run: (frame) => frame.otherSplit(), now: hasOther },
  { name: "split/previous", keys: ["shift+f6"], run: (frame) => frame.otherSplit(-1), now: hasOther },
  { name: "split/right", keys: ["mod+\\", "mod+f6"], tab: (frame, { split }) => frame.divide(split, "right"), now: hasRoom },
  { name: "tab/close", keys: ["mod+w"], tab: (frame, at) => frame.closeTab(at), parked: (frame, at) => frame.closeParked(at) },
  { name: "tab/close-others", keys: [], tab: (frame, at) => frame.closeOthers(at), now: (_, { split }) => (split.tabs.length > 1 ? {} : null) },
  { name: "tab/list", keys: ["mod+shift+a"], run: openTabs },
  { name: "tab/move-left", keys: ["mod+shift+pageup"], run: (frame) => frame.shiftTab(-1) },
  { name: "tab/move-right", keys: ["mod+shift+pagedown"], run: (frame) => frame.shiftTab(1) },
  { name: "tab/new", keys: ["mod+t"], tab: (frame, { split }) => frame.newTab(split) },
  { name: "tab/next", keys: ["mod+pagedown", ...NEXT], run: (frame) => frame.nextTab(1) },
  { name: "tab/out", keys: [], unlisted: true, tab: (frame, at) => frame.levelTab(at, -1), now: (frame, at) => (frame.canLevel(at, -1) ? {} : null) },
  { name: "tab/pin", keys: [], tab: (frame, at) => frame.pin(at), now: (_, { tab }) => ({ on: tab.pinned }) },
  { name: "tab/previous", keys: ["mod+pageup", ...PREVIOUS], run: (frame) => frame.nextTab(-1) },
  { name: "tab/reopen", keys: ["mod+shift+t"], run: (frame) => frame.reopenTab() },
  { name: "tab/to-1", keys: ["mod+1"], unlisted: true, run: (frame) => frame.nthTab(0) },
  { name: "tab/to-2", keys: ["mod+2"], unlisted: true, run: (frame) => frame.nthTab(1) },
  { name: "tab/to-3", keys: ["mod+3"], unlisted: true, run: (frame) => frame.nthTab(2) },
  { name: "tab/to-4", keys: ["mod+4"], unlisted: true, run: (frame) => frame.nthTab(3) },
  { name: "tab/to-5", keys: ["mod+5"], unlisted: true, run: (frame) => frame.nthTab(4) },
  { name: "tab/to-6", keys: ["mod+6"], unlisted: true, run: (frame) => frame.nthTab(5) },
  { name: "tab/to-7", keys: ["mod+7"], unlisted: true, run: (frame) => frame.nthTab(6) },
  { name: "tab/to-8", keys: ["mod+8"], unlisted: true, run: (frame) => frame.nthTab(7) },
  { name: "tab/to-last", keys: ["mod+9"], unlisted: true, run: (frame) => frame.nthTab(-1) },
  { name: "tab/to-next-split", keys: [], tab: (frame, at) => frame.carryTabOn(at), now: hasSeveral },
  { name: "tab/under", keys: [], unlisted: true, tab: (frame, at) => frame.levelTab(at, 1), now: (frame, at) => (frame.canLevel(at, 1) ? {} : null) },
  { name: "ui/toggle-document-mode", keys: ["t d"], run: (frame) => frame.setDevice({ DocumentMode: !frame.device.document_mode }) },
  { name: "ui/toggle-left-sidebar", keys: ["t l"], run: (frame) => frame.open("left", !frame.isOpen("left")) },
  { name: "ui/toggle-right-sidebar", keys: ["t r"], run: (frame) => frame.open("right", !frame.isOpen("right")) },
  { name: "ui/own-styles", keys: [], run: (frame) => writesStyles(frame.core) },
  { name: "ui/toggle-own-styles", keys: ["shift+f1"], fixed: true, run: switchesOwn }, // no graph can take the key away together with what it hides
  { name: "ui/toggle-theme", keys: ["t t"], run: (frame) => frame.setDevice({ Look: isDark(frame.device.dress.look) ? "Light" : "Dark" }) },
  { name: "ui/toggle-wide-mode", keys: ["t w"], run: (frame) => frame.setDevice({ Wide: !frame.device.dress.wide }) },
  { name: "ui/select-theme-color", keys: ["t i"], run: (_, __, all) => openSettings(all, "colours") },
  { name: "ui/accent-colors-picker", keys: ["c c"], run: (_, __, all) => openSettings(all, "accent") },
  { name: "ui/choose-font", keys: [], run: (_, __, all) => openSettings(all, "textFont") },
  { name: "ui/choose-style", keys: [], run: (_, __, all) => openSettings(all, "style") },
  { name: "ui/choose-width", keys: [], run: (_, __, all) => openSettings(all, "width") },
  { name: "graph/backups", keys: [], run: openBackups },
  { name: "ui/diagnostics", keys: [], run: (frame, _, all) => diagnostics(frame.core, all.notices) },
  { name: "ui/quick-capture", keys: ["mod+shift+n"], run: (frame) => frame.core.tell("OpenBox") },
  { name: "ui/recent-errors", keys: [], run: (_, __, all) => recentErrors(all.notices) },
  { name: "ui/language", keys: [], run: (_, __, all) => openSettings(all, "language") },
  { name: "ui/toggle-settings", keys: ["mod+,", "t s"], run: (_, __, all) => openSettings(all) },
  { name: "ui/zoom-in", keys: ["mod+=", "mod+shift+="], run: (frame, at) => (at.byKey && sendToPdf(at.column, "ZoomIn") ? true : frame.resize(1)) },
  { name: "ui/zoom-out", keys: ["mod+-"], run: (frame, at) => (at.byKey && sendToPdf(at.column, "ZoomOut") ? true : frame.resize(-1)) },
  { name: "ui/zoom-reset", keys: ["mod+0"], run: (frame, at) => (at.byKey && sendToPdf(at.column, "ZoomReset") ? true : frame.resize(0)) },
  { name: "window/new", keys: ["mod+n"], run: (frame, { show }) => frame.newWindow(show) },
  { name: "window/quit", keys: ["mod+q"], run: (frame) => frame.quit() },
];
