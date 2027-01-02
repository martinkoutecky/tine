import type { Day } from "../../channel";
import { openDayToGoTo } from "../calendar";
import { isoOf, plusDays, today } from "../days";
import type { Frame, Here } from "../frame";
import { homeOf } from "../home";
import { followHere } from "../links";
import { openSearch, pickPage } from "../search";
import { openSettings } from "../settings";
import { arrangeToday } from "../today";
import { view } from "../views";
import { forWords } from "../views/search";
import { pageName } from "../../surface";
import { isMac } from "../keys";
import type { Command } from "./command";

/** On a Mac these go from word to word, in every program. */
const [ALT_LEFT, ALT_RIGHT]: readonly [readonly string[], readonly string[]] = isMac ? [[], []] : [["alt+left"], ["alt+right"]];

/** A day is found by this name whatever the graph calls its days; no file comes of looking at it. */
const goToDay = (frame: Frame, day: Day): void => frame.go({ Page: pageName(isoOf(day)) });
/** The day one is on; on another page, today. */
const dayOf = ({ column }: Here): Day => column.dayHere() ?? today();

/** Where the window goes. */
export const going: readonly Command[] = [
  { name: "editor/follow-link", keys: ["mod+o"], run: (_, { column }, all) => followHere(all, column, "here") },
  { name: "editor/open-link-in-other-split", keys: [], run: (_, { column }, all) => followHere(all, column, "split") },
  { name: "editor/open-link-in-sidebar", keys: ["mod+shift+o"], run: (_, { column }, all) => followHere(all, column, "panel") },
  { name: "editor/open-link-in-tab", keys: [], run: (_, { column }, all) => followHere(all, column, "tab") },
  { name: "editor/zoom-in", keys: ["mod+."], run: (frame, at) => frame.zoomIn(at) },
  // where ">" needs AltGr, Shift and the key of "." make ":"
  { name: "editor/zoom-out", keys: ["mod+shift+.", "mod+shift+;"], run: (frame, at) => frame.zoomOut(at) },
  { name: "go/backward", keys: [...ALT_LEFT, "mod+["], tab: (frame, { split }) => frame.step(split, -1), parked: (frame, at) => frame.stepIn(at, -1) },
  { name: "go/forward", keys: [...ALT_RIGHT, "mod+]"], tab: (frame, { split }) => frame.step(split, 1), parked: (frame, at) => frame.stepIn(at, 1) },
  { name: "go/home", keys: ["g h"], run: (frame) => frame.go(homeOf(frame)) },
  { name: "go/journals", keys: ["g j"], run: (frame) => frame.go("Journal") },
  { name: "go/keyboard-shortcuts", keys: ["g s"], run: (_, __, all) => openSettings(all, "keys") },
  { name: "go/next-journal", keys: ["g n"], run: (frame, at) => goToDay(frame, plusDays(dayOf(at), 1)) },
  { name: "go/prev-journal", keys: ["g p"], run: (frame, at) => goToDay(frame, plusDays(dayOf(at), -1)) },
  { name: "go/tomorrow", keys: ["g t"], run: (frame) => goToDay(frame, plusDays(today(), 1)) },
  { name: "go/arrange-today", keys: [], run: arrangeToday },
  { name: "go/day", keys: [], run: (frame, { column }) => openDayToGoTo(column.dayHere(), (day) => goToDay(frame, day)) },
  { name: "go/all-pages", keys: ["g a"], run: (frame) => frame.go(view("all-pages")) },
  { name: "go/new-page", keys: [], run: (frame) => pickPage(frame, (name) => frame.go({ Page: name }), true) },
  { name: "go/kept-search", keys: [], run: (frame) => frame.go(view("search", { Search: forWords("") }), "front") },
  { name: "go/search-in-page", keys: ["mod+shift+k"], run: (_, at, all) => openSearch(all, at, "page") },
  { name: "go/search", keys: ["mod+k"], unlisted: true, run: (_, at, all) => openSearch(all, at) },
];
