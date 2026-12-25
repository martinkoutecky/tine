import { render, t } from "../i18n";
import { For, Show, createSignal, type JSX } from "solid-js";
import { linkAuxClick, linkMouseDown } from "../navigation";
import { toolbarActionLabel, type ToolbarActionId } from "../prefs/state";
import { FloatingBox } from "../actions/FloatingBox";

export interface TopbarOverflowMenuProps {
  actions: ToolbarActionId[];
  visible: boolean;
  onWorkspaces?: () => void;
  onCustomize?: () => void;
  onCalendar: () => void;
  onJournals: (event: MouseEvent) => void;
  /** Share the current page; absent where sharing does not apply (a published export). */
  onShare?: () => void;
  canShare?: () => boolean;
  onToggleTheme: () => void;
  onToggleRightSidebar: (trigger?: HTMLElement | null) => void;
  onBack: () => void;
  onForward: () => void;
  canGoBack: () => boolean;
  canGoForward: () => boolean;
  /** Absent where Settings does not apply (a published export). */
  onSettings?: () => void;
}

/**
 * Optional rows come from the toolbar placement owner, in its menu order.
 * Fixed navigation retains its container tiers. Shared transient dismissal.
 */
export function TopbarOverflowMenu(props: TopbarOverflowMenuProps): JSX.Element {
  let trigger: HTMLButtonElement | undefined;
  const [open, setOpen] = createSignal(false);

  const run = (action: () => void) => {
    // Restore focus to the "···" trigger before invoking the action. This is
    // correct menu a11y on its own, and it also makes the trigger the opener an
    // action-opened overlay (e.g. the right sidebar drawer) restores focus to on
    // close — instead of focus falling back to the document body (GH #205).
    setOpen(false);
    trigger?.focus();
    action();
  };
  const handlers = () => ({ calendar: props.onCalendar, journals: props.onJournals,
    share: props.onShare, theme: props.onToggleTheme,
    "right-sidebar": () => props.onToggleRightSidebar(trigger),
    workspaces: props.onWorkspaces, settings: props.onSettings });
  // A bar too narrow for its own Back and Forward leaves them to the menu.
  const navigationHidden = () => {
    const own = trigger?.closest(".topbar")?.querySelector(".topbar-navigation-action");
    return !own?.getClientRects().length;
  };
  const rows = () => props.actions.filter(id => handlers()[id]);

  return (
    <div class="topbar-overflow" style={{ display: props.visible ? "block" : "none" }}>
      <button
        ref={trigger}
        type="button"
        class="icon-btn topbar-overflow-trigger"
        title={t("topbar-overflow-menu-more-toolbar-actions")}
        aria-label={t("topbar-overflow-menu-more-toolbar-actions")}
        aria-haspopup="menu"
        aria-expanded={open()}
        data-topbar-overflow-trigger
        onClick={() => setOpen((value) => !value)}
      >···</button>
      <Show when={open()}>
        <FloatingBox id="topbar-overflow" veilClass={null} at={trigger!} align="end" gap={6} class="topbar-overflow-menu" role="menu"
          label={t("topbar-overflow-menu-more-toolbar-actions")} opener={trigger} dismiss={() => setOpen(false)}
          box={(menu) => queueMicrotask(() => menu.querySelector<HTMLButtonElement>("button:not(:disabled)")?.focus())}>
          <For each={rows()}>{id => <button type="button" role="menuitem" data-topbar-overflow-action={id}
            disabled={id === "share" && props.canShare ? !props.canShare() : false}
            onClick={event => run(() => handlers()[id]!(event))}
            // Journals also takes a page link's middle-click (GH #1050).
            onMouseDown={id === "journals" ? (event) => linkMouseDown(event, false) : undefined}
            onAuxClick={id === "journals" ? event => linkAuxClick(event, () => run(() => props.onJournals(event))) : undefined}
          >{render(toolbarActionLabel(id))}</button>}</For>
          <Show when={navigationHidden()}>
          <div class="topbar-overflow-sep" role="separator" />
          <button type="button" role="menuitem" data-topbar-overflow-action="back" disabled={!props.canGoBack()} onClick={() => run(props.onBack)}>{t("topbar-overflow-menu-back")}</button>
          <button type="button" role="menuitem" data-topbar-overflow-action="forward" disabled={!props.canGoForward()} onClick={() => run(props.onForward)}>{t("topbar-overflow-menu-forward")}</button>
          </Show>
          <Show when={props.onCustomize}>
            <div class="topbar-overflow-settings-sep" role="separator" />
            <button type="button" role="menuitem" onClick={() => run(props.onCustomize!)}>{t("toolbar-customize")}</button>
          </Show>
        </FloatingBox>
      </Show>
    </div>
  );
}
