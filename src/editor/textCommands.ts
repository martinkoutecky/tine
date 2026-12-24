import { killLineBefore, killLineAfter, killWordBackward, killWordForward, wordBackward, wordForward, type Edit } from "../text";

// Command semantics are shared; each editor applies edits and caret moves to
// its own buffer. A motion must not publish a text edit or create an undo unit.
export const textCommands: Readonly<Record<string, (text: string, start: number) => Edit | number>> = {
  "editor/clear-block": () => ({ text: "", start: 0, end: 0 }),
  "editor/kill-line-before": killLineBefore,
  "editor/kill-line-after": killLineAfter,
  "editor/backward-kill-word": killWordBackward,
  "editor/forward-kill-word": killWordForward,
  "editor/backward-word": wordBackward,
  "editor/forward-word": wordForward,
  "editor/beginning-of-block": () => 0,
  "editor/end-of-block": text => text.length,
};
/** These measure the whole block, so a view of only a part of it is left first. */
const blockMotions = new Set(["editor/beginning-of-block", "editor/end-of-block"]);

export function textCommandHandlers(ctx: {
  text(): string; start(): number; apply(edit: Edit): void; move(pos: number): void; showWholeBlock(): void;
}): Record<string, () => boolean> {
  return Object.fromEntries(Object.entries(textCommands).map(([id, operation]) => [id, () => {
    if (blockMotions.has(id)) ctx.showWholeBlock();
    const result = operation(ctx.text(), ctx.start());
    if (typeof result === "number") ctx.move(result);
    else ctx.apply(result);
    return true;
  }]));
}
