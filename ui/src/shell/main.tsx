// What the window begins with: the core, the surface, the frame, and what is told. Its look is in `shell.tsx`. design/17-shell.md
import "./common.css"; // first: what a part says of itself comes after it
import { createEffect, createMemo, createRoot } from "solid-js";
import { render } from "solid-js/web";
import { connect, whenNotCopied, type PageId, type PageName } from "../channel";
import { type Aim, type Around, type Column, type Link, listensToHand, nameOf, pageName, type Point, start, takesKeys, titleAt, Window } from "../surface";
import { codeOf, type Language, say, speakIn } from "../speech";
import { isInTable } from "./answer-table";
import { tellFailures } from "./parts/press";
import { Selection } from "./bar";
import { offersBeside } from "./beside-title";
import { daysFrom, firstWeekday, openCalendar } from "./calendar";
import { Capture, CaptureBox } from "./capture";
import { Completing } from "./completing";
import type { CommandName } from "./commands";
import { Do, isText, undoesInField } from "./do";
import { watchTyping } from "./diagnostics";
import { Drafts } from "./drafts";
import { Frame } from "./frame";
import { isHelpOpen } from "./help";
import { howOf } from "./how";
import { type KeptActs, KeptTexts } from "./kept";
import { favouritesOf, withGone } from "./arranged";
import { pagesOf } from "./leading";
import { nothingOpensByADrop } from "./files";
import { asVideo } from "./players";
import { switchesOwn, wearsOwn } from "./own-styles";
import { middleButtonPastesOnlyInText } from "./middle";
import { markLinks } from "./missing";
import { isSame } from "./names";
import { reasonOf } from "./matters";
import { whoHears } from "./news";
import { Notices } from "./notices";
import { menuElsewhere } from "./menu-elsewhere";
import { clear, escape, handsOver, layers, losesPlace, pointOf } from "./parts";
import { openLarge } from "./pictures";
import { openPlaces } from "./places";
import { runPrintSheet } from "./print-sheet";
import { openPriority } from "./priority";
import { Quotes } from "./quotes";
import { askToOpenPdf } from "./outside";
import { hearOutsidePdf, initPdfHost, syncOverlays } from "./pdf-host";
import { pressCode } from "./code";
import { openWorked } from "./worked";
import { recentPages } from "./recent";
import { askAboutNames, writtenTitle } from "./renaming";
import { takeCaptureKey } from "./settings/capture-key";
import { takeTray } from "./settings/tray";
import { followsSettings, habitsOf, settingsOf } from "./settings/in-force";
import { Shell } from "./shell";
import { slots } from "./slots";
import { drawUpcoming } from "./today";
import { drawTree } from "./tree";
import { wayTo } from "./way";
import { hearShown } from "./went";
import { resizesByWheel } from "./larger";

const printParam = new URLSearchParams(location.search).get("print");
if (printParam !== null && /^\d+$/.test(printParam)) {
  await runPrintSheet(Number(printParam));
} else {
  await bootWindow();
}

async function bootWindow(): Promise<void> {
listensToHand();
/** The letters of the text are here before the first is drawn, or all would be laid out twice. What else there is comes when a text needs it. */
const letters = document.fonts.load(`1em ${getComputedStyle(document.documentElement).getPropertyValue("--text-font")}`, "a\u017e").catch(() => []);
const [core] = await Promise.all([connect(), start(), letters]);
daysFrom(core);
firstWeekday(core.opening.hello.settings.first_weekday);
const kept = new KeptTexts();
const notices = new Notices(core, kept);
/** A question is open, or something is said that doesn't go by itself: no window that has it is hidden, and one that gets it comes back. */
const mustBeSeen = createRoot(() => createMemo(() => layers().some((l) => l.kind === "dialog" && !l.givesWay) || notices.list.some((n) => !n.passes && !n.waits)));
const selection = new Selection();
const [settings, takeSettings] = settingsOf(core.opening.hello.settings);
const [device, takeDevice] = settingsOf(core.opening.device);
const activeLanguage = (): Language => codeOf(device.language === "AsTheSystem" ? core.opening.system_language : device.language);
speakIn(activeLanguage, () => device.language !== "AsTheSystem");
const { recent, favourites, leads } = createRoot(() => {
  const kept = favouritesOf(core, settings);
  const named = pagesOf(core, () => [...kept().rows.flatMap((row) => ("Page" in row.is ? [row.is.Page] : [])), ...(settings.home === null ? [] : [settings.home!])]);
  return { recent: recentPages(core), favourites: withGone(kept, named), leads: (name: PageName) => named(name)?.alias_of ?? name };
});
const habits = habitsOf(core, settings, device);

takeCaptureKey(core.opening.capture_key);
takeTray(core.opening.tray, notices);

const quotes = new Quotes(core);
const named = (page: PageId): Promise<PageName> => window.nameOf(page, window.signal);
const around: Around = {
  ...notices.hearings.around,
  ...whoHears(notices, () => ({ core, frame, window, all, box, kept, recent, takeDevice, takeSettings, mustBeSeen })),
  settled: (pages) => pages.forEach((page) => notices.away("TitleIsTaken", page)),
  waiting: (acts) => void notices.waiting(acts, named),
  waitsFor: (by, on, end) => notices.waitsFor(by, on, end),
  told: (told, refused, step) => {
    for (const t of told) {
      if (typeof t === "string") continue;
      if ("Captured" in t) box?.told(t.Captured);
      if ("FieldRenamed" in t) drafts.renamed(t.FieldRenamed);
      if ("StandsApart" in t && step !== null) void frame.goToBlockOf(t.StandsApart.page, t.StandsApart.block); // who has joined them sees what doesn't go together
    }
    if (refused.length) box?.isRefused();
    notices.told(box ? told.filter((t) => typeof t === "string" || !("Captured" in t)) : told, askAboutNames(frame, refused), step);
  },
  elsewhere: (pages, changed = []) => void notices.elsewhere(pages.filter((page) => !changed.some(([on, block]) => on === page && isInTable(page, block))), named),
  leaves: () => frame.flushArrangement(),
  asVideo: (text) => device.video_paste ? asVideo(text) : null,
  habits: habits.all,
  closes() {
    const left = handsOver();
    return drafts.closes(left && { row: left.words, field: left.label, text: left.words, why: say("field.hasGone") });
  },
  follow: (link: Link, by: MouseEvent) => void all.follow(link, howOf(by)),
  date: (column, aim, which, at) => void openCalendar(column, aim, which, at),
  worked: (column, aim) => void openWorked(column, aim),
  code: (column, aim, by) => pressCode(all, column, aim, by),
  priority: (column, aim, by) => void openPriority(column, aim, pointOf(by)),
  menu: (column, aim, at) => blockMenu(column, aim, at),
  referred: (column, of, id, at) => openPlaces(frame, column, of, id, at),
  menuOfReference: (column, reference, at) =>
    void quotes.isGone(reference.id).then((isGone) => all.menu(isGone ? "goneReference" : "reference", say("block.reference"), { column, reference }, pointOf(at))),
  menuOfPage: (name, by) => frame.menuOf({ Page: name }, by),
  menuOfPicture: (column, aim, at) => all.menu("picture", say("picture.menu"), { column, aim }, pointOf(at)),
  large: (column, aim) => void openLarge(column, aim, frame, all),
  menuInText: (column, at) => all.menu(column.selectedWords === null ? "text" : "words", say("text.menu"), { column }, pointOf(at)),
  pins: () => (frame.narrow() ? 3 : 10),
  open: (column, block, by) => frame.zoom(column, block, howOf(by)),
  way: (column, section, page, way) => wayTo(frame, all, column, section, page, way),
  offers: offersBeside(() => all),
  title: (_, section, page, end) => writtenTitle(frame, section, page, end),
  titled(column, names, zoomed) {
    hearShown(column, zoomed ? [...names, zoomed.page] : names);
    frame.titled(column, names, zoomed);
  },
  lost(column) {
    const block = frame.lost(column);
    if (block) notices.put("lostPlace", block);
  },
  given: (column) => frame.given(column),
  goesOn: (column) => frame.goesOn(column),
  queries: (column) => frame.queries(column),
  grids: (column) => frame.grids(column),
  begun: (column, begun) => completing.begun(column, begun),
  selected: (column, part) => selection.selected(column, part),
  menuKey: (name, time, column) => {
    const taken = (name === "escape" && escape(column)) || completing.key(name, time, column) || box?.key(name) === true || frame.entersGrid(name, column);
    all.keys().beforeText(name, column, taken !== false);
    return taken;
  },
  // where one writes, Tab never leaves the text, also when it means nothing: the next letters would be lost
  key: (name, column) => all.key(name, column) || (/^(shift\+)?tab$/.test(name) && !!column.cursorNow),
  drawSlot: (column) => slots(core, (under, box) => drawTree(frame, core, under, box), (_, box, by) => drawUpcoming(frame, core, box, frame.boxIn(column, by.place())), {
    quotes,
    act: (what, { page, block, print }) => void window.wish(what, { Words: { page, blocks: [{ block, print }] } }, null, null),
  }),
};
const completing = new Completing(core, recent.pages, device, (name, column, sign) => all.choose(name, { column }, sign));
const window = new Window(core, around);
const drafts: Drafts = new Drafts(core, (what) => window.wishToHear(what), {
  refused: (name, draft) => (draft ? notices.put("cellNotWritten", name, draft) : notices.away("cellNotWritten", name)),
  why: reasonOf,
  tell: (text) => notices.put("answer", text, "soon"),
  homeless: (words) => around.homeless(words),
  changed: () => frame.changed(),
  settled: () => window.isTakenIn(),
});
const [frame, hand] = Frame.begin(core, window, recent.pages, settings, device, favourites, leads, drafts);
const wrote = window.takesUp(hand.here().column);
drafts.comeBack(core.opening.arrangement?.drafts ?? []);
whenNotCopied(around.notCopied);
tellFailures((words) => notices.put("failed", words));
const all = new Do(frame, hand, core, kept, notices);
// before the layers hear keys, and by no way that a dialog, a menu or the box for captures closes: his own styles may have hidden whatever is open
globalThis.addEventListener("keydown", (e) => {
  if (all.keys().single(nameOf(e))?.name !== "ui/toggle-own-styles") return;
  e.preventDefault();
  e.stopImmediatePropagation();
  if (!e.repeat) switchesOwn(frame);
}, true);
const box = core.opening.is_box ? new Capture(core, frame, hand) : null;
if (box) all.ofBox = (name) => box.does(name);
watchTyping(core);
document.addEventListener("drawing-failed", (e) => notices.drawingFailed((e as CustomEvent<{ isRepaired: boolean } | null>).detail?.isRepaired ?? false));
notices.atTheStart(device.dress);

initPdfHost(frame, (key) => void all.key(key));
core.onPdf((msg) => {
  if ("AskFirstPdf" in msg) void askToOpenPdf(frame, msg.AskFirstPdf.address, msg.AskFirstPdf.shown, msg.AskFirstPdf.how);
  else if ("OpenPdf" in msg) frame.openPdf(msg.OpenPdf.file, msg.OpenPdf.page, msg.OpenPdf.how);
  else if ("OutsidePdf" in msg) hearOutsidePdf(msg.OutsidePdf.path, msg.OutsidePdf.address);
});

function blockMenu(column: Column, aim: Aim, at: Point): void {
  // what is opened from there is the block one sees: of an embed its source (chapter 04)
  const block = aim.on?.blocks.length === 1 ? column.stands.zoomed(column.inRow.seenIn({ section: aim.on.section, block: aim.on.blocks[0]! })) : null;
  all.menu("block", say("block.menu"), { column, aim, ...(block && { show: { Block: block } }) }, pointOf(at));
}

const keptActs: KeptActs = {
  putBack(texts) {
    for (const text of texts) {
      const to = { Page: text.name };
      const { show, column } = hand.here();
      if (!isSame(show, to) && (text.page === null || !column.shows(text.page))) frame.go(to);
      hand.here().column.wish({ OfCore: { PutBack: { text: text.id } } });
    }
  },
  forget: (text) => core.tell({ Forget: text.id }),
};

const graph = core.opening.folder.split(/[\\/]/).filter(Boolean).at(-1) ?? core.opening.folder;
render(() => box ? <CaptureBox of={box} frame={frame} do={all} graph={graph} kept={kept} keptActs={keptActs} notices={notices} completing={completing} /> : <Shell frame={frame} do={all} kept={kept} keptActs={keptActs} notices={notices} selection={selection} completing={completing} graph={graph} />, document.getElementById("window")!);
if (wrote) losesPlace(wrote.label, wrote.words); // he goes on there
else frame.focus(); // keys wait there for the first page

document.addEventListener("contextmenu", (e) => {
  const title = titleAt(e.target);
  if (title !== null) frame.menuOf({ Page: pageName(title) }, e);
  else if (!e.defaultPrevented) menuElsewhere(all, e);
});

// the menu bar of a Mac (`app/src/menu.rs`)
document.addEventListener("menu", (e) => all.fromMenuBar((e as CustomEvent<CommandName>).detail, layers().length > 0));

document.addEventListener("keydown", (e) => {
  if (e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
  if (layers().length) {
    if (undoesInField(e)) return e.preventDefault();
    const c = all.fromField(e);
    if (c?.name === "command-palette/toggle" && clear()) all.choose(c.name), e.preventDefault();
    else if (c?.name === "help/open") {
      e.preventDefault();
      if (!isHelpOpen()) {
        clear();
        all.choose(c.name);
      }
    } else if (c?.name.startsWith("ui/zoom-")) all.choose(c.name), e.preventDefault();
    return;
  }
  if ((!isText(e.target) && ((nameOf(e) === "escape" && escape()) || box?.key(nameOf(e)))) || all.keyElsewhere(e)) e.preventDefault();
});

wearsOwn(core.opening.styles, window, notices);
resizesByWheel(frame);
createRoot(() => createEffect(() => syncOverlays(frame.over(), layers())));
followsSettings(core, frame, habits.seen, activeLanguage);
core.onPrintOutcome((_, outcome) => notices.put("printed", outcome));
if (!box) createRoot(() => createEffect(() => mustBeSeen() && core.tell("MustBeSeen")));
middleButtonPastesOnlyInText();
markLinks(core);
nothingOpensByADrop();
if (!box) core.tell("KeptTexts");
takesKeys(() => !hand.here().column.isArriving);
}
