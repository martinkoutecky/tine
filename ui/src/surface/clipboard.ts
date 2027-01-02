// The system's clipboard: a text, and beside it, for Tine alone, which blocks it was made of (C11).
//
// In WebKitGTK a page may write to it only while a key or a button is being answered, and never read it: it is asked what to
// copy, and given what is pasted. A type of our own comes through, to other windows as well.
//
// It never shows a page the files or the picture there, and then hides the words beside them too: so the system is asked.
import type { BlockId, Clip, Core, Incoming, Lacks, PageId, PasteAs, Web } from "../channel";
import { webOf } from "./web";

const BLOCKS = "application/x-tine-blocks";

/** What is copied, or was. */
export interface Paper {
  readonly text: string;
  /** null: words, or another program has written it. */
  readonly clip: Clip | null;
  /** The same for programs that take HTML. */
  readonly html?: string;
  /** The same as a web page said it. */
  readonly web?: Web[] | null;
  /** Why there is nothing. */
  readonly lacks?: Lacks;
  /** Files, or a picture without words. */
  readonly files?: readonly Incoming[];
}

export interface Pasted {
  readonly paper: Paper | Promise<Paper>;
  readonly byMiddleButton: boolean;
}

export class Clipboard {
  private readonly core: Core;
  /** What this window put there last beside a text. */
  private mine = "";
  private next: Paper | null = null;
  private byMiddleButton = false;
  /** Who has asked for a paste gets it, wherever the browser lets it happen. */
  private asked: { readonly how: PasteAs; readonly come: (paper: Paper | Promise<Paper>) => void } | null = null;
  /** What the app was asked for, in order: it tells the page behind each that it was done, whatever came of it. */
  private readonly asks: (() => void)[] = [];

  constructor(core: Core) {
    this.core = core;
    document.addEventListener("beforecopy", (e) => void (this.next && e.preventDefault())); // else there is nothing to copy without a selection
    document.addEventListener(
      "copy",
      (e) => {
        if (!this.next) return;
        this.fill(e, this.next);
        e.stopImmediatePropagation();
      },
      true,
    );
    document.addEventListener(
      "paste",
      (e) => {
        const { asked } = this;
        if (!asked) return;
        this.asked = null;
        e.preventDefault();
        e.stopImmediatePropagation();
        asked.come(this.paperOf(e, asked.how));
      },
      true,
    );
    window.addEventListener("asked", () => this.asks.shift()?.());
    window.addEventListener("mousedown", (e) => void (this.byMiddleButton = e.button === 1), true);
    window.addEventListener("keydown", () => void (this.byMiddleButton = false), true);
  }

  /** Comes when the event for it has come, or none will. */
  private async asksFor(what: "Copy" | "Paste" | "PasteAsPlainText"): Promise<void> {
    let come!: () => void;
    const done = new Promise<void>((c) => this.asks.push((come = c)));
    await this.core.asks(what).catch(() => {
      this.asks.splice(this.asks.indexOf(come), 1);
      come();
    });
    await done;
  }

  /** Answers whether another program would get it now (chapter 02: "copied" only when it is true); null: that can't be told here. */
  async put(paper: Paper): Promise<boolean | null> {
    this.next = paper;
    // a key that has waited is answered no more: then the program has to ask
    if (!document.execCommand("copy")) await this.asksFor("Copy");
    this.next = null;
    return this.holds(paper);
  }

  /** The browser itself has asked what to copy. */
  async give(e: ClipboardEvent, paper: Paper): Promise<boolean | null> {
    this.fill(e, paper);
    return this.holds(paper);
  }

  private fill(e: ClipboardEvent, { text, clip, html }: Paper): void {
    e.preventDefault();
    e.clipboardData?.setData("text/plain", text);
    if (html) e.clipboardData?.setData("text/html", html);
    this.mine = clip ? [clip.page, ...clip.blocks].join(" ") : "";
    if (clip) e.clipboardData?.setData(BLOCKS, this.mine);
  }

  private async holds({ text }: Paper): Promise<boolean | null> {
    await new Promise((r) => setTimeout(r)); // the system gets it when the event is over
    const there = await this.core.clipboard(false);
    const isThere = there === null ? null : withPlainEnds(there) === withPlainEnds(text);
    if (isThere !== false) this.core.tell("Copied");
    return isThere;
  }

  /** What is pasted. With the middle button WebKitGTK says in the event what the *other* clipboard has, so the system is asked. */
  brought(e: ClipboardEvent): Pasted {
    if (!this.byMiddleButton) return { paper: this.paperOf(e, "Usual"), byMiddleButton: false };
    this.byMiddleButton = false;
    return { paper: this.core.clipboard(true).then((text): Paper => ({ text: text ?? "", clip: null })), byMiddleButton: true };
  }

  private paperOf(e: ClipboardEvent, how: PasteAs): Paper | Promise<Paper> {
    const mark = e.clipboardData?.getData(BLOCKS) ?? "";
    const web = mark || how === "Plain" ? null : webOf(e.clipboardData?.getData("text/html") ?? "");
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const files = how === "Usual" && !mark ? filesOf([...(e.clipboardData?.files ?? [])], text) : [];
    return text || files.length ? { text, clip: this.clipOf(mark), web, files } : this.unseen(web, how);
  }

  /** The page is shown no words. A browser says of a picture that is copied there also how a page would show it: the picture counts. */
  private async unseen(seen: Web[] | null, how: PasteAs): Promise<Paper> {
    const all = await this.core.onClipboard();
    const text = all?.text ?? "";
    const web = how === "Plain" ? null : (webOf(all?.html ?? "") ?? seen);
    const paper: Paper = { text, clip: null, web, files: how === "Usual" ? filesOf(all?.files ?? [], text) : [] };
    return paper.text || paper.web || paper.files?.length ? paper : this.lacking();
  }

  /** The last cut before Tine was closed is there again, but only if the clipboard is empty: one pastes what one has copied last. */
  private async lacking(): Promise<Paper> {
    const lacks = await this.core.clipboardLacks();
    const text = lacks === "Empty" ? await this.core.lastCut() : null;
    return { text: text ?? "", clip: null, lacks };
  }

  private clipOf(mark: string): Clip | null {
    const [page, ...blocks] = mark.split(" ").map(Number);
    if (page === undefined || !blocks.length || ![page, ...blocks].every(Number.isFinite)) return null; // none, or not of ours
    return { page: page as PageId, blocks: blocks as BlockId[], is_mine: mark === this.mine };
  }

  /** From a menu, or not the usual way, or after a wait. null: the system does not let us. */
  async ask(how: PasteAs): Promise<Paper | null> {
    let paper: Paper | Promise<Paper> | null = null;
    const mine = { how, come: (come: Paper | Promise<Paper>) => void (paper = come) };
    this.asked = mine;
    await this.asksFor(how === "Plain" ? "PasteAsPlainText" : "Paste");
    if (this.asked === mine) this.asked = null;
    return paper;
  }
}

/** The words count, if there are words as well as a picture of them (chapter 03); where a file lies is no word. */
function filesOf(files: readonly Incoming[], text: string): readonly Incoming[] {
  const lines = text.split(/[\r\n]+/).filter((line) => line.trim());
  return lines.every((line) => /^(file:\/\/)?\/[^/]/.test(line)) ? files : [];
}

export const withPlainEnds = (text: string): string => text.replace(/\r\n?/g, "\n");
