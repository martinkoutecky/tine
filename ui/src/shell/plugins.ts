// What plugins add to the window, as the door tells it (`crates/doors/src/plugins`): made into entries of the window's own lists.
import type { PluginShown } from "../channel";
import { type Added, ADDED, takeAdded } from "./commands";

/** All of it, in the place of what there was. */
export const takePlugins = (all: readonly PluginShown[]): void => takeAdded(all.flatMap(commandsOf));

/** One wish for where he is when its turn has come, as with Tine's own; the plugin answers it later, and keeps no key waiting. */
const commandsOf = ({ name, sender, commands }: PluginShown): readonly Added[] =>
  commands.map((c) => ({
    name: `${ADDED}${name}/${c.name}`,
    words: c.label,
    keys: [],
    act: {
      what: (on, near) => ({ OfCore: { Press: { plugin: sender, command: c.name, page: on?.page ?? near.pageSeen(), block: on?.blocks.length === 1 ? on.blocks[0]! : null } } }),
    },
  }));
