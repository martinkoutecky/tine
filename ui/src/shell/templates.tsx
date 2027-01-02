// Templates (chapter 05): a block becomes one by getting a name, and a copy is inserted by that name. What a copy says, and
// whether a name is free, only the core knows; here is what one is asked.
import { createSignal, type JSX, Show } from "solid-js";
import { say } from "../speech";
import type { BlockId, PageName, What } from "../channel";
import { type Aim, type Column, nameKey, pageName, said } from "../surface";
import type { Frame } from "./frame";
import { reasonOf } from "./matters";
import { once } from "./leading";
import { Buttons, checkedAction, openDialog, submission, TextField } from "./parts";
import { pickTemplate } from "./search";
import "./templates.css";
import "./choices.css";

const isSame = (a: string, b: string): boolean => nameKey(pageName(a)) === nameKey(pageName(b));

/** A sample of what is filled in; it stands in one piece. */
const SAMPLE = /(<%.*?%>)/;

/** Goes where pasted blocks go, for the cursor or the selection of when the list was opened. */
export function insertTemplate(column: Column, aim: Aim, frame: Frame): false | Promise<boolean> {
  const { on } = aim;
  const spot = on?.at?.spot;
  if (!on || !(spot || on.blocks.length)) return false;
  const at = spot ? { Spot: spot } : { Blocks: { page: on.page, blocks: [...on.blocks] } };
  return new Promise((answer) => {
    pickTemplate(
      frame,
      (name) => answer(column.act({ what: () => ({ InsertTemplate: { at, name } }) }, aim)),
      {
        after: (keys) => column.presses(keys),
        closed: () => answer(false), // after a choice it says nothing more
      },
    );
  });
}

/** One block, with what stands under it. */
export function makeTemplate(column: Column, aim: Aim, frame: Frame): false | Promise<boolean> {
  const on = aim.whole ?? aim.on;
  const [block, ...others] = on?.blocks ?? [];
  const own = on && block !== undefined ? column.inRow.templateOf({ section: on.section, block }) : null;
  if (!on || block === undefined || others.length || !own) return false;
  return new Promise((answer) => {
    const view = (close: () => void): JSX.Element => {
      const [name, setName] = createSignal(own.name ?? "");
      const [withParent, setWithParent] = createSignal(own.with_parent);
      type Conflict = { readonly name: string; readonly page: PageName; readonly block: BlockId };
      const fields = () => ({ name: name().trim(), withParent: withParent() });
      const action = checkedAction<ReturnType<typeof fields>, Conflict | string>(fields);
      const taken = (): Conflict | null => {
        const why = action.problem();
        return typeof why === "string" ? null : why;
      };
      const submit = submission(close);
      const accepted = (): void => answer(true);
      const does = (): Promise<boolean> => {
        return action.run(async ({ name }, signal) => {
          if (own.name !== null && isSame(name, own.name)) return null;
          const found = await once(frame.core, { TemplateNamed: { name } }, 1, signal);
          if (!found) return say("dialog.checkFailed");
          const other = "Blocks" in found.rows ? found.rows.Blocks[0] : undefined;
          return other?.blocks[0] ? { name, page: other.name, block: other.blocks[0].block } : null;
        }, (why, value) => why ?? makes(value.name, value.withParent));
      };
      const makes = async (name: string | null, with_parent: boolean): Promise<string | null> => {
        if (column.signal.aborted || !column.aims.hasStill(aim)) return say("command.notHere");
        column.settle();
        const then: What = { MakeTemplate: { page: on.page, block, name, with_parent } };
        const why = await frame.window.wishToHear(aim.instead ? { Instead: { letters: aim.instead, then } } : then, undefined, on.section);
        return why === null ? null : reasonOf(why);
      };
      return (
        <>
          <TextField type="text" class="wide" autofocus autocomplete="off" spellcheck={false} label={say("template.name")} placeholder={say("template.name")} value={own.name ?? ""} onInput={(e) => setName(e.currentTarget.value)} />
          <Show when={typeof action.problem() === "string"}><p role="alert">{String(action.problem())}</p></Show>
          <Show when={taken()}>
            {(other) => (
              <p role="alert">
                {say("refused.TemplateIsTaken", { name: other().name, page: said(other().page) })}{" "}
                <button
                  type="button"
                  onClick={() => {
                    const { page, block } = other();
                    close();
                    frame.goToBlock(page, block, "here");
                  }}
                >
                  {say("notice.goThere")}
                </button>
              </p>
            )}
          </Show>
          <Show when={own.has_children || !own.with_parent}>
            <div class="choices" role="radiogroup" aria-label={say("template.what")} onMouseDown={(e) => e.preventDefault() /* the name keeps the keys, and Enter makes it */}>
              <button type="button" role="radio" aria-checked={withParent()} onClick={() => setWithParent(true)}>
                {say("template.whole")}
              </button>
              <button type="button" role="radio" aria-checked={!withParent()} onClick={() => setWithParent(false)}>
                {say("template.children")}
              </button>
            </div>
          </Show>
          <p>{say("template.blanks").split(SAMPLE).map((part) => (part.startsWith("<%") ? <span class="whole">{part}</span> : part))}</p>
          <Show when={own.name !== null}>
            <p>
              <button type="button" disabled={action.busy()} onClick={() => submit(() => action.run(null, () => makes(null, withParent())), accepted)}>
                {say("template.none")}
              </button>
            </p>
          </Show>
          <Buttons yes={say("template.make")} does={does} accepted={accepted} close={close} not={!name().trim() || action.busy()} />
        </>
      );
    };
    openDialog(say("template.title"), view, () => {
      queueMicrotask(() => answer(false)); // after another answer it says nothing more
    });
  });
}
