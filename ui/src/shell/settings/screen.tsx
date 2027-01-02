// The settings (chapter 18): grouped, searched by words, each saying where it lives. A control shows what is in force and not
// what was pressed: it changes when the core says so, and a setting that could not be saved stands as it was.
import { lifetime } from "../parts/press";
import { createEffect, createMemo, createResource, createSignal, For, type JSX, onMount, onCleanup, Show as When } from "solid-js";
import { inEnglish, isMirrored, languageNow, say, sayIfAny } from "../../speech";
import { installedFonts, type MadeTheme, type PageName } from "../../channel";
import { holds, isLetter, nameKey, pageName, said } from "../../surface";
import { About } from "../about";
import type { Do } from "../do";
import { Shortcuts } from "./shortcuts";
import { CaptureKeySays } from "./capture-key";
import { TraySays } from "./tray";
import type { CommandName } from "../commands";
import type { Frame } from "../frame";
import { Choose, IconButton, open, TextField } from "../parts";
import { wearsMade } from "../wears";
import { pickPage, pickTemplate } from "../search";
import { categories, type Category, type Choice, type FontControl, type SettingName, type InForce, type Line, FONTS, putsBack, SEARCH, SELDOM, settings, SMALL, type Wanted } from "./list";
import "./screen.css";
import "../choices.css";

const pageSaid = (page: PageName | null): string => (page === null ? say("settings.noPage") : said(page));
/** Nobody has so many templates. */
const ALL = 10_000;

/** Never the shortcuts: there the field searches only them, and who opens the settings to look for one would find nothing. */
let last: Category = "looks";

/** At a setting or a category; else where one was last. */
export function openSettings(all: Do, target?: SettingName | Category): void {
  const start = settings.find((line) => line.name === target);
  const at = start?.category ?? categories.find((category) => category === target) ?? last;
  const close = open({ kind: "dialog", givesWay: true, label: () => say("settings.name"), view: () => <Screen do={all} close={() => close()} at={at} start={start} /> });
}

const title = (category: Category) => say(`settings.group.${category}`);

/** The active language and English, including choices and folded entries (chapter 18). */
const inBoth = (keys: readonly Choice["words"][]): string => keys.flatMap((key) => (typeof key === "function" ? [key()] : [say(key), inEnglish(key)])).join(" ");
const wordsOf = (line: Line): string =>
  `${sayIfAny(`setting.${line.name}.also`)} ${line.under ? inBoth([line.under]) : ""} ` +
  inBoth([
    `settings.group.${line.category}`,
    `setting.${line.name}`,
    `setting.${line.name}.about`,
    ...(line.lives === "graph" ? (["settings.graph"] as const) : []),
    ...("choices" in line ? line.choices.map(({ words }) => words) : []),
  ]);
const calls = (words: Choice["words"]): string => (typeof words === "function" ? words() : say(words));

/** What can be done on a page beside its settings; a search finds it too. */
const acts: Readonly<Record<Category, readonly CommandName[]>> = {
  looks: [], themes: ["ui/own-styles", "ui/toggle-own-styles"], writing: [], tasks: [], files: [], keys: ["go/keyboard-shortcuts"],
  safety: ["graph/backups", "git/history"],
  finding: ["graph/show-folder", "graph/switch"],
  help: ["ui/diagnostics", "ui/recent-errors"],
  about: [],
};
const heads = [undefined, SEARCH, FONTS, SMALL] as const;

function Screen(props: { readonly do: Do; readonly close: () => void; readonly at: Category; readonly start: Line | undefined }): JSX.Element {
  const { frame } = props.do;
  const { folder, version } = frame.core.opening;
  const [page, setPage] = createSignal(props.at);
  const [large, enlarge] = createSignal(false);
  const [advanced, expand] = createSignal(props.start?.under === SELDOM);
  const [query, search] = createSignal("");
  const now = (): InForce => ({ graph: frame.settings, device: frame.device });
  const there = createMemo(() => settings.filter((line) => line.when?.(now()) ?? true));
  const lines = createMemo(() => there().filter((line) => line.category === page()));
  /** The shortcuts are searched by the same field, while one is there. */
  const hits = createMemo(() => query() && page() !== "keys" ? there().filter((line) => holds(wordsOf(line), query())) : undefined);
  const extras = createMemo(() => (hits() ? categories.filter((c) => acts[c].length && holds(inBoth([`settings.group.${c}`, ...(c === "keys" ? (["settings.shortcuts", "also.go/keyboard-shortcuts"] as const) : acts[c].map((name) => `command.${name}` as const))]), query())) : []));
  const want = (wanted: Wanted): void => ("graph" in wanted ? void frame.set(wanted.graph) : frame.setDevice(wanted.device));
  const sought = () => (page() === "keys" ? "keys.find" : "settings.search");
  let field!: HTMLInputElement;
  let panel!: HTMLDivElement;
  const tabs: HTMLButtonElement[] = [];

  function choose(category: Category, line?: Line): void {
    if (category !== "keys") last = category;
    setPage(category);
    field.value = "";
    search("");
    expand(line?.under === SELDOM);
    panel.scrollTop = 0;
    if (line) jump(line);
  }

  function visit(category: Category): void {
    choose(category);
    // what was looked for may stand far down
    (category === "keys" ? field : panel.querySelector<HTMLElement>(".acts button") ?? panel.querySelector("button"))?.focus();
  }

  function jump(line: Line): void {
    const row = panel.querySelector<HTMLElement>(`#setting-${line.name}`)!.closest(".setting")!;
    row.scrollIntoView({ block: "nearest" });
    row.querySelector<HTMLElement>("input, select, button:not(.source)")?.focus();
    row.classList.add("found-setting");
  }
  onMount(() => { if (props.start) jump(props.start); });

  function walk(e: KeyboardEvent, i: number): void {
    if (isLetter(e) && e.key !== " ") return field.focus(); // where it then is written
    const n = tabs.length;
    const next = (i + 1) % n, previous = (i + n - 1) % n;
    const to = { ArrowRight: isMirrored() ? previous : next, ArrowLeft: isMirrored() ? next : previous, ArrowDown: next, ArrowUp: previous, Home: 0, End: n - 1 }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    choose(categories[to]!);
    tabs[to]!.focus();
  }

  const draw = (line: Line) => <One frame={frame} line={line} now={now()} want={want} go={hits() ? () => choose(line.category, line) : undefined} close={props.close} />;
  return (
    <div class="settings" classList={{ enlarged: large() }}>
      <header>
        <h2>{hits() ? say("settings.name") : title(page())}</h2>
        <TextField ref={field} data-begins={props.start ? undefined : ""} type="search" autocomplete="off" spellcheck={false} placeholder={say(sought())} label={say(sought())}
          onInput={(e) => { search(e.currentTarget.value.trim()); panel.scrollTop = 0; }}
          onKeyDown={(e) => {
            if (/^Arrow(Up|Down)$/.test(e.key)) {
              if (!query()) return walk(e, categories.indexOf(page()));
              e.preventDefault();
              return panel.querySelector("button")?.focus();
            }
            if (e.key !== "Enter") return;
            e.preventDefault();
            const first = hits()?.[0];
            if (first) choose(first.category, first);
            else if (extras().length) visit(extras()[0]!);
          }} />
        <IconButton of={large() ? "restore" : "maximize"} words={say(large() ? "settings.restore" : "settings.large")} does={() => enlarge(!large())} />
        <IconButton of="close" words={say("settings.close")} does={props.close} />
      </header>
      <aside>
        <h2>{say("settings.name")}</h2>
        <div role="tablist" aria-label={say("settings.name")} aria-orientation="vertical">
          <For each={categories}>{(category, index) =>
            <button ref={(el) => { tabs[index()] = el; }} role="tab" aria-selected={page() === category} aria-controls="preferences"
              tabindex={page() === category ? 0 : -1} onClick={() => { choose(category); field.focus(); }} onKeyDown={(e) => walk(e, index())}>
              {title(category)}
            </button>}
          </For>
        </div>
        <small>{say("settings.scope")}</small>
        <small><bdi dir="ltr">{say("settings.version", { version })}</bdi></small>
      </aside>
      <div ref={panel} class="groups" id="preferences" role="tabpanel" aria-label={hits() ? say("settings.search") : title(page())}>
        <When when={hits()} fallback={
          <>
            <When when={page() === "finding"}>
              <div class="setting">
                <span class="name">{say("settings.folder")}</span>
                <div class="choices">
                  <button onClick={() => props.do.choose("graph/show-folder")}>{say("settings.showFolder")}</button>
                  <button onClick={() => props.do.choose("graph/switch")}>{say("settings.otherGraph")}</button>
                </div>
                <p>{folder}</p>
              </div>
            </When>
            <For each={heads}>{(under) =>
              <When when={lines().some((line) => line.under === under)}>
                <When when={under}>{(head) => <h3>{say(head())}</h3>}</When>
                <For each={lines().filter((line) => line.under === under)}>{draw}</For>
              </When>}
            </For>
            <When when={lines().some((line) => line.under === SELDOM)}>
              <button class="settings-head" aria-expanded={advanced()} onClick={() => expand(!advanced())}>{say(SELDOM)}</button>
              <When when={advanced()}><For each={lines().filter((line) => line.under === SELDOM)}>{draw}</For></When>
            </When>
            <When when={page() === "about"}>
              <About version={version} />
            </When>
            <When when={page() === "keys"} fallback={<When when={page() !== "finding" && acts[page()].length}>
              <footer>
                <Acts of={page()} do={props.do} />
              </footer>
            </When>}>
              <Shortcuts all={props.do} typed={query()} />
            </When>
          </>
        }>
          {(matches) => <>
            <For each={matches()}>{draw}</For>
            <For each={extras()}>{(category) =>
              <button class="extra hit" onClick={() => visit(category)}>
                {title(category)} <small>{category === "keys" ? say("settings.shortcuts") : acts[category].map((name) => say(`command.${name}`)).join(" · ")}</small>
              </button>}
            </For>
            <When when={!matches().length && !extras().length}><p class="none" role="status">{say("search.none")}</p></When>
          </>}
        </When>
      </div>
    </div>
  );
}

function Acts(props: { readonly of: Category; readonly do: Do }): JSX.Element {
  return <div class="acts"><For each={acts[props.of]}>{(name) => <button onClick={() => props.do.choose(name)}>{say(`command.${name}`)}</button>}</For></div>;
}

function One(props: { readonly frame: Frame; readonly line: Line; readonly now: InForce; readonly want: (wanted: Wanted) => void; readonly go: (() => void) | undefined; readonly close: () => void }): JSX.Element {
  const { name, lives, saidBy } = props.line;
  const id = `setting-${name}`;
  const [page, isSaidBy] = createSignal<PageName>();
  void saidBy?.(props.frame, lifetime()).then(isSaidBy);
  return (
    <div class="setting" classList={{ hit: !!props.go }} onClick={(event) => {
      if (!(event.target as Element).closest("button, input, select")) props.go?.();
    }}>
      <div>
        <span class="name" id={id}>{say(`setting.${name}`)}</span>
        <When when={props.go}><button class="source" aria-describedby={id} onClick={props.go}>{title(props.line.category)}</button></When>
        <p id={`${id}-about`}>
          {say(props.line.overruled?.(props.now) ?? `setting.${name}.about`)}
          <When when={lives === "graph"}>{languageNow() === "zh" ? "" : " "}{say("settings.graph")}</When>
        </p>
        <When when={page()}>{(page) => <p role="status"><button class="source" onClick={() => { props.close(); props.frame.go({ Page: page() }); }}>{say("settings.saidBy", { page: said(page()) })}</button></p>}</When>
      </div>
      <When when={props.line.under === SMALL && putsBack(props.line, props.now, props.frame.core.opening.usual)}>
        {(wanted) => <IconButton of="undo" words={say("settings.putBack")} does={() => props.want(wanted())} />}
      </When>
      <ControlOf {...props} id={id} />
      <When when={name === "captureKey"}><CaptureKeySays /></When>
      <When when={name === "tray"}><TraySays /></When>
    </div>
  );
}

/** Choices that are chosen by what they look like. Their colours are in the styles, by `data-colours` and the hue. */
function seenAs(wanted: Wanted, name: string): JSX.ButtonHTMLAttributes<HTMLButtonElement> & { readonly "data-colours"?: string } {
  if (!("device" in wanted)) return {};
  if ("Colours" in wanted.device) return typeof wanted.device.Colours === "string" ? { "data-colours": wanted.device.Colours } : {};
  return "Accent" in wanted.device ? { title: name, ...(wanted.device.Accent === null ? {} : { class: "of-hue", style: { "--own-accent": wanted.device.Accent } }) } : {};
}

/** Any colour, from the field that the system has for that. */
function OwnAccent(props: { readonly now: string | null; readonly want: (colour: string) => void }): JSX.Element {
  const name = (): string => say("setting.accent.own");
  return <input type="color" role="radio" aria-checked={props.now !== null} aria-label={name()} title={name()} value={props.now ?? undefined} onChange={(e) => props.want(e.currentTarget.value)} />;
}

function ControlOf(props: { readonly frame: Frame; readonly line: Line; readonly now: InForce; readonly want: (wanted: Wanted) => void; readonly id: string }): JSX.Element {
  const { line, frame, id } = props;
  if ("choices" in line && line.other) {
    const { choices, other } = line;
    const at = (): number => choices.findIndex(({ is }) => is(props.now));
    return <Choose label={say(`setting.${line.name}`)} words={choices.map(({ words }) => calls(words))} now={at()} none={at() < 0 ? other(props.now) : undefined} take={(i) => props.want(choices[i]!.wanted)} />;
  }
  if ("choices" in line) {
    return (
      <div class={line.name === "colours" ? "theme-cards" : line.name === "accent" ? "hues" : "choices"} role="radiogroup" aria-labelledby={id} aria-describedby={`${id}-about`}>
        <For each={line.choices}>
          {({ words, is, wanted }) => (
            <button role="radio" aria-checked={is(props.now)} onClick={() => props.want(wanted)} {...seenAs(wanted, calls(words))}>
              <When when={line.name === "colours" || line.name === "accent"} fallback={calls(words)}>
                <i aria-hidden="true" />
                <span>{calls(words)}</span>
              </When>
            </button>
          )}
        </For>
        <When when={line.name === "accent"}>
          <OwnAccent now={props.now.device.dress.own_accent} want={(colour) => props.want({ device: { OwnAccent: colour } })} />
        </When>
        <When when={line.name === "colours"}><MadeThemes frame={frame} now={props.now} want={props.want} /></When>
      </div>
    );
  }
  if ("isOn" in line) {
    return <button class="switch" role="switch" aria-checked={line.isOn(props.now)} aria-labelledby={id} aria-describedby={`${id}-about`} onClick={() => props.want(line.to(!line.isOn(props.now)))} />;
  }
  if ("text" in line) {
    const [wrong, setWrong] = createSignal<string>();
    const change = (text: string): void => void (setWrong(line.wrong(text, true)) ?? props.want(line.to(text)));
    return (
      <div class="written">
        <TextField label={say(`setting.${line.name}`)}
          type="text"
          autocomplete="off"
          spellcheck={false}
          aria-labelledby={id}
          aria-describedby={`${id}-about ${id}-wrong`}
          aria-invalid={wrong() !== undefined}
          value={line.text(props.now)}
          onInput={(e) => setWrong(line.wrong(e.currentTarget.value, false))}
          onChange={(e) => change(e.currentTarget.value)}
        />
        <p class="wrong" id={`${id}-wrong`} role="status">
          {wrong()}
        </p>
      </div>
    );
  }
  if ("font" in line) return <FontOf line={line} now={props.now} want={props.want} />;
  if ("page" in line) {
    return (
      <div class="choices">
        <button aria-describedby={id} onClick={() => pickPage(frame, (page) => props.want(line.to(page)))}>
          {pageSaid(line.page(props.now))}
        </button>
        <When when={line.page(props.now) !== null}>
          <IconButton of="close" words={say("settings.takePageAway")} does={() => props.want(line.to(null))} />
        </When>
      </div>
    );
  }
  return (
    <div class="choices">
      <button aria-describedby={id} onClick={() => pickTemplate(frame, (name) => props.want(line.to(name)))}>
        {line.template(props.now) ?? say("settings.noTemplate")}
      </button>
      <When when={line.template(props.now)}>
        {(name) => (
          <>
            <IconButton of="close" words={say("settings.takeTemplateAway")} does={() => props.want(line.to(null))} />
            <Missing frame={frame} name={name()} />
          </>
        )}
      </When>
    </div>
  );
}

/** These every device has, as whatever it has of that kind. */
const KINDS: readonly string[] = ["serif", "sans-serif", "monospace", "cursive", "system-ui"];
const namesOf = (fonts: string): readonly string[] => fonts.split(",").map((name) => name.replaceAll('"', "").replaceAll("'", "").trim()).filter((name) => name && !KINDS.includes(name));

/** Those made by others that he has loaded, beside Tine's own; and a file with one more. */
function MadeThemes(props: { readonly frame: Frame; readonly now: InForce; readonly want: (wanted: Wanted) => void }): JSX.Element {
  let file!: HTMLInputElement;
  const all = () => props.now.device.themes;
  const isWorn = (theme: MadeTheme): boolean => props.now.device.dress.made?.id === theme.id;
  const [installed] = createResource(installedFonts);
  /** The lists of which this device has not one font. */
  const missing = (): readonly (readonly string[])[] => {
    const made = props.now.device.dress.made, have = new Set(installed()?.map(([name]) => nameKey(pageName(name))));
    return made && have.size ? [made.text_font, made.title_font, made.code_font].filter((fonts) => fonts !== null).map(namesOf).filter((names) => names.length && !names.some((name) => have.has(nameKey(pageName(name))))) : [];
  };
  const take = async (): Promise<void> => {
    const taken = file.files?.[0];
    file.value = "";
    if (taken) props.frame.core.tell({ TakeTheme: await taken.text() });
  };
  const goes = (theme: MadeTheme): void => {
    if (isWorn(theme)) props.want({ device: { Colours: "Tine" } });
    props.want({ device: { Themes: all().filter(({ id }) => id !== theme.id) } });
  };
  return (
    <>
      <For each={all()}>
        {(theme) => (
          <div class="made">
            <button ref={(card) => createEffect(() => wearsMade(card, theme))} role="radio" aria-checked={isWorn(theme)} title={theme.author} data-colours="Made" onClick={() => props.want({ device: { Colours: { Made: theme.id } } })}>
              <i aria-hidden="true" />
              <span>{theme.name}</span>
            </button>
            <IconButton of="close" words={say("theme.goes", { name: theme.name })} does={() => goes(theme)} />
          </div>
        )}
      </For>
      <When when={missing().length}><p class="missing" role="status">{say("theme.fonts", { names: missing().map((names) => names.join(", ")).join("; ") })}</p></When>
      <button class="takes" onClick={() => file.click()}>{say("theme.load")}</button>
      <input ref={file} type="file" accept=".json,application/json" hidden onChange={() => void take()} />
    </>
  );
}

/** Of the fonts of this device. Of one that is not there, as it was chosen elsewhere or taken away since, it says so. */
function FontOf(props: { readonly line: Line & FontControl; readonly now: InForce; readonly want: (wanted: Wanted) => void }): JSX.Element {
  const [all] = createResource(installedFonts);
  const names = createMemo(() => (all() ?? []).filter(([, isFixed]) => isFixed || !props.line.isFixed).map(([name]) => name));
  const font = () => props.line.font(props.now);
  const at = (): number => { const now = font(); return now === null ? 0 : names().indexOf(now) + 1; };
  const isMissing = () => all.state === "ready" && font() !== null && at() === 0;
  return (
    <>
      <Choose label={say(`setting.${props.line.name}`)} words={[say("setting.font.style"), ...names()]} now={at() || (font() === null ? 0 : -1)} none={font() !== null && !at() ? font()! : undefined}
        take={(i) => props.want(props.line.to(i ? names()[i - 1]! : null))} />
      <When when={isMissing()}><p class="missing" role="status">{say("setting.font.missing")}</p></When>
    </>
  );
}

/** Says so when no block is a template of this name. */
function Missing(props: { readonly frame: Frame; readonly name: string }): JSX.Element {
  const [isMissing, setMissing] = createSignal(false);
  createEffect(() => {
    const name = nameKey(pageName(props.name));
    const asking = props.frame.core.ask({ Values: { of: "template", typed: "" } }, ALL, (answer) => {
      if (answer && "Used" in answer.rows) setMissing(answer.whole === "Yes" && !answer.rows.Used.some((t) => nameKey(pageName(t.words)) === name));
    });
    onCleanup(() => asking.end());
  });
  return (
    <When when={isMissing()}>
      <span class="missing" role="status">
        {say("settings.templateMissing")}
      </span>
    </When>
  );
}
