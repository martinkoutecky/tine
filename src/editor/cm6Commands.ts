import { textCommandHandlers } from "./textCommands";

type CommandHandlers = Readonly<Record<string, () => boolean>>;

/** The command registry used by both keyboard and focused-editor dispatch.
 * Keep configured command IDs here, never physical key exceptions. The registry
 * completeness test requires every editor-scoped keybinding to have a route. */
export function cm6CommandHandlers(ctx: {
  text: Parameters<typeof textCommandHandlers>[0];
  /** The shared command table (`editorCommandTable`). */
  table: CommandHandlers;
  completion: CommandHandlers;
  clipboard: CommandHandlers;
  capture(): boolean;
  upload(): void;
  photo(): void;
  voice(): void;
}): Record<string, () => boolean> {
  return {
    ...textCommandHandlers(ctx.text),
    ...ctx.table, ...ctx.completion, ...ctx.clipboard,
    "editor/quick-capture-file": ctx.capture,
    "editor/upload-asset": () => { ctx.upload(); return true; },
    "editor/capture-photo": () => { ctx.photo(); return true; },
    "editor/voice-memo": () => { ctx.voice(); return true; },
  };
}
