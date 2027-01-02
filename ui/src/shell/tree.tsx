// Names with slashes as a tree (chapter 04): for the list of all pages, under a page, and where a text says `{{namespace Name}}`.
import { createMemo, For, type JSX, Show as When } from "solid-js";
import type { Core, Name, PageName as Page } from "../channel";
import { say, sayCount } from "../speech";
import { nameKey, pageName, said } from "../surface";
import { inText, PageName } from "./entries";
import type { Frame } from "./frame";
import { answerTo } from "./leading";
import "./tree.css";

/** A name in the tree: the pages under it, and itself if it is one. */
export interface Node {
  readonly full: Page;
  readonly last: string;
  self: Name | null;
  readonly under: Map<string, Node>;
  /** So many names lie under it. */
  count: number;
}

export function treeOf(names: readonly Name[]): Map<string, Node> {
  const top = new Map<string, Node>();
  for (const name of names) {
    let level = top;
    let node: Node | undefined;
    const parts = said(name.name).split("/");
    parts.forEach((part, i) => {
      const key = nameKey(pageName(part));
      node = level.get(key);
      if (!node) level.set(key, (node = { full: pageName(parts.slice(0, i + 1).join("/")), last: part, self: null, under: new Map(), count: 0 }));
      if (i < parts.length - 1) node.count++;
      level = node.under;
    });
    node!.self = name;
  }
  return top;
}

/** `names`: those under `under`. What is no page itself, but has some under it, stands there too. */
export function Tree(props: { readonly frame: Frame; readonly under: Page; readonly names: readonly Name[] }): JSX.Element {
  const top = createMemo(() => {
    const parts = said(props.under).split("/");
    return parts.reduce((level, part) => level.get(nameKey(pageName(part)))?.under ?? new Map<string, Node>(), treeOf(props.names));
  });
  return <Level frame={props.frame} nodes={[...top().values()]} />;
}

function Level(props: { readonly frame: Frame; readonly nodes: readonly Node[] }): JSX.Element {
  return (
    <ul class="tree">
      <For each={props.nodes}>
        {(node) => (
          <li>
            <PageName frame={props.frame} name={node.full} words={node.last} missing={!node.self?.page} />
            <When when={node.under.size}>
              <Level frame={props.frame} nodes={[...node.under.values()]} />
            </When>
          </li>
        )}
      </For>
    </ul>
  );
}

/** So many names a tree in a text shows. */
const MOST = 300;

/** In the place of `{{namespace Name}}`. */
export function drawTree(frame: Frame, core: Core, under: Page, box: HTMLElement, isHigh: (pixels: number) => void): () => void {
  const view = (): JSX.Element => {
    const answer = answerTo(core, () => ({ asks: { Pages: { under } }, most: MOST }));
    const names = (): readonly Name[] => {
      const rows = answer()?.rows;
      return rows && "Names" in rows ? rows.Names : [];
    };
    return (
      <>
        <PageName frame={frame} name={under} />
        <Tree frame={frame} under={under} names={names()} />
        <When when={answer() && !names().length}>
          <span class="none">{say("tree.none")}</span>
        </When>
        <When when={answer()?.more}>{(more) => <span class="none">{sayCount("tree.more", more())}</span>}</When>
      </>
    );
  };
  return inText(box, isHigh, Object.assign(document.createElement("span"), { className: "names-under" }), view);
}
