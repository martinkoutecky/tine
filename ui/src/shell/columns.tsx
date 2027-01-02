// A column of a table as a whole (chapter 09; design/24): a new one, another name, and off with it. Both of these are done in all rows of the
// answer that have it, and he is told before how many they are; the core does it in just these.
import { lifetime } from "./parts/press";
import { createSignal, type JSX, onMount, Show as When } from "solid-js";
import type { Arranged, Field, InColumn, PropertyName } from "../channel";
import { say, sayCount, sayList } from "../speech";
import { propertyName, said } from "../surface";
import type { Frame } from "./frame";
import { once } from "./leading";
import { chooseField, type ShownQuery } from "./look";
import { Buttons, checkedAction, openDialog, TextField } from "./parts";

/** More than any graph has. */
const ALL = 1_000_000_000;

/** A table whose look he can change. */
export interface TableQuery extends ShownQuery {
  /** The column has gone: it is not kept for having been seen. */
  readonly forget: (field: Field) => void;
}

interface Rows {
  readonly all: readonly InColumn[];
  readonly where: string;
}

/** All that is found and has the property; null: that can't be said, so nothing may be done. */
async function rowsWith(query: TableQuery, name: PropertyName, leavesInside = false, place: AbortSignal): Promise<Rows | null> {
  const answer = await once(query.core, { InColumn: [query.asked(), name] }, ALL, place);
  if (!answer || !("InColumn" in answer.rows)) return null;
  const all = answer.rows.InColumn.filter((row) => !leavesInside || !row.inside);
  const inside = answer.rows.InColumn.length - all.length;
  const pages = sayCount("seek.pages", new Set(all.map((row) => row.page)).size);
  const blocks = all.filter((row) => row.block !== null).length;
  const count = !all.length ? say("column.nowhere") : blocks ? say("column.where", { blocks: sayCount("seek.blocks", blocks), pages }) : say("column.wherePages", { pages });
  const where = inside ? `${count} ${sayCount("column.inside", inside)}` : count;
  const unread = answer.not_read.map((page) => said(page.name));
  return { all, where: unread.length ? `${where} ${say("column.notRead", { pages: sayList(unread) })}` : where };
}

/** Says how many there are, and then does it; while it is refused the dialog stays and says why. `does` answers with the reason. */
function openOver(query: TableQuery, name: PropertyName, what: { readonly title: string; readonly text?: string; readonly yes: string; readonly harms?: boolean; readonly typed?: () => string | null; readonly input?: () => JSX.Element; /** What stands within another result is in no row. */ readonly leavesInside?: boolean; readonly check?: (to: string, signal: AbortSignal) => Promise<string | null>; readonly does: (rows: readonly InColumn[], to: string) => Promise<string | null> }): void {
  openDialog(what.title, (close) => {
    const [rows, setRows] = createSignal<Rows | null | undefined>();
    const place = lifetime();
    onMount(() => void rowsWith(query, name, what.leavesInside, place).then(setRows));
    const to = (): string | null => (what.typed ? what.typed() : "");
    const action = checkedAction(() => {
      const [now, name] = [rows(), to()];
      return now && name !== null ? { all: now.all, name } : null;
    });
    const does = (): Promise<boolean> => {
      return action.run(async ({ name }, signal) => what.check?.(name, signal), async (problem, { all, name }) => {
        if (problem) return problem;
        return what.does(all, name);
      });
    };
    return (
      <>
        {what.input?.()}
        <p>
          {rows() === undefined ? say("column.counting") : rows()?.where ?? say("column.failed")} {what.text}
        </p>
        <When when={action.problem()}>
          <p class="problem" role="alert">
            {action.problem()}
          </p>
        </When>
        <Buttons yes={what.yes} harms={what.harms ?? false} not={!rows() || to() === null || action.busy()} close={close} does={does} />
      </>
    );
  });
}

export function rename(frame: Frame, query: TableQuery, old: PropertyName): void {
  const within = query.asked().within;
  if (!within) return;
  const [page, block] = within;
  const [typed, setTyped] = createSignal(said(old));
  openOver(query, old, {
    title: say("column.renameAsk", { field: said(old) }),
    yes: say("column.renameYes"),
    typed: () => (typed().trim() === "" || propertyName(typed()) === old ? null : typed().trim()),
    input: () => <TextField type="text" class="wide" autofocus autocomplete="off" spellcheck={false} label={say("column.newName")} value={typed()} onFocus={(e) => e.currentTarget.select()} onInput={(e) => setTyped(e.currentTarget.value)} />,
    check: async (to, signal) => {
      const name = propertyName(to);
      const used = await rowsWith(query, name, false, signal);
      if (!used) return say("column.failed");
      if (used.all.length) return sayCount("column.isUsed", used.all.length, { name: said(name) });
      return null;
    },
    does: async (rows, to) => {
      const name = propertyName(to);
      const why = await frame.drafts.hear({ RenameField: { rows: rows.map(({ page, block }) => ({ page, block })), old, new: name, page, block } });
      if (why === null) query.forget({ Property: old });
      return why;
    },
  });
}

export function remove(frame: Frame, query: TableQuery, name: PropertyName): void {
  const within = query.asked().within;
  if (!within) return;
  const [page, block] = within;
  const field: Field = { Property: name };
  openOver(query, name, {
    title: say("column.deleteAsk", { field: said(name) }),
    text: say("column.deleteText"),
    yes: say("column.deleteYes"),
    harms: true,
    leavesInside: true,
    does: async (rows) => {
      const cells = rows.map(({ page, block, was }) => ({ page, block, field, was, or: null, to: "" }));
      const why = await frame.drafts.hear({ SetCells: { cells, off: { page, block, name } } });
      if (why === null) query.forget(field);
      return why;
    },
  });
}

/** All that stand, in this order. */
function putColumns(query: TableQuery, now: Arranged, these: readonly Field[]): void {
  query.change(query.isUnder && !now.chosen ? { Fields: [...these] } : { Columns: { these: [...these], as_logseq: now.plain.view === "Table" } });
}

/** One more, behind those that stand: nothing is written in a row before he writes there. */
export function addColumn(query: TableQuery): void {
  const now = query.arranged();
  if (!now) return;
  const these = now.chosen ?? now.columns;
  chooseField(query, say("command.field/new"), (field) => putColumns(query, now, [...these, field]), these);
}
