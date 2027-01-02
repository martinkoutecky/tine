// The favourites in the left side bar (chapter 07), and what one does with them.
import { createMemo, createSignal, For, type JSX, Show as When } from "solid-js";
import { type GivenId, type Hit, isPublished, type PageName, type SectionPage, type Show } from "../channel";
import { say } from "../speech";
import { type Aim, type Column, idAsWritten, type Offer, said } from "../surface";
import { arrangeByPage, canLand, type Favourite, foldHeading, forLogseq, keep, keepNoMore, type Landing, put } from "./arranged";
import type { Do } from "./do";
import { drag } from "./drag";
import type { Frame, How } from "./frame";
import { howOf } from "./how";
import { blocksOf } from "./leading";
import { PageRow, sayIfCut } from "./left";
import { isSame } from "./names";
import { ask, boxOf, Icon, openPicker, pointOf } from "./parts";
import "./favourites.css";
import "./place.css";

const [landing, setLanding] = createSignal<Landing | null>(null);
const lands = (at: number, how: Landing["how"]): boolean => landing()?.at === at && landing()!.how === how;

/** The page a favourite leads to; it may stand there under another name of its, or another spelling of its day. */
const pageOf = (frame: Frame, name: PageName): Show => ({ Page: frame.leads(name) });
const leadingTo = (frame: Frame, show: Show): readonly Favourite[] => frame.favourites().rows.filter(({ is }) => "Page" in is && isSame(pageOf(frame, is.Page), show));

export const isFavourite = (frame: Frame, page: PageName): boolean => leadingTo(frame, { Page: page }).length > 0;

/** Beside the title of a page: is it a favorite, and the page's menu. */
export function signsAtTitle({ page, name }: SectionPage, all: Do): readonly Offer[] {
  const { frame } = all;
  const isOn = isFavourite(frame, name);
  const show: Show = { Page: name };
  return [
    { page, picture: "star", isOn, words: say(isOn ? "page.notFavourite" : "page.favourite"), does: () => toggleFavourite(frame, name) },
    { page, picture: "more", words: say("page.menu"), does: (button) => all.menu("page", said(name), { show }, boxOf(button)) },
  ];
}

export function toggleFavourite(frame: Frame, page: PageName): void {
  if (frame.favourites().isAwaited) return;
  const those = leadingTo(frame, { Page: page });
  if (those.length) keepNoMore(frame, those);
  else keep(frame, [{ Page: page }]);
}

/** Blocks go in or out all together: out, if all of them are in. */
export async function toggleBlocks(frame: Frame, column: Column, aim: Aim): Promise<void> {
  const ids = await column.transfer.idsOf(aim);
  const of = (id: GivenId): Favourite | undefined => frame.favourites().rows.find(({ is }) => "Block" in is && is.Block === id);
  const [there, others] = [ids.flatMap((id) => of(id) ?? []), ids.filter((id) => !of(id))];
  if (others.length) await keep(frame, others.map((id) => ({ Block: id })));
  else if (there.length) keepNoMore(frame, there);
}

export async function newHeading(all: Do): Promise<boolean> {
  const heading = await askHeading();
  if (!heading) return false;
  return all.frame.favourites().page ? keep(all.frame, [{ Heading: heading }]) : begin(all, heading);
}

/** A page arranges them from now on, and it opens. */
export async function arrange(all: Do): Promise<boolean> {
  const made = await begin(all, null);
  if (made) all.frame.go({ Page: all.frame.settings.favorites_page! });
  return made;
}

async function begin(all: Do, heading: string | null): Promise<boolean> {
  const name = await arrangeByPage(all.frame, say("favourites.pageName"), heading);
  if (name) all.tell(say("favourites.arranged", { page: said(name) }), "withAPress");
  return name !== null;
}

const askHeading = (): Promise<string | null> =>
  new Promise((answer) => openPicker<string>({
    hint: say("favourites.heading"),
    entries: (typed) => (typed.trim() ? [typed.trim()] : []),
    draw: (heading) => <span>{heading}</span>,
    pick: (heading) => answer(heading),
    closed: () => answer(null),
    none: () => "",
  }));

export async function handOver(frame: Frame): Promise<boolean> {
  const names = forLogseq(frame);
  return ask({ title: say("favourites.handOverAsk"), text: say("favourites.handOverText"), yes: say("favourites.handOverYes") }, () => frame.set({ Favorites: names }));
}

/** A row that is seen, with its number among all. */
interface Seen {
  readonly row: Favourite;
  readonly at: number;
}

function seen(rows: readonly Favourite[]): readonly Seen[] {
  const all: Seen[] = [];
  let folded = Infinity;
  rows.forEach((row, at) => {
    if (row.isGone || row.depth > folded) return;
    folded = "Heading" in row.is && row.line?.folded ? row.depth : Infinity;
    all.push({ row, at });
  });
  return all;
}

export function Favourites(props: { readonly frame: Frame; readonly do: Do }): JSX.Element {
  const { frame } = props;
  const rows = createMemo(() => seen(frame.favourites().rows));
  const blockAt = blocksOf(frame.core, () => rows().flatMap(({ row: { is } }) => ("Block" in is ? [is.Block] : [])));
  let list!: HTMLDivElement;
  /** Where a hand at this height would put it; far from the list, nowhere. */
  const under = (e: PointerEvent, taken: Favourite): Landing | null => {
    const boxes = [...list.children].map((row) => row.getBoundingClientRect());
    const [first, last] = [boxes[0]!, boxes.at(-1)!];
    if (e.clientX < first.left || e.clientX > first.right || e.clientY < first.top - first.height || e.clientY > last.bottom + last.height) return null;
    const n = boxes.findIndex((box) => e.clientY < box.bottom);
    const [box, { row, at }] = [boxes.at(n)!, rows().at(n)!];
    const isBefore = e.clientY < (box.top + box.bottom) / 2;
    const to: Landing = { at, how: isBefore ? "before" : "Heading" in row.is && n >= 0 ? "into" : "behind" };
    return canLand(frame.favourites().rows, taken, to) ? to : null;
  };
  return (
    <>
    <div ref={list} class="favourites">
      <For each={rows()} fallback={<p class="none">{frame.favourites().isAwaited ? "" : say("left.noFavourites")}</p>}>
        {({ row, at }) => (
          <div
            style={{ "--level": row.depth }}
            classList={{ before: lands(at, "before"), into: lands(at, "into"), behind: lands(at, "behind") }}
            onPointerDown={(e) => !isPublished && drag(e, { under: (now) => under(now, row), show: setLanding, land: (to) => put(frame, row, to) })}
          >
            <RowOf frame={frame} do={props.do} row={row} blockAt={blockAt} />
          </div>
        )}
      </For>
    </div>
    <When when={!isPublished && rows().length}>
      <button class="new-heading" onClick={() => props.do.choose("favourites/new-heading", { favourites: frame.favourites() })}>
        {say("command.favourites/new-heading")}
      </button>
    </When>
    </>
  );
}

function RowOf({ frame, do: all, row, blockAt }: { readonly frame: Frame; readonly do: Do; readonly row: Favourite; readonly blockAt: (id: GivenId) => Hit | null | undefined }): JSX.Element {
  const { is } = row;
  if ("Page" in is) return <PageRow frame={frame} show={pageOf(frame, is.Page)} of="star" />;
  if ("Block" in is) return <BlockRow frame={frame} row={row} id={is.Block} words={blockAt(is.Block)} />;
  return (
    <button
      class="favourites-head"
      aria-expanded={!row.line!.folded}
      onClick={() => foldHeading(frame, row)}
      onContextMenu={(e) => {
        e.preventDefault();
        all.menu("favouriteHeading", is.Heading, { favourite: row, favourites: frame.favourites() }, pointOf(e));
      }}
    >
      {is.Heading}
    </button>
  );
}

/** A block among the favourites, by its first words. `null`: nobody has this id; it stays, as the block may come back. */
function BlockRow(props: { readonly frame: Frame; readonly row: Favourite; readonly id: GivenId; readonly words: Hit | null | undefined }): JSX.Element {
  const { frame, id, row } = props;
  const words = (): string => props.words?.words || idAsWritten(id);
  const to = (how: How) => (): void => void frame.goToId(id, how);
  return (
    <button
      class="place"
      classList={{ missing: props.words === null }}
      onPointerEnter={sayIfCut}
      onClick={(e) => to(howOf(e))()}
      onAuxClick={(e) => e.button === 1 && to("tab")()}
      onContextMenu={(e) => {
        e.preventDefault();
        frame.menu("favourite", words(), { favourite: row }, pointOf(e));
      }}
    >
      <Icon of="block" />
      <span dir="auto">{words()}</span>
    </button>
  );
}
