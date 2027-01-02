import type { AtRest } from "./glass";
import type { Window } from "./window";

/** What `Window.picture` has put there. */
export class Picture {
  readonly section: number;
  private readonly drawn: AtRest;
  private readonly window: Window;
  private readonly gone: () => void;

  constructor(drawn: AtRest, section: number, window: Window, gone: () => void) {
    [this.drawn, this.section, this.window, this.gone] = [drawn, section, window, gone];
    this.draw();
  }

  draw(): void {
    this.drawn.draw(this.window.rows(this.section));
  }

  /** Something in it is more than rows: an answer, or a grid. */
  get isAlive(): boolean {
    const { near } = this.window;
    return near.queries(this.section).length > 0 || near.grids(this.section).length > 0;
  }

  end(): void {
    this.drawn.end();
    this.window.near.hide(this.section);
    this.gone();
  }
}
