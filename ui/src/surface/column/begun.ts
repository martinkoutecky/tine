// What is being typed for a menu before the cursor (`[[`, `/`, W12), and what is selected: told to the shell when it changes. A menu opens
// only by letters; a cursor that comes to a finished link opens none.
import type { Begun, Part } from "../../channel";
import type { Column } from "../column";
import type { Glass, Target } from "../glass";
import type { Window } from "../window";

export class Beginning {
  private readonly window: Window;
  /** For whom it is told; not asked anything here. */
  private readonly column: Column;
  private readonly glass: () => Glass;
  /** As it was last told. */
  private begun: Begun | null = null;
  private selected: Target["part"] = null;
  /** A command has begun that, or what comes in a moment. */
  private byCommand = false;
  private byLetters = false;
  private isDue = false;

  constructor(window: Window, column: Column, glass: () => Glass) {
    this.window = window;
    this.column = column;
    this.glass = glass;
  }

  /** Is told still in the task of the key, but when the row is drawn. */
  changed(byLetters: boolean): void {
    this.byLetters ||= byLetters;
    if (this.isDue) return;
    this.isDue = true;
    queueMicrotask(() => this.tells());
  }
  /** A command has written signs that begin something, as if they had been typed. */
  byOfCommand(): void {
    this.byCommand = true;
    this.changed(true);
  }
  tells(): void {
    if (!this.isDue || this.window.isGone) return;
    const { byLetters } = this;
    this.isDue = this.byLetters = false;
    const { part, caret } = this.glass().target;
    const begun = caret && (byLetters || this.begun) ? this.window.near.begun(this.byCommand) : null;
    const now = byLetters || begun?.sign === this.begun?.sign ? begun : null;
    if (!now) this.byCommand = false;
    if (now || this.begun) this.window.around.begun(this.column, (this.begun = now));
    if (part || this.selected) this.window.around.selected(this.column, (this.selected = part));
  }

  /** What stands there of it, to be replaced by what was chosen; null: it is not there any more. */
  with(sign: Begun["sign"]): Part | null {
    this.glass().settle();
    const { near } = this.window;
    const begun = near.begun(this.byCommand);
    return begun?.sign === sign ? (near.part(begun.from, begun.to) ?? null) : null;
  }
}
