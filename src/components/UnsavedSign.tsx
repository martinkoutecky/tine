// The "not saved" sign: a strip at the bottom of a window naming the pages whose
// typed text is not proved to be in their file after a minute, since when, and
// the way to the recovery panel. It sits in the window's own column, so it covers
// no text and leaves the page where it is, however far it is scrolled.
import { For, Show, createMemo, type JSX } from "solid-js";
import { watchUnwritten } from "../document";
import { activeLocale, t } from "../i18n";
import { journalClock } from "../journal";
import { openUnsavedRecovery } from "../unsavedRecovery";
import { useWindowId } from "../windowRealm";
import "../styles/unsavedSign.css";

function sinceText(since: number): string {
  const then = new Date(since);
  const today = then.toDateString() === journalClock.now().toDateString();
  return new Intl.DateTimeFormat(activeLocale(), { ...(today ? {} : { dateStyle: "medium" }), timeStyle: "short" }).format(then);
}

export function UnsavedSign(): JSX.Element {
  const windowId = useWindowId();
  const unwrittenPages = watchUnwritten();
  // Names, not entries: a screen reader hears a page when it joins, once.
  const names = createMemo(() => unwrittenPages().map((page) => page.name), [], {
    equals: (a, b) => a.length === b.length && a.every((name, i) => name === b[i]),
  });
  const line = (name: string) => {
    const since = unwrittenPages().find((page) => page.name === name)?.since;
    return typeof since === "number" ? t("document-unwritten-page", { name, time: sinceText(since) })
      : t("document-unwritten-page-earlier", { name });
  };
  return (
    <div class="unsaved-sign" role="status" aria-live="polite">
      <Show when={names().length > 0}>
        <ul class="unsaved-sign-pages">
          <For each={names()}>
            {(name) => <li>{line(name)}</li>}
          </For>
        </ul>
        <span class="unsaved-sign-advice">{t("document-unwritten-advice")}</span>
        <button type="button" class="conflict-btn" onClick={() => openUnsavedRecovery(windowId)}>{t("document-review-unsaved")}</button>
      </Show>
    </div>
  );
}
