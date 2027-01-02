// The box in which a computed column or the filter of an answer is written (chapter 09): one text, and what is picked is put in
// it where the cursor stands. So whatever he typed stays, also what nobody here can read.
import { createMemo, createSignal, Show } from "solid-js";
import type { Field, PropertyName } from "../channel";
import { say } from "../speech";
import { formulaLiteral, formulaName, formulaSource, propertyName, said } from "../surface";
import type { Frame } from "./frame";
import { nameOfField, type ShownQuery } from "./look";
import { Buttons, Choose, open, TextField } from "./parts";
import "./computed.css";

const COMPARISONS = [["Equal", "=="], ["Different", "!="], ["Less", "<"], ["AtMost", "<="], ["More", ">"], ["AtLeast", ">="]] as const;
const VALUES = ["true", "false", "null", "today()", "now()"];
const OF_BLOCKS: readonly Field[] = ["State", "Priority", "Scheduled", "Deadline"];

/** As a formula has it. */
const inFormula = (field: Field): string => (typeof field === "string" ? said(propertyName(field)) : "Property" in field ? said(field.Property) : `formula.${said(field.Formula)}`);

/** `first`: what is changed: a column, null for the filter, or a column that is to come. */
export function computed(frame: Frame, query: ShownQuery, first: PropertyName | null | "new" = null): void {
  const { looks: { expressions }, within, text } = query.asked();
  if (!within) return;
  const [page, block] = within;
  const of_pages = query.ofPages();
  const formulas = expressions.flatMap(({ name }) => name ?? []);
  const available = (): readonly Field[] => query.arranged()?.available.filter((field) => typeof field !== "string" && "Property" in field) ?? [];
  const fields: readonly Field[] = [...(of_pages ? [] : OF_BLOCKS), "Tags", "Page", ...available(), ...formulas.map((Formula): Field => ({ Formula }))];
  const all = [null, ...formulas, "new"] as const;
  const title = say("command.query/computed");

  const [what, setWhat] = createSignal<PropertyName | null | "new">(first);
  const [typedName, setTypedName] = createSignal("");
  const was = (): string | null => expressions.find(({ name }) => name === what())?.source ?? null;
  const [source, setSource] = createSignal(was() ?? "");
  const name = (): PropertyName | null => (what() === "new" ? formulaName(typedName()) ?? null : (what() as PropertyName | null));
  const isChanged = (): boolean => typedName() !== "" || source() !== (was() ?? "");
  const noName = (): string | null => {
    if (what() !== "new") return null;
    const its = name();
    if (its === null) return say("computed.invalid");
    const taken = [...(["Title", ...OF_BLOCKS, "Tags", "Page"] as string[]).map((own) => propertyName(own)), ...formulas, ...available().map((field) => (field as { readonly Property: PropertyName }).Property)];
    return taken.includes(its) ? say("computed.used") : null;
  };
  const left = () => (isChanged() ? { row: text || title, field: what() === null ? say("computed.filter") : typedName() || (name() ? said(name()!) : title), text: source() } : null);
  const leave = (): void => {
    const draft = left();
    const to = formulaSource(source());
    if (draft) void frame.drafts.leaveBox(draft, noName() ?? { SetAnswerLook: { page, block, of_pages, change: { Expression: { name: name(), was: was(), source: to || (what() === "new" ? "" : null) } } } });
  };

  const close = open({
    kind: "small",
    label: title,
    closed: (by) => {
      frame.drafts.box = null;
      if (by !== "escape" && !isGivenUp) leave();
      else frame.changed();
    },
    view: (close) => {
      const stands = createMemo(() => formulaSource(source()));
      let area!: HTMLTextAreaElement;
      const typed = (): void => (setSource(area.value), frame.changed());
      const choose = (at: number): void => {
        setWhat(() => all[at]!);
        setSource((area.value = was() ?? ""));
        area.focus();
      };
      const insert = (words: string, back = 0): void => {
        area.setRangeText(words, area.selectionStart, area.selectionEnd, "end");
        area.setSelectionRange(area.selectionEnd - back, area.selectionEnd - back);
        area.focus();
        typed();
      };
      const quote = (): void => {
        const part = area.value.slice(area.selectionStart, area.selectionEnd);
        insert(formulaLiteral(part), part ? 0 : 1);
      };
      const inserts = (words: string, put: () => void) => <button class="quiet" type="button" onClick={put}>{words}</button>;
      return (
        <div class="dialog computed">
        <form onSubmit={(e) => e.preventDefault()}>
          <h2>{title}</h2>
          {/* another one only when this one is saved or given up */}
          <fieldset disabled={isChanged()}>
            <Choose label={say("computed.edit")} words={all.map((one) => (one === null ? say("computed.filter") : one === "new" ? say("command.field/new-computed") : said(one)))} now={all.indexOf(what())} take={choose} />
          </fieldset>
          <Show when={what() === "new"}>
            <TextField class="wide" data-begins autofocus autocomplete="off" spellcheck={false} label={say("computed.name")} placeholder={say("computed.name")} onInput={(e) => (setTypedName(e.currentTarget.value), frame.changed())} onKeyDown={(e) => e.key === "Enter" && (e.preventDefault(), area.focus())} />
            <Show when={typedName() && noName()}>{(why) => <p class="problem">{why()}</p>}</Show>
          </Show>
          <TextField lines
            data-begins
            autofocus
            ref={area}
            rows={3}
            dir="ltr"
            spellcheck={false}
            label={say("computed.source")}
            value={source()}
            onInput={typed}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.shiftKey) return;
              e.preventDefault();
              close();
            }}
          />
          <Show when={stands().replace(/\s+/g, " ") !== source().trim().replace(/\s+/g, " ")}>
            <p>{say("computed.preview", { source: stands() })}</p>
          </Show>
          <div class="inserts">
            <Choose label={say("build.field")} none={say("build.field")} words={fields.map(nameOfField)} now={-1} take={(at) => insert(inFormula(fields[at]!))} />
            <Choose label={say("build.compare")} none={say("build.compare")} words={COMPARISONS.map(([key]) => say(`build.${key}`))} now={-1} take={(at) => insert(` ${COMPARISONS[at]![1]} `)} />
            <Choose label={say("computed.value")} none={say("computed.value")} words={VALUES} now={-1} take={(at) => insert(VALUES[at]!)} />
            {inserts(say("computed.quote"), quote)}
            {inserts(say("computed.if"), () => insert("if("))}
            {inserts(say("computed.then"), () => insert(", "))}
            {inserts(say("computed.else"), () => insert(", "))}
            {inserts(say("computed.end"), () => insert(")"))}
          </div>
          <Buttons yes={say("computed.save")} does={() => true} close={close} cancel={() => ((isGivenUp = true), close())} />
        </form>
        </div>
      );
    },
  });
  let isGivenUp = false;
  frame.drafts.box = { left, close };
}
