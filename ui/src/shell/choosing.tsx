// The window in which a graph is chosen, as none is open. It has no core.
import "./common.css"; // first: what a part says of itself comes after it
import { render } from "solid-js/web";
import { graphs } from "../channel";
import { codeOf, isMirrored, langTag, say, speakIn } from "../speech";
import { listed } from "./commands/things/listed";
import { Choosing } from "./graphs";
import { type Finds, openOn } from "./opening";
import { presses } from "./parts/press";
import { choiceOf } from "./parts";

const choice = await graphs.choice();
const language = codeOf(choice.language);
speakIn(() => language);
document.documentElement.dataset.speech = language;
document.documentElement.lang = langTag();
document.documentElement.dir = isMirrored() ? "rtl" : "ltr";

/** There is no `Do` here, and no command but those of a graph in the list. */
const press = presses<(typeof listed)[number], string>();
const finds: Finds = (name, { listed: on }) =>
  listed.flatMap((c) => {
    const now = c.name === name && on ? (c.now ? c.now(on) : {}) : null;
    return now ? [{ now, words: () => now.words, entry: choiceOf(() => say(`command.${c.name}`), { does: () => press(c, on!.graph.drawer, () => c.listed(on!)) }) }] : [];
  });
render(() => <Choosing choice={choice} menu={(label, on, at) => void openOn(finds, "listed", label, { listed: on }, at)} />, document.getElementById("window")!);
