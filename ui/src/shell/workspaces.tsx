// Arrangements with names: the line at the top of the left side bar, the list one chooses from, and what it is asked with (chapter 10).
import { createSignal, type JSX, Show } from "solid-js";
import type { Workspace } from "../channel";
import { say } from "../speech";
import { holds, nameKey, pageName } from "../surface";
import type { Frame } from "./frame";
import { ask, type Box, boxOf, Buttons, IconButton, openDialog, openPicker, pointOf, TextField } from "./parts";
import "./graphs.css";
import "./workspaces.css";

/** null: what is open here has no name. */
export const workspaceHere = (frame: Frame): Workspace | null => frame.workspaces().all.find((one) => one.key === frame.workspaces().here) ?? null;
/** What it is called until it has one, and from then on if it is left for another. */
const first = (): string => say("workspaces.first");
const nameHere = (frame: Frame): string => workspaceHere(frame)?.name ?? first();

export function WorkspaceLine(props: { readonly frame: Frame }): JSX.Element {
  const words = (): string => say("workspaces.here", { name: nameHere(props.frame) });
  return (
    <Show when={props.frame.device.workspaces}>
      <button class="workspace-switch" title={words()} aria-label={words()} aria-haspopup="listbox" onClick={() => openWorkspaces(props.frame)}>
        <span class="mark" aria-hidden="true">W</span>
        <span>
          <bdi>{nameHere(props.frame)}</bdi>
        </span>
      </button>
    </Show>
  );
}

function Drawn(props: { readonly of: Workspace; readonly isHere: boolean; readonly menu: (at: Box) => void }): JSX.Element {
  return (
    <>
      <span class="graph">
        <span classList={{ here: props.isHere }}><bdi>{props.of.name}</bdi></span> <span>{props.isHere ? say("workspaces.current") : props.of.is_open ? say("workspaces.elsewhere") : ""}</span>
      </span>
      <span onMouseUp={(e) => e.stopPropagation() /* else it picks the line */}>
        <IconButton of="more" words={say("workspaces.rowMenu", { name: props.of.name })} does={(e) => props.menu(boxOf(e.currentTarget))} />
      </span>
    </>
  );
}

/** That of this window stands last, so an Enter at once goes to the one before. */
export function openWorkspaces(frame: Frame): void {
  const line = document.querySelector(".workspace-switch");
  const isHere = (one: Workspace): boolean => one.key === frame.workspaces().here;
  const all = (): readonly Workspace[] => [...frame.workspaces().all].sort((a, b) => Number(isHere(a)) - Number(isHere(b)));
  const others = [
    { words: say(workspaceHere(frame) ? "workspaces.renameHere" : "command.workspaces/name"), does: () => nameWorkspace(frame) },
    { words: say("command.workspaces/new"), does: () => newWorkspace(frame) },
  ];
  const menuOf = (one: Workspace, at: Box): void => frame.menu("workspace", say("workspaces.rowMenu", { name: one.name }), { workspace: one }, at);
  const close = openPicker<Workspace | (typeof others)[number]>({
    ...(line?.checkVisibility() ? { at: boxOf(line) } : {}),
    hint: say("command.workspaces/choose"),
    entries: (typed) => [...all().filter(({ name }) => holds(name, typed.trim())), ...others.filter(({ words }) => holds(words, typed.trim()))],
    same: (one) => ("does" in one ? one.words : String(one.key)),
    none: () => say("workspaces.none"),
    draw: (one) => ("does" in one ? <span class="stays" classList={{ above: one === others[0] }}>{one.words}</span> : <Drawn of={one} isHere={isHere(one)} menu={(at) => (close(), menuOf(one, at))} />),
    menu: (one, by) => "does" in one || menuOf(one, pointOf(by)),
    pick(one) {
      if ("does" in one) one.does();
      else if (!isHere(one)) frame.wishWorkspace({ Go: { to: one.key, first: first() } });
    },
  });
}

/** `of`: the one that gets the name, which may be the one it has. */
function askName(frame: Frame, { title, about, yes, of = null }: { readonly title: string; readonly about?: string; readonly yes: string; readonly of?: Workspace | null }, does: (name: string) => void): void {
  openDialog(title, (close) => {
    const [name, setName] = createSignal(of?.name ?? "");
    const isTaken = (): boolean => frame.workspaces().all.some((one) => one.key !== of?.key && nameKey(pageName(one.name)) === nameKey(pageName(name().trim())));
    return (
      <>
        <Show when={about}>
          <p class="quiet">{about}</p>
        </Show>
        <label>
          <span>{say("workspaces.name")}</span>
          <TextField label={say("workspaces.name")} class="wide" name="workspace" autofocus autocomplete="off" spellcheck={false} value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
        <p class="harm" role="alert">
          {isTaken() ? say("workspaces.taken") : ""}
        </p>
        <Buttons
          yes={yes}
          not={!name().trim() || isTaken()}
          close={close}
          does={() => (does(name().trim()), true)}
        />
      </>
    );
  });
}

/** What is open here gets a name, or another one. */
export function nameWorkspace(frame: Frame): void {
  const here = workspaceHere(frame);
  if (here) return renameWorkspace(frame, here);
  askName(frame, { title: say("workspaces.nameTitle"), about: say("workspaces.nameAbout"), yes: say("workspaces.nameYes") }, (name) => frame.wishWorkspace({ Name: name }));
}
export const newWorkspace = (frame: Frame): void =>
  askName(frame, { title: say("workspaces.newTitle"), about: say("workspaces.newAbout", { name: nameHere(frame) }), yes: say("workspaces.newYes") }, (name) => frame.wishWorkspace({ New: { name, first: first() } }));
export const renameWorkspace = (frame: Frame, of: Workspace): void =>
  askName(frame, { title: say("workspaces.renameTitle", { name: of.name }), yes: say("workspaces.renameYes"), of }, (name) => frame.wishWorkspace({ Rename: { key: of.key, name } }));
export async function deleteWorkspace(frame: Frame, { key, name, is_open }: Workspace): Promise<boolean> {
  const text = say(is_open ? "workspaces.deleteOpen" : "workspaces.deleteText");
  const isMeant = await ask({ title: say("workspaces.deleteTitle", { name }), text, yes: say("workspaces.deleteYes"), harms: true });
  if (isMeant) frame.wishWorkspace({ Delete: key });
  return isMeant;
}
