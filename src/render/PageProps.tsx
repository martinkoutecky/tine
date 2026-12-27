import { dismissTopTransient } from "../actions";
import { FloatingBox } from "../actions/FloatingBox";
import { imeOwnsKey } from "../base/shortcutKey";
import { msg, t } from "../i18n";
import { For, Show, createComputed, createMemo, onCleanup, untrack, type JSX } from "solid-js";
import { createStore } from "solid-js/store";
import { pagePropsPanel, closePageProps, type PropsPanelScope } from "../ui";
import {
  formatForBlock, node, loadedPage, pageHeaderProperties, pageOpening, pageInstanceGeneration, propertyHomeEditable,
  confirmDiscardUntaken, historyReplaying, historyStep, keepTitleOpen, pinPageWhileDrafting, setBlockProperty, setPageProperty,
} from "../document";
import { COMMENT_QUOTE_KEY, PAGE_PROP_SPECS, isEditablePropertyKey, FORM_MANAGED, hides, propertiesByIdentity, propertyKeyIdentities, type PagePropSpec, facetsOf, parseBody } from "../text";
import { literalBlockLine } from "./block";
import { blockRegions, parsedPropertiesOf } from "../text/parse";
import { bindingCurrent, type Binding } from "../binding";
import { pushToast } from "../toasts";
import "../styles/props-panel.css";

// Properties panel: labelled fields for the properties of a page's pre-block or
// of one block. Every field reads the current value and writes back through the
// document (undo-safe, persisted via the normal save path). Opened from the page
// title gear, the "/Page properties" command, the page menu, or a block's menu.
// GH #164 (master eae864acb): ANY key the file has, plus an add-row; the five
// page presets stay first; an undeclared key labels itself and edits as text.
export function PageProps(): JSX.Element {
  return (
    <Show when={pagePropsPanel()} keyed>
      {(p) => <Panel panel={p} scope={p.scope} x={p.x} y={p.y} binding={p.binding} />}
    </Show>
  );
}

// Machine-managed keys (`id`, `collapsed`, `logseq.order-list-type`, `tine.*`)
// keep their own surfaces. Other hidden editor keys remain editable here.
// The Rust policy owns this list independently of textarea visibility.
// `own` is {@link ownProperties}, read once per change of the scope's source.
function machineManaged(own: [string, string][], key: string): boolean {
  return hides(FORM_MANAGED, key, own);
}

/** What the policy reads of the scope's own primary properties: whether they make it a comment. They are a
 *  block's, or a page's header's, never its opening text's. One parse of that source. */
function ownProperties(scope: PropsPanelScope): [string, string][] {
  const page = scope.kind === "page" ? loadedPage(scope.name) : undefined;
  const raw = scope.kind === "block" ? node(scope.id)?.raw ?? "" : (page && pageOpening(page).properties) ?? "";
  const format = scope.kind === "block" ? formatForBlock(scope.id) : page?.format ?? "md";
  const quote = propertiesByIdentity(blockRegions(raw, format).properties.filter((p) => p.primary).map((p) => [p.key, p.value])).get(COMMENT_QUOTE_KEY);
  return quote ? [[...quote]] : [];
}

function existingProperties(scope: PropsPanelScope): [string, string][] {
  if (scope.kind === "page") {
    const page = loadedPage(scope.name);
    return page ? pageHeaderProperties(page, null, true) : [];
  }
  const n = node(scope.id);
  return n ? facetsOf(n.raw, formatForBlock(scope.id)).properties : [];
}

/** What the panel shows. `at`: the object a save replaces when it splits, for a page its first root, which can hold the
 *  page's properties. `lines`: every line shown, by place and value; null, and equal to nothing, when a place is unknown. */
type View = { at: ReturnType<typeof node> | undefined; existing: ReturnType<typeof propertiesByIdentity>; lines: string | null; locked: boolean };
function look(scope: PropsPanelScope, format: "md" | "org"): View {
  const at = node(scope.kind === "block" ? scope.id : loadedPage(scope.name)?.roots[0] ?? ""), own = existingProperties(scope);
  const fields: ReturnType<typeof parsedPropertiesOf> = scope.kind === "block" && at ? parsedPropertiesOf(parseBody(at.raw, format)) : own;
  return { at, existing: propertiesByIdentity(own), lines: fields.some((field) => field[2] === null) ? null : JSON.stringify(fields), locked: false };
}

// DOM owners survive a reload. Deferred writes additionally own the loaded-page
// generation, which retires even when their unchanged live objects survive. A
// block's own object is replaced when a save splits it, so its page stands for it.
const subjectOf = (scope: PropsPanelScope): object | undefined =>
  loadedPage((scope.kind === "page" ? scope.name : node(scope.id)?.page) ?? "");

/** The one write door of the panel. A write lands only while the graph session
 *  (`binding`) AND the subject instance captured at open are both current;
 *  otherwise it is refused visibly and the panel closes, so a typed edit is
 *  never dropped silently and never overwrites an intervening change. False
 *  too while the setter refuses (a graph rewrite, a held page). */
function writeOne(scope: PropsPanelScope, binding: Binding, subject: object | undefined, instance: number | null, key: string, value: string | null): boolean {
  const name = scope.kind === "page" ? scope.name : node(scope.id)?.page;
  const stale = !bindingCurrent(binding) ? "graph" : !subject || subjectOf(scope) !== subject || !name || pageInstanceGeneration(name) !== instance
    ? scope.kind : null;
  if (stale) {
    pushToast(msg("page-props-stale-panel", { stale, key }), "error");
    closePageProps();
    return false;
  }
  return scope.kind === "page" ? setPageProperty(scope.name, key, value) : setBlockProperty(scope.id, key, value);
}

function scopeLabel(scope: PropsPanelScope): { title: string; subject: string } {
  if (scope.kind === "page") return { title: t("page-props-page-properties"), subject: scope.name };
  const first = literalBlockLine(node(scope.id)?.raw ?? "");
  return { title: t("page-props-block-properties"), subject: first.length > 48 ? `${first.slice(0, 48)}…` : first };
}

/** Presets (page scope only, shown even when absent) then a row for every other key
 *  of `keys`. Presets stay FIRST so the first `.pp-input` is a preset. */
function rowsFor(scope: PropsPanelScope, own: [string, string][], keys: string[]): PagePropSpec[] {
  const rows = scope.kind === "page" ? [...PAGE_PROP_SPECS] : [];
  const shown = new Set(propertyKeyIdentities(rows.map((spec) => spec.key)));
  for (const [i, identity] of propertyKeyIdentities(keys).entries()) {
    if (shown.has(identity) || machineManaged(own, keys[i])) continue;
    shown.add(identity);
    rows.push({ key: keys[i], label: keys[i], hint: "", kind: "text" });
  }
  return rows;
}

const sameKeys = (a: PagePropSpec[], b: PagePropSpec[]) =>
  a.length === b.length && a.every((row, i) => row.key === b[i].key);

/** What a panel holds until it closes. The window that draws it can close first; the next one draws the same panel.
 *  `drafts`: the typed values not written yet, by key identity. A field may unmount whenever the rows change. Only a
 *  draft is written on leaving, so an untouched field never overwrites a value reloaded underneath. `added`: the Add
 *  row, a draft once it was submitted and refused. `view`: what it showed last; `told`: it said why it is locked;
 *  `writing`: its own write is changing the lines now; `steps`: what it did, in the undo history. */
function holdFor(scope: PropsPanelScope) {
  const name = scope.kind === "page" ? scope.name : node(scope.id)?.page;
  const [drafts, setDrafts] = createStore<Record<string, Draft>>({});
  const [added, setAdded] = createStore<Added>({ key: "", value: "", submitted: false });
  return { name, view: undefined as View | undefined, told: false, writing: false, steps: new WeakSet<object>(), subject: subjectOf(scope), instance: name ? pageInstanceGeneration(name) : null, drafts, setDrafts, added, setAdded };
}
type PropsPanel = NonNullable<ReturnType<typeof pagePropsPanel>>;
const held = new WeakMap<PropsPanel, ReturnType<typeof holdFor>>();

function Panel(props: { panel: PropsPanel; scope: PropsPanelScope; x: number; y: number; binding: Binding }): JSX.Element {
  const hold = held.get(props.panel) ?? untrack(() => holdFor(props.scope));
  held.set(props.panel, hold);
  const { name, subject, instance, drafts, setDrafts, added, setAdded } = hold;
  const unwritten = (): Draft[] => [...Object.values(drafts), ...(added.submitted ? [added] : [])];
  const untaken = () => {
    const rows = unwritten();
    return name && rows.length ? { page: name, text: rows.map((row) => `${row.key}:: ${row.value}`).join("\n"), parts: rows } : null;
  };
  onCleanup(pinPageWhileDrafting(() => null, untaken));
  onCleanup(keepTitleOpen(() => name));
  // Keyed by the KEY SET: an unrelated store change (reload, save) must not
  // remount the fields and discard what the user is halfway through typing.
  const format = props.scope.kind === "page" ? (loadedPage(props.scope.name)?.format ?? "md") : formatForBlock(props.scope.id);
  const own = createMemo(() => ownProperties(props.scope));
  // Open, or locked for good. Once a save has replaced the object the shown lines stand in and they are not the same,
  // the panel cannot say which line a value belongs to: it shows what it showed, writes nothing and takes no letter.
  // The panel, not a draft, holds this: a draft comes and goes with each letter. An undo and the panel's own write show their lines and do not lock;
  // another instance is refused in `writeOne`.
  const view = createMemo((): View => {
    const was = hold.view;
    if (was?.locked) return was;
    const now = look(props.scope, format);
    if (!now.at) return hold.view = { ...now, at: was?.at, lines: was?.lines ?? null };
    const locked = !!was?.at && was.at !== now.at && (was.lines === null || was.lines !== now.lines)
      && !hold.writing && !historyReplaying() && pageInstanceGeneration(name!) === instance;
    return hold.view = locked ? { ...was!, locked } : now;
  });
  const existing = () => view().existing;
  const locked = createMemo(() => view().locked);
  const refuse = (key: string) => {
    if (!hold.told) pushToast(msg("page-props-stale-panel", { stale: props.scope.kind, key }), "error");
    hold.told = true;
  };
  createComputed(() => locked() && untrack(() => {
    if (added.key.trim() || added.value.trim()) setAdded("submitted", true); // Add cannot be pressed any more
    if (unwritten().length) refuse(unwritten()[0].key);
  }));
  const idOf = (key: string) => `prop:${propertyKeyIdentities([key])[0]}`;
  const property = (key: string) => existing().get(propertyKeyIdentities([key])[0]);
  // A row once shown stays until the panel closes, empty like a preset when its property is gone, so that no other row
  // comes to stand under the pointer. New properties come after the rows there are.
  const rows = createMemo<PagePropSpec[]>((was) => rowsFor(props.scope, own(), [...was.map(({ key }) => property(key)?.[0] ?? key), ...[...existing().values()].map(([key]) => key), ...Object.values(drafts).map((draft) => draft.key)]),
    [], { equals: sameKeys });
  // An unknown or no-longer-loaded page/block shows the read-only notice, never an edit row.
  const writable = createMemo(() => propertyHomeEditable(props.scope));
  // Fields once shown stay, locked, while the page cannot be written: a delete that
  // comes back, or a page that turns read-only, must not discard a typed value,
  // which the window that draws the panel next shows too.
  const shown = createMemo<boolean>((was) => was || writable() || !!untaken(), false);
  const savedValue = (key: string) => {
    const value = property(key)?.[1] ?? "";
    return props.scope.kind === "block" ? value.trim() : value;
  };
  const write = (key: string, value: string | null) => {
    hold.writing = true;
    const before = historyStep("undo");
    let written: boolean;
    try { written = !locked() && writeOne(props.scope, props.binding, subject, instance, property(key)?.[0] ?? key, value); }
    finally { hold.writing = false; }
    const step = historyStep("undo");
    if (step && step !== before) hold.steps.add(step);
    if (written) setDrafts(idOf(key), undefined!);
    return written;
  };
  // Undo and redo take back and repeat what this panel did, never an older edit of the page behind it. What is typed and
  // not written yet is the field's own to undo.
  const runs = (command: string, run: () => void) => {
    const way = command === "editor/undo" ? "undo" : command === "editor/redo" ? "redo" : null;
    const step = way && !unwritten().length && historyStep(way);
    if (!way || !step || !hold.steps.has(step)) return false;
    run();
    const back = historyStep(way === "undo" ? "redo" : "undo");
    if (back) hold.steps.add(back);
    return true;
  };
  const save = (draft: Draft | undefined) => !draft || write(draft.key, draft.value.trim() || null);
  const heading = createMemo(() => scopeLabel(props.scope));
  // isEditablePropertyKey is the grammar every Tine reader finds again, so an
  // added key can be updated and removed. Machine-managed keys have their own
  // surfaces; an existing key is edited on its own row (the add-row would
  // silently replace a value the user can see above).
  const refusal = createMemo(() => {
    const k = added.key.trim();
    if (!k && !added.submitted) return null;
    if (!isEditablePropertyKey(k, format)) return t("page-prose-key-grammar");
    if (machineManaged(own(), k)) return t("page-prose-key-managed", { key: k });
    if (property(k) || drafts[idOf(k)]) return t("page-prose-key-exists", { key: k });
    return null;
  });
  const add = () => {
    if (!added.key.trim() || refusal()) return;
    setAdded(write(added.key.trim(), added.value.trim() || null) ? { key: "", value: "", submitted: false } : { submitted: true });
  };
  const drop = () => {
    // Dropped first: removing a focused field can fire its blur, which writes a draft.
    for (const id of Object.keys(drafts)) setDrafts(id, undefined!);
    closePageProps();
  };
  // Every way out but Escape writes every draft, and asks while one is left. True: left.
  let asking: Promise<boolean> | undefined;
  const leave = props.panel.leave = () => {
    Object.values(drafts).forEach(save);
    if (added.submitted) add();
    const text = untaken();
    if (!text || pagePropsPanel() !== props.panel) return closePageProps(), true; // a stale panel said so and closed
    return asking ??= confirmDiscardUntaken(text).then((discard) => {
      if (discard && pagePropsPanel() === props.panel) drop();
      return discard;
    }).finally(() => { asking = undefined; });
  };
  return (
    <FloatingBox id="page-properties" tight="lift" class="page-props-panel" veilClass="pp-overlay" at={{ x: props.x, y: props.y }} runs={runs}
      dismiss={(reason) => { if (reason === "escape") drop(); else leave(); }}>
        <div class="pp-head">
          {heading().title} <span class="pp-page">{heading().subject}</span>
        </div>
        <Show when={!writable()}><div class="pp-hint">{t("page-props-read-only", { kind: props.scope.kind })}</div></Show>
        <Show when={shown()}>
          <fieldset class="pp-fields" disabled={!writable() && !locked()}>
            <For each={rows()}>{(spec) => <Field
              spec={spec}
              format={format}
              locked={locked()}
              there={!!property(spec.key)}
              value={drafts[idOf(spec.key)]?.value ?? savedValue(spec.key)}
              edit={(value) => locked() ? refuse(spec.key) : setDrafts(idOf(spec.key), value === savedValue(spec.key) ? undefined! : { key: spec.key, value })}
              save={() => save(drafts[idOf(spec.key)])}
              write={(value) => write(spec.key, value)}
              leave={leave}
            />}</For>
            <AddRow row={added} locked={locked()} refusal={refusal()} add={add} edit={(part) => {
              if (locked()) return refuse(part.key || part.value || "");
              setAdded(part);
              if (!added.key.trim() && !added.value.trim()) setAdded("submitted", false);
            }} />
          </fieldset>
        </Show>
        <div class="pp-foot">
          <button class="pp-done" onClick={leave}>{t("page-props-done")}</button>
        </div>
    </FloatingBox>
  );
}

type Draft = { key: string; value: string };
type Added = Draft & { submitted: boolean };

/** Reports what was typed. A locked field refuses it, though an input method can go on typing into one, and shows its own value again. */
function typed(e: { currentTarget: HTMLInputElement }, edit: (value: string) => void, value: () => string) {
  edit(e.currentTarget.value);
  if (e.currentTarget.value !== value()) e.currentTarget.value = value();
}

/** A letter pressed in a read-only field, which fires no input event. */
const isLetter = (e: KeyboardEvent) => e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey;

/** `there`: the property exists. `value` is the draft, or else the saved value; `save` writes the draft, if there is one. */
function Field(props: { value: string; locked: boolean; there: boolean; spec: PagePropSpec; format: "md" | "org"; edit: (value: string) => void; save: () => void; write: (value: string | null) => void; leave: () => void }): JSX.Element {
  if (props.spec.kind === "bool") {
    const on = () => props.value.toLowerCase() === "true";
    return (
      <label class="pp-field pp-bool">
        <input
          type="checkbox"
          checked={on()}
          disabled={props.locked}
          onChange={(e) => {
            props.write(e.currentTarget.checked ? "true" : null);
            e.currentTarget.checked = on();
          }}
        />
        <span class="pp-text">
          <span class="pp-label">{props.spec.label}</span>
          <span class="pp-hint">{props.spec.hint}</span>
        </span>
      </label>
    );
  }

  // A key with no preset is removable; presets clear by emptying the field. A
  // A key outside the editable grammar is shown
  // read-only: rewriting it would keep a key some Tine readers cannot see.
  const removable = !PAGE_PROP_SPECS.some((spec) => spec.key === props.spec.key);
  const editable = isEditablePropertyKey(props.spec.key, props.format);
  const remove = (event: MouseEvent & { currentTarget: HTMLButtonElement }) => {
    const row = event.currentTarget.closest(".pp-field");
    props.write(null);
    // From the keyboard, Tab goes on from this row: the button, disabled now, cannot keep the focus.
    if (!event.detail) row?.querySelector("input")?.focus();
  };
  return (
    <div class="pp-field">
      <div class="pp-row-head">
        <label class="pp-label">{props.spec.label}</label>
        <Show when={removable}>
          <button class="pp-remove" disabled={props.locked || !props.there} title={t("page-props-remove", { key: String(props.spec.key) })} onClick={remove}>{t("page-props-remove-action")}</button>
        </Show>
      </div>
      <input
        class="pp-input"
        disabled={!editable}
        readOnly={props.locked}
        title={editable ? undefined : t("page-props-tine-can-remove-this-key-but-not-rewrite")}
        value={props.value}
        placeholder={props.spec.kind === "list" ? t("page-props-comma-separated") : ""}
        onInput={(e) => typed(e, props.edit, () => props.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (imeOwnsKey(e)) return;
          if (props.locked && isLetter(e)) props.edit(e.key);
          else if (e.key === "Enter") {
            props.leave();
          } else if (e.key === "Escape") {
            if (dismissTopTransient("escape")) e.preventDefault();
          }
        }}
        onBlur={() => props.save()}
      />
      <Show when={props.spec.hint}>
        <div class="pp-hint">{props.spec.hint}</div>
      </Show>
    </div>
  );
}

function AddRow(props: { row: Added; locked: boolean; refusal: string | null; edit: (part: Partial<Added>) => void; add: () => void }): JSX.Element {
  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (imeOwnsKey(e)) return;
    if (props.locked && isLetter(e)) props.edit({ key: e.key });
    else if (e.key === "Enter") props.add();
    else if (e.key === "Escape" && dismissTopTransient("escape")) e.preventDefault();
  };
  return (
    <div class="pp-field pp-add">
      <label class="pp-label">{t("page-props-add-a-property")}</label>
      <div class="pp-add-row">
        <input class="pp-input pp-add-key" readOnly={props.locked} value={props.row.key} placeholder={t("page-props-key")} onInput={(e) => typed(e, (key) => props.edit({ key }), () => props.row.key)} onKeyDown={onKeyDown} />
        <input class="pp-input pp-add-value" readOnly={props.locked} value={props.row.value} placeholder={t("page-props-value")} onInput={(e) => typed(e, (value) => props.edit({ value }), () => props.row.value)} onKeyDown={onKeyDown} />
        <button class="pp-add-commit" disabled={props.locked || !props.row.key.trim() || !!props.refusal} onClick={() => props.add()}>{t("page-props-add")}</button>
      </div>
      <Show when={props.refusal} fallback={<div class="pp-hint">{t("page-props-any-key-you-like-written-to-the-file")}</div>}>
        <div class="pp-hint pp-error">{props.refusal}</div>
      </Show>
    </div>
  );
}
