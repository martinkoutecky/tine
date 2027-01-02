// The left side bar: the way around the graph (chapters 07 and 10).
import { For, type JSX, Show as When } from "solid-js";
import { isPublished, type PageName, plainAddress, type Show } from "../channel";
import { say, sayNumber } from "../speech";
import type { Do } from "./do";
import { Favourites } from "./favourites";
import type { Frame } from "./frame";
import { openGraphs } from "./graphs";
import { howOf } from "./how";
import { isSame, nameOfShow, wholePage } from "./names";
import { type Box, boxOf, Icon, IconButton, type Picture, pointOf } from "./parts";
import { TabColumn } from "./tabs";
import { view } from "./views";
import { WorkspaceLine } from "./workspaces";
import "./side.css";
import "./left.css";
import "./rows.css";
import "./place.css";

/** So many of the last pages are listed. */
const RECENT = 15;

/** Its whole name on pointing, where the row has no room for it; else it would only cover the row under it. */
export function sayIfCut(e: { readonly currentTarget: HTMLElement }): void {
  const words = e.currentTarget.querySelector("span")!;
  if (words.scrollWidth > words.clientWidth) e.currentTarget.title = words.textContent;
  else e.currentTarget.removeAttribute("title");
}

/** One row: the whole of it is what one presses. */
export function PageRow(props: { readonly frame: Frame; readonly show: Show; readonly of?: Picture | null }): JSX.Element {
  const name = (): string => nameOfShow(props.show);
  const page = (): string | undefined => (wholePage(props.show) === null ? undefined : name());
  return (
    <button
      class="place"
      onPointerEnter={sayIfCut}
      aria-current={isSame(props.frame.main, props.show) ? "page" : undefined}
      onClick={(e) => props.frame.go(props.show, howOf(e))}
      onContextMenu={(e) => props.frame.menuOf(props.show, e)}
      onAuxClick={(e) => e.button === 1 && props.frame.go(props.show, "tab")}
    >
      <When when={props.of !== null}>
        <Icon of={props.of ?? "page"} />
      </When>
      <span dir="auto" data-page={page()}>{name()}</span>
    </button>
  );
}

/** A part of the side bar that folds, and stays as it was left. */
export function Section(props: { readonly frame: Frame; readonly name: string; readonly words: string; readonly number?: number; readonly menu?: (at: Box) => void; readonly children: JSX.Element }): JSX.Element {
  const folded = (): boolean => props.frame.now.left.folded.includes(props.name);
  const open = (e: MouseEvent): void => {
    if (!props.menu) return;
    e.preventDefault();
    props.menu(e.type === "contextmenu" || !(e.currentTarget instanceof Element) ? pointOf(e) : boxOf(e.currentTarget));
  };
  return (
    <section>
      <div class="over-part">
        <button class="side-head folds" aria-expanded={!folded()} onClick={() => props.frame.fold("left", props.name)} onContextMenu={open}>
          <span>{props.words}</span>
          <When when={props.number}>
            <span class="number" aria-hidden="true">
              {sayNumber(props.number!)}
            </span>
          </When>
        </button>
        <When when={props.menu}>
          <IconButton of="more" words={say("left.menu", { part: props.words })} does={open} />
        </When>
      </div>
      <When when={!folded()}>{props.children}</When>
    </section>
  );
}

export function Left(props: { readonly frame: Frame; readonly do: Do; readonly graph: string }): JSX.Element {
  const { frame } = props;
  const recent = (): readonly PageName[] => frame.recent().slice(0, RECENT);
  return (
    <nav class="side left" aria-label={say("left.name")}>
      <header>
        <WorkspaceLine frame={frame} />
        <strong>{isPublished ? props.graph : say("left.program")}</strong>
        <div>
          <When when={!isPublished}>
          <button class="graph-switch" title={say("graphs.menu")} aria-label={say("left.graph", { graph: props.graph })} onClick={() => openGraphs(frame)}>
            <Icon of="graph" />
            <span><bdi>{props.graph}</bdi></span>
          </button>
          </When>
          <IconButton of="close" {...props.do.button("ui/toggle-left-sidebar")} />
        </div>
      </header>
      <div class="rows">
        <PageRow frame={frame} show="Journal" of="journal" />
        <Section frame={frame} name="favourites" words={say("left.favourites")} number={frame.favourites().rows.filter(({ is, isGone }) => !("Heading" in is) && !isGone).length} menu={(at) => props.do.menu("favourites", say("left.favourites"), { favourites: frame.favourites() }, at)}>
          <Favourites frame={frame} do={props.do} />
        </Section>
        <When when={recent().length}>
          <Section frame={frame} name="recent" words={say("left.recent")} number={recent().length}>
            <For each={recent()}>
              {(name) => <PageRow frame={frame} show={{ Page: name }} of={null} />}
            </For>
          </Section>
        </When>
        <Section frame={frame} name="tabs" words={say("tab.all")} number={frame.now.splits.reduce((n, split) => n + split.tabs.length, 0)}>
          <TabColumn frame={frame} do={props.do} />
        </Section>
        <PageRow frame={frame} show={view("all-pages")} of={null} />
      </div>
      <footer>
        <When when={!isPublished} fallback={<a class="plain-page" href="../index.html" onClick={(e) => (e.currentTarget.href = plainAddress())}>{say("left.plainPage")}</a>}>
          <button onClick={() => props.do.choose("go/new-page")}>
            <Icon of="plus" />
            {say("left.newPage")}
          </button>
        </When>
      </footer>
    </nav>
  );
}
