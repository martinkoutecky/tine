// The place where a view stands: in a split, or in the right side bar.
import { createSignal, type JSX, Match, onCleanup, Show as When, Switch, untrack } from "solid-js";
import type { Parked, Split, Visit } from "../../channel";
import { say } from "../../speech";
import { type Frame, placeIn } from "../frame";
import { nameOfShow, viewOf } from "../names";
import { isKnown, views } from "./index";
import { Retry } from "../parts/retry";

/** If a view is shown there. Each visit has its own, drawn as it was left. */
export function ViewIn(props: { readonly frame: Frame; readonly of: Split | Parked }): JSX.Element {
  const at = (): Visit | Parked | null => (viewOf(placeIn(props.of).show) ? placeIn(props.of) : null);
  return (
    <When when={at()} keyed>
      {(at) => <Retry><One frame={props.frame} of={props.of} at={at} /></Retry>}
    </When>
  );
}

function One({ frame, of, at }: { readonly frame: Frame; readonly of: Split | Parked; readonly at: Visit | Parked }): JSX.Element {
  const { name, about } = viewOf(at.show)!;
  const [block, setBlock] = createSignal<"there" | "sought" | "gone">("sought");
  if (about && "Block" in about) {
    const end = frame.window.whereIs(about.Block, (now) => {
      if (now) frame.isAbout(at, { Block: now });
      setBlock(now ? "there" : "gone");
    });
    onCleanup(end);
  } else setBlock("there");
  onCleanup(() => (frame.takesKeys(of, null), frame.stepsItself(of, null), frame.turnsPages(at, null)));
  const drawn = (): JSX.Element =>
    isKnown(name) ? (
      views[name].draw({
        frame,
        get about() {
          return viewOf(at.show)?.about ?? null;
        },
        isAbout: (about) => frame.isAbout(at, about),
        get kept() {
          return at.kept;
        },
        keep: (text) => frame.keep(at, text),
        focus: (take) => frame.takesKeys(of, take),
        steps: (step) => frame.stepsItself(of, step),
        turns: (turn) => frame.turnsPages(at, turn),
        isOf: (column) => frame.isOf(of, column),
      })
    ) : (
      <p class="none">{say("place.unknown", { view: nameOfShow(at.show) })}</p>
    );
  return (
    <Switch>
      <Match when={block() === "gone"}>
        <p class="none">{say("block.gone")}</p>
      </Match>
      <Match when={block() === "there"}>
        {untrack(drawn)}
      </Match>
    </Switch>
  );
}
