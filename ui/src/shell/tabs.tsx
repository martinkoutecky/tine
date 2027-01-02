// The tabs of a split: as a row above it, as a column in the left side bar, as a list one types in.
import { createEffect, For, type JSX, onCleanup, onMount, Show as When } from "solid-js";
import type { Split, Tab } from "../channel";
import { isMirrored, say } from "../speech";
import { holds } from "../surface";
import type { Do, Target } from "./do";
import { dragTab, landsAt, takesTabs } from "./drag";
import { behindGroup, type Frame, shownIn } from "./frame";
import { iconOfShow, nameOfShow } from "./names";
import { Icon, openPicker, pointOf } from "./parts";
import "./tabs.css";

interface Of {
  readonly frame: Frame;
  readonly do: Do;
  readonly split: Split;
}
export const nameOfTab = (tab: Tab): string => nameOfShow(shownIn(tab));

function One(props: Of & { readonly tab: Tab; readonly at: number; readonly down?: boolean }): JSX.Element {
  const { frame, split } = props;
  const name = (): string => nameOfTab(props.tab);
  const target = (): Target => ({ tab: { split, tab: props.tab }, show: shownIn(props.tab) });
  const close = (): void => props.do.choose("tab/close", target());
  const menu = (e: MouseEvent): void => {
    e.preventDefault();
    props.do.menu("tab", say("tab.menu"), target(), pointOf(e));
  };
  let element!: HTMLDivElement;
  onMount(() => takesTabs(element, split, () => props.at, props.down));
  return (
    <div
      ref={element}
      class="tab"
      classList={{ front: props.at === split.front, pinned: props.tab.pinned, landing: landsAt(split, props.at) }}
      style={{ "--level": props.tab.level }}
      onContextMenu={menu}
      onAuxClick={(e) => e.button === 1 && close()}
      onMouseDown={(e) => e.button || e.preventDefault() /* the text keeps the focus: of the row he is in the signs would go and come */}
      onDblClick={(e) => (e.target as Element).closest(".close") || props.do.choose("tab/pin", target())}
      onPointerDown={(e) => dragTab(frame, split, props.tab, e)}
    >
      <When when={props.tab.pinned}>
        <span class="pin" aria-hidden="true">
          📌
        </span>
      </When>
      <button role="tab" dir="auto" aria-selected={props.at === split.front} title={`${name()}\n${say(props.tab.pinned ? "tab.unpins" : "tab.pins")}`} data-page={iconOfShow(shownIn(props.tab))} onClick={() => frame.toTab(split, props.at)}>
        {name()}
      </button>
      <button class="close" aria-label={say("tab.closeNamed", { page: name() })} title={say("command.tab/close")} onClick={close}>
        <Icon of="close" />
      </button>
    </div>
  );
}

export function TabRow(props: Of): JSX.Element {
  const { split } = props;
  let row!: HTMLDivElement;
  // in a row from the right WebKit puts what is sticky in a wrong place: there the row goes to the tab in front
  const goesToFront = (): void => void (isMirrored() && row.querySelector(".front")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  const watch = new ResizeObserver(goesToFront);
  onMount(() => watch.observe(row));
  onCleanup(() => watch.disconnect());
  createEffect(() => void (split.front + split.tabs.length, queueMicrotask(goesToFront)));
  return (
    <div
      ref={(element) => takesTabs((row = element), split, () => split.tabs.length)}
      class="tabs"
      classList={{ landing: landsAt(split, split.tabs.length) }}
      role="tablist"
      aria-label={say("tab.all")}
    >
      <For each={split.tabs}>{(tab, at) => <One {...props} tab={tab} at={at()} />}</For>
    </div>
  );
}

/** Those of all splits, one under the other, grouped as the user likes. */
export function TabColumn(props: { readonly frame: Frame; readonly do: Do }): JSX.Element {
  const { frame } = props;
  const hidden = (split: Split, at: number): boolean => split.tabs.some((t, i) => t.folded && i < at && at < behindGroup(split.tabs, i));
  const isGroup = (split: Split, at: number): boolean => behindGroup(split.tabs, at) > at + 1;
  return (
    <For each={frame.now.splits}>
      {(split) => (
        <div class="tab-column" role="tablist" aria-orientation="vertical" aria-label={say("tab.all")} classList={{ here: frame.opensIn(split) }}>
          <For each={split.tabs}>
            {(tab, at) => (
              <When when={!hidden(split, at())}>
                <div class="grouped">
                  <When when={isGroup(split, at())}>
                    <button class="fold" aria-expanded={!tab.folded} aria-label={say("tab.fold", { page: nameOfTab(tab) })} onClick={() => frame.foldTab(split, at())} />
                  </When>
                  <One frame={frame} do={props.do} split={split} tab={tab} at={at()} down />
                </div>
              </When>
            )}
          </For>
        </div>
      )}
    </For>
  );
}

/** All tabs with their full names. */
export function openTabs(frame: Frame): void {
  const all = frame.now.splits.flatMap((split) => split.tabs.map((tab) => ({ split, tab })));
  openPicker({
    hint: say("command.tab/list"),
    entries: (typed) => all.filter(({ tab }) => holds(nameOfTab(tab), typed)),
    draw: ({ tab }) => <span>{nameOfTab(tab)}</span>,
    pick: ({ split, tab }) => frame.toTab(split, split.tabs.indexOf(tab)),
    none: () => say("tab.none"),
  });
}
