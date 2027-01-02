// Every command, including the ones only a menu offers. The only draft is the recording in the top dialog.
import { createMemo, createSignal, For, type JSX, Show, untrack } from "solid-js";
import { compareWords, say, sayList } from "../../speech";
import { holds, isHeld, nameOf } from "../../surface";
import { type AnyCommand, type AnyName, commands, isAdded, wordsOf as words } from "../commands";
import type { Do } from "../do";
import { type Binding, readable } from "../keys";
import { commandWords } from "../palette";
import { Buttons, Icon, IconButton, open, submission } from "../parts";
import { inOrder } from "../ranking";
import "./shortcuts.css";

/** `typed`: what they are searched by. */
export function Shortcuts(props: { readonly all: Do; readonly typed: string }): JSX.Element {
  const { all } = props;
  const typed = (): string => props.typed;
  // As they were when this opened: a row stays in its place while its keys change.
  const had = new Map<AnyName, boolean>();
  const hasKeys = (c: AnyCommand): boolean => {
    if (!had.has(c.name)) had.set(c.name, all.keys().row(c.name).bindings.length > 0);
    return had.get(c.name)!;
  };
  const sorted = createMemo(() => {
    const now = [...commands().values(), ...all.keys().gone];
    return untrack(() => now.sort((a, b) => Number(hasKeys(b)) - Number(hasKeys(a)) || compareWords(words(a), words(b))));
  });
  const basics = [say("keys.basics"), say("keys.menus"), say("keys.paste", { paste: readable("mod+v"), menu: readable("shift+f10"), start: readable("mod+home"), end: readable("mod+end") })];
  const found = createMemo(() => sorted().filter((c) => {
    if (!typed()) return true;
    const keys = all.keys().row(c.name).bindings.map((b) => b.text + " " + readable(b.text)).join(" ");
    return holds([commandWords(c), c.name, keys, c.fixed ? say("keys.fixed") : ""].join(" "), typed()) || inOrder(words(c), typed());
  }));
  return (
    <div class="shortcuts">
      <div class="bindings">
        <p>{say("settings.shortcuts")} {say("settings.graph")}</p>
        <Show when={all.keys().unreadable}>
          <p class="warning" role="status">{say("keys.unreadable")}</p>
        </Show>
        <Show when={all.keys().problems.length}>
          <div class="warning" role="status">{say("keys.unread")}
            <For each={all.keys().problems}>{(problem) => <div>{[words(problem.command), problem.key, say(problem.why)].filter(Boolean).join(" — ")}</div>}</For>
          </div>
        </Show>
        <Show when={all.keys().unknown.length}>
          <p>{say("keys.unknown", { ids: sayList(all.keys().unknown) })}</p>
        </Show>
        <For each={found()} fallback={<p class="none">{say("palette.none")}</p>}>
          {(c) => <CommandKeys c={c} all={all} />}
        </For>
        <Show when={!typed() || holds([say("keys.fixedTitle"), ...basics].join(" "), typed())}>
          <h2>{say("keys.fixedTitle")}</h2>
          <For each={basics}>{(line) => <p>{line}</p>}</For>
        </Show>
      </div>
    </div>
  );
}

function Clash(props: { binding: Binding }): JSX.Element {
  const b = props.binding;
  const conflict = (other: Binding, win: boolean): string => {
    if (other.command === b.command && b.text === other.text) return say("keys.same");
    return say(win ? "keys.wins" : "keys.taken", { key: readable(other.text), command: words(other.command) });
  };
  return <div class="warning">
    {b.fault ? say(b.fault) : b.lostTo && conflict(b.lostTo, false)}
    <For each={b.wins}>{(other) => <div>{conflict(other, true)}</div>}</For>
  </div>;
}

function CommandKeys(props: { c: AnyCommand; all: Do }): JSX.Element {
  const { c, all } = props;
  const row = () => all.keys().row(c.name);
  const editable = () => !row().blocked;
  let adds!: HTMLButtonElement;
  /** The button that was pressed goes with its key: the focus stays in the row. */
  const submit = submission();
  const change = (keys: string[] | null): void => {
    adds.focus();
    submit(() => all.changeKeys(c.name, keys));
  };
  const without = (b: Binding): string[] => row().bindings.filter((other) => other !== b).map((other) => other.text);
  /** Of a plugin's command without keys of its own nothing is left in the file, as "no key" is what it has anyway. */
  const remove = (b: Binding): void => change(isAdded(c.name) && !c.keys.length && row().bindings.length === 1 ? null : without(b));
  return (
    <section class="shortcut" aria-label={words(c)}>
      <span>{words(c)}</span>
      <div class="keys">
        <Show when={isAdded(c.name) && !commands().has(c.name)}><small>{say("keys.gone")}</small></Show>
        <Show when={c.fixed}><small>{say("keys.fixed")}</small></Show>
        <Show when={editable()}>
          <button ref={adds} class="adds" title={say("keys.record")} aria-label={say("keys.record")} onClick={() => record(all, c, row().bindings.map((b) => b.text))}><Icon of="plus" /></button>
          <Show when={row().own}><button class="usual" onClick={() => change(null)}>{say("keys.defaults")}</button></Show>
        </Show>
        <For each={row().bindings}>
          {(b) => (
            <Show when={editable()} fallback={<kbd classList={{ lost: !!b.lostTo }}>{readable(b.text)}</kbd>}>
              <span class="key">
                <button title={say("keys.instead")} onClick={() => record(all, c, without(b))}>
                  <kbd classList={{ lost: !!b.lostTo }}>{b.fault ? b.text : readable(b.text)}</kbd>
                </button>
                <IconButton of="close" words={say("keys.remove", { key: readable(b.text) })} does={() => remove(b)} />
              </span>
            </Show>
          )}
        </For>
      </div>
      <For each={row().bindings}>{(b) => <Clash binding={b} />}</For>
    </section>
  );
}

/** `kept`: the keys that stay beside the new one. */
function record(all: Do, c: AnyCommand, kept: readonly string[]): void {
  const original = all.keys();
  const title = say("keys.for", { command: words(c) });
  const [text, setText] = createSignal("");
  const [error, setError] = createSignal("");
  let field!: HTMLButtonElement;
  const close = open({
    kind: "dialog", label: title,
    record(e) {
      if (e.target !== field) return false;
      if (isHeld(e) || e.repeat) return true;
      if (e.getModifierState("AltGraph")) setError(say("keys.altgr"));
      else if (nameOf(e) === "enter") field.closest("form")!.querySelector<HTMLButtonElement>(".yes:not(:disabled)")?.focus();
      else {
        setError("");
        setText((s) => (s ? s + " " : "") + nameOf(e));
      }
      return true;
    },
    view: () => {
      const proposed = createMemo(() => text() ? original.with(c.name, [...kept, text()]).row(c.name).bindings.at(-1) : undefined);
      const add = (): Promise<boolean> => all.changeKeys(c.name, [...kept, text()]);
      return (
        <form class="record" onSubmit={(e) => e.preventDefault()}>
          <h2>{title}</h2>
          <p>{say("keys.instructions")}</p>
          <button type="button" ref={field} autofocus onClick={() => { setText(""); setError(""); field.focus(); }}>
            <kbd>{readable(text()) || say("keys.record")}</kbd> {text() && say("keys.again")}
          </button>
          <div role="status">
            <Show when={proposed()} keyed>{(binding) => <Clash binding={binding} />}</Show>
            <div class="warning">{all.keys() !== original ? say("keys.changed") : error()}</div>
          </div>
          <p>{say("keys.text")} {say("keys.system")}</p>
          <Buttons close={() => close()} yes={say("keys.add")} does={add} not={!text() || !!error() || all.keys() !== original || !!proposed()?.fault || kept.includes(text())} />
        </form>
      );
    },
  });
}
