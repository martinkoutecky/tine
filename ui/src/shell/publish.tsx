// A website from the graph (chapter 15, row 89): which pages go is seen before anything is written, and only those go.
import { createEffect, createSignal, For, type JSX, on, onMount, Show } from "solid-js";
import { type AskedQuery, graphs, type PublishedSite, type ToPublish } from "../channel";
import { say, sayCount } from "../speech";
import type { Frame } from "./frame";
import { showFolder } from "./graphs";
import { Action, openDialog, TextField } from "./parts";
import "./graphs.css";
import "./publish.css";

/** `query`: only what it finds, in the graph's folder. */
export function openPublish(frame: Frame, query: AskedQuery | null = null): void {
  openDialog(say(query ? "publish.ofQuery" : "publish.title"), (close) => <PublishDialog frame={frame} query={query} close={close} />);
}

function Names(props: { readonly class: string; readonly says: string; readonly names: readonly string[] }): JSX.Element {
  return (
    <Show when={props.names.length}>
      <p class="counted">{props.says}</p>
      <ul class={`to-publish ${props.class}`} tabindex="0">
        <For each={props.names}>{(name) => <li dir="auto">{name}</li>}</For>
      </ul>
    </Show>
  );
}

function PublishDialog(props: { readonly frame: Frame; readonly query: AskedQuery | null; readonly close: () => void }): JSX.Element {
  const [all, setAll] = createSignal(false);
  const [replaces, setReplaces] = createSignal(false);
  const [comments, setComments] = createSignal(true);
  const [showsQuery, setShowsQuery] = createSignal(false);
  const [above, setAbove] = createSignal("");
  const [name, setName] = createSignal("");
  const [most, setMost] = createSignal(0);
  const [found, setFound] = createSignal<ToPublish | null>(null);
  const [problem, setProblem] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [done, setDone] = createSignal<PublishedSite | null>(null);

  onMount(async () => {
    const last = await graphs.publishedLast().catch(() => null);
    if (!last) return;
    setAbove((typed) => typed || last.above);
    if (!props.query) setName((typed) => typed || last.name);
    setMost((typed) => typed || last.most);
  });

  const place = () => ({ above: above().trim(), name: name().trim(), most: most() });
  const choice = () => ({ query: props.query, all: all(), comments: comments(), shows_query: showsQuery() });
  let asked = 0;
  /** What stands there is of another place or choice than what is asked for now. */
  const [isOld, setOld] = createSignal(true);
  const look = async (): Promise<void> => {
    const mine = ++asked;
    setOld(true);
    setProblem("");
    try {
      const pages = await graphs.toPublish(choice(), place());
      if (mine === asked) (setFound(pages), setOld(false));
    } catch (why) {
      if (mine === asked) (setFound(null), setProblem(String(why)));
    }
  };
  createEffect(on([all, comments, above, name], () => void look()));

  const choose = async (): Promise<boolean> => {
    const chosen = await graphs.chooseFolder(say("publish.choose"), say("graphs.browseChoose"), say("dialog.cancel"));
    if (chosen !== null) setAbove(chosen);
    return chosen !== null;
  };
  const publish = async (): Promise<boolean> => {
    const pages = found();
    if (!pages || isOld() || busy()) return false;
    setBusy(true);
    setProblem("");
    try {
      setDone(await graphs.publish({ choice: choice(), seen: pages.pages, place: place(), replaces: replaces() }));
    } catch (why) {
      await look(); // the list may be another one now
      setProblem(String(why));
    }
    setBusy(false);
    return !problem();
  };

  return (
    <Show when={done()} fallback={
      <div class="graph-form publish">
        <p class="quiet">{say(props.query ? "publish.aboutQuery" : "publish.about")}</p>
        <For each={props.query ? [] : [false, true]}>
          {(one) => (
            <label>
              <input type="radio" name="which" checked={all() === one} disabled={busy()} onChange={() => setAll(one)} /> {say(one ? "publish.all" : "publish.marked")}
            </label>
          )}
        </For>
        <label>
          <input type="checkbox" checked={comments()} disabled={busy()} onChange={(e) => setComments(e.currentTarget.checked)} /> {say("publish.comments")}
        </label>
        <Show when={props.query}>
          <label>
            <input type="checkbox" name="shows-query" checked={showsQuery()} disabled={busy()} onChange={(e) => setShowsQuery(e.currentTarget.checked)} /> {say("publish.showQuery")}
          </label>
        </Show>
        <p class="quiet">{say("publish.asTheyAre")}</p>
        <Show when={found()}>
          {(found) => (
            <>
              <Names class="doubtful" says={say("publish.doubtful")} names={found().doubtful} />
              <p class="counted">{sayCount("publish.pages", found().pages.length)}</p>
              <Names class="new" says={say("publish.new")} names={found().new} />
              <Show when={found().private.length}>
                <p class="quiet">{say("publish.private", { pages: found().private.join(", ") })}</p>
              </Show>
            </>
          )}
        </Show>
        <Show when={!props.query}>
          <div class="labelled">
            <span>{say("publish.above")}</span>
            <span class="folder">
              <TextField label={say("publish.above")} class="wide" name="above" autocomplete="off" spellcheck={false} readOnly={busy()} value={above()} onInput={(e) => setAbove(e.currentTarget.value)} />
              <Action type="button" disabled={busy()} does={choose}>
                {say("graphs.browse")}
              </Action>
            </span>
          </div>
        </Show>
        <label>
          <span>{say("publish.name")}</span>
          <TextField label={say("publish.name")} class="wide" name="name" required placeholder={say("publish.nameMissing")} autocomplete="off" spellcheck={false} readOnly={busy()} value={name()} onInput={(e) => setName(e.currentTarget.value)} />
        </label>
        <Show when={props.query}>
          <label>
            <input type="checkbox" name="replaces" checked={replaces()} disabled={busy()} onChange={(e) => setReplaces(e.currentTarget.checked)} /> {say("publish.replaces")}
          </label>
        </Show>
        <label>
          <span>{say("publish.most")}</span>
          <TextField label={say("publish.most")} class="wide" name="most" type="number" min="1" step="1" readOnly={busy()} value={most() || ""} onInput={(e) => setMost(Math.max(0, Math.floor(Number(e.currentTarget.value)) || 0))} />
        </label>
        <p class="harm" role="alert">
          {problem()}
        </p>
        <div class="buttons">
          <button type="button" onClick={props.close}>
            {say("dialog.cancel")}
          </button>
          <Action type="button" class="yes" disabled={busy() || !found() || isOld() || (!props.query && !above().trim()) || !name().trim() || !most()} does={publish}>
            {say(busy() ? "publish.doing" : "publish.do")}
          </Action>
        </div>
      </div>
    }>
      {(done) => (
        <div class="graph-form publish">
          <p role="status">{sayCount("publish.done", done().pages, { folder: done().folder })}</p>
          <Show when={done().missing.length}>
            <p>{say("publish.missing", { files: done().missing.join(", ") })}</p>
          </Show>
          <Show when={done().too_large.length}>
            <p>{say("publish.tooLarge", { pages: done().too_large.join(", ") })}</p>
          </Show>
          <div class="buttons">
            <Action type="button" does={() => showFolder((words) => props.frame.tell(words, "withAPress"), done().folder).then(() => true)}>
              {say("publish.show")}
            </Action>
            <button type="button" class="yes" onClick={props.close}>
              {say("publish.close")}
            </button>
          </div>
        </div>
      )}
    </Show>
  );
}
