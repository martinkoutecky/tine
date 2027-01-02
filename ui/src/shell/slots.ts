// What stands among the words of a row and is no text: a picture, a formula, a result, a tree of names, the time spent on a task. `surface` leaves the
// box for it and hears how high it is (16, W9; 17, H9). One drawing for each kind, looked up by its name (22, O1).
import { createEffect, createRoot } from "solid-js";
import { say } from "../speech";
import type { Core, PageName, Size, SlotKind } from "../channel";
import type { DrawSlot, InSlot } from "../surface";
import { drawCalculated } from "./calculated";
import { formula } from "./formula";
import { drawReference, drawReferred, type Quoter } from "./quoted";
import { showsMissing } from "./asset";
import { drawCode } from "./code";
import { recording } from "./media";
import { drawMoment, remote } from "./players";
import { stands } from "./playing";
import { drawWorked } from "./worked";
import "./slots.css";

type Drawer<What> = (what: What, box: HTMLElement, isHigh: (pixels: number) => void, by: InSlot) => () => void;
type NameIn<Kinds> = Kinds extends Kinds ? keyof Kinds : never;
type Told<Kinds, Name extends PropertyKey> = Kinds extends Record<Name, infer What> ? What : never;
/** A kind of box that has no drawing here does not compile. */
type Drawers = { readonly [Name in NameIn<SlotKind>]: Drawer<Told<SlotKind, Name>> };

/** Of the box; of a high one the picture itself has the height. */
const widthOf = (size: Size): string => (size === "Own" || "High" in size ? "" : "Part" in size ? `${size.Part}%` : `${size.Wide}px`);

/** The editor hears a press on it and pulls (`glass/picture.ts`). */
function grip(): readonly [HTMLElement, () => void] {
  const grip = document.createElement("span");
  grip.className = "grip";
  const end = createRoot((stop) => {
    createEffect(() => void (grip.title = say("picture.pull")));
    return stop;
  });
  return [grip, end];
}

/** `files`: where the web view gets a file of the graph from. */
function drawPicture(files: Core["file"]): Drawer<Told<SlotKind, "Picture">> {
  return ({ file, name, size }, box, isHigh) => {
    let shown: HTMLElement | null = null;
    // also when the column gets wider or narrower
    const watch = new ResizeObserver(() => {
      if (shown?.offsetHeight) isHigh(shown.offsetHeight);
    });
    const show = (element: HTMLElement, ...grip: readonly HTMLElement[]): void => {
      watch.disconnect();
      box.replaceChildren((shown = element), ...grip); // until then what was drawn before stands there
      box.style.width = widthOf(size);
      watch.observe(element);
    };
    const showMissing = (): void => {
      follow();
      const [missing, end] = showsMissing(file, name);
      follow = end;
      show(missing);
    };
    let follow = (): void => {};
    let last: string | null = null;
    const end = files(file, (address) => {
      last = address;
      if (address === null) return showMissing();
      // one that has changed stays as it was until it can be seen
      const picture = document.createElement("img");
      picture.alt = name;
      picture.draggable = false;
      if (size !== "Own") {
        picture.className = "sized";
        if ("High" in size) picture.style.height = `${size.High}px`;
      }
      picture.onload = () => {
        if (last !== address) return;
        follow();
        const [handle, stop] = grip();
        follow = stop;
        show(picture, handle);
      };
      picture.onerror = () => void (last === address && showMissing());
      picture.src = address;
    });
    return () => {
      last = null;
      follow();
      end();
      watch.disconnect();
    };
  };
}

export function slots(core: Core, tree: Drawer<PageName>, upcoming: Drawer<null>, { quotes, act }: Omit<Quoter, "others">): DrawSlot {
  const drawers: Drawers = {
    Calculated: drawCalculated,
    Code: drawCode,
    Formula: formula,
    Moment: drawMoment,
    Player: ({ site, source }, box, isHigh) => {
      const browse = (address: string): void => core.tell({ OpenAddress: { address, is_sure: false, how: "Here", from_pdf: false } });
      return stands(`${site} ${source}`, box, isHigh, () => remote(site, source, box.dataset["source"] ?? source, browse))[1];
    },
    Picture: drawPicture(core.file),
    Media: ({ file, video, size, grip: canPull }, box, isHigh) => {
      box.style.width = widthOf(size);
      const [player, leaves] = stands(`file ${file}`, box, isHigh, () => recording(core, file, video));
      player.fit(size);
      if (!canPull) return leaves;
      const [handle, end] = grip();
      box.append(handle);
      return () => (end(), leaves());
    },
    Reference: (id, box, _, by) => drawReference({ quotes, act, others: draw }, id, box, by),
    Referred: (id, box, _, by) => drawReferred(quotes, id, box, by),
    Tree: tree,
    Upcoming: upcoming,
    Worked: drawWorked,
  };
  const draw: DrawSlot = (what, box, isHigh, by) => {
    const name = Object.keys(what)[0] as NameIn<SlotKind>; // a kind is told as one field, of its name
    const drawer: Drawer<never> = drawers[name];
    // of a picture the one before stays until the next can be seen, and what plays is never taken out of the page
    if (name !== "Picture" && name !== "Media" && name !== "Player") box.replaceChildren();
    return drawer((what as Record<typeof name, never>)[name], box, isHigh, by);
  };
  return draw;
}
