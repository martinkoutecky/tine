// What a command is called. Whoever shows one or looks for one asks here: only Tine's own have a sentence in words/, and for the
// name of another say(`command.${name}`) doesn't compile.
import { inEnglish, say, sayIfAny } from "../../speech";
import type { Added, AnyCommand, CommandName } from "./command";

type Called = AnyCommand | { readonly name: CommandName };
const isOfPlugin = (c: Called): c is Added => "words" in c;

export const wordsOf = (c: Called): string => (isOfPlugin(c) ? c.words : say(`command.${c.name}`));
/** For whoever looks for it by its English name; that of a plugin has only the one that the plugin gives. */
export const englishOf = (c: Called): string => (isOfPlugin(c) ? c.words : inEnglish(`command.${c.name}`));
/** What else it is called. */
export const alsoOf = (c: Called): string => (isOfPlugin(c) ? "" : sayIfAny(`also.${c.name}`));
