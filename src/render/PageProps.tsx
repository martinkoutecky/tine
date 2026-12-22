import { dismissTopTransient, registerTransientLayer } from "../actions";
import { imeOwnsKey } from "../base/shortcutKey";
import { msg, t } from "../i18n";
import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount, untrack, type JSX } from "solid-js";
import { pagePropsPanel, closePageProps, type PropsPanelScope } from "../ui";
import {
  formatForBlock, node, loadedPage, pageHeaderProperties, pageOpening, pageInstanceGeneration, propertyHomeEditable,
  setBlockProperty, setPageProperty,
} from "../document";
import { PAGE_PROP_SPECS, isEditablePropertyKey, FORM_MANAGED, hides, propertiesByIdentity, propertyKeyIdentities, type PagePropSpec, facetsOf } from "../text";
import { literalBlockLine } from "./block";
import { blockRegions } from "../text/parse";
import { bindingCurrent, type Binding } from "../binding";
import { pushToast } from "../toasts";
import "../styles/props-panel.css";
import { viewportOf } from "../windowRealm";

// Properties panel: labelled fields for the properties of a page's pre-block or
// of one block. Every field reads the current value and writes back through the
// document (undo-safe, persisted via the normal save path). Opened from the page
// title gear, the "/Page properties" command, the page menu, or a block's menu.
// GH #164 (master eae864acb): ANY key the file has, plus an add-row; the five
// page presets stay first; an undeclared key labels itself and edits as text.
export function PageProps(): JSX.Element {
  return (
    <Show when={pagePropsPanel()} keyed>
      {(p) => <Panel scope={p.scope} x={p.x} y={p.y} binding={p.binding} />}
    </Show>
  );
}

// Machine-managed keys (`id`, `collapsed`, `logseq.order-list-type`, `tine.*`)
// keep their own surfaces. Other hidden editor keys remain editable here.
// The Rust policy owns this list independently of textarea visibility.
// `own` is the scope's own properties ({@link ownProperties}), read once per
// change of the scope's source by the panel and shared by its callers.
function machineManaged(own: [string, string][], key: string): boolean {
  return hides(FORM_MANAGED, key, own);
}

/** The scope's own primary properties: a block's, or a page's header's,
 *  never its opening text's (D-20261119-PG). One parse of that source. */
function ownProperties(scope: PropsPanelScope): [string, string][] {
  const page = scope.kind === "page" ? loadedPage(scope.name) : undefined;
  const raw = scope.kind === "block" ? node(scope.id)?.raw ?? "" : (page && pageOpening(page).properties) ?? "";
  const format = scope.kind === "block" ? formatForBlock(scope.id) : page?.format ?? "md";
  return blockRegions(raw, format).properties.filter((p) => p.primary).map((p): [string, string] => [p.key, p.value]);
}

function existingProperties(scope: PropsPanelScope): [string, string][] {
  if (scope.kind === "page") {
    const page = loadedPage(scope.name);
    return page ? pageHeaderProperties(page, null, true) : [];
  }
  const n = node(scope.id);
  return n ? facetsOf(n.raw, formatForBlock(scope.id)).properties : [];
}

// DOM owners survive a reload. Deferred writes additionally own the loaded-page
// generation, which retires even when their unchanged live objects survive.
const subjectOf = (scope: PropsPanelScope): object | undefined =>
  scope.kind === "page" ? loadedPage(scope.name) : node(scope.id);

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

/** Presets (page scope only, shown even when absent) then every other property
 *  the scope has. Presets stay FIRST so the first `.pp-input` is a preset. */
function rowsFor(scope: PropsPanelScope, own: [string, string][], existing: ReturnType<typeof propertiesByIdentity>): PagePropSpec[] {
  const rows = scope.kind === "page" ? [...PAGE_PROP_SPECS] : [];
  const presets = new Set(propertyKeyIdentities(rows.map((spec) => spec.key)));
  for (const [identity, [key]] of existing) {
    if (presets.has(identity) || machineManaged(own, key)) continue;
    rows.push({ key, label: key, hint: "", kind: "text" });
  }
  return rows;
}

const sameKeys = (a: PagePropSpec[], b: PagePropSpec[]) =>
  a.length === b.length && a.every((row, i) => row.key === b[i].key);

function Panel(props: { scope: PropsPanelScope; x: number; y: number; binding: Binding }): JSX.Element {
  const viewport = typeof window !== "undefined" ? viewportOf() : { width: 1280, height: 800 };
  const w = viewport.width;
  const h = viewport.height;
  const left = Math.max(8, Math.min(props.x, w - 332));
  // Anchor at the click, then once mounted lift the panel up by its measured
  // height so its full content stays on-screen — no scrollbar for normal content.
  const [top, setTop] = createSignal(Math.max(8, Math.min(props.y, h - 380)));
  let el: HTMLDivElement | undefined;
  createEffect(() => {
    const unregister = registerTransientLayer({ id: "page-properties", root: () => el ?? null, dismiss: () => { closePageProps(); return true; } });
    onCleanup(unregister);
  });
  onMount(() => setTop(Math.max(8, Math.min(props.y, h - (el?.offsetHeight ?? 380) - 8))));
  // Keyed by the KEY SET: an unrelated store change (reload, save) must not
  // remount the fields and discard what the user is halfway through typing.
  const own = createMemo(() => ownProperties(props.scope));
  const existing = createMemo(() => propertiesByIdentity(existingProperties(props.scope)));
  const rows = createMemo(() => rowsFor(props.scope, own(), existing()), undefined, { equals: sameKeys });
  // An unknown or no-longer-loaded page/block shows the read-only notice, never an edit row.
  const writable = createMemo(() => propertyHomeEditable(props.scope));
  // Fields once shown stay, locked, while the page cannot be written: a delete that
  // comes back, or a page that turns read-only, must not discard a typed value.
  const shown = createMemo<boolean>((was) => was || writable(), false);
  const subject = untrack(() => subjectOf(props.scope));
  const name = props.scope.kind === "page" ? props.scope.name : node(props.scope.id)?.page;
  const instance = untrack(() => name ? pageInstanceGeneration(name) : null);
  const property = (key: string) => existing().get(propertyKeyIdentities([key])[0]);
  const savedValue = (key: string) => {
    const value = property(key)?.[1] ?? "";
    return props.scope.kind === "block" ? value.trim() : value;
  };
  const write = (key: string, value: string | null) => writeOne(props.scope, props.binding, subject, instance, property(key)?.[0] ?? key, value);
  const format = props.scope.kind === "page" ? (loadedPage(props.scope.name)?.format ?? "md") : formatForBlock(props.scope.id);
  const heading = createMemo(() => scopeLabel(props.scope));
  const drafts = new Set<Draft>();
  const hold = (draft: Draft) => { drafts.add(draft); onCleanup(() => drafts.delete(draft)); };
  // Every way out but Escape writes what is still a draft, and stays while one is refused.
  const leave = () => { if ([...drafts].every((write) => write())) closePageProps(); };
  return (
    <div
      class="pp-overlay"
      onClick={leave}
      onContextMenu={(e) => {
        e.preventDefault();
        leave();
      }}
    >
      <div ref={el} class="page-props-panel" style={{ left: `${left}px`, top: `${top()}px` }} onClick={(e) => e.stopPropagation()}>
        <div class="pp-head">
          {heading().title} <span class="pp-page">{heading().subject}</span>
        </div>
        <Show when={!writable()}><div class="pp-hint">{t("page-props-read-only", { kind: props.scope.kind })}</div></Show>
        <Show when={shown()}>
          <fieldset class="pp-fields" disabled={!writable()}>
            <For each={rows()}>{(spec) => <Field saved={savedValue(spec.key)} spec={spec} format={format} write={write} hold={hold} leave={leave} />}</For>
            <AddRow exists={(key) => !!property(key)} own={own} format={format} write={write} hold={hold} />
          </fieldset>
        </Show>
        <div class="pp-foot">
          <button class="pp-done" onClick={leave}>{t("page-props-done")}</button>
        </div>
      </div>
    </div>
  );
}

type Write = (key: string, value: string | null) => boolean;
/** Writes a field's unwritten value, if it has one. False: refused, still a draft. */
type Draft = () => boolean;

function Field(props: { saved: string; spec: PagePropSpec; format: "md" | "org"; write: Write; hold: (draft: Draft) => void; leave: () => void }): JSX.Element {
  // The value last written or read; only a real local edit writes (see commit).
  let saved = props.saved;
  const write = (value: string | null) => props.write(props.spec.key, value);

  if (props.spec.kind === "bool") {
    const [on, setOn] = createSignal(saved.toLowerCase() === "true");
    return (
      <label class="pp-field pp-bool">
        <input
          type="checkbox"
          checked={on()}
          onChange={(e) => {
            const checked = e.currentTarget.checked;
            if (write(checked ? "true" : null)) setOn(checked);
            else e.currentTarget.checked = on();
          }}
        />
        <span class="pp-text">
          <span class="pp-label">{props.spec.label}</span>
          <span class="pp-hint">{props.spec.hint}</span>
        </span>
      </label>
    );
  }

  const [v, setV] = createSignal(saved);
  // Only write on an actual local edit. Otherwise blurring/closing the panel
  // re-commits the value read when it opened — clobbering a concurrent external
  // edit (OG/Syncthing) that the file-watcher reloaded while the panel was open.
  const commit = () => {
    if (v() !== saved && write(v().trim() || null)) saved = v();
    return v() === saved;
  };
  props.hold(commit);
  // A key with no preset is removable; presets clear by emptying the field. A
  // A key outside the editable grammar is shown
  // read-only: rewriting it would keep a key some Tine readers cannot see.
  const removable = !PAGE_PROP_SPECS.some((spec) => spec.key === props.spec.key);
  const editable = isEditablePropertyKey(props.spec.key, props.format);
  return (
    <div class="pp-field">
      <div class="pp-row-head">
        <label class="pp-label">{props.spec.label}</label>
        <Show when={removable}>
          <button class="pp-remove" title={t("page-props-remove", { key: String(props.spec.key) })} onClick={() => write(null)}>{t("page-props-remove-action")}</button>
        </Show>
      </div>
      <input
        class="pp-input"
        disabled={!editable}
        title={editable ? undefined : t("page-props-tine-can-remove-this-key-but-not-rewrite")}
        value={v()}
        placeholder={props.spec.kind === "list" ? t("page-props-comma-separated") : ""}
        onInput={(e) => setV(e.currentTarget.value)}
        onKeyDown={(e) => {
          e.stopPropagation();
          if (imeOwnsKey(e)) return;
          if (e.key === "Enter") {
            if (commit()) props.leave();
          } else if (e.key === "Escape") {
            if (dismissTopTransient("escape")) e.preventDefault();
          }
        }}
        onBlur={commit}
      />
      <Show when={props.spec.hint}>
        <div class="pp-hint">{props.spec.hint}</div>
      </Show>
    </div>
  );
}

function AddRow(props: { exists: (key: string) => boolean; own: () => [string, string][]; format: "md" | "org"; write: Write; hold: (draft: Draft) => void }): JSX.Element {
  const [key, setKey] = createSignal("");
  const [value, setValue] = createSignal("");
  // isEditablePropertyKey is the grammar every Tine reader finds again, so an
  // added key can be updated and removed. Machine-managed keys have their own
  // surfaces; an existing key is edited on its own row (the add-row would
  // silently replace a value the user can see above).
  const trimmed = () => key().trim();
  const refusal = createMemo(() => {
    const k = trimmed();
    if (!k) return null;
    if (!isEditablePropertyKey(k, props.format)) return t("page-prose-key-grammar");
    if (machineManaged(props.own(), k)) return t("page-prose-key-managed", { key: k });
    if (props.exists(k)) return t("page-prose-key-exists", { key: k });
    return null;
  });
  const valid = () => !!trimmed() && !refusal();
  // A new row is a draft once its Add was refused; one never added is dropped on leaving.
  let refused = false;
  const commit = () => {
    refused = false;
    if (!valid() || (refused = !props.write(trimmed(), value().trim() || null))) return;
    setKey("");
    setValue("");
  };
  props.hold(() => { if (refused) commit(); return !refused; });
  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (imeOwnsKey(e)) return;
    if (e.key === "Enter") commit();
    else if (e.key === "Escape" && dismissTopTransient("escape")) e.preventDefault();
  };
  return (
    <div class="pp-field pp-add">
      <label class="pp-label">{t("page-props-add-a-property")}</label>
      <div class="pp-add-row">
        <input class="pp-input pp-add-key" value={key()} placeholder={t("page-props-key")} onInput={(e) => setKey(e.currentTarget.value)} onKeyDown={onKeyDown} />
        <input class="pp-input pp-add-value" value={value()} placeholder={t("page-props-value")} onInput={(e) => setValue(e.currentTarget.value)} onKeyDown={onKeyDown} />
        <button class="pp-add-commit" disabled={!valid()} onClick={commit}>{t("page-props-add")}</button>
      </div>
      <Show when={refusal()} fallback={<div class="pp-hint">{t("page-props-any-key-you-like-written-to-the-file")}</div>}>
        <div class="pp-hint pp-error">{refusal()}</div>
      </Show>
    </div>
  );
}
