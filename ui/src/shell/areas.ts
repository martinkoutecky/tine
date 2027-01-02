// How the splits share the window (chapter 10, "Side by side"). Areas stand side by side; what is in one of them stands one below
// the other, what is in one of those side by side again, and so on. Only numbers, and nothing here changes what it was given.
import type { Area } from "../channel";

export type Way = "left" | "right" | "up" | "down";
/** Of the room of all splits, from 0 to 1. */
export interface Box {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
}
/** What lies between two areas: before the `at`th of those that stand in the area to which `inside` leads. */
export interface Between {
  readonly inside: readonly number[];
  readonly at: number;
}
export interface Line extends Between {
  /** It lies between an upper and a lower one. */
  readonly flat: boolean;
  /** It has no width, or no height. */
  readonly box: Box;
  /** From where to where the two areas reach that it divides, and what of that the first has. */
  readonly from: number;
  readonly to: number;
  readonly share: number;
}
/** Where a new split can come: beside one that is there, between two areas, or along a whole side of the window. */
export type Place = { readonly beside: number; readonly side: Way } | { readonly between: Between } | { readonly along: Way };

export const WHOLE: Box = { left: 0, top: 0, width: 1, height: 1 };
/** Of two areas neither has less of what both have. */
const LEAST = 0.1;

const leaf = (share: number): Area => ({ share, areas: [] });
const isFlat = (side: Way): boolean => side === "up" || side === "down";
const isBefore = (side: Way): boolean => side === "left" || side === "up";
const sum = (all: readonly Area[]): number => all.reduce((n, { share }) => n + share, 0);
const scaled = (all: readonly Area[], by: number): Area[] => all.map(({ share, areas }) => ({ share: share * by, areas }));

/** Where the splits stand, in their order, and the lines between them. */
export function drawn(all: readonly Area[]): { readonly splits: readonly Box[]; readonly lines: readonly Line[] } {
  const splits: Box[] = [];
  const lines: Line[] = [];
  const walk = (areas: readonly Area[], room: Box, inside: readonly number[]): void => {
    const flat = inside.length % 2 === 1;
    const [start, length] = flat ? [room.top, room.height] : [room.left, room.width];
    let [from, before] = [start, 0];
    areas.forEach((area, at) => {
      const size = area.share * length;
      const box = flat ? { ...room, top: from, height: size } : { ...room, left: from, width: size };
      if (at) lines.push({ inside, at, flat, box: flat ? { ...box, height: 0 } : { ...box, width: 0 }, from: from - before, to: from + size, share: before / (before + size) });
      if (area.areas.length) walk(area.areas, box, [...inside, at]);
      else splits.push(box);
      [from, before] = [from + size, size];
    });
  };
  walk(all, WHOLE, []);
  return { splits, lines };
}

const leavesOf = (all: readonly Area[]): Area[] => all.flatMap((area) => (area.areas.length ? leavesOf(area.areas) : [area]));

/** The way to the nth split. */
function wayTo(all: readonly Area[], nth: number): number[] {
  let before = 0;
  for (const [at, area] of all.entries()) {
    const count = leavesOf([area]).length;
    if (nth < before + count) return area.areas.length ? [at, ...wayTo(area.areas, nth - before)] : [at];
    before += count;
  }
  throw new RangeError(`split ${nth}`);
}

/** Those that stand together in one area are others now. */
function changed(all: readonly Area[], [first, ...rest]: readonly number[], how: (areas: readonly Area[]) => readonly Area[]): Area[] {
  if (first === undefined) return [...how(all)];
  return all.map((area, at) => (at === first ? { ...area, areas: changed(area.areas, rest, how) } : area));
}

/** With one more split; `at` is its number. */
export function withOne(all: readonly Area[], place: Place): { readonly areas: Area[]; readonly at: number } {
  let made = leaf(0.5);
  const besideIt = (area: Area, side: Way): Area[] => {
    made = leaf(area.share / 2);
    const half = { ...area, share: area.share / 2 };
    return isBefore(side) ? [made, half] : [half, made];
  };
  const along = (areas: readonly Area[], side: Way): Area[] => {
    made = leaf(1 / (areas.length + 1));
    const others = scaled(areas, 1 - made.share);
    return isBefore(side) ? [made, ...others] : [...others, made];
  };
  const put = (): Area[] => {
    if ("between" in place) {
      const { inside, at } = place.between;
      return changed(all, inside, (areas) => {
        const two = areas.slice(at - 1, at + 1);
        made = leaf(sum(two) / 3);
        const [first, second] = scaled(two, 2 / 3);
        return [...areas.slice(0, at - 1), first!, made, second!, ...areas.slice(at + 1)];
      });
    }
    if ("along" in place) {
      if (!isFlat(place.along)) return along(all, place.along);
      const [only] = all;
      if (all.length === 1 && only!.areas.length) return [{ share: 1, areas: along(only!.areas, place.along) }];
      return [{ share: 1, areas: besideIt({ share: 1, areas: all.length === 1 ? [] : [...all] }, place.along) }];
    }
    const way = wayTo(all, place.beside);
    const at = way.pop()!;
    const { side } = place;
    return changed(all, way, (areas) =>
      areas.flatMap((area, i) => {
        if (i !== at) return [area];
        return isFlat(side) === (way.length % 2 === 1) ? besideIt(area, side) : [{ share: area.share, areas: besideIt(leaf(1), side) }];
      }),
    );
  };
  const areas = put();
  return { areas, at: leavesOf(areas).indexOf(made) };
}

/** Without the nth split; `to`: the number that the one beside it has then, which gets its room. */
export function withoutOne(all: readonly Area[], nth: number): { readonly areas: Area[]; readonly to: number } {
  const way = wayTo(all, nth);
  const at = way.pop()!;
  const to = at ? nth - 1 : nth;
  const areas = changed(all, way, (areas) => {
    const [gone, heir] = [areas[at]!, at ? at - 1 : 1];
    return areas.flatMap((area, i) => (i === at ? [] : [i === heir ? { ...area, share: area.share + gone.share } : area]));
  });
  if (!way.length) return { areas, to };
  // one that stands alone in an area is that area; and what is in it stands as those do that are beside the area
  const over = way.pop()!;
  const tidy = changed(areas, way, (areas) =>
    areas.flatMap((area, i) => {
      const [only, more] = area.areas;
      if (i !== over || more) return [area];
      return only!.areas.length ? scaled(only!.areas, area.share) : [leaf(area.share)];
    }),
  );
  return { areas: tidy, to };
}

/** The line stands there now, as near as the two beside it allow. */
export function withLineAt(all: readonly Area[], { inside, at, from, to }: Line, where: number): Area[] {
  const share = Math.min(1 - LEAST, Math.max(LEAST, (where - from) / (to - from)));
  return changed(all, inside, (areas) => {
    const both = sum(areas.slice(at - 1, at + 1));
    return areas.map((area, i) => (i === at - 1 ? { ...area, share: both * share } : i === at ? { ...area, share: both * (1 - share) } : area));
  });
}

/** What a new split there would have of the window. */
export function roomAt(all: readonly Area[], place: Place): Box {
  const { areas, at } = withOne(all, place);
  return drawn(areas).splits[at]!;
}
