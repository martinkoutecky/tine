// The conditions of a query as rows (chapter 08). They are read from its text and written into it by the core; only what is still being
// typed is held here.
import { createEffect, createMemo, createRoot, createSignal, For, type JSX, on, onCleanup, Show } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import type { AskedQuery, Builder, Clause, Connect, Core, EditCondition, PageId, Predicate, PropertyKind, Proposal, Subject, TestAs, ValueKind } from "../channel";
import { say, sayCount } from "../speech";
import { nameOf, propertyName, said } from "../surface";
import type { Frame } from "./frame";
import { answerTo, once } from "./leading";
import { ask, boxOf, Choose, givesBack, TextField } from "./parts";
import "./builder.css";

type Field = { readonly field: Subject; readonly label: string; readonly kind: ValueKind; readonly detail?: PropertyKind };
const OF_BLOCKS = ["Task", "Priority", "Content", "Scheduled", "Deadline", "Created", "Modified", "Ref", "DirectRef", "Tag"] as const;
const OF_PAGES = ["Name", "Day", "Namespace", "Journal", "UsedAsTag", "PageTag"] as const;
const DATES: readonly Subject[] = ["Day", "Scheduled", "Deadline", "Created", "Modified"];
const LINKS: readonly Subject[] = ["Ref", "DirectRef", "Tag", "PageTag"];
const TRUTHS: readonly Subject[] = ["UsedAsTag", "Journal"];
const JOINS: readonly Connect[] = ["All", "Any", "NotAll"];
const DAYS = { yesterday: "yesterday", today: "today", tomorrow: "tomorrow", "+7d": "next", "-1m": "past" } as const;

const isDate = (kind: ValueKind): boolean => kind === "Date" || kind === "Datetime";
const same = <T extends AskedQuery | PropertyKind[] | Predicate | Subject | null | undefined>(a: T, b: T): boolean => JSON.stringify(a) === JSON.stringify(b);
const hasValue = (op: TestAs): boolean => op !== "Set" && op !== "Missing";

function fieldOf(field: Subject, detail?: PropertyKind): Field {
  if (typeof field === "string") return { field, kind: DATES.includes(field) ? "Date" : TRUTHS.includes(field) ? "Checkbox" : "Text", label: say(`build.${field}`) };
  const label = "Property" in field ? said(field.Property) : say("build.ofPage", { name: said(field.PageProperty) });
  if (!detail) return { field, label, kind: "Unknown" };
  let kind = say(detail.kind === "Ref" ? "build.RefKind" : `build.${detail.kind}`);
  if (detail.many) kind = say("build.list", { kind });
  if (!detail.declared) kind = say("build.observed", { kind });
  return { field, label: say("build.kind", { name: label, kind }), kind: detail.kind, detail };
}

function testsOf({ field, kind }: Field, isLogseqs: boolean): TestAs[] {
  if (field === "Content") return isLogseqs ? ["Contains", "Matches", "Like", "Regexp", "Equal"] : ["Matches", "Like", "Regexp", "Equal", "Different"];
  if (LINKS.includes(field) || TRUTHS.includes(field)) return ["Equal"];
  const isChosen = field === "Task" || field === "Priority";
  return [
    ...(["Equal", "Different"] as const),
    ...(isDate(kind) || kind === "Number" || kind === "Unknown" ? (["Less", "More", "AtMost", "AtLeast", "Between"] as const) : []),
    ...(!isChosen && ["Text", "Unknown", "Ref"].includes(kind) ? (["Like"] as const) : []),
    ...(field === "Name" ? [] : (["Set", "Missing"] as const)),
  ];
}

/** A field that hands on what was typed with Enter or when it is left. What is being typed in it stays, whatever comes from elsewhere. */
function Typed(props: { label: string; value: string; isNew?: boolean; done: (typed: string) => void; drops?: () => void }): JSX.Element {
  let field!: HTMLInputElement;
  let known = props.value;
  createEffect(on(() => props.value, (now) => {
    if (field.value === known || field !== document.activeElement) field.value = now;
    known = now;
  }));
  if (props.isNew) queueMicrotask(() => (field.focus(), field.select()));
  let sent: string | null = null;
  const hands = (): void => {
    if (field.value === known && !props.isNew || field.value === sent) return;
    props.done((sent = field.value));
  };
  return (
    <TextField
      ref={field}
      label={props.label}
      placeholder={props.label}
      value={known}
      onInput={() => (sent = null)}
      onBlur={() => (document.hasFocus() || !props.isNew) && hands()}
      onKeyDown={(e) => {
        if (e.key !== "Enter" && e.key !== "Escape") return;
        e.preventDefault();
        if (e.key === "Enter") return hands();
        if (field.value === known && !props.isNew) return; // nothing to drop: it closes the builder
        e.stopPropagation();
        field.value = sent = known;
        props.drops?.();
      }}
    />
  );
}

/** What waits for its value, or, without `line`, for the name of a property. `id`: which condition becomes that; 0: a new one. */
type Draft = { readonly id: number; readonly was: Predicate | null; readonly line: Predicate | null };
type OnQuery = { core: Core; frame: Frame; section: number; query: AskedQuery; empty: boolean; text: () => void; close: () => void };

/** Those that have to be what he saw when he changed them. */
function conditionsIn(edit: EditCondition): readonly number[] {
  if ("Put" in edit) return [edit.Put[0]];
  if ("Add" in edit) return edit.Add[0] === null ? [] : [edit.Add[0]];
  if ("Group" in edit) return [edit.Group[0]];
  if ("Move" in edit) return edit.Move;
  if ("Swap" in edit) return edit.Swap;
  if ("Delete" in edit) return [edit.Delete];
  if ("Toggle" in edit) return [edit.Toggle];
  return "Ungroup" in edit ? [edit.Ungroup] : [];
}

export function Conditions(props: OnQuery): JSX.Element {
  let holder!: HTMLDivElement;
  const question = createMemo(() => props.query, undefined, { equals: same });
  const isLogseqs = (): boolean => question().language === "Logseq";
  const [why, explain] = createSignal(false);
  const [message, tell] = createSignal("");
  const [draft, setDraft] = createSignal<Draft | null>(null);
  /** As text, though it could be chosen: the value of which condition, by its number, the second one below zero. */
  const [asText, setAsText] = createSignal<number | null>(null);
  // the rows stay when one of them changes, and with them the focus and what is being typed
  const [read, setRead] = createStore<{ rows: Builder | null }>({ rows: null });
  const building = answerTo(props.core, () => ({ asks: { Building: [question(), why() && props.empty ? "Explain" : "Rows"] }, most: 0 }));
  let isFirst = true;
  createEffect(() => {
    if (building.failed()) return void tell(say("build.failed"));
    if (!building.current()) return;
    const rows = building()?.rows;
    setRead("rows", reconcile(rows && "Conditions" in rows ? rows.Conditions : null, { key: "id" }));
    if (isFirst) queueMicrotask(() => holder.querySelector<HTMLElement>("select, button")?.focus({ preventScroll: true }));
    isFirst = false;
  });

  const known = answerTo(props.core, () => ({ asks: "Kinds", most: 0 }));
  const fields = createMemo((): readonly Field[] => {
    const isOfBlocks = read.rows?.blocks ?? true;
    const rows = known()?.rows;
    const own = rows && "Kinds" in rows ? rows.Kinds : [];
    return [
      ...[...(isOfBlocks ? OF_BLOCKS : []), ...OF_PAGES].map((field) => fieldOf(field)),
      ...own.flatMap((kind) => [...(isOfBlocks ? [fieldOf({ Property: kind.name }, kind)] : []), fieldOf({ PageProperty: kind.name }, kind)]),
    ];
  });
  const all = (from: readonly Clause[] = read.rows?.nodes ?? []): Clause[] => from.flatMap((row) => [row, ...all(row.children)]);
  const lineOf = (id: number): Predicate | null => all().find((row) => row.id === id)?.line ?? null;

  let hasAgreed = false;
  const [isGone, setGone] = createSignal(false);
  onCleanup(() => setGone(true));
  // by the press with which he leaves the last field all this may go, and its page with it: that change is made all the same
  const page = createMemo((before: PageId | undefined) => props.frame.window.pageOf(props.section)?.page ?? before);
  const until = (is: () => boolean): Promise<void> =>
    new Promise((come) => createRoot((end) => createEffect(() => (isGone() || is()) && (end(), come()))));
  /** One change is made after the other, each in the rows as they are after the one before: `last` is the newest, `turn` when the next may begin. */
  let last: Promise<void> = Promise.resolve();
  let turn: Promise<void> = last;
  const inTurn = (does: () => Promise<void>): Promise<void> => {
    const done = turn.then(() => until(() => building.current() || building.failed())).then(does);
    turn = done.catch(() => undefined);
    return done;
  };
  /** What is to be written for this. Null: he was told why not, or doesn't want it. */
  async function proposed(edit: EditCondition): Promise<Proposal | null> {
    const from = question();
    const of = page();
    if (of === undefined || !(building.current() || isGone())) return tell(say(building.failed() ? "build.failed" : "build.changed")), null;
    tell("");
    const answer = await once(props.core, { Building: [from, { Change: [of, edit] }] }, 0, props.frame.window.signal);
    const said = answer && "Proposed" in answer.rows ? answer.rows.Proposed : { Err: "" };
    if ("Err" in said) return tell(said.Err ? say("build.noWords", { part: said.Err }) : say("build.failed")), null;
    if (said.Ok.leaves_logseq && !hasAgreed) {
      hasAgreed = await ask({ title: say("build.leaves"), text: say("build.leavesText"), yes: say("build.leavesYes") });
      if (!hasAgreed) return null;
    }
    if (from !== question()) return tell(say("build.changed")), null;
    return said.Ok;
  }
  /** What a condition says, wherever it stands. */
  const saying = (id: number): string => {
    const row = all().find((one) => one.id === id);
    return row ? JSON.stringify([row.join, row.line, row.words, row.off !== null, row.children.length]) : "";
  };
  /** `edit`: or what it is once the one before is made; null: what it was meant for is no more. `typed`: his own words in it. */
  function change(edit: EditCondition | (() => EditCondition | null), then?: () => void, typed = ""): void {
    const of = typeof edit === "function" ? [] : conditionsIn(edit);
    const said = of.map(saying);
    last = new Promise((come) => {
      void inTurn(async () => {
        const now = typeof edit === "function" ? edit() : of.every((id, i) => saying(id) === said[i]) ? edit : null;
        const from = question();
        const what = now ? await proposed(now) : (tell(say("build.changed")), null);
        if (!what) return void (isGone() && typed.trim() && givesBack(typed)); // nothing here tells him any more
        const { page, block } = what.letters;
        const shown = props.frame.window.wish({ Replace: { parts: [what.letters], text: what.text } }, { Words: { page, blocks: [{ block, print: what.print }] } }, null, isGone() ? null : props.section);
        then?.();
        come();
        if (!shown.refused.length) await until(() => question() !== from);
      }).finally(come);
    });
  }
  /** Before the window closes: what stands in a field goes into the text. */
  const hands = (): Promise<void> => {
    if (holder.contains(document.activeElement)) (document.activeElement as HTMLElement).blur();
    return last;
  };
  props.frame.window.fields.add(hands);
  onCleanup(() => props.frame.window.fields.delete(hands));

  const edits = (id: number, line: Predicate): EditCondition => (id ? { Put: [id, line] } : { Add: [null, line] });
  /** With its value, if it needs one that isn't there. */
  function put(id: number, line: Predicate): void {
    if (line.value || !hasValue(line.op)) return change(edits(id, line));
    const waits = (): void => void setDraft({ id, was: lineOf(id), line });
    if (!isLogseqs() || hasAgreed) return waits();
    // that Logseq has no word for it is asked before he types
    void inTurn(async () => {
      if (await proposed(edits(id, { ...line, value: "x", to: "x" }))) waits();
    });
  }
  function choose(id: number, item: Field): void {
    const op = typeof item.field === "string" ? testsOf(item, isLogseqs())[0]! : "Set";
    put(id, { field: item.field, op, value: hasValue(op) ? first(item) : "", to: "" });
  }
  function first({ field, kind }: Field): string {
    if (field === "Task") return read.rows!.tasks[0]!;
    if (field === "Priority") return "A";
    return isDate(kind) ? "today" : kind === "Checkbox" ? "true" : "";
  }
  function finish(typed: string): void {
    const { id, was, line } = draft()!;
    if (!typed.trim()) return void setDraft(null);
    if (id && !same(was, lineOf(id))) return void (setDraft({ id, was: lineOf(id), line: line && { ...line, value: typed } }), tell(say("build.changed")));
    if (!line) {
      const name = propertyName(typed.trim());
      setDraft(null);
      return choose(id, fieldOf(read.rows!.blocks ? { Property: name } : { PageProperty: name }));
    }
    change(edits(id, { ...line, value: typed, to: line.op === "Between" ? typed : "" }), () => {
      setDraft(null);
      holder.querySelector<HTMLElement>(".adds select")?.focus();
    }, typed);
  }

  const picks = (id: number, now: () => Field | null): JSX.Element => {
    const those = createMemo(() => {
      const own = now();
      return own && !fields().some((one) => same(one.field, own.field)) ? [...fields(), own] : fields();
    });
    return (
      <Choose
        label={say(id ? "build.field" : "build.add")}
        none={id ? undefined : say("build.add")}
        words={[...those().map((one) => one.label), say("build.newKey")]}
        now={those().findIndex((one) => same(one.field, now()?.field))}
        take={(i) => (those()[i] ? choose(id, those()[i]!) : setDraft({ id, was: lineOf(id), line: null }))}
      />
    );
  };

  function choicesOf({ field, kind, detail }: Field): readonly (readonly [value: string, words: string])[] {
    if (field === "Task") return read.rows!.tasks.map((words, i) => [words, i === 0 ? say("build.open") : i === 1 ? say("build.anyTask") : words] as const);
    if (field === "Priority") return ["A", "B", "C", "A B", "A B C"].map((words) => [words, words] as const);
    if (kind === "Checkbox") return [["true", say("build.yes")], ["false", say("build.no")]];
    if (isDate(kind)) return Object.entries(DAYS).map(([value, name]) => [value, say(`build.${name}`)] as const);
    return detail?.choices.map((words) => [words, words] as const) ?? [];
  }

  function Value(it: { row: Clause; line: Predicate; item: Field; end: "value" | "to" }): JSX.Element {
    const key = (): number => (it.end === "to" ? -it.row.id : it.row.id);
    const choices = createMemo(() => choicesOf(it.item));
    const now = (): number => choices().findIndex(([value]) => value === it.line[it.end]);
    // what he typed was meant for this field and this comparison
    const meant = (): Predicate => ({ ...it.line, value: "", to: "" });
    let was = meant();
    // the other end may just be changing: only this one is set
    const takes = (value: string): void => {
      const [id, { field, op }] = [it.row.id, it.line];
      change(() => {
        const line = lineOf(id);
        return line && same(line.field, field) && line.op === op ? { Put: [id, { ...line, [it.end]: value }] } : null;
      }, undefined, value);
    };
    const typed = (value: string): void => {
      if (same(was, meant())) return takes(value);
      was = meant();
      tell(say("build.changed"));
    };
    return (
      <Show
        when={now() >= 0 && asText() !== key()}
        fallback={<span class="typed" onFocusIn={() => (was = meant())}><Typed label={say("build.value")} value={it.line[it.end]} isNew={asText() === key()} done={(value) => (setAsText(null), typed(value))} drops={() => setAsText(null)} /></span>}
      >
        <Choose
          label={it.item.label}
          words={[...choices().map(([, words]) => words), say("build.custom")]}
          now={now()}
          take={(i) => (choices()[i] ? takes(choices()[i]![0]) : setAsText(key()))}
        />
      </Show>
    );
  }

  function Sentence(it: { row: Clause; line: Predicate }): JSX.Element {
    const item = createMemo(() => fields().find((one) => same(one.field, it.line.field)) ?? fieldOf(it.line.field));
    const tests = createMemo(() => {
      const those = testsOf(item(), isLogseqs());
      return those.includes(it.line.op) ? those : [...those, it.line.op];
    });
    const words = (op: TestAs): string => say(isDate(item().kind) && op === "Less" ? "build.before" : isDate(item().kind) && op === "More" ? "build.after" : `build.${op}`);
    const takes = (op: TestAs): void => {
      const value = hasValue(op) ? it.line.value || first(item()) : "";
      put(it.row.id, { ...it.line, op, value, to: op === "Between" ? it.line.to || (isDate(item().kind) ? "+7d" : value) : "" });
    };
    return (
      <>
        {picks(it.row.id, item)}
        <Choose label={say("build.compare")} words={tests().map(words)} now={tests().indexOf(it.line.op)} take={(i) => takes(tests()[i]!)} />
        <Show when={hasValue(it.line.op)}><Value row={it.row} line={it.line} item={item()} end="value" /></Show>
        <Show when={it.line.op === "Between"}>{say("build.through")}<Value row={it.row} line={it.line} item={item()} end="to" /></Show>
        <Show when={item().detail?.wrong}>{(n) => <span class="problem">{sayCount("build.wrong", n())}</span>}</Show>
      </>
    );
  }

  let dragged: Clause | null = null;
  function options(row: Clause, beside: readonly Clause[], button: HTMLElement): void {
    const { nodes, blocks, tasks } = read.rows!;
    const isWithin = (group: Clause): boolean => all([row]).includes(group) || group.children.includes(row);
    const groups = all().filter((group) => group.join && !isWithin(group)).map((group) => ({ id: group.id, n: number(group) }));
    props.frame.menu("clause", say("build.options"), { clause: { row, beside, groups, isWhole: row === nodes[0], state: blocks ? tasks[0]! : null, change } }, boxOf(button));
  }
  /** Groups are counted as one reads. */
  const number = (group: Clause): number => all().filter((row) => row.join).findIndex((row) => row.id === group.id) + 1;

  const Rows = (it: { rows: readonly Clause[] }): JSX.Element => (
    <For each={it.rows}>
      {(row) => (
        <div class="condition">
          <div
            class="clause"
            on:dragover={(e) => dragged && e.preventDefault()}
            on:drop={(e) => {
              if (!dragged) return;
              e.preventDefault();
              change({ Move: [dragged.id, row.id] });
            }}
          >
            <button
              draggable="true"
              aria-label={say("build.options")}
              on:dragstart={(e) => {
                dragged = row;
                e.dataTransfer?.setData("text/plain", "");
              }}
              on:dragend={() => (dragged = null)}
              onClick={(e) => options(row, it.rows, e.currentTarget)}
            >
              ⋯
            </button>
            <Show when={row.join}>
              {(join) => (
                <>
                  <span class="number">{say("build.group.number", { n: number(row) })}</span>
                  <Choose label={say("build.join")} words={JOINS.map((one) => say(`build.${one}`))} now={JOINS.indexOf(join())} take={(i) => change({ Group: [row.id, JOINS[i]!] })} />
                </>
              )}
            </Show>
            <Show when={!row.join && row.line} fallback={<Show when={!row.join}><button class="raw" onClick={() => props.text()}>{row.words}</button></Show>}>
              {(line) => <Sentence row={row} line={line()} />}
            </Show>
            <Show when={row.wrong}>{(wrong) => <span class="problem">{say("build.mistake", { part: wrong().part })}</span>}</Show>
            <Show when={!row.active && !row.wrong && !row.join}><span>{say("build.disabled")}</span></Show>
            <Show when={row.active && read.rows?.counts?.[row.id]}>{(n) => <span class="counts">{say("build.counts", { alone: n()[0], without: n()[1] })}</span>}</Show>
          </div>
          <Rows rows={row.children} />
        </div>
      )}
    </For>
  );

  return (
    <div
      ref={holder}
      class="builder"
      on:keydown={(e) => {
        if (nameOf(e) === "escape") {
          e.preventDefault();
          holder.closest(".query")?.querySelector<HTMLElement>(".build")?.focus();
          props.close();
        }
        if (!(e.ctrlKey || e.metaKey)) e.stopPropagation(); // no letter goes into the text around it
      }}
      on:mousedown={(e) => e.stopPropagation()}
      on:contextmenu={(e) => e.stopPropagation()}
    >
      <Show when={read.rows && !read.rows.opaque && read.rows}>
        {(rows) => (
          <>
            <div class="clause">
              {say("build.find")}
              <Choose label={say("build.what")} words={[say("build.Blocks"), say("build.Pages")]} now={rows().blocks ? 0 : 1} take={(i) => change({ Blocks: i === 0 })} />
              {say("build.where")}
            </div>
            <Rows rows={rows().nodes} />
            <div class="clause adds">
              {picks(0, () => null)}
              <Show when={props.empty && rows().nodes.some((row) => row.active)}>
                <button class="why" onClick={() => explain((was) => !was)}>{say("build.why")}</button>
              </Show>
            </div>
          </>
        )}
      </Show>
      <Show when={draft()} keyed>
        {({ line }) => <Typed label={say(line ? "build.value" : "build.key")} value={line?.value ?? ""} isNew done={finish} drops={() => setDraft(null)} />}
      </Show>
      <Show when={!isLogseqs()}><div>{say("build.logseq")}</div></Show>
      <Show when={message()}><div role="alert" class="problem">{message()}</div></Show>
      <button onClick={() => props.text()}>{say("build.text")}</button>
    </div>
  );
}
