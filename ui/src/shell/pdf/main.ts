// Entry point for the isolated PDF reader child webview (`ui/pdf.html`).
// Zero note-graph access: only receives `ToReader` messages and sends `FromReader` events.
import { connectReader, fileUrl, type Dress, type InLanguage, type PdfTone, type ReaderCommand, type ToReader } from "../../channel";
import { asciiDigits, codeOf, langTag, type Language, say, speakIn } from "../../speech";
import { isEngineSupported, type PdfReason } from "./limits";
import { parsePlace, PdfDocumentView } from "./viewer";
import { keepsSteps, undoes } from "../parts/undoing";
import "./pdf.css";
import { wears } from "../wears";

const IS_MAC = /Mac|iPhone|iPad/i.test(navigator.platform);
const TONES: readonly PdfTone[] = ["Light", "Warm", "Dark"];
const FOCUSABLE = "button:not(:disabled), input, a[href], [tabindex='0']";

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className?: string, text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

let language: Language = "en";
speakIn(() => language);
/** All that says something the whole time, to say it anew in another language. */
const says: (() => void)[] = [];
function worded(puts: () => void): void {
  says.push(puts);
  puts();
}

function btn(text: string | (() => string), label: () => string, onClick: () => void): HTMLButtonElement {
  const b = el("button");
  b.type = "button";
  worded(() => {
    b.textContent = typeof text === "string" ? text : text();
    b.setAttribute("aria-label", label());
  });
  b.addEventListener("click", onClick);
  return b;
}

const elsewhereBtn = (): HTMLButtonElement => {
  const b = el("button", undefined, say("pdf.elsewhere"));
  b.type = "button";
  b.addEventListener("click", () => send("OpenElsewhere"));
  return b;
};

const root = document.getElementById("pdf-root");
if (!root) throw new Error("missing #pdf-root");

let currentSearch = "";
let isOutside = false;
let currentTone: PdfTone = "Light";
let pagesInAll = 0;
/** It has so many, more than are shown; 0: it has not. */
let pagesOfFile = 0;

const outlineBtn = btn(() => say("pdf.outlineShort"), () => say("pdf.outlineShow"), () => setOutline(Boolean(outlinePane.hidden)));
outlineBtn.setAttribute("aria-pressed", "false");
const prevBtn = btn("‹", () => say("pdf.prevPage"), () => viewer.stepPage(-1));
const nextBtn = btn("›", () => say("pdf.nextPage"), () => viewer.stepPage(1));
const pageInput = el("input", "pdf-page-input");
pageInput.type = "text";
pageInput.inputMode = "numeric";
worded(() => pageInput.setAttribute("aria-label", say("pdf.page")));
pageInput.value = "1";
const pagesTotal = el("span", "pdf-muted");
worded(() => void (pagesTotal.textContent = say("pdf.ofPages", { n: pagesInAll })));
const zoomOutBtn = btn("−", () => say("pdf.zoomOut"), () => viewer.zoomStep(-1));
const zoomReadout = el("span", "pdf-zoom-readout", "100%");
zoomReadout.classList.add("pdf-muted");
const zoomInBtn = btn("+", () => say("pdf.zoomIn"), () => viewer.zoomStep(1));
const fitWidthBtn = btn(() => say("pdf.fitWidthShort"), () => say("pdf.fitWidth"), () => viewer.setScalePreset("page-width"));
const fitPageBtn = btn(() => say("pdf.fitPageShort"), () => say("pdf.fitPage"), () => viewer.setScalePreset("page-fit"));
const rotateBtn = btn("↻", () => say("pdf.rotate"), () => viewer.rotateClockwise());
const toneBtn = btn(() => say(`pdf.tone.${currentTone}`), () => say("pdf.tone"), () => send({ SetTone: TONES[(TONES.indexOf(currentTone) + 1) % TONES.length]! }));
const secondBtn = btn(() => say("pdf.secondViewShort"), () => say("pdf.secondView"), () => send("SecondView"));
const findBtn = btn(() => say("pdf.searchShort"), () => say("pdf.search"), openFindBar);

const toolbar = el("header", "pdf-toolbar");
toolbar.setAttribute("role", "toolbar");
worded(() => toolbar.setAttribute("aria-label", say("pdf.toolbar")));
toolbar.append(
  outlineBtn, el("span", "pdf-sep"),
  prevBtn, pageInput, pagesTotal, nextBtn, el("span", "pdf-sep"),
  zoomOutBtn, zoomReadout, zoomInBtn, fitWidthBtn, fitPageBtn, el("span", "pdf-sep"),
  rotateBtn, toneBtn, secondBtn, el("span", "pdf-spacer"), findBtn,
);

const findBar = el("div", "pdf-find-bar");
findBar.hidden = true;
const findInput = el("input");
findInput.type = "search";
worded(() => void (findInput.placeholder = say("pdf.searchPlaceholder")));
worded(() => findInput.setAttribute("aria-label", say("pdf.search")));
const findCount = el("span", "pdf-find-count");
findBar.append(
  findInput,
  findCount,
  btn("‹", () => say("pdf.searchPrev"), () => viewer.find(findInput.value, true, true)),
  btn("›", () => say("pdf.searchNext"), () => viewer.find(findInput.value, true, false)),
  btn("×", () => say("pdf.searchClose"), closeFindBar),
);

const banner = el("div", "pdf-banner");
banner.hidden = true;
const bannerText = el("span");
const bannerReload = btn(() => say("pdf.reload"), () => say("pdf.reload"), () => send("Reload"));
const bannerElsewhere = elsewhereBtn();
banner.append(bannerText, bannerReload, bannerElsewhere);

const outlinePane = el("aside", "pdf-outline");
worded(() => outlinePane.setAttribute("aria-label", say("pdf.outline")));
outlinePane.hidden = true;
const container = el("div", "pdf-container");
container.tabIndex = 0;
const viewerEl = el("div", "pdfViewer");
container.append(viewerEl);
const stateOverlay = el("div", "pdf-state");
stateOverlay.hidden = true;
const stage = el("div", "pdf-stage");
stage.append(container, stateOverlay);
const body = el("div", "pdf-body");
body.append(outlinePane, stage);
const contextMenu = el("div", "pdf-context-menu");
contextMenu.setAttribute("role", "menu");
contextMenu.hidden = true;
const copyMenuBtn = el("button");
worded(() => void (copyMenuBtn.textContent = say("pdf.copy")));
copyMenuBtn.type = "button";
copyMenuBtn.setAttribute("role", "menuitem");
copyMenuBtn.addEventListener("mousedown", (e) => e.preventDefault());
copyMenuBtn.addEventListener("click", () => {
  hideContextMenu();
  document.execCommand("copy");
});
contextMenu.append(copyMenuBtn);
root.append(toolbar, findBar, banner, body, contextMenu);

let menuScrollTop = 0;
let menuScrollLeft = 0;

function showPages(n: number): void {
  pagesInAll = n;
  pagesTotal.textContent = say("pdf.ofPages", { n });
}

function hideContextMenu(): void {
  contextMenu.hidden = true;
}

container.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  const selected = getSelection()?.toString() ?? "";
  if (!selected) {
    hideContextMenu();
    return;
  }
  menuScrollTop = container.scrollTop;
  menuScrollLeft = container.scrollLeft;
  contextMenu.hidden = false;
  const maxX = Math.max(4, window.innerWidth - contextMenu.offsetWidth - 4);
  const maxY = Math.max(4, window.innerHeight - contextMenu.offsetHeight - 4);
  contextMenu.style.left = `${Math.min(Math.max(4, e.clientX), maxX)}px`;
  contextMenu.style.top = `${Math.min(Math.max(4, e.clientY), maxY)}px`;
});
document.addEventListener("mousedown", (e) => {
  if (!contextMenu.hidden && (!(e.target instanceof Node) || !contextMenu.contains(e.target))) hideContextMenu();
});
container.addEventListener("scroll", () => {
  if (!contextMenu.hidden && (Math.abs(container.scrollTop - menuScrollTop) > 2 || Math.abs(container.scrollLeft - menuScrollLeft) > 2)) {
    hideContextMenu();
  }
}, { passive: true });

interface HowItLooks { readonly dress: Dress; readonly tone: PdfTone; readonly language: InLanguage; readonly size: number }
function dresses({ dress, tone, language: spoken, size }: HowItLooks): void {
  currentTone = tone;
  wears(dress);
  document.documentElement.dataset.tone = tone;
  document.documentElement.style.setProperty("--everything", `${size / 100}`); // the pages have their own
  language = codeOf(spoken);
  document.documentElement.lang = langTag(language);
  for (const puts of says) puts();
}

function showBanner(message: string, withReload: boolean): void {
  bannerText.textContent = message;
  bannerReload.hidden = !withReload;
  bannerElsewhere.hidden = true;
  banner.hidden = false;
}

function clearBanner(): void {
  if (pagesOfFile) {
    showBanner(say("pdf.morePages", { n: pagesOfFile, limit: pagesInAll }), false);
    bannerElsewhere.hidden = false;
  } else if (isOutside) showBanner(say("pdf.outsideNote"), false);
  else banner.hidden = true;
}

function showError(reason: PdfReason): void {
  stateOverlay.replaceChildren();
  const msg = el("p", undefined, say(`pdf.reason.${reason}`));
  msg.dataset.reason = reason;
  stateOverlay.append(msg);
  if (reason === "locked" || reason === "wrongPassword") {
    const form = el("form");
    const input = el("input");
    input.type = "password";
    input.placeholder = say("pdf.password");
    input.setAttribute("aria-label", say("pdf.password"));
    const submit = el("button", undefined, say("pdf.unlock"));
    submit.type = "submit";
    form.append(input, submit);
    form.addEventListener("submit", (e) => (e.preventDefault(), viewer.submitPassword(input.value)));
    stateOverlay.append(form);
    stateOverlay.hidden = false;
    // Never look focused with a blue ring and caret while the notes window owns keyboard focus.
    if (document.hasFocus()) input.focus();
    return;
  }
  if (reason === "changed" || reason === "missing") {
    stateOverlay.append(btn(() => say("pdf.reload"), () => say("pdf.reload"), () => send("Reload")));
  }
  if (reason === "damaged" || reason === "unsupported" || reason === "tooLarge") stateOverlay.append(elsewhereBtn());
  stateOverlay.hidden = false;
}

/** On the page itself, above what it does show; all other pages can be read. */
function showMissing(page: HTMLElement, what: "page" | "picture" | null): void {
  page.querySelector(":scope > .pdf-missing")?.remove();
  if (!what) return;
  const note = el("div", "pdf-missing");
  note.append(el("p", undefined, say(what === "page" ? "pdf.missingPage" : "pdf.missingPicture")), elsewhereBtn());
  page.append(note);
}

function setOutline(open: boolean): void {
  outlinePane.hidden = !open;
  outlineBtn.setAttribute("aria-pressed", String(open));
  viewer.setOutlineOpen(open);
  requestAnimationFrame(() => viewer.relayout());
}

function openFindBar(): void {
  findBar.hidden = false;
  findInput.focus();
  findInput.select();
}

function closeFindBar(): void {
  findBar.hidden = true;
  currentSearch = "";
  findInput.value = "";
  findCount.textContent = "";
  viewer.clearFind();
  container.focus();
}

/** With the keyboard: the cursor alone stays when that goes. */
const writesIn = (field: HTMLElement): boolean => document.activeElement === field && document.hasFocus();

const viewer = new PdfDocumentView(container, viewerEl, outlinePane, {
  onLoaded(pages, inAll) {
    pagesOfFile = inAll > pages ? inAll : 0;
    showPages(pages);
    stateOverlay.hidden = true;
    stateOverlay.replaceChildren();
    clearBanner();
  },
  onPage(page, total) {
    if (!writesIn(pageInput)) pageInput.value = String(page);
    showPages(total);
  },
  onScale(scale, preset) {
    zoomReadout.textContent = `${Math.round(scale * 100)}%`;
    fitWidthBtn.setAttribute("aria-pressed", String(preset === "page-width"));
    fitPageBtn.setAttribute("aria-pressed", String(preset === "page-fit"));
  },
  onFind(status) {
    if (status.state === "idle") findCount.textContent = "";
    else if (status.state === "pending") findCount.textContent = say("pdf.searchSeeking", { n: status.total });
    else if (status.state === "none") findCount.textContent = say("pdf.noMatches");
    else findCount.textContent = say("pdf.searchCount", { at: status.current, n: status.total });
  },
  onWays: (back, forward) => send({ Ways: { back, forward } }),
  onSharp: () => send("Sharp"),
  onPlace(kept, calm) {
    const safeCalm = calm && !getSelection()?.toString() && !writesIn(findInput) && !writesIn(pageInput);
    send({ Place: { kept, calm: safeCalm, search: findBar.hidden ? null : currentSearch || null } });
  },
  onExternal: (address) => send({ OpenExternal: { address } }),
  onMissing: showMissing,
  onPassword: showError,
  onError: showError,
  onChanged: () => showBanner(say("pdf.changedBanner"), true),
});

const syncPageInput = (): void => {
  pageInput.value = String(viewer.currentPage());
};
pageInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    const n = Number(asciiDigits(pageInput.value.trim()));
    container.focus();
    if (Number.isInteger(n) && n >= 1) viewer.jumpTo(n);
    syncPageInput();
  } else if (e.key === "Escape") {
    e.preventDefault();
    container.focus();
    syncPageInput();
  }
});
pageInput.addEventListener("blur", syncPageInput);

let findTimer = 0;
findInput.addEventListener("input", () => {
  currentSearch = findInput.value;
  clearTimeout(findTimer);
  findTimer = window.setTimeout(() => viewer.find(currentSearch, false, false), 120);
});
findInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    clearTimeout(findTimer);
    viewer.find(findInput.value, true, e.shiftKey);
  } else if (e.key === "Escape") {
    e.preventDefault();
    closeFindBar();
  }
});

function runCommand(command: ReaderCommand): void {
  if (command === "ZoomIn") viewer.zoomStep(1);
  else if (command === "ZoomOut") viewer.zoomStep(-1);
  else if (command === "ZoomReset") viewer.setNumericScale(1);
  else if (command === "FitWidth") viewer.setScalePreset("page-width");
  else if (command === "FitPage") viewer.setScalePreset("page-fit");
  else if (command === "ToggleOutline") setOutline(Boolean(outlinePane.hidden));
  else if (command === "Rotate") viewer.rotateClockwise();
  else if (command === "Back" || command === "Forward") viewer.stepWay(command);
  else if (command === "Find") openFindBar();
  else if (command === "FindNext" && !findBar.hidden && findInput.value) viewer.find(findInput.value, true, false);
  else if (command === "FindPrev" && !findBar.hidden && findInput.value) viewer.find(findInput.value, true, true);
}

// what the input method has is for no field and no command here
window.addEventListener("keydown", (e) => (e.isComposing || e.keyCode === 229) && e.stopPropagation(), true);

keepsSteps();

// Every command of the window's goes there (`is_of_reader` in app/src/hand.rs) and comes back as a `ReaderCommand`, so there is one table
// of keys, with those the user chose. Here is only what a page has by itself.
document.addEventListener("keydown", (e) => {
  const mod = IS_MAC ? e.metaKey : e.ctrlKey;
  if (mod && !e.altKey && !e.shiftKey && (e.key === "Home" || e.key === "End") && !(document.activeElement instanceof HTMLInputElement)) {
    e.preventDefault();
    container.scrollTo({ top: e.key === "Home" ? 0 : container.scrollHeight });
  }
  // In a PDF is nothing to undo, so it is for the notes, as in Logseq. A field undoes its own.
  const letter = /^[a-z]$/i.test(e.key) ? e.key : e.code.slice(3); // by its place, where the key bears no Latin letter
  const isY = /^y$/i.test(letter);
  if (mod && !e.altKey && (/^z$/i.test(letter) || (isY && !e.shiftKey))) {
    const again = isY || e.shiftKey;
    e.preventDefault();
    if (!undoes(document.activeElement, again ? "redo" : "undo")) send({ Undo: { again } });
  }
  if (!mod && !e.altKey) {
    if (e.key === "Escape" && !contextMenu.hidden) return e.preventDefault(), hideContextMenu();
    if (e.key === "Escape" && !findBar.hidden) return e.preventDefault(), closeFindBar();
    if (e.key === "Tab" || (e.key === "Unidentified" && e.code === "Tab")) {
      const visible = [...document.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((node) => node.offsetParent !== null);
      if (visible.length) {
        const at = visible.indexOf(document.activeElement as HTMLElement);
        if (!e.shiftKey && at === visible.length - 1) return e.preventDefault(), send({ Leave: { backward: false } });
        if (e.shiftKey && at <= 0) return e.preventDefault(), send({ Leave: { backward: true } });
      }
    }
  }
});

window.addEventListener("resize", () => {
  hideContextMenu();
  viewer.relayout();
});
// The field he is in keeps the cursor when the keyboard goes, as a command goes over the window and WebKit tells late of both ways; it
// only doesn't look so (pdf.css).
const hasKeyboard = (has: boolean) => (): void => void document.documentElement.classList.toggle("elsewhere", !has);
window.addEventListener("focus", hasKeyboard(true));
window.addEventListener("focus", () => send("Focused"));
window.addEventListener("blur", hasKeyboard(false));
window.addEventListener("blur", hideContextMenu);
hasKeyboard(document.hasFocus())();

function handleMessage(msg: ToReader): void {
  if (msg === "Focus") {
    const pw = !stateOverlay.hidden ? stateOverlay.querySelector<HTMLInputElement>("input[type='password']") : null;
    if (pw) pw.focus();
    else if (document.activeElement instanceof HTMLInputElement) return; // he is in a field
    else container.focus();
    return;
  }
  if ("Dress" in msg) return dresses(msg.Dress);
  if ("Jump" in msg) return viewer.follow(() => viewer.jumpTo(msg.Jump.page));
  if ("Command" in msg) return runCommand(msg.Command), send("Did");
  const { address, name, outside, kept, page, search } = msg.Load;
  document.title = name;
  dresses(msg.Load);
  isOutside = outside;
  pagesOfFile = 0;
  const parsed = parsePlace(kept);
  outlinePane.hidden = !parsed.outline;
  outlineBtn.setAttribute("aria-pressed", String(parsed.outline));
  findBar.hidden = !search;
  findInput.value = currentSearch = search ?? "";
  findCount.textContent = "";
  if (!isEngineSupported()) return showError("unsupported");
  stateOverlay.hidden = true;
  stateOverlay.replaceChildren();
  clearBanner();
  void viewer.load(fileUrl(address), kept, page, search);
}

const send = connectReader(handleMessage);
if (document.hasFocus()) send("Focused");
