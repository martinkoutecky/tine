// The hidden page round a plugin (`ui/plugin.html`) and the app: nothing of the notes comes by here but what the door hands on.
import { Channel, convertFileSrc, invoke } from "@tauri-apps/api/core";

/** What a program has said since the last was taken: its lines, `null` when it is through with its
 * beginning or with a line; the last thing it threw; and why it could not begin. */
export type OfPlugin = { said: (string | null)[]; fault: string | null; failed: string | null };

/** What goes to the frame: the program once, then lines; or that the last batch was taken. */
export type ToPlugin = { program: string } | { line: string } | { taken: true };

/** The address of the locked frame (`app/src/plugins/frame.html`). */
export const pluginFrame = (): string => convertFileSrc("", "tine-plugin");

/** Its program; from then on its lines come. */
export const pluginReady = (hears: (line: string) => void): Promise<string | null> =>
  invoke<string | null>("plugin_ready", { stream: new Channel<string>(hears) });

/** Answers when the door has taken all of it. */
export const pluginSays = (of: OfPlugin): Promise<void> => invoke<void>("plugin_says", of);
