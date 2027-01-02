// What was deleted, and its way back (chapter 12): a list that is asked for by a command. The core moves the file; whatever
// shows its page hears of it as of any file that has come.
import { createSignal, For, type JSX, Show } from "solid-js";
import type { Core, InTrash, PageName } from "../channel";
import { say } from "../speech";
import { said } from "../surface";
import { age } from "./kept";
import { openDialog } from "./parts";
import "./trash.css";

const calledSo = (file: InTrash): string => (file.page === null ? (file.path ?? file.name) : said(file.page));

export class Trash {
  private readonly core: Core;
  private readonly files = createSignal<readonly InTrash[]>();
  /** Why something was not done. */
  private readonly why = createSignal("");
  /** `page`: of this one; null: of a file that is none. */
  private readonly tell: (words: string, page: PageName | null) => void;

  constructor(core: Core, tell: (words: string, page: PageName | null) => void) {
    this.core = core;
    this.tell = tell;
  }

  open(): void {
    this.files[1]();
    this.why[1]("");
    this.core.tell("Trash");
    openDialog(say("trash.title"), (close) => this.view(close));
  }

  listed(listed: { Ok: InTrash[] } | { Err: string }): void {
    if ("Ok" in listed) this.files[1](listed.Ok);
    else this.why[1](say("trash.notRead", { why: listed.Err }));
  }

  came({ name, back, page, is_beside }: { name: string; back: { Ok: string } | { Err: string }; page: PageName | null; is_beside: boolean }): void {
    const file = this.files[0]()?.find((f) => f.name === name);
    const called = file ? calledSo(file) : name;
    if ("Err" in back) return void this.why[1](say("trash.notBack", { name: called, why: back.Err }));
    this.files[1]((all) => all?.filter((f) => f.name !== name));
    this.why[1]("");
    this.tell(is_beside ? say("trash.backAs", { name: called, path: back.Ok }) : say("trash.back", { name: called }), page);
  }

  private view(close: () => void): JSX.Element {
    return (
      <>
        <p class="note">{say("trash.text")}</p>
        <Show when={this.why[0]()}>
          <p role="alert">{this.why[0]()}</p>
        </Show>
        <Show when={this.files[0]()?.length === 0}>
          <p>{say("trash.empty")}</p>
        </Show>
        <ul class="trash">
          <For each={this.files[0]()}>
            {(file) => (
              <li>
                <span>
                  {calledSo(file)} <small>{say("trash.changed", { age: age(file.seconds) })}</small>
                </span>
                <Show when={file.path} fallback={<small>{say("trash.byHand")}</small>}>
                  <button type="button" onClick={() => this.core.tell({ FromTrash: file.name })}>
                    {say("trash.putBack")}
                  </button>
                </Show>
              </li>
            )}
          </For>
        </ul>
        <div class="buttons">
          <button type="button" autofocus onClick={close}>
            {say("trash.close")}
          </button>
        </div>
      </>
    );
  }
}
