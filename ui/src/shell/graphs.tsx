// The graphs of this computer: to go from one to another, to open a folder or make a new graph, and the window in which one is
// chosen when none is open (chapters 10, 12, 13, 19).
import { createSignal, For, type JSX, onMount, Show } from "solid-js";
import { copyText, whenNotCopied, type Choice, graphs, type Listed } from "../channel";
import { say } from "../speech";
import { holds } from "../surface";
import { tellFailures } from "./parts/press";
import type { ListedGraph } from "./commands/things/listed";
import type { Frame } from "./frame";
import { Above, Action, type Box, boxOf, Buttons, checkedAction, IconButton, openDialog, openPicker, pointOf, TextField } from "./parts";
import "./graphs.css";

/** Who asks for a graph: a window with one, or the one for choosing. */
export interface Asking {
  /** Before he goes to another graph: his notes are in this window. */
  readonly hasGraph: boolean;
  readonly tell: (words: string) => void;
  /** Opens the menu of one in the list. */
  readonly menu: (label: string, on: ListedGraph, at: Box) => void;
  /** The list may be another one now. */
  readonly changed?: () => void;
}
const from = (frame: Frame): Asking => ({ hasGraph: true, tell: (words) => frame.tell(words, "withAPress"), menu: (label, listed, at) => frame.menu("listed", label, { listed }, at) });

/** A window goes to one graph at a time. When it does so instead of staying, it takes no other wish till it is closed. */
let isGoing = false;
async function goes(does: () => Promise<boolean>, refused: (why: string) => void): Promise<boolean> {
  if (isGoing) return refused(say("dialog.busy")), false;
  isGoing = true;
  try {
    isGoing = await does();
    return true;
  } catch (why) {
    isGoing = false;
    refused(String(why));
    return false;
  }
}
export const goTo = (asking: Asking, { folder }: Listed, isNew: boolean): Promise<boolean> =>
  goes(() => graphs.open(folder, isNew), asking.tell);

export const nameOfGraph = (folder: string): string => folder.split(/[\\/]/).filter(Boolean).at(-1) ?? folder;
export const showFolder = (tell: Asking["tell"], folder: string): Promise<void> =>
  graphs.showFolder(folder).catch(() => tell(say("graphs.showFailed", { path: folder })));
export const copyPath = (tell: Asking["tell"], folder: string): Promise<boolean> =>
  copyText(folder).then((ok) => (ok && tell(say("graphs.copied", { path: folder })), ok));

export const whyMissing = ({ stands }: Listed): string | null => (typeof stands === "object" ? stands.Missing : null);

/** `isNamed`: no other has its name, so its folder needs to be told only to who points at it. */
function Drawn(props: { readonly graph: Listed; readonly isNamed?: boolean; readonly menu: (at: Box) => void; readonly pick?: (at: Box) => void }): JSX.Element {
  const missing = whyMissing(props.graph);
  const stands = missing ?? (props.graph.stands === "Here" ? say("graphs.current") : props.graph.stands === "Open" ? say("graphs.openElsewhere") : "");
  const words = (
    <span class="graph" title={props.graph.folder}>
      <span classList={{ here: props.graph.stands === "Here" }}>{props.graph.name}</span> <span classList={{ harm: missing !== null }}>{stands}</span>
      <Show when={!props.isNamed}>
        <span class="folder">{props.graph.folder}</span>
      </Show>
    </span>
  );
  return (
    <>
      <Show when={props.pick} fallback={words}>
        {(pick) => <button onClick={(e) => pick()(boxOf(e.currentTarget))}>{words}</button>}
      </Show>
      <span onMouseUp={(e) => e.stopPropagation() /* else it picks the line */}>
        <IconButton of="more" words={say("graphs.rowMenu", { name: props.graph.name })} does={(e) => props.menu(boxOf(e.currentTarget))} />
      </span>
    </>
  );
}

const menuOf = (asking: Asking, graph: Listed, at: Box): void => asking.menu(say("graphs.rowMenu", { name: graph.name }), { graph, asking }, at);

/** All of them, to go to one: instead of this one, or with Ctrl beside it. At the name of this one, where that is seen. */
export function openGraphs(frame: Frame): void {
  const asking = from(frame);
  const name = document.querySelector(".graph-switch");
  const [listed, setListed] = createSignal<readonly Listed[] | null>(null); // the box is there at once: he types on
  // this one last: so an Enter at once goes to the one before
  graphs.list().then((all) => setListed([...all].sort((a, b) => Number(a.stands === "Here") - Number(b.stands === "Here"))), (why: string) => (setListed([]), asking.tell(why)));
  const others = [
    { words: say("graphs.openExisting"), does: () => openFolder(asking) },
    { words: say("graphs.createNew"), does: () => makeGraph(asking) },
  ];
  const close = openPicker<Listed | (typeof others)[number]>({
    ...(name?.checkVisibility() ? { at: boxOf(name) } : {}),
    hint: say("graphs.search"),
    entries: (typed) => listed() === null ? [] : [...listed()!.filter(({ name, folder }) => holds(`${name} ${folder}`, typed.trim())), ...others],
    none: () => say("list.looking"),
    draw: (line) => ("does" in line ? line.words : <Drawn graph={line} isNamed={listed()!.filter(({ name }) => name === line.name).length === 1} menu={(at) => (close(), menuOf(asking, line, at))} />),
    menu: (line, by) => "does" in line || menuOf(asking, line, pointOf(by)),
    pick(line, by) {
      if ("does" in line) line.does();
      else if (whyMissing(line) !== null) menuOf(asking, line, boxOf(by.target as Element));
      else if (line.stands !== "Here") void goTo(asking, line, line.stands === "Closed" && (by.ctrlKey || by.metaKey));
    },
  });
}

/** What both dialogs have: a folder that can be chosen, whether it opens beside, and why it can't. */
function FolderForm(props: {
  readonly asking: Asking;
  readonly about: string;
  readonly folderIs: string;
  readonly folder: string;
  readonly setFolder: (folder: string) => void;
  readonly chooses: string;
  readonly yes: string;
  readonly does: (folder: string, isNew: boolean, name: string) => Promise<boolean>;
  readonly close: () => void;
  readonly children?: JSX.Element;
  readonly foot?: JSX.Element;
  readonly name?: string;
}): JSX.Element {
  const [isNew, setNew] = createSignal(false);
  const action = checkedAction(() => ({ folder: props.folder, isNew: isNew(), name: props.name ?? "" }));
  /** What he chose there counts, also when he typed a name meanwhile. */
  const choose = async (): Promise<boolean> => {
    const chosen = await graphs.chooseFolder(props.chooses, say("graphs.browseChoose"), say("dialog.cancel"));
    if (chosen === null) return false;
    props.setFolder(chosen);
    return true;
  };
  // whether it can be opened shows only as it is opened: nothing is checked before
  const does = (): Promise<boolean> =>
    action.run(null, async (_, { folder, isNew, name }) => {
      let why: string | null = null;
      await goes(() => props.does(folder, isNew, name), (refused) => (why = refused));
      return why;
    });
  return (
    <div class="graph-form">
      <p class="quiet">{props.about}</p>
      {props.children}
      <div class="labelled">
        <span>{props.folderIs}</span>
        <span class="folder">
          <TextField label={props.folderIs} class="wide" name="folder" autofocus={!props.children} autocomplete="off" spellcheck={false} value={props.folder} onInput={(e) => props.setFolder(e.currentTarget.value)} />
          <Action type="button" does={choose}>
            {say("graphs.browse")}
          </Action>
        </span>
      </div>
      {props.foot}
      <Show when={props.asking.hasGraph}>
        <label>
          <input type="checkbox" onChange={(e) => setNew(e.currentTarget.checked)} /> {say("graphs.newWindowOption")}
        </label>
      </Show>
      <p class="harm" role="alert">
        {action.problem()}
      </p>
      <Buttons yes={props.yes} not={action.busy()} does={does} close={props.close} />
    </div>
  );
}

/** `was`: a graph that isn't where it was, and that he looks for. */
export function openFolder(asking: Asking, was?: Listed): void {
  openDialog(was ? say("graphs.locateTitle", { name: was.name }) : say("graphs.openTitle"), (close) => {
    const [folder, setFolder] = createSignal(was?.folder ?? "");
    return (
      <FolderForm
        asking={asking}
        about={say("graphs.openHint")}
        folderIs={say("graphs.folderLabel")}
        folder={folder()}
        setFolder={setFolder}
        chooses={say("graphs.browseTitle")}
        yes={say("graphs.openYes")}
        does={(folder, isNew) => graphs.open(folder, isNew, was?.drawer)}
        close={close}
      />
    );
  });
}

function makeGraph(asking: Asking): void {
  openDialog(say("graphs.newTitle"), (close) => {
    const [name, setName] = createSignal("");
    const [above, setAbove] = createSignal("");
    onMount(async () => {
      const place = await graphs.placeForNew();
      setAbove((typed) => typed || place);
    });
    const isWindows = (): boolean => /^[a-z]:|^\\\\/i.test(above());
    const whole = (): string => `${above().replace(/[\\/]+$/, "")}${isWindows() ? "\\" : "/"}${name()}`;
    return (
      <FolderForm
        asking={asking}
        about={say("graphs.newHint")}
        folderIs={say("graphs.parentLabel")}
        folder={above()}
        name={name()}
        setFolder={setAbove}
        chooses={say("graphs.parentBrowseTitle")}
        yes={say("graphs.newYes")}
        does={(above, isNew, name) => graphs.make(above, name, isNew)}
        close={close}
        foot={<p class="quiet whole">{name() && above() ? say("graphs.preview", { path: whole() }) : ""}</p>}
      >
        <label>
          <span>{say("graphs.nameLabel")}</span>
          <TextField label={say("graphs.nameLabel")} class="wide" name="name" autofocus autocomplete="off" spellcheck={false} placeholder={say("graphs.namePlaceholder")} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
      </FolderForm>
    );
  });
}

export const openFolderFrom = (frame: Frame): void => openFolder(from(frame));
export const makeGraphFrom = (frame: Frame): void => makeGraph(from(frame));

/** All of the window in which a graph is chosen: at the first start, and when the one that was open last can't be. */
export function Choosing(props: { readonly choice: Choice; readonly menu: Asking["menu"] }): JSX.Element {
  const [listed, setListed] = createSignal<readonly Listed[]>([]);
  const [told, setTold] = createSignal("");
  const load = (): Promise<void> => graphs.list().then((all) => void setListed(all), (why: string) => void setTold(why));
  tellFailures(setTold);
  whenNotCopied(() => setTold(say("notice.notCopied")));
  onMount(load);
  const asking: Asking = { hasGraph: false, tell: setTold, menu: props.menu, changed: load };
  const failed = props.choice.failed;
  return (
    <>
      <main class="choosing">
        <h1>{say(failed?.[0] ? "graphs.start.failedTitle" : "graphs.start.title")}</h1>
        <Show when={failed} fallback={<p class="quiet">{say("graphs.start.lead")}</p>}>
          {(last) => (
            <>
              <p>{last()[0]}</p>
              <p class="harm">{last()[1]}</p>
              <p>
                <Show when={last()[0]}>
                  <Action class="yes" does={() => goes(() => graphs.open(last()[0], false), setTold)}>
                    {say("graphs.start.tryAgain")}
                  </Action>
                </Show>
                <Action does={() => copyText(last().join("\n"))} accepted={() => setTold(say("graphs.start.detailsCopied"))}>{say("graphs.start.copyDetails")}</Action>
              </p>
            </>
          )}
        </Show>
        <p>
          <button classList={{ yes: !failed }} onClick={() => openFolder(asking)}>
            {say("graphs.start.open")}
          </button>
          <button onClick={() => makeGraph(asking)}>{say("graphs.start.create")}</button>
          <Action does={() => goes(() => graphs.guide(null, false).then(() => false), setTold)}>{say("graphs.start.guide")}</Action>
        </p>
        <p class="quiet">{say("graphs.start.guideNote")}</p>
        <p role="status">{told()}</p>
        <Show when={listed().length}>
          <h2>{say("graphs.start.remembered")}</h2>
          <For each={listed()}>
            {(graph) => (
              <div class="graph-line" onContextMenu={(e) => (e.preventDefault(), menuOf(asking, graph, pointOf(e)))}>
                <Drawn graph={graph} menu={(at) => menuOf(asking, graph, at)} pick={(at) => (whyMissing(graph) === null ? void goTo(asking, graph, false) : menuOf(asking, graph, at))} />
              </div>
            )}
          </For>
        </Show>
      </main>
      <Above offers={() => {}} back={() => {}} presses={() => false} />
    </>
  );
}
