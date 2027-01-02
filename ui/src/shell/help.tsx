// Help (chapter 18): searchable commands with current keys, fixed keys, Guide graph, release notes, first-run screen, and About.
import { createMemo, createSignal, For, type JSX, Match, Show as When, Switch } from "solid-js";
import { graphs } from "../channel";
import { compareWords, inEnglish, type Plain, say } from "../speech";
import { holds } from "../surface";
import { About } from "./about";
import { type Command, type CommandName, commands } from "./commands";
import type { Do } from "./do";
import type { Frame, Here } from "./frame";
import { modKey, needsEscape, readable } from "./keys";
import { commandRank, commandWords, rememberUsed } from "./palette";
import { fit, isExactCommand, meaningful } from "./ranking";
import { ask, IconButton, layers, open, submission, TextField } from "./parts";
import "./help.css";

export type HelpTab = "keys" | "release" | "welcome" | "about";
const TABS: readonly HelpTab[] = ["keys", "release", "welcome", "about"];
const NOTES: readonly (readonly [Plain, Plain])[] = [
  ["help.note.save", "help.note.save.for"],
  ["help.note.textSize", "help.note.textSize.for"],
  ["help.note.plugins", "help.note.plugins.for"],
  ["help.note.styles", "help.note.styles.for"],
  ["help.note.sync", "help.note.sync.for"],
];
const MAX_QUERY = 300;

let helpOpen = false;
/** True while the Help dialog is open, so F1 does not stack a second copy. */
export const isHelpOpen = (): boolean => helpOpen;

/** The Guide is a graph of its own, in a window of its own. */
export async function openGuide(frame: Frame, page: string | null = null, afresh = false): Promise<boolean> {
  try {
    const before = await graphs.guide(page, afresh);
    if (before !== null) frame.tell(say("guide.resetDone", { folder: before }), "withAPress");
    return true;
  } catch (why) {
    frame.tell(say("guide.openFailed", { why: String(why) }), "withAPress");
    return false;
  }
}

/** A new Guide beside the one there was, which stays as it is. */
export async function freshGuide(frame: Frame): Promise<boolean> {
  return ask({ title: say("guide.resetAsk"), text: say("guide.resetText"), yes: say("guide.resetYes") }, () => openGuide(frame, null, true));
}

export function openHelp(frame: Frame, all: Do, at: Here, initial: HelpTab = "keys"): void {
  const overModal = layers().some((l) => !l.givesWay);
  helpOpen = true;
  const close = open({
    kind: "dialog",
    givesWay: true,
    label: () => say("help.title"),
    view: () => <HelpScreen frame={frame} do={all} at={at} initial={initial} overModal={overModal} close={() => close()} />,
    closed: () => { helpOpen = false; },
  });
}

interface ShownKey { readonly text: string; readonly afterEscape: boolean; }
interface Row {
  readonly name: CommandName; readonly words: string; readonly english: string;
  readonly keys: readonly ShownKey[]; readonly fixed: boolean; readonly here: boolean; readonly found: string;
}

function HelpScreen(props: { readonly frame: Frame; readonly do: Do; readonly at: Here; readonly initial: HelpTab; readonly overModal: boolean; readonly close: () => void }): JSX.Element {
  const { frame } = props;
  const { version } = frame.core.opening;
  const [tab, setTab] = createSignal<HelpTab>(props.initial);
  const [typed, setTyped] = createSignal("");

  const on = { ...props.at, aim: props.at.column.aims.now() };
  const seen = new Set<CommandName>();
  const all: readonly Command[] = commands
    .filter((c) => {
      if (seen.has(c.name) || (c.unlisted && c.keys.length === 0)) return false;
      seen.add(c.name);
      return true;
    });
  const isHere = new Set(all.filter((c) => props.do.isHere(c.name, on)).map((c) => c.name));
  /** It follows the keys, as he may set them meanwhile. */
  const rows = createMemo((): readonly Row[] => all
    .map((c) => {
      const words = say(`command.${c.name}`);
      const english = inEnglish(`command.${c.name}`);
      const rawKeys = c.name === "editor/paste" ? ["mod+v"] : props.do.keys().of(c.name);
      const keys: readonly ShownKey[] = rawKeys.map((k) => ({ text: readable(k), afterEscape: needsEscape(k) }));
      const rawSearch = rawKeys.map((k) => k.replace(/\bmod\b/g, "Ctrl"));
      const escHint = keys.some((k) => k.afterEscape) ? "escape" : "";
      const found = [commandWords(c), ...keys.map((k) => k.text), ...rawSearch, escHint].join(" ");
      return { name: c.name, words, english, keys, fixed: c.fixed === true, here: isHere.has(c.name), found };
    })
    .sort((a, b) => Number(b.here) - Number(a.here) || commandRank(a.name) - commandRank(b.name) || compareWords(a.words, b.words)));

  const fixedItems: readonly (readonly [string, string])[] = [
    [say("help.fixed.escape"), say("help.fixed.escapeKey")],
    [say("help.fixed.arrows"), say("help.fixed.arrowsKey")],
    [say("help.fixed.follow", { mod: modKey() }), say("help.fixed.followKey")],
  ];

  const raw = createMemo(() => typed().trim());
  const q = createMemo(() => meaningful(raw()));
  const shown = createMemo((): readonly Row[] => {
    if (raw().length > MAX_QUERY) return [];
    const query = q();
    if (!query) return rows();
    const isIt = (r: Row): boolean => isExactCommand(r.words, raw(), query) || isExactCommand(r.english, raw(), query);
    const inTitle = (r: Row): boolean => holds(r.words, query) || holds(r.english, query);
    const how = (r: Row): number | undefined => fit([r.words, r.english], r.found, raw());
    /** A name begins so, which counts before what only has the words inside. */
    const begun = (r: Row): number => ({ 1: 2, 2: 1 })[how(r) ?? 0] ?? 0;
    return rows()
      .filter((r) => how(r) !== undefined)
      .sort(
        (a, b) =>
          Number(isIt(b)) - Number(isIt(a)) ||
          Number(b.here) - Number(a.here) ||
          begun(b) - begun(a) ||
          commandRank(a.name) - commandRank(b.name) ||
          Number(inTitle(b)) - Number(inTitle(a)) ||
          compareWords(a.words, b.words),
      );
  });
  const fixedRows = createMemo(() => (raw().length > MAX_QUERY ? [] : fixedItems.filter(([w, k]) => !q() || holds(`${w} ${k}`, q()))));
  // beside commands only if he has typed the whole word: "save" finds "Save as PDF", and means the notes
  const matchedNotes = createMemo(() => {
    if (!q() || raw().length > MAX_QUERY) return [];
    const isMeant = (words: string): boolean => (shown().length ? words.split(" ").includes(q()) : holds(words, q()));
    return NOTES.filter(([, words]) => isMeant(say(words))).map(([text]) => say(text));
  });
  const submit = submission(props.close);
  const goGuide = (page: string | null): void => submit(() => openGuide(frame, page));
  const run = (name: CommandName): void => {
    if (props.overModal) return;
    props.close();
    rememberUsed(name);
    props.do.choose(name);
  };

  return (
    <div class="help">
      <header>
        <h2>{say("help.title")}</h2>
        <div class="actions">
          <button type="button" onClick={() => goGuide(null)}>{say("help.openGuide")}</button>
          <button type="button" onClick={() => goGuide("Guide/What Tine can do")}>{say("help.openFeatures")}</button>
          <button type="button" onClick={() => { props.close(); props.do.choose("help/reset-guide"); }}>{say("help.resetGuide")}</button>
        </div>
        <IconButton of="close" words={say("help.close")} does={props.close} />
      </header>
      <div class="tabs" role="tablist" aria-label={say("help.title")}>
        <For each={TABS}>{(t) => <button type="button" role="tab" aria-selected={tab() === t} onClick={() => setTab(t)}>{say(`help.tab.${t}`)}</button>}</For>
      </div>
      <div class="body">
        <Switch>
          <Match when={tab() === "keys"}>
            <TextField
              type="search" autofocus autocomplete="off" spellcheck={false}
              placeholder={say("help.search")} label={say("help.search")} value={typed()}
              onInput={(e) => setTyped(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && raw() && !props.overModal) {
                  const first = shown().find((r) => !r.fixed);
                  if (first) { e.preventDefault(); run(first.name); }
                }
              }}
            />
            <When when={matchedNotes().length}>
              <div class="help-notes"><For each={matchedNotes()}>{(note) => <p>{note}</p>}</For></div>
            </When>
            <When when={!shown().length && !fixedRows().length && !matchedNotes().length}><p class="none">{say("help.none")}</p></When>
            <When when={shown().length}>
              <h3>{say("help.commandsHeading")}</h3>
              <ul class="key-list">
                <For each={shown()}>
                  {(row) => (
                    <li>
                      <button type="button" disabled={row.fixed || props.overModal} onClick={() => run(row.name)}>
                        <span>{row.words}</span>
                        <span class="keys">
                          <When when={row.fixed}><small>{say("help.fixed")}</small></When>
                          <When when={row.keys.length} fallback={<small>{say("help.noKey")}</small>}>
                            <For each={row.keys}>
                              {(k) => <><When when={k.afterEscape}><small>{say("help.afterEscape")}</small></When><kbd>{k.text}</kbd></>}
                            </For>
                          </When>
                        </span>
                      </button>
                    </li>
                  )}
                </For>
              </ul>
            </When>
            <When when={fixedRows().length}>
              <h3>{say("help.fixedHeading")}</h3>
              <ul class="key-list fixed"><For each={fixedRows()}>{([w, k]) => <li><span>{w}</span><kbd>{k}</kbd></li>}</For></ul>
            </When>
          </Match>
          <Match when={tab() === "release"}>
            <article class="prose">
              <h3>{say("help.release.title", { version })}</h3>
              <p>{say("help.release.intro")}</p>
              <ul>
                <li>{say("help.release.writing")}</li><li>{say("help.release.pages")}</li>
                <li>{say("help.release.finding")}</li><li>{say("help.release.safety")}</li>
              </ul>
              <p class="quiet">{say("help.release.later")}</p>
            </article>
          </Match>
          <Match when={tab() === "welcome"}>
            <article class="prose">
              <h3>{say("help.welcome.heading")}</h3>
              <p>{say("help.welcome.files")}</p><p>{say("help.welcome.safety")}</p><p>{say("help.welcome.start")}</p>
              <div class="welcome-actions">
                <button type="button" class="yes" onClick={() => goGuide(null)}>{say("help.openGuide")}</button>
                <button type="button" onClick={() => goGuide("Guide/Coming from Logseq")}>{say("help.welcome.logseq")}</button>
                <button type="button" onClick={props.close}>{say("help.welcome.done")}</button>
              </div>
            </article>
          </Match>
          <Match when={tab() === "about"}>
            <About version={version} />
          </Match>
        </Switch>
      </div>
    </div>
  );
}
