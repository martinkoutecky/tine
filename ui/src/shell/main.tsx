// What the window begins with: the core, the surface, the frame, and what is told. Its look is in `shell.tsx`. design/17-shell.md
import "./common.css"; // first: what a part says of itself comes after it
import { createEffect, createMemo, createRoot, on } from "solid-js";
import { render } from "solid-js/web";
import { type BlockId, connect, installedFonts, isPublished, whenNotCopied, type PageId, type PageName, type Waiting } from "../channel";
import { type Aim, type Around, type Column, type Link, listensToHand, nameOf, pageName, type Point, said, start, takesKeys, titleAt, whyReadOnly, Window } from "../surface";
import { codeOf, isMirrored, langTag, type Language, say, sayCount, sayList, speakIn } from "../speech";
import { isInTable } from "./answer-table";
import { askToRestore, hearBackups, hearShelves, hearWouldRestore } from "./backups";
import { tellFailures } from "./parts/press";
import { Selection } from "./bar";
import { offerToCarry } from "./carrying";
import { daysFrom, firstWeekday, openCalendar } from "./calendar";
import { Capture, CaptureBox } from "./capture";
import { Completing } from "./completing";
import { onNewDay } from "./days";
import type { CommandName } from "./commands";
import { Do, isText, undoesInField } from "./do";
import { watchTyping } from "./diagnostics";
import { Drafts } from "./drafts";
import { endingsDrawn } from "./endings";
import { Frame } from "./frame";
import { isHelpOpen } from "./help";
import { hearHistory } from "./history";
import { howOf } from "./how";
import { type KeptActs, KeptTexts } from "./kept";
import { favouritesOf, withGone } from "./arranged";
import { pagesOf } from "./leading";
import { nothingOpensByADrop } from "./files";
import { asVideo } from "./players";
import { switchesOwn, wearsOwn } from "./own-styles";
import { stylesAreOther, stylesHeld, stylesWent, writesStyles } from "./styles-editor";
import { middleButtonPastesOnlyInText } from "./middle";
import { markLinks } from "./missing";
import { isSame, nameOfBlock, some } from "./names";
import { Notices, reasonOf } from "./notices";
import { menuElsewhere } from "./menu-elsewhere";
import { clear, closeMenus, escape, handsOver, layers, onEscape, losesPlace, pointOf } from "./parts";
import { openLarge } from "./pictures";
import { openPlaces } from "./places";
import { runPrintSheet } from "./print-sheet";
import { takePlugins } from "./plugins";
import { openSettings } from "./settings";
import { openPriority } from "./priority";
import { Quotes } from "./quotes";
import { hearEmptied, hearOldText, hearOldTexts } from "./older";
import { askToOpen, askToOpenPdf, hasScheme } from "./outside";
import { hearOutsidePdf, initPdfHost, syncOverlays } from "./pdf-host";
import { takeOutside } from "./attachments";
import { drawingNotOpened } from "./drawings";
import { pressCode } from "./code";
import { openWorked } from "./worked";
import { recentPages } from "./recent";
import { askAboutNames, writtenTitle } from "./renaming";
import { takeCaptureKey } from "./settings/capture-key";
import { takeTray } from "./settings/tray";
import { settingsOf } from "./settings/in-force";
import { Shell } from "./shell";
import { slots } from "./slots";
import { drawUpcoming } from "./today";
import { drawTree } from "./tree";
import { wayTo } from "./way";
import { signsAtTitle } from "./favourites";
import { hearShown, hearWent, signsOf } from "./went";
import { resizer, resizesByWheel } from "./larger";
import { wears } from "./wears";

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
const notices = new Notices(kept, {
  notice: (kind) => core.measure(kind),
  callOff(wish) {
    core.tell({ CallOff: wish });
    frame.focus();
  },
  without: () => core.tell("Without"),
  undelete: (page) => core.tell({ Undelete: page }),
  restore: (backup) => askToRestore(frame, backup),
  leaveRestoreCut: () => core.tell("LeaveRestoreCut"),
  leaveFirstCopy: () => core.tell("LeaveFirstCopy"),
  showBackups: () => core.tell("ShowBackups"),
  takeBack: (step) => hand.here().column.wish({ OfCore: { Undo: { page: null, step } } }),
  whenLinksLead: (ids, does) =>
    core.ask({ Quotes: { ids: [...ids] } }, ids.length, (answer) => {
      if (answer && "Quotes" in answer.rows && answer.rows.Quotes.every((q) => q.of || !q.refers)) does();
    }),
  whenTemplate: (name, does) =>
    core.ask({ TemplateNamed: { name } }, 1, (answer) => {
      if (answer && "Blocks" in answer.rows && answer.rows.Blocks.length) does();
    }),
  insertTemplate: async (day, name) => window.accept({ InsertTemplate: { at: { Blocks: { page: await window.page(day, window.signal), blocks: [] } }, name } }),
  goTo: (page, block) => frame.goToBlock(page, block, "here"),
  goToPage: (page, block) => goToPage(page, block),
  titleBack: (page, title) => window.accept({ PutTitleBack: { page, title } }),
  // an ordinary renaming, which asks and takes the links along: they still have the old title
  mergeByTitle: (page, title, name) => window.accept({ RenamePage: { page, name, is_sure: false, into: [], takes_alias: false, had: title } }),
});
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
const endings = createRoot(() => endingsDrawn(core, () => device.short_names));

takeCaptureKey(core.opening.capture_key);
takeTray(core.opening.tray, notices);

const goToPage = async (page: PageId, block: BlockId): Promise<void> => frame.goToBlock(await window.nameOf(page, window.signal), block, "here");

const quotes = new Quotes(core);
const around: Around = {
  told: (told, refused, step) => {
    for (const t of told) {
      if (typeof t === "string") continue;
      if ("Captured" in t) box?.told(t.Captured);
      if ("FieldRenamed" in t) drafts.renamed(t.FieldRenamed);
      if ("StandsApart" in t && step !== null) void goToPage(t.StandsApart.page, t.StandsApart.block); // who has joined them sees what doesn't go together
    }
    told = told.filter((t) => typeof t === "string" || !("FieldRenamed" in t)); // the table shows it
    if (refused.length) box?.isRefused();
    notices.told(box ? told.filter((t) => typeof t === "string" || !("Captured" in t)) : told, askAboutNames(frame, refused), step);
  },
  stepsGone: (steps) => notices.stepsGone(steps),
  boxShown: () => box?.shown(),
  slip: (slip) => box?.hears(slip),
  captureKey: (now) => void takeCaptureKey(now),
  tray: (now) => takeTray(now, notices),
  hide: () => (mustBeSeen() ? notices.put("hide", say("tray.notHidden"), { passes: "withAPress" }) : core.tell("MayBeHidden")),
  settled: (pages) => pages.forEach((page) => notices.away(`title ${page}`)),
  elsewhere: (pages, changed = []) => void elsewhere(pages.filter((page) => !changed.some(([on, block]) => on === page && isInTable(page, block)))),
  unsaved: (pages) => notices.unsaved(pages),
  kept: (texts) => kept.take(texts),
  backups: hearBackups,
  history: (status) => hearHistory(all, status),
  shelves: hearShelves,
  wouldRestore: hearWouldRestore,
  restoreCut: (cut) => notices.restoreCut(cut),
  firstCopy: (stands) => notices.firstCopy(stands),
  oldTexts: hearOldTexts,
  oldText: hearOldText,
  emptied: (how) => hearEmptied(frame, how, (what) => notices.put("emptied", what)),
  went: (pages) => {
    hearWent(pages);
    window.offersAnew();
  },
  trash: (listed) => all.trash.listed(listed),
  fromTrash: (file) => all.trash.came(file),
  recent: recent.take,
  go: (to, block) => {
    closeMenus(); // of what was shown before
    notices.away("link");
    frame.go(to, "here", block === null ? null : { block, place: null });
  },
  ofLink: (says, link) => notices.put("link", says, link === null ? { passes: "withAPress" } : { button: { says: say("links.follow"), does: () => (notices.away("link"), core.tell({ OpenAddress: { address: link, is_sure: true, how: "Here", from_pdf: false } })) } }),
  workspaces: (all) => frame.takeWorkspaces(all),
  woken(one) {
    clear();
    recent.take(one.recent); // first: what is opened now is at home there
    frame.woken(one);
  },
  notWoken: () => notices.put("workspace", say("workspaces.notWoken"), { passes: "withAPress" }),
  pluginFailed: (name, failed) => {
    const [kind, why] = typeof failed === "string" ? [failed, ""] : "Fault" in failed ? (["Fault", failed.Fault] as const) : (["NotBegun", failed.NotBegun] as const);
    notices.put(`plugin ${name}`, say(`notice.plugin${kind}`, { name, why }));
  },
  plugins: takePlugins,
  stillUnsaved: ({ graph, pages }) => notices.put(`graph ${graph}`, say("graphs.stillUnsaved", { graph, pages: some(pages.map(pageName)) })),
  leaves: () => frame.flushArrangement(),
  asVideo: (text) => device.video_paste ? asVideo(text) : null,
  habits: () => ({
    closesPairs: device.closes_pairs,
    arrows: device.arrows,
    wrapsCode: device.wraps_code,
    showsPath: device.dress.thread === "Path",
    entersLines: device.document_mode && !settings.splits_in_document_mode,
    undoesHere: device.undoes_here,
    blankBehindLink: device.blank_behind_link,
    endings: endings(),
  }),
  device: (all) => {
    const isResized = all.size !== device.size;
    takeDevice(all);
    if (isResized) resized(all.size);
  },
  styles: (own) => {
    wearsOwn(own, window, notices, () => writesStyles(core));
    stylesAreOther(own);
  },
  stylesHeld,
  stylesWent,
  deviceNotSet: (why) => notices.put("device", say("notice.deviceNotSet", { why })),
  askFirst: (address) => void askToOpen(frame, address),
  noTheme: (why) => notices.put("theme", "NotOne" in why ? say("theme.notOne", { why: why.NotOne }) : "Newer" in why ? say("theme.newer", { why: why.Newer }) : say("theme.notAllowed", { why: why.NotAllowed })),
  notOpened: (address) => notices.put(`address ${address}`, say(hasScheme(address) ? "notice.notOpened" : "notice.notYetOpened"), { words: address }),
  drawingNotOpened: (file, kind, program) => drawingNotOpened(file, kind, program, notices, core),
  attachments: (outside) => takeOutside(outside, notices, core),
  waiting: (acts) => void waits(acts),
  settings: (all) => {
    firstWeekday(all.first_weekday);
    takeSettings(all);
    frame.sectionsOfToday();
  },
  silent: (is) => {
    if (is) {
      core.measure("InputMethod");
      // the app hears that press itself (app/src/hand.rs): it would wait behind the keys
      notices.put("silent", say("notice.silent"), { button: { says: say("notice.goOn"), does: () => notices.away("silent") } });
    } else notices.away("silent");
  },
  waitsFor: (by, on, end) => notices.waitsFor(by, on, end),
  homeless: (words) => notices.put(`homeless ${words}`, say("notice.homeless"), { words }),
  notAdded: (name, why) => notices.put(`file ${name}`, why ? say("notice.notAdded", { name, why }) : say("notice.notAddedAtAll", { name })),
  notCut: () => notices.put("notCopied", say("notice.notCut")),
  notPasted: (why) => notices.put("notPasted", typeof why === "string" ? say(`notice.notPasted.${why}`) : whyReadOnly(why.isReadOnly)),
  codeEnds: () => notices.put("codeEnds", say("notice.codeEnds")),
  notCopied: () => notices.put("notCopied", say("notice.notCopied")),
  gone: (text) => notices.stay(say("notice.gone"), text),
  closes() {
    const left = handsOver();
    return drafts.closes(left && { row: left.words, field: left.label, text: left.words, why: say("field.hasGone") });
  },
  cameBack: (isWhole) => notices.put("returned", say(isWhole ? "notice.cameBackWhole" : "notice.cameBack")),
  notSaved: (text) => notices.put("returned", say("notice.notSaved"), text ? { words: text } : {}),
  neverCame(files) {
    for (const { name, page } of files) notices.put(`never ${name} ${page}`, say(page ? "notice.neverCame" : "notice.neverCameAnywhere", { name, page: said(pageName(page)) }));
  },
  takesIn: (files) => notices.put("closing", files.length ? say("notice.closingFiles", { names: some(files.map(pageName)) }) : say("notice.closing")),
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
  fileStays(file, why) {
    const words = why === "Outside" ? say("picture.outside", { file }) : "NamedIn" in why ? say("picture.isUsed", { file, by: why.NamedIn }) : "Failed" in why ? say("picture.stays", { file, why: why.Failed }) : "BackAs" in why ? say("picture.backAs", { file, as: why.BackAs }) : say("picture.notBack", { file, why: why.NotBack });
    notices.put(`file ${file}`, words);
  },
  menuInText: (column, at) => all.menu(column.selectedWords === null ? "text" : "words", say("text.menu"), { column }, pointOf(at)),
  pins: () => (!device.pins_parents ? 0 : frame.narrow() ? 3 : 10),
  open: (column, block, by) => frame.zoom(column, block, howOf(by)),
  way: (column, section, page, way) => wayTo(frame, all, column, section, page, way),
  offers: (page) => [...(isPublished ? [] : signsAtTitle(page, all)), ...signsOf(page, all), offerToCarry(frame, page)].filter((one) => one !== null),
  title: (_, section, page, end) => writtenTitle(frame, section, page, end),
  openedAsBefore: (page) => notices.put("openedAsBefore", say("notice.openedAsBefore", { page: said(page) })),
  noFile: (page) => notices.put("noFile", say("notice.noFile", { page: said(page) }), { passes: "soon" }),
  titled(column, names, zoomed) {
    hearShown(column, zoomed ? [...names, zoomed.page] : names);
    frame.titled(column, names, zoomed);
  },
  lost(column) {
    const block = frame.lost(column);
    if (block) notices.put(`lost ${block.nth} ${block.page}`, say("notice.lost", { page: said(block.page) }), { words: nameOfBlock(block.words) });
  },
  renamed: (number, pages) => frame.renamed(number, pages),
  given: (column) => frame.given(column),
  goesOn: (column) => frame.goesOn(column),
  queries: (column) => frame.queries(column),
  grids: (column) => frame.grids(column),
  begun: (column, begun) => completing.begun(column, begun),
  selected: (column, part) => selection.selected(column, part),
  menuKey: (name, time, column) => {
    const taken = (name === "escape" ? escape(column) : completing.key(name, time, column)) || box?.key(name) === true || frame.entersGrid(name, column);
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
const resized = resizer(core, window);
const drafts: Drafts = new Drafts(core, (what) => window.wishToHear(what), {
  refused(name, draft) {
    if (!draft) return notices.away(`cell ${name}`);
    const { row, field, text, why } = draft;
    notices.put(`cell ${name}`, say("notice.cellNotWritten", { field, row: nameOfBlock(row), why }), { words: text, closed: () => drafts.forget(name), recent: why });
  },
  why: reasonOf,
  tell: (text) => notices.put("command", text, { passes: "soon" }),
  homeless: (words) => around.homeless(words),
  changed: () => frame.changed(),
  settled: () => window.isTakenIn(),
});
const [frame, hand] = Frame.begin(core, window, recent.pages, settings, device, favourites, leads, drafts);
const wrote = window.takesUp(hand.here().column);
drafts.comeBack(core.opening.arrangement?.drafts ?? []);
whenNotCopied(around.notCopied);
tellFailures((words) => notices.put("action", words));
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
if (core.opening.interrupted) notices.put("interrupted", say("trouble.interrupted"), {
  passes: "whenOld", // it is said once (chapter 18), and the report can be had later too
  button: { says: say("command.ui/diagnostics"), does: () => {
    notices.away("interrupted");
    all.choose("ui/diagnostics");
  } },
});
if (core.opening.log_redirected) notices.put("log", say("trouble.redirected"));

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

let heardOfWaiting = 0;
/** The file that is waited for may be of a page that this window doesn't know, as the core has found it. */
async function waits(acts: readonly Waiting[]): Promise<void> {
  const mine = ++heardOfWaiting;
  const newest = acts.at(-1);
  if (!newest || newest.stopped_by !== null || typeof newest.on === "string") return notices.waiting(acts);
  const stopped_by = await window.nameOf(newest.on.Page, window.signal);
  if (mine === heardOfWaiting) notices.waiting([...acts.slice(0, -1), { ...newest, stopped_by }]);
}

/** So many pages are named in one notice. */
const NAMED = 3;

async function elsewhere(pages: readonly PageId[]): Promise<void> {
  if (!pages.length) return;
  const names = await Promise.all(pages.slice(0, NAMED).map((page) => window.nameOf(page, window.signal)));
  const more = pages.length - names.length;
  notices.put("elsewhere", say("notice.elsewhere", { pages: sayList([...names.map(said), ...(more ? [sayCount("notice.morePages", more)] : [])]) }), { passes: "withAPress" });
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

wearsOwn(core.opening.styles, window, notices, () => writesStyles(core));
resizesByWheel(frame);
onEscape("completing", (column) => column !== undefined && completing.escape(column));
onEscape("beside", (column) => frame.closeOver(column));
// At the start `wears.js` has dressed the page before it was read, so who scrolls at once is held nowhere. But a page that is loaded anew in
// its window was dressed as at the window's beginning.
createRoot(() => createEffect(on(() => ({ ...device.dress }), (dress, before) => {
  const back = before && window.keepsInSight();
  wears(dress);
  back?.();
})));
void (async () => {
  const { text_font, title_font, code_font } = device.dress;
  const chosen = [text_font, title_font, code_font].filter((font) => font !== null);
  const there = chosen.length ? await installedFonts() : [];
  const missing = there.length ? [...new Set(chosen)].filter((font) => !there.some(([name]) => name === font)) : [];
  if (missing.length) notices.put("font", say("notice.fontMissing", { fonts: sayList(missing) }), { button: { says: say("command.ui/select-theme-color"), does: () => openSettings(all, "textFont") } });
})();
createRoot(() => createEffect(() => syncOverlays(frame.over(), layers())));
createRoot(() =>
  createEffect(() => {
    const lang = activeLanguage();
    document.documentElement.lang = langTag(lang);
    document.documentElement.dir = isMirrored() ? "rtl" : "ltr";
    document.documentElement.dataset.speech = lang;
    document.documentElement.classList.toggle("outline-right", device.outline_from_right ?? isMirrored());
  }),
);
createRoot(() =>
  createEffect(
    on(
      activeLanguage,
      () => {
        window.anew();
        window.offersAnew();
        frame.sectionsOfToday(); // their titles are words of the window
      },
      { defer: true },
    ),
  ),
);
createRoot(() => createEffect(() => void document.documentElement.classList.toggle("document-mode", device.document_mode)));
createRoot(() => createEffect(on([() => device.arrows, () => device.wraps_code, () => device.pins_parents, () => device.dress.thread, endings], () => window.anew(), { defer: true })));
createRoot(() => createEffect(on(() => device.offers_to_carry, () => window.offersAnew(), { defer: true })));
createRoot(() => createEffect(on(() => frame.favourites().rows, () => window.offersAnew(), { defer: true })));
onNewDay(() => window.offersAnew());
const unread = core.opening.device_unread;
if (unread !== null) notices.put("device", say("notice.deviceUnread", { file: unread }), { kind: "CannotRead" });
if (core.opening.are_workspaces_unread) notices.put("workspaces", say("workspaces.unread"), { kind: "CannotRead" });
core.onPrintOutcome((_, outcome) => {
  if (outcome === "Saved") notices.put("print", say("print.saved"), { passes: "soon" });
  else if (outcome === "Printed") notices.put("print", say("print.printed"), { passes: "soon" });
  else if (outcome === "NotThere") notices.put("print", say("print.notThere"));
  else if (typeof outcome === "object" && "Failed" in outcome) notices.put("print", say("print.failed", { why: outcome.Failed }));
});
/** A question is open, or something is said that doesn't go by itself: no window that has it is hidden, and one that gets it comes back. */
const mustBeSeen = createRoot(() => createMemo(() => layers().some((l) => l.kind === "dialog" && !l.givesWay) || notices.list.some((n) => !n.passes && !n.waits)));
if (!box) createRoot(() => createEffect(() => mustBeSeen() && core.tell("MustBeSeen")));
middleButtonPastesOnlyInText();
markLinks(core);
nothingOpensByADrop();
if (!box) core.tell("KeptTexts");
takesKeys(() => !hand.here().column.isArriving);
}
