// Ctrl or Cmd with a click opens a background tab on these controls, as on a link.
import { readNow } from "../tests/shownNow.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { For, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { resetStore, loadedPage } from "../document";
import { loadSingle } from "../document/workingSet";
import { bindTestHost } from "../document/host/wiring.test.support";
import { journalClock, journalTitle } from "../journal";
import { current } from "../navigation";
import { resetTabsToJournals } from "../navigation/router";
import { applySidebarSession, rightSidebar } from "../ui";
import { LiveRefGroup } from "../references/view/LiveRefGroup";
import type { BlockDto, PageDto } from "../types";
import { CalendarJump } from "./CalendarJump";

// Every block counts as referenced, so the badge renders without a backend answer.
vi.mock("../references/blockRefCounts", () => ({ blockRefCount: () => 3 }));
const { Block } = await import("../render/BlockView");

beforeAll(() => initParser());

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  resetTabsToJournals();
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  resetStore();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

function mount(node: () => JSX.Element): HTMLElement {
  const root = document.createElement("div");
  document.body.append(root);
  dispose = render(node, root);
  return root;
}

const leaf = (id: string, raw: string, children: BlockDto[] = []): BlockDto => ({ id, raw, collapsed: false, children });
const page = (name: string, blocks: BlockDto[]): PageDto => ({ name, title: name, kind: "page", format: "md", pre_block: null, blocks });
const today = () => ({ kind: "page", pageKind: "journal", name: journalTitle(journalClock.now()) });

function calendar(inPicker?: string): () => Promise<HTMLElement> {
  return async () => {
    const root = mount(() => <CalendarJump />);
    const trigger = root.querySelector<HTMLElement>('button[title="Go to date"]')!;
    if (!inPicker) return trigger;
    trigger.click();
    return document.querySelector<HTMLElement>(inPicker)!;
  };
}

const controls: { control: string; show: () => Promise<HTMLElement>; opens: () => object; untouched: string }[] = [
  { control: "a day in Go to date", show: calendar(".dp-cell.today"), opens: today, untouched: ".calendar-jump-pop" },
  { control: "Today in Go to date", show: calendar(".dp-today"), opens: today, untouched: ".calendar-jump-pop" },
  { control: "the calendar button", show: calendar(), opens: today, untouched: ".calendar-jump-pop" },
  {
    control: "a reference crumb",
    async show() {
      const hit = leaf("hit", "Hit [[Target]]");
      loadSingle(page("Context", [leaf("parent", "Parent", [hit, leaf("sibling", "Nonmatching sibling")])]));
      await bindTestHost();
      const root = mount(() => <LiveRefGroup readAt={readNow().readAt} page="Context" kind="page" blocks={[hit]} surface="ref" showBreadcrumb eager />);
      return vi.waitFor(() => {
        const crumb = root.querySelector<HTMLElement>('.ref-crumb[role="button"]');
        expect(crumb?.textContent).toBe("Parent");
        return crumb!;
      });
    },
    opens: () => ({ kind: "page", name: "Context", block: "parent" }),
    // The plain click would show the parent's other children here.
    untouched: '[data-block-id="sibling"]',
  },
  {
    control: "a reference count badge",
    async show() {
      loadSingle(page("Refs", [leaf("counted", "Referenced block")]));
      const root = mount(() => <For each={loadedPage("Refs")?.roots ?? []}>{(id) => <Block id={id} />}</For>);
      return root.querySelector<HTMLElement>(".block-refs-count")!;
    },
    opens: () => ({ kind: "page", name: "Refs", block: "counted" }),
    untouched: ".block-references",
  },
];

it.each(controls.flatMap((row) => (["ctrlKey", "metaKey"] as const).map((key) => ({ ...row, key }))))(
  "a $key click on $control opens a background tab",
  async ({ show, opens, untouched, key }) => {
    const element = await show();
    const tabs = current().tabs().length, route = current().route();
    element.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, [key]: true }));
    await vi.waitFor(() => expect(current().tabs()).toHaveLength(tabs + 1));
    expect(current().tabs().at(-1)!.history[0]).toMatchObject(opens());
    expect(current().route()).toEqual(route);
    expect(rightSidebar()).toEqual([]);
    expect(document.querySelector(untouched)).toBeNull();
  },
);
