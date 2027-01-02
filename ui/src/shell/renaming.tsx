// Renaming a page (chapter 04): asked for by its menu or by a command. The core does it, with all links and the pages under
// it, and refuses it if something is to be asked first: that links use the new name already, or a page has it.
import { createSignal, For } from "solid-js";
import type { PageName, Reason, What } from "../channel";
import { say, sayCount } from "../speech";
import { type DrawBox, pageName, said } from "../surface";
import { boxed } from "./entries";
import type { Frame, Here } from "./frame";
import { isSamePage, ownName, some } from "./names";
import { ask, asked, Buttons, openDialog, submission, TextField, WrittenLine } from "./parts";
import "./renaming.css";

export async function renamePage(frame: Frame, name: PageName): Promise<boolean> {
  const standing = await frame.window.standing(name, frame.signal);
  if (!standing) return false;
  const { page, isDay } = standing;
  // of a link by another name of the page, that name is meant
  const isAlias = !isDay && !isSamePage(name, standing.name);
  const text = (): string => (isDay ? say("page.moveNotes") : isAlias ? say("page.renameAlias", { page: said(standing.name) }) : say("page.renameText"));
  const title = isAlias ? said(name) : ownName(standing.name);
  return asked(() => say(isDay ? "page.moveNotesAsk" : "page.renameAsk", { page: title }), (close, accepted) => {
    const [typed, setTyped] = createSignal(isDay ? "" : title);
    const wanted = (): string => typed().trim();
    const isNone = (): boolean => !wanted() || wanted() === title;
    const does = async (place: AbortSignal): Promise<boolean> => {
      const to = pageName(wanted());
      if (isDay) return rename(frame, { MoveNotes: { page, to: await frame.window.page(to, place) } });
      const what: What = isAlias ? { RenameAlias: { page, alias: name, name: to, is_sure: false } }
        : { RenamePage: { page, name: to, is_sure: false, into: [], takes_alias: false, had: null } };
      return rename(frame, what);
    };
    return (
      <>
        <TextField
          type="text"
          class="wide"
          autocomplete="off"
          spellcheck={false}
          label={say("page.newName")}
          value={typed()}
          onFocus={(e) => e.currentTarget.select()}
          onInput={(e) => setTyped(e.currentTarget.value)}
        />
        <p class="note">{text()}</p>
        <Buttons yes={say(isDay ? "page.moveNotesYes" : "page.renameYes")} does={does} accepted={accepted} close={close} not={isNone()} />
      </>
    );
  });
}

/** Two files say the same name (chapter 04): he says which of them takes the other in. */
export async function mergeFiles(frame: Frame, one: PageName, other: PageName, place: AbortSignal): Promise<boolean> {
  const [here, there] = await Promise.all([frame.window.standing(one, place), frame.window.standing(other, place)]);
  if (!here || !there) return false;
  const name = pageName(ownName(one));
  openDialog(() => say("page.filesAsk", { page: said(name) }), (close) => {
    const submit = submission(close);
    return <>
      <p>{say("page.filesText")}</p>
      <For
        each={[
          [here, there],
          [there, here],
        ]}
      >
        {([into, goes]) => (
          <p>
            <button
              type="button"
              onClick={() => submit(() => rename(frame, { RenamePage: { page: goes!.page, name, is_sure: true, into: [into!.page], takes_alias: false, had: null } }))}
            >
              {say("page.filesInto", { file: into!.file ?? said(into!.name), other: goes!.file ?? said(goes!.name) })}
            </button>
          </p>
        )}
      </For>
      <div class="buttons">
        <button type="button" autofocus onClick={close}>
          {say("dialog.cancel")}
        </button>
      </div>
    </>;
  });
  return true;
}

/** A title is renamed where it stands: by Enter, or as one goes elsewhere (chapter 04). */
export const writtenTitle = (frame: Frame, section: number, page: PageName, end: () => void): DrawBox =>
  boxed(52, () => {
    const given = frame.window.pageOf(section)?.page;
    const hands = (words: string): void => {
      const name = words.trim();
      if (name && name !== ownName(page) && given !== undefined) frame.window.wish({ RenamePage: { page: given, name: pageName(name), is_sure: false, into: [], takes_alias: false, had: null } }, "Nothing", null, null);
    };
    const does = (words: string | null): void => {
      end();
      if (words !== null) hands(words);
    };
    return (
      <div class="written-title">
        <WrittenLine words={ownName(page)} label={say("page.newName")} gone={() => ({ hands })} end={does} />
      </div>
    );
  });

/** The page to which the link at the cursor leads, or this other name of it. */
export function renameLinked(frame: Frame, { column }: Here): false | Promise<boolean> {
  const pages = column.aims.links().flatMap(({ link }) => ("page" in link ? [link.page] : []));
  return pages.length === 1 && renamePage(frame, pages[0]!);
}

/** A name can require another question. Its answer belongs to the original submission. */
const rename = (frame: Frame, what: What): Promise<boolean> =>
  frame.window.accept(what, (why) => aboutName(frame, why));

export function askAboutNames(frame: Frame, refused: readonly Reason[]): readonly Reason[] {
  return refused.filter((why) => aboutName(frame, why) === null);
}

function aboutName(frame: Frame, reason: Reason): Promise<boolean> | null {
  if (typeof reason === "string") return null;
  if ("NameIsLinked" in reason) {
    const { again, name, links, on } = reason.NameIsLinked;
    return ask(() => ({ title: say("page.renameLinked", { name: said(name) }), text: sayCount("page.renameLinks", links, { pages: some(on) }), yes: say("page.renameYes") }),
      () => rename(frame, again));
  }
  if ("WouldMerge" in reason) {
    const { again, names } = reason.WouldMerge;
    return ask(() => ({ title: sayCount("page.mergeAsk", names.length, { pages: some(names) }), text: say("page.mergeText"), yes: say("page.mergeYes") }),
      () => rename(frame, { RenamePage: again }));
  }
  if (!("NameIsAlias" in reason)) return null;
  const { of, merge, take } = reason.NameIsAlias;
  return asked(() => say("page.aliasAsk", { name: said(merge.name), page: said(of) }), (close, accepted) => {
    const submit = submission(close);
    return <>
      <p>{say("page.aliasText")}</p>
      <p>
        <button type="button" onClick={() => submit(() => rename(frame, { RenamePage: take }), accepted)}>
          {say("page.aliasTake")}
        </button>
      </p>
      <Buttons yes={say("page.mergeYes")} does={() => rename(frame, { RenamePage: merge })} accepted={accepted} close={close} />
    </>;
  });
}
