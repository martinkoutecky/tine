import { settings } from "../prefs/settingsForm";
import { settingDescription } from "../prefs/settingsForm";
import { For, Show, createRenderEffect, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import { formatWhen, t } from "../i18n";
import { backend, type GitAutocommitStatus } from "../interface";
import type { Policy } from "../interface/ipc.gen";
import { graphMeta } from "../graphSession";
import { bindingOwner, graphOwner, readOwned, writeOwned } from "../owned";
import { Field } from "../prefs/settingsForm";
import { DialogActions } from "../components/DialogActions";
import { GitSyncFixes } from "../components/GitSyncNotice";
import { gitLineEndingsProblem, gitStaleLockProblem, gitSyncProblem, gitSyncResult } from "../gitSync";
import { ignoreLines } from "../gitIgnoreNotice";

const SYNCS: readonly Policy[] = ["sync-on-demand", "sync-automatically"];

/** A field the person types into (#1035). Until they type, the element shows the device's value and follows it; once
 *  they type, nothing writes the element, so the text (and a number field's own parsing of it) is theirs and is read
 *  from the element. The edit ends, and the device's value shows again, when the element is replaced (its form closed
 *  and reopened), when `end()` is called, or, for a field that commits on change, when its submissions are answered and
 *  the person has not typed since the last of them (or since leaving the field), or when they leave it with nothing in
 *  flight. */
function draftField(device: () => string) {
  const [edited, setEdited] = createSignal(false);
  let element!: HTMLInputElement;
  let edits = 0, pending = 0, leftAt = -1, sentAt = -1;
  const end = () => setEdited(false);
  return {
    ref: (el: HTMLInputElement) => {
      element = el;
      setEdited(false);
      createRenderEffect(() => { const value = device(); if (!edited()) el.value = value; });
    },
    text: () => element.value,
    onInput: () => { edits++; setEdited(true); },
    onBlur: () => { if (pending === 0) end(); else leftAt = edits; },
    /** A submission of the typed text; call the returned function when it is answered, accepted or refused. */
    submitted: () => {
      sentAt = edits;
      pending++;
      // Answers may arrive in any order: the last one to arrive ends the edit if nothing was typed since the newest submission.
      return () => { if (--pending === 0 && (edits === sentAt || edits === leftAt)) end(); };
    },
    end,
  };
}

/** Settings → Graph → Git (ADR 0078 slices 1–2): whether Tine commits this graph's changes to the git repository it
 *  sits in, how often, and whether it syncs them with the branch's upstream. The setting is per device and per graph
 *  (`tine-settings.json`); the backend applies it to the running worker at once. Shows the branch, the remote (read
 *  from the repository config), why Tine can't commit or sync, the last commit and sync, each sync
 *  problem with a way to fix it, an `index.lock` left held for a long time (a stale one is offered for removal on
 *  the person's click, GS-LOCK; Tine never removes a lock unasked), and the sign-in
 *  for an HTTPS remote (the token goes to a private file on this device). */
export function GitAutocommitSetting(): JSX.Element {
  let alive = true;
  onCleanup(() => { alive = false; });
  const [status, setStatus] = createSignal<GitAutocommitStatus | null>(null);
  const [error, setError] = createSignal<string | null>(null);
  const [signingIn, setSigningIn] = createSignal(false);
  const [initializing, setInitializing] = createSignal(false);
  const setupUrl = draftField(() => status()?.remote?.url ?? "");
  const interval = draftField(() => status()?.interval_minutes?.toString() ?? "");
  const repository = () => {
    const current = status();
    return current?.available && current.repository ? current : undefined;
  };
  const message = (failure: unknown) => failure instanceof Error ? failure.message : String(failure);

  const load = async () => {
    const owner = graphOwner(() => alive);
    try {
      const answer = await readOwned(owner, backend().gitAutocommitStatus());
      if (answer.kind === "current") { setStatus(answer.value); setError(null); }
    } catch (failure) {
      if (owner()) setError(t("git-settings-load-failed", { error: message(failure) }));
    }
  };
  onMount(() => {
    void load();
    // The last commit, a sync and a long-held lock change while Settings is open; a running sync is followed closely.
    let ticks = 0;
    const timer = setInterval(() => {
      ticks++;
      if (status()?.last?.sync?.running || ticks % 15 === 0) void load();
    }, 1000);
    onCleanup(() => clearInterval(timer));
  });

  /** A write whose answer is the new status; a failure shows the device's actual state and the error. */
  const write = async (call: () => Promise<GitAutocommitStatus>, failed: (error: string) => string, done?: () => void, settled?: () => void) => {
    const owner = bindingOwner(() => alive);
    try {
      const answer = await writeOwned(owner, call());
      if (answer.kind === "current") { setStatus(answer.value); setError(null); done?.(); }
    } catch (failure) {
      if (!owner()) return;
      // The control shows what the device has, not the refused choice.
      await load();
      // A fresh object even when nothing changed: the select is reset too.
      const now = status();
      if (now) setStatus({ ...now });
      setError(failed(message(failure)));
    } finally { settled?.(); }
  };
  const change = (policy: Policy, minutes: number, answered?: () => void) =>
    void write(() => backend().setGitAutocommit(policy, minutes), (e) => t("git-settings-save-failed", { error: e }), undefined, answered);
  const syncNow = () => void write(() => backend().gitSyncNow(), (e) => t("git-settings-sync-now-failed", { error: e }));
  const initGraph = () => {
    if (initializing()) return;
    setInitializing(true);
    void write(() => status()?.setup_pending ? backend().gitFinishSetup(setupUrl.text().trim()) : backend().gitInitGraph(setupUrl.text().trim()), e => t("git-init-failed", { error: e }), undefined, () => { if (alive) setInitializing(false); });
  };

  const username = draftField(() => status()?.signed_in ?? "");
  let token!: HTMLInputElement;
  const signIn = () => {
    void write(() => backend().gitSignIn(username.text(), token.value), (e) => t("git-settings-sign-in-failed", { error: e }), () => setSigningIn(false));
    // The token leaves the page as soon as it was handed over (the call above took it synchronously).
    token.value = "";
  };
  const signOut = () => void write(() => backend().gitSignOut(), (e) => t("git-settings-sign-out-failed", { error: e }));

  const at = (seconds: number) => formatWhen(seconds * 1000, "time");
  const syncing = () => SYNCS.includes(status()?.policy ?? "off");
  const problem = () => syncing() || status()?.setup_pending ? gitSyncProblem(status()?.last?.sync, graphMeta()?.root) : null;
  const conversionProblem = () => gitLineEndingsProblem(status()?.line_endings);
  return <Field setting={settings["git-settings-label"]} hint={<>
    <Show when={status()?.available !== false}>
      <h4 class="settings-section">{t("git-settings-commits-heading")}</h4>
      <div>{settingDescription(settings["git-settings-label"])}</div>
    </Show>
    <Show when={status()}>{(s) => <>
      <div class="settings-value" role="status">
      <Show when={!s().available}><div>{t("git-settings-not-available")}</div></Show>
      <Show when={s().available && (!s().repository || s().setup_pending)}>
        <Show when={!s().repository}><div>{t("git-settings-not-a-repository")}</div></Show>
        <Show when={s().setup_pending}><div>{t("git-init-pending")}</div></Show>
        <div>{t("git-setup-off")}</div>
        <label>{t("git-init-remote")}<input data-typed="none" type="url" class="settings-input" data-git-initial-remote ref={setupUrl.ref} disabled={initializing()}
          onInput={setupUrl.onInput} /></label>
        <button class="settings-btn" data-git-init disabled={initializing()} onClick={() => void initGraph()}>{initializing() ? t("git-setup-working") : s().setup_pending ? t("git-init-finish") : t("git-init-label")}</button>
      </Show>
      <Show when={s().branch}>{(branch) => <div>{t("git-settings-branch", { branch: branch() })}</div>}</Show>
      <Show when={s().unusable}>{(why) => <div data-git-unusable={why()[0]}>{t("git-settings-unusable", { message: why()[1] })}</div>}</Show>
      <Show when={s().last?.commit && s().last?.committed_at}>
        <div data-git-last-commit={s().last!.commit!}>{t("git-settings-last-commit", { commit: s().last!.commit!.slice(0, 8), time: at(s().last!.committed_at!) })}</div>
      </Show>
      <Show when={!s().unusable && s().last?.refused}>{(why) => <div>{t("git-settings-last-refused", { message: why()[1] })}</div>}</Show>
      <Show when={s().last?.stale_lock}>{(path) => <div>{t("git-settings-stale-lock", { path: path() })}</div>}</Show>
      <Show when={gitStaleLockProblem(s().last?.stale_lock_offer)}>{(p) => <div data-git-stale-lock>
        {p().text}
        <GitSyncFixes problem={p()} onSignIn={() => setSigningIn(true)} onSyncNow={syncNow} onRepaired={(value) => setStatus(value)} />
      </div>}</Show>
      <Show when={s().last?.repack_deferred}><div>{t("git-settings-repack-deferred")}</div></Show>
      </div>
      <Show when={s().available}>
        <h4 class="settings-section">{t("git-settings-sync-heading")}</h4>
        <div>{t("git-settings-sync-hint")}</div>
      </Show>
      <div class="settings-value" role="status">
      <Show when={s().remote}>{(remote) => <div data-git-remote={remote().name}>{t("git-settings-remote", { name: remote().name, url: remote().url })}</div>}</Show>
      <Show when={!s().unusable && s().repository && s().sync_unusable}>{(why) => <div data-git-sync-unusable={why()[0]}>{why()[1] ? t("git-settings-sync-unusable", { message: why()[1] }) : gitSyncProblem({ code: why()[0] }, undefined)?.text}</div>}</Show>
      <Show when={conversionProblem()}>{(p) => <div role="status" data-git-line-endings>
        {p().text}
        <GitSyncFixes problem={{ ...p(), fixes: p().fixes.filter((fix) => fix !== "sync-now") }} onSignIn={() => setSigningIn(true)} onSyncNow={syncNow} onRepaired={(value) => setStatus(value)} />
      </div>}</Show>
      <Show when={syncing()}>
        <div class="git-sync-fixes">
          <Show when={gitSyncResult(s().last?.sync)}>{(line) => <span data-git-sync-result={s().last?.sync?.running ? "running" : s().last?.sync?.code ?? ""}>{line()}</span>}</Show>
          <button class="settings-btn" data-git-sync-now disabled={!!s().last?.sync?.running} onClick={syncNow}>{t("git-settings-sync-now")}</button>
        </div>
      </Show>
      <Show when={!conversionProblem() && problem()}>{(p) => <div role="status" data-git-sync-problem={s().last?.sync?.code ?? ""}>
        {p().text}
        {/* Sync now has its own button above. */}
        <GitSyncFixes problem={{ ...p(), fixes: p().fixes.filter((fix) => fix !== "sync-now") }} onSignIn={() => setSigningIn(true)} onSyncNow={syncNow} onRepaired={(value) => setStatus(value)} />
      </div>}</Show>
      <Show when={s().remote?.https_origin}>{(origin) => <div data-git-sign-in>
        <Show when={s().signed_in} fallback={<>{t("git-settings-not-signed-in", { origin: origin() })}{" "}
          <Show when={!signingIn()}><button class="settings-btn" data-git-sign-in-open onClick={() => setSigningIn(true)}>{t("git-settings-sign-in")}</button></Show>
        </>}>{(user) => <>
          {t("git-settings-signed-in", { origin: origin(), username: user() })}{" "}
          <button class="settings-btn" data-git-sign-out onClick={signOut}>{t("git-settings-sign-out")}</button>{" "}
          <Show when={!signingIn()}><button class="settings-btn" data-git-sign-in-open onClick={() => setSigningIn(true)}>{t("git-settings-sign-in")}</button></Show>
        </>}</Show>
        {/* The form belongs to the origin it was opened for: another origin gets a fresh form (its own saved username if it has one, no token), never this one's typed name and token. */}
        <Show when={signingIn() && origin()} keyed>{(_origin) =>
          <form data-git-sign-in-form onSubmit={(e) => { e.preventDefault(); signIn(); }}>
            <div>{t("git-settings-sign-in-hint")}</div>
            <input data-typed="none" class="settings-input" ref={username.ref} onInput={username.onInput} autocomplete="username" aria-label={t("git-settings-username")} placeholder={t("git-settings-username")} data-git-username />
            <input data-typed="none" class="settings-input" ref={token} type="password" autocomplete="off" aria-label={t("git-settings-token")} placeholder={t("git-settings-token")} data-git-token />
            <DialogActions
              cancel={<button class="settings-btn" type="button" onClick={() => { token.value = ""; setSigningIn(false); }}>{t("git-settings-sign-in-cancel")}</button>}
              primary={<button class="settings-btn" type="submit">{t("git-settings-sign-in-save")}</button>} />
          </form>}
        </Show>
      </div>}</Show>
      </div>
      <Show when={s().available}>
        <h4 class="settings-section">{t("git-settings-ignore-heading")}</h4>
        <div>{t("git-settings-ignore-hint")}</div>
      </Show>
      <div class="settings-value" role="status">
        <Show when={s().last?.gitignore_added}>{(path) => <div>{t("git-settings-ignore-status", { path: path(), ...ignoreLines(s().last) })}</div>}</Show>
        <Show when={s().last?.gitignore_failed}><div>{t("git-settings-ignore-failed", ignoreLines(s().last))}</div></Show>
      </div>
    </>}</Show>
    <Show when={error()}>{(e) => <div role="alert">{e()}</div>}</Show>
  </>}>
    <Show when={repository()}>{(current) => <>
      <select class="settings-select" data-git-policy value={current().policy ?? "off"} disabled={initializing() || !!current().setup_pending}
        onChange={(e) => change(e.currentTarget.value as Policy, current().interval_minutes)}>
        <option value="off">{t("git-settings-policy-off")}</option>
        <option value="commit">{t("git-settings-policy-commit")}</option>
        <For each={SYNCS}>{(policy) =>
          // Refused with the repository's reason (shown below); a device already set to it keeps showing it.
          <option value={policy} disabled={!!current().sync_unusable && current().policy !== policy}>
            {t(policy === "sync-on-demand" ? "git-settings-policy-sync-on-demand" : "git-settings-policy-sync-automatically")}
          </option>}</For>
      </select>
      <Show when={current().policy && current().policy !== "off"}>
        {t("git-settings-interval")}
        <input data-typed="leave" class="settings-input" type="number" min="1" max="1440" data-git-interval
          aria-label={t("git-settings-interval-aria")} ref={interval.ref} onInput={interval.onInput} onBlur={interval.onBlur}
          onChange={(e) => {
            const minutes = Number(e.currentTarget.value);
            if (Number.isInteger(minutes) && minutes >= 1) change(current().policy!, Math.min(minutes, 1440), interval.submitted());
            else interval.end();
          }} />
        {t("git-settings-minutes")}
      </Show>
    </>}</Show>
  </Field>;
}
