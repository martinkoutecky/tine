import { FloatingBox } from "../actions/FloatingBox";
import { imeOwnsKey } from "../base/shortcutKey";
import { msg, t } from "../i18n";
import { ReferenceDisclosure } from "./ReferenceDisclosure";
import { ToolbarActionIcon } from "./ToolbarActionIcon";
import { For, Show, createEffect, createMemo, createSignal, onCleanup, type JSX } from "solid-js";
import { backend } from "../interface";
import { bindingOwner, readOwned, writeOwned } from "../owned";
import { EmojiText } from "../render/emoji";
import { pushToast } from "../toasts";
import { hoverIntent } from "./hoverIntent";
import { useOwnerWindow, listen } from "../windowRealm";
import { mobileDrawerMode } from "../navigation/leaf";
import { sidebarOpen } from "../ui";
import {
  activeWorkspaceId,
  createWorkspace,
  deleteWorkspace,
  renameWorkspace,
  switchWorkspace,
  workspaceDisplayName,
  workspaces,
  type Workspace,
} from "../workspaces";

type EditState = { kind: "new"; value: string } | { kind: "rename"; id: string; value: string };

export function WorkspaceSwitcher(props: { compact?: boolean; toolbarStyle?: JSX.CSSProperties } = {}): JSX.Element {
  let root!: HTMLDivElement;
  let trigger!: HTMLButtonElement;
  let editInput: HTMLInputElement | undefined;
  const [hoverOpen, setHoverOpen] = createSignal(false);
  const hover = hoverIntent(() => setHoverOpen(false));
  const [menuOpen, setMenuOpen] = createSignal(false);
  // The edit's identity and its typed text are separate signals on purpose. The
  // form renders under a keyed <Show>; keying it on a state object rebuilt on
  // every keystroke replaced the <input> each time and destroyed any IME
  // composition in progress (master GH #498).
  const [edit, setEdit] = createSignal<EditState | null>(null);
  const [editValue, setEditValue] = createSignal("");
  const openEdit = (state: EditState) => {
    setEditValue(state.value);
    setEdit(state);
  };
  onCleanup(listen(useOwnerWindow(), "tine-open-workspace-menu", event => {
    // One visible switcher claims creation. A hidden chosen toolbar control
    // declines, letting the command reveal the sidebar instead.
    if (event.defaultPrevented || (props.compact && (mobileDrawerMode() || sidebarOpen() || props.toolbarStyle?.display === "none"))) return;
    event.preventDefault();
    setHoverOpen(false);
    setMenuOpen(true);
    if (event.detail.create) openEdit({ kind: "new", value: "" });
    else setEdit(null);
  }));
  const active = createMemo(() => workspaces().find((workspace) => workspace.id === activeWorkspaceId()));

  const closeMenu = () => {
    setMenuOpen(false);
    setEdit(null);
  };

  createEffect(() => {
    if (edit()) queueMicrotask(() => editInput?.focus());
  });

  // In the sidebar it is as wide as the button there.
  const boxClass = (name: string) => props.compact ? name : `${name} workspace-menu-wide`;

  const report = (operation: Promise<unknown>, message: string) => {
    void operation.catch((error) => pushToast(`${message}: ${String(error)}`, "error"));
  };

  const choose = (workspace: Workspace) => {
    setHoverOpen(false);
    closeMenu();
    report(switchWorkspace(workspace.id), "Couldn't switch workspace");
  };

  const submitEdit = () => {
    const state = edit();
    if (!state) return;
    const name = editValue().trim();
    if (!name) return;
    setEdit(null);
    if (state.kind === "new") report(createWorkspace(name), "Couldn't create workspace");
    else report(renameWorkspace(state.id, name), "Couldn't rename workspace");
  };

  const remove = async (workspace: Workspace) => {
    const owner = bindingOwner();
    const name = workspaceDisplayName(workspace);
    const confirmed = await readOwned(owner, backend().confirm(t("workspace-switcher-delete-workspace", { name: String(name) }), { title: t("confirm-delete-workspace"), okLabel: t("confirm-delete-workspace"), cancelLabel: t("confirm-cancel") }));
    if (confirmed.kind === "stale" || !confirmed.value) return;
    try {
      await writeOwned(owner, deleteWorkspace(workspace.id));
    } catch (error) {
      pushToast(msg("workspace-switcher-couldn-t-delete-workspace", { error: String(error) }), "error");
    }
  };

  return (
    <div
      class="workspace-switcher"
      classList={{ "workspace-switcher-compact": props.compact === true }}
      data-workspace-switcher
      data-toolbar-action={props.toolbarStyle ? "workspaces" : undefined}
      style={props.toolbarStyle}
      data-workspace-switcher-compact={props.compact ? "true" : undefined}
      ref={root}
      onMouseEnter={() => { hover.enter(); if (!menuOpen() && workspaces().length) setHoverOpen(true); }}
      onMouseLeave={hover.leave}
    >
      {/* GH #1024: in the toolbar it is one of the toolbar's icon buttons, with the toolbar's own glyph and no caret. */}
      <button
        ref={trigger}
        type="button"
        class={props.compact ? "icon-btn" : "workspace-switcher-btn"}
        aria-label={t("workspace-switcher-workspace", { name: String(active() ? workspaceDisplayName(active()!) : "loading") })}
        aria-haspopup="menu"
        aria-expanded={menuOpen() || hoverOpen()}
        disabled={!workspaces().length}
        onClick={() => {
          setHoverOpen(false);
          setMenuOpen((open) => !open);
          setEdit(null);
        }}
      >
        <Show when={!props.compact} fallback={<ToolbarActionIcon id="workspaces" />}>
          <span class="workspace-switcher-mark" aria-hidden="true">W</span>
          <span class="workspace-switcher-name">
            <EmojiText text={active() ? workspaceDisplayName(active()!) : "Workspace"} />
          </span>
          <ReferenceDisclosure class="workspace-switcher-caret" collapsed={false} />
        </Show>
      </button>

      <Show when={hoverOpen() && !menuOpen()}>
        <FloatingBox id="workspace-quick-menu" keys={false} at={root} gap={5} class={boxClass("workspace-quick-menu")} role="menu"
          label={t("workspace-switcher-quick-switch-workspace")} attrs={{ onMouseEnter: hover.enter, onMouseLeave: hover.leave }} dismiss={() => setHoverOpen(false)}>
          <For each={workspaces()}>
            {(workspace) => (
              <button
                type="button"
                role="menuitem"
                class="workspace-quick-row"
                classList={{ active: workspace.id === activeWorkspaceId() }}
                onClick={() => choose(workspace)}
              >
                <EmojiText text={workspaceDisplayName(workspace)} />
              </button>
            )}
          </For>
        </FloatingBox>
      </Show>

      <Show when={menuOpen()}>
        <FloatingBox id="workspace-switcher" veilClass={null} at={root} gap={5} class={boxClass("workspace-menu")} role="menu" label={t("workspace-switcher-workspaces")}
          opener={trigger} dismiss={closeMenu}>
          <For each={workspaces()}>
            {(workspace) => (
              <div class="workspace-menu-row" classList={{ active: workspace.id === activeWorkspaceId() }}>
                <button type="button" role="menuitem" class="workspace-menu-name" onClick={() => choose(workspace)}>
                  <EmojiText text={workspaceDisplayName(workspace)} />
                </button>
                <button
                  type="button"
                  class="workspace-menu-action"
                  aria-label={t("workspace-switcher-rename", { name: String(workspaceDisplayName(workspace)) })}
                  title={t("workspace-switcher-rename-action")}
                  onClick={() => openEdit({ kind: "rename", id: workspace.id, value: workspaceDisplayName(workspace) })}
                >{t("workspace-switcher-rename-action")}</button>
                <button
                  type="button"
                  class="workspace-menu-action danger"
                  aria-label={t("workspace-switcher-delete", { name: String(workspaceDisplayName(workspace)) })}
                  title={t("workspace-switcher-delete-action")}
                  onClick={() => void remove(workspace)}
                >{t("workspace-switcher-delete-action")}</button>
              </div>
            )}
          </For>
          <div class="ctx-sep" />
          <button
            type="button"
            role="menuitem"
            class="workspace-new-btn"
            onClick={() => openEdit({ kind: "new", value: "" })}
          >{t("workspace-switcher-new-workspace")}</button>
          <Show when={edit()} keyed>
            {(state) => (
              <form
                class="workspace-edit-form"
                onSubmit={(event) => {
                  event.preventDefault();
                  submitEdit();
                }}
              >
                <input data-typed="none"
                  ref={editInput}
                  class="workspace-edit-input"
                  aria-label={state.kind === "new" ? t("workspace-switcher-new-workspace-name") : t("workspace-switcher-workspace-name")}
                  value={state.value}
                  maxlength={80}
                  onInput={(event) => setEditValue(event.currentTarget.value)}
                  onKeyDown={(event) => {
                    if (imeOwnsKey(event)) return;
                    if (event.key === "Escape") setEdit(null);
                  }}
                />
                <button class="settings-btn" type="submit" disabled={!editValue().trim()}>{state.kind === "new" ? t("workspace-switcher-create") : t("workspace-switcher-save")}</button>
              </form>
            )}
          </Show>
        </FloatingBox>
      </Show>
    </div>
  );
}
