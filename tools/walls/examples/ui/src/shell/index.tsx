import { Show, createEffect as whenever, createMemo, createSignal, onMount, type JSX } from "solid-js";
import { core } from "../channel";
import { column } from "../surface";
import { rows } from "../surface/glass"; //~ direction
import type { Globals } from "csstype";

const send = core.wish;
const { wish: post, ask } = core;

function save(name: string): void {
  void send(name);
}

export function Tab(props: { name: string; close: () => void }): JSX.Element {
  const [open, setOpen] = createSignal(false);
  whenever(() => void core.wish(props.name)); //~ reaction
  whenever(() => void send(props.name)); //~ reaction
  whenever(() => {
    if (open()) setTimeout(() => save(props.name), 10); //~ reaction
  });
  whenever(() => void post(props.name)); //~ reaction
  whenever(() => void core["wish"](props.name)); //~ reaction
  whenever(() => void ask(props.name));
  whenever(() => {
    window.addEventListener("click", () => save(props.name));
  });
  const width = createMemo(() => column(props.name).rows);
  onMount(() => props.close());
  return (
    <div onClick={() => save(props.name)} title={props.name}>
      <Show when={open()}>
        <Greedy name="a" /> {/* ~ reaction */}
        <Field name="b" />
        <input type="checkbox" />
        <input value={props.name} /> {/* ~ field */}
        <textarea rows={2} /> {/* ~ field */}
        <i ref={() => save("made")} /> {/* ~ reaction */}
      </Show>
      <button onClick={props.close} data-width={width()} />
      {String(save(props.name))} {/* ~ reaction */}
    </div>
  );
}

const hooks = [() => save("a")];
const bound = core.wish.bind(core);
const slowly = after(100, () => save("a"));
const width = after(100, () => undefined);

function after(ms: number, what: () => void): () => void {
  return () => void setTimeout(what, ms);
}

export function more(): void {
  whenever(() => hooks[0]?.()); //~ reaction
  whenever(() => void bound("a")); //~ reaction
  whenever(() => slowly()); //~ reaction
  whenever(() => width());
}

function Greedy(props: { name: string }): JSX.Element {
  save(props.name);
  return <p />;
}

function Field(props: { name: string }): JSX.Element {
  const enter = (): void => save(props.name);
  return <form onSubmit={(e) => e.currentTarget.submit()} ref={(form) => form.addEventListener("reset", enter)} />;
}

const lazy = (name: string): Promise<object> => import(name); //~ hidden bag
const pages = import.meta.glob("./*.ts"); //~ hidden

const saving = (): Promise<boolean> => Promise.resolve(true);
export function Press(): JSX.Element {
  return <>
    <button onClick={saving} /> {/* //~ press */}
    <button onClick={() => void saving()} /> {/* //~ press */}
    <button onClick={() => { saving(); }} /> {/* //~ press */}
    <button onClick={() => save("here")} />
  </>;
}
export const bad = { run: () => { saving(); } }; //~ press
export const good = { does: () => saving() };
