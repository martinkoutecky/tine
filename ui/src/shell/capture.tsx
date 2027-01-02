// The box for captures (chapter 15): one column on the page that stands in it, the page to which that goes, and a button. All else
// of the window is as in any other: `main.tsx`.
import { createSignal, type JSX, type Signal, Show as When } from "solid-js";
import type { Core, PageName, Settings } from "../channel";
import { say } from "../speech";
import { pageName, said } from "../surface";
import { type Completing, CompletingMenu } from "./completing";
import type { CommandName } from "./commands";
import { onNewDay } from "./days";
import type { Do } from "./do";
import type { Frame, Hand } from "./frame";
import { readable } from "./keys";
import type { KeptActs, KeptTexts } from "./kept";
import { NoticeList, type Notices } from "./notices";
import { Above } from "./parts";
import { pickPage } from "./search";
import "./capture.css";

const FILES = "mod+enter";

export class Capture {
  private readonly core: Core;
  private readonly frame: Frame;
  private readonly hand: Hand;
  private readonly settings: Settings;
  private readonly entersFile: () => boolean;
  private readonly pick: () => void;
  /** The name he has given, or nothing; where it goes without one; where the last one went. */
  readonly to: Signal<string> = createSignal("");
  readonly goesTo: Signal<PageName | null> = createSignal<PageName | null>(null);
  readonly last: Signal<PageName | null> = createSignal<PageName | null>(null);
  /** It was filed, and the core has not said yet that it is there: the notes are still being read, or the disk is slow. */
  readonly files: Signal<boolean> = createSignal(false);

  constructor(core: Core, frame: Frame, hand: Hand) {
    [this.core, this.frame, this.hand, this.settings] = [core, frame, hand, frame.settings];
    this.entersFile = () => frame.device.capture_enter_files;
    this.pick = () => pickPage(frame, (name) => this.core.tell({ Slip: said(name) }), true);
    onNewDay(() => this.core.tell({ Slip: null }));
    this.shown();
  }

  /** It is on the screen again. */
  shown(): void {
    this.core.tell({ Slip: null });
    this.hand.here().column.writeOn();
  }
  hears({ to, goes_to }: { readonly to: string; readonly goes_to: PageName }): void {
    this.to[1](to);
    this.goesTo[1](goes_to);
    this.hand.here().column.writeOn(); // also while nobody sees it: the first letters may come before `shown`
  }

  /** Before those of the text: the box has only these few keys. */
  key(name: string): boolean {
    if (name === "escape") this.hides();
    else if (name === FILES || (name === "enter" && this.entersFile())) this.file();
    else {
      this.files[1](false); // he writes on, and is not to lose the box over it
      this.last[1](null);
      return false;
    }
    return true;
  }
  /** Of the commands that are none for the text only these have a meaning here. */
  does(name: CommandName): (() => void) | null {
    if (name === "go/search") return this.pick;
    if (name === "ui/zoom-in") return () => this.frame.resize(1);
    if (name === "ui/zoom-out") return () => this.frame.resize(-1);
    if (name === "ui/zoom-reset") return () => this.frame.resize(0);
    return null;
  }

  file(): void {
    const { column } = this.hand.here();
    const page = column.pageHere()?.page;
    if (page === undefined) return;
    this.files[1](true);
    column.wish({ Capture: { page, to: this.to[0]() } });
  }
  hides(): void {
    this.files[1](false);
    this.hand.here().column.settle();
    this.core.tell("HideBox");
  }
  isRefused(): void {
    this.files[1](false);
  }
  told({ name }: { readonly name: PageName }): void {
    this.last[1](name);
    this.core.tell({ Slip: null });
    if (this.settings.captures.opens) this.core.tell({ ShowInFront: { Page: name } });
    if (this.files[0]()) this.hides();
  }
}

export function CaptureBox(props: { readonly of: Capture; readonly frame: Frame; readonly do: Do; readonly graph: string; readonly notices: Notices; readonly kept: KeptTexts; readonly keptActs: KeptActs; readonly completing: Completing }): JSX.Element {
  const box = props.of;
  const split = props.frame.now.splits[0]!;
  const goesTo = (): string => said(box.to[0]() ? pageName(box.to[0]()) : (box.goesTo[0]() ?? pageName("")));
  document.title = say("capture.name");
  return (
    <div class="capture">
      <header>
        <button class="to" title={props.do.keys().label("go/search")} onClick={() => props.do.choose("go/search")}>
          {say("capture.to", { page: goesTo() })}
        </button>
        <When when={box.to[0]()}>
          <button onClick={() => props.frame.core.tell({ Slip: "" })}>{say("capture.notThere")}</button>
        </When>
        <span class="note">{props.graph}</span>
      </header>
      <main ref={(element) => props.frame.hears(split, element)}>{props.frame.element(split)}</main>
      <NoticeList of={props.notices} kept={props.kept} acts={props.keptActs} />
      <footer>
        <span class="note" role="status">
          {box.files[0]() ? say("capture.files") : (box.last[0]() && say("told.Captured", { page: said(box.last[0]()!) })) || ""}
        </span>
        <button onClick={() => box.hides()}>
          {say("capture.close")} <kbd>{readable("escape")}</kbd>
        </button>
        <button class="yes" onClick={() => box.file()}>
          {say("capture.file")} <kbd>{readable(props.frame.device.capture_enter_files ? "enter" : FILES)}</kbd>
        </button>
      </footer>
      <CompletingMenu of={props.completing} />
      <Above offers={(words) => props.frame.window.around.homeless(words)} back={() => props.frame.focus()} presses={(key) => props.do.presses([key])} />
    </div>
  );
}
