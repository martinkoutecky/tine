import type { AppPlatform } from "../ipc.gen";
import { settingLabel, settingAttributes } from "../components/settingsField";
import { settings } from "../components/settingDefinitions";
// About: build/project information and device-local update controls.
import { createSignal, onCleanup, onMount, Show, type JSX } from "solid-js";
import { ownedWhen, readOwned } from "../owned";
import { APP_PRODUCT_NAME } from "../appIdentity";
import { writeClipboardTextStrict } from "../clipboard";
import { isTauri } from "../backend";
import { platformKind } from "../platform";
import { checkForUpdateNow, openReleasesPage, isMsixPackaged, packagedBy } from "../update";
import { checkForUpdatesAutomatically, setCheckForUpdatesAutomatically, initUpdateSettings } from "../updateSettings";
import { openExternal } from "../components/primitives";
import { t, msg, render, type Msg } from "../i18n";

const WEBSITE = "https://tine.page";
const REPO = "https://github.com/martinkoutecky/tine";
const ISSUES = "https://github.com/martinkoutecky/tine/issues";
const CHANGELOG = "https://github.com/martinkoutecky/tine/blob/HEAD/CHANGELOG.md";
const KOFI = "https://ko-fi.com/martinkoutecky";
const PRIVACY = "https://tine.page/privacy.html";
const SUPPORT_EMAIL = "mailto:support@tine.page";

// Build-time constants (vite.config.ts). __GIT_COMMIT__ is "" outside a git
// checkout — the commit row is hidden then.
function buildStamp(): string {
  try {
    return new Date(__BUILD_TIME__).toLocaleString();
  } catch {
    return __BUILD_TIME__;
  }
}

/** Render build/project information and the automatic-update preference. Each link opens through the
 * backend once per click; a failed open shows fixed text without error detail. */
export function AboutTab(): JSX.Element {
  const [version, setVersion] = createSignal("");
  const [status, setStatus] = createSignal<Msg | null>(null);
  // The version the last check offered, for the Releases link.
  const [offered, setOffered] = createSignal<string | undefined>();
  const [copyStatus, setCopyStatus] = createSignal(msg("about-copy-version"));
  const versionLabel = () => t("about-version-label", { product: APP_PRODUCT_NAME, version: version(), build: version() ? "release" : "development" });
  const copyVersion = async () => {
    try { await writeClipboardTextStrict(versionLabel()); setCopyStatus(msg("about-copied")); }
    catch { setCopyStatus(msg("about-copy-failed")); }
  };
  // View-only ownership: nothing here reads or writes graph state, so only the
  // tab's own lifetime decides whether a late completion may land (I-20).
  let alive = true;
  onCleanup(() => { alive = false; });
  const owner = ownedWhen(() => alive);
  const [checking, setChecking] = createSignal(false);
  const [storeManaged, setStoreManaged] = createSignal(false);
  // The package manager that built this copy (TINE_PACKAGED_BY, tine#187).
  const [packager, setPackager] = createSignal<string | null>(null);
  const updatesManaged = () => storeManaged() || packager() !== null;
  const [nativePlatform, setNativePlatform] = createSignal<"loading" | AppPlatform | "unavailable">(
    isTauri() ? "loading" : "unavailable"
  );

  const desktop = () => nativePlatform() === "desktop";

  onMount(async () => {
    if (!isTauri()) return;
    try {
      const platform = await platformKind();
      if (!owner()) return;
      const onDesktop = platform === "desktop";
      const packaged = onDesktop && await isMsixPackaged() === true;
      if (!owner()) return;
      const byPackager = onDesktop && !packaged ? await packagedBy() : "none";
      if (!owner()) return;
      const packagerName = typeof byPackager === "object" ? byPackager.name : null;
      setStoreManaged(packaged);
      setPackager(packagerName);
      if (onDesktop && !packaged && packagerName === null) await initUpdateSettings();
      if (!owner()) return;
      setNativePlatform(platform);
    } catch {
      // Fail closed: an unknown native platform must not expose the desktop updater.
      if (owner()) setNativePlatform("unavailable");
    }
    try {
      const { getVersion } = await import("@tauri-apps/api/app");
      const read = await readOwned(owner, getVersion());
      if (read.kind === "current") setVersion(read.value);
    } catch {
      /* dev / non-Tauri — no runtime version */
    }
  });

  const check = async () => {
    setChecking(true);
    setStatus(null);
    setOffered(undefined);
    const result = await readOwned(owner, checkForUpdateNow());
    if (result.kind === "stale") return;
    const r = result.value;
    setChecking(false);
    if (r.kind === "current") setStatus(msg("about-update-current", { version: r.version }));
    else if (r.kind === "available") {
      setOffered(r.version);
      setStatus(msg("about-update-available", { product: APP_PRODUCT_NAME, version: r.version, mode: r.manual ? "manual" : "automatic" }));
    }
    else setStatus(msg("about-update-unavailable"));
  };

  return (
    <div class="about-tab">
      <div class="about-head">
        <svg class="about-mark" width="44" height="55" viewBox="0 0 64 80" aria-hidden="true">
          <g stroke="currentColor" stroke-width="6" stroke-linecap="round" fill="none">
            <path d="M16 14 V36" /><path d="M32 14 V36" /><path d="M48 14 V36" />
            <path d="M16 36 H48" /><path d="M32 36 V70" />
          </g>
        </svg>
        <div class="about-title">
          <div class="about-name">{APP_PRODUCT_NAME}</div><div class="about-tagline">{t("about-a-fast-local-first-logseq-compatible-outliner")}</div>
        </div>
      </div>

      <div class="about-version"><Show when={version()} fallback={<span class="settings-hint">{t("about-development-build")}</span>}>
          <span class="about-ver-num">{versionLabel()}</span>
        </Show>
        <button class="btn-secondary" onClick={() => void copyVersion()}>{render(copyStatus())}</button>
        <Show when={__GIT_COMMIT__}>
          <span class="about-commit mono">· {__GIT_COMMIT__}</span>
        </Show>
        <Show when={desktop() && !updatesManaged()}>
          <button class="btn-secondary about-check" onClick={check} disabled={checking()}>{checking() ? t("about-checking") : t("about-check-for-updates")}
          </button>
        </Show>
      </div>
      <Show when={desktop() && !updatesManaged()}>
        <div class="settings-row" {...settingAttributes(settings["about-check-for-updates-automatically"])}><span class="settings-label">{settingLabel(settings["about-check-for-updates-automatically"])}</span>
          <button class="settings-toggle" classList={{ on: checkForUpdatesAutomatically() }}
            role="switch" aria-label={settingLabel(settings["about-check-for-updates-automatically"])} aria-checked={checkForUpdatesAutomatically()}
            onClick={() => setCheckForUpdatesAutomatically(!checkForUpdatesAutomatically())}>
            <span class="settings-toggle-knob" />
          </button>
        </div><div class="settings-hint">{t("about-applies-to-this-device-manual-checks-remain")}</div>
      </Show>
      <Show when={storeManaged()}>
        <div class="settings-hint about-status">{t("settings-about-store-updates")}</div>
      </Show>
      <Show when={desktop() && packager()}>
        {(name) => <div class="settings-hint about-status">{t("about-packaged-by-update-there", { product: APP_PRODUCT_NAME, packager: name() })}</div>}
      </Show>
      <Show when={nativePlatform() === "android" || nativePlatform() === "ios"}>
        <div class="settings-hint about-status">{t("about-updates-arrive-through-your-app-s-distribution-channel")}</div>
      </Show>
      <Show when={status()}>
        <div class="settings-hint about-status">
          {render(status()!)}{" "}<button class="about-linkbtn" onClick={() => openReleasesPage(offered())}>{t("about-releases")}</button>
        </div>
      </Show><div class="settings-hint about-build">{t("about-built", { buildStamp: buildStamp() })}</div>

      <div class="about-links">
        <button class="about-link" onClick={() => openExternal(WEBSITE)}>
          <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7">
            <circle cx="12" cy="12" r="9" /><path d="M3 12h18" />
            <path d="M12 3a15 15 0 0 1 0 18a15 15 0 0 1 0-18z" />
          </svg><span>{t("about-website")}</span><span class="about-link-url">tine.page</span>
        </button>

        <button class="about-link" onClick={() => openExternal(REPO)}>
          <svg viewBox="0 0 24 24" aria-hidden="true" fill="currentColor">
            <path d="M12 1.5A10.5 10.5 0 0 0 8.68 22a.55.55 0 0 0 .73-.53c0-.26-.01-1.13-.02-2.05-2.92.64-3.54-1.24-3.54-1.24-.48-1.22-1.17-1.54-1.17-1.54-.95-.65.07-.64.07-.64 1.06.07 1.62 1.09 1.62 1.09.94 1.61 2.47 1.14 3.07.87.1-.68.37-1.14.66-1.4-2.33-.27-4.78-1.17-4.78-5.18 0-1.15.41-2.08 1.08-2.82-.11-.27-.47-1.35.1-2.8 0 0 .88-.28 2.88 1.07a10 10 0 0 1 5.24 0c2-1.35 2.88-1.07 2.88-1.07.57 1.45.21 2.53.1 2.8.68.74 1.08 1.67 1.08 2.82 0 4.02-2.46 4.9-4.8 5.16.38.33.71.97.71 1.96 0 1.42-.01 2.56-.01 2.91 0 .28.19.61.74.51A10.5 10.5 0 0 0 12 1.5z" />
          </svg><span>{t("about-source-code")}</span><span class="about-link-url">GitHub</span>
        </button>

        <Show when={!isTauri() || nativePlatform() === "desktop" || nativePlatform() === "android"}>
          <button class="about-link" onClick={() => openExternal(KOFI)}>
            <svg viewBox="0 0 24 24" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round">
              <path d="M4 8h13v5a4 4 0 0 1-4 4H8a4 4 0 0 1-4-4z" />
              <path d="M17 9h1.8a2.2 2.2 0 0 1 0 4.4H17" />
              <path d="M8 3.2c-.6.7-.6 1.4 0 2.1M11.5 3.2c-.6.7-.6 1.4 0 2.1" stroke-linecap="round" />
            </svg><span>{t("about-support-tine")}</span><span class="about-link-url">Ko-fi</span>
          </button>
        </Show>
      </div>

      <div class="about-meta"><button class="about-linkbtn" onClick={() => openExternal(CHANGELOG)}>{t("about-changelog")}</button>
        <span class="about-dot">·</span><button class="about-linkbtn" onClick={() => openExternal(ISSUES)}>{t("about-report-an-issue")}</button>
        <span class="about-dot">·</span><button class="about-linkbtn" onClick={() => openExternal(PRIVACY)}>{t("about-privacy")}</button>
        <span class="about-dot">·</span><button class="about-linkbtn" onClick={() => openExternal(SUPPORT_EMAIL)}>{t("about-email-support")}</button>
        <span class="about-dot">·</span><span>{t("about-license-agpl-3-0-only")}</span>
      </div>

      <div class="about-credits">
        <div class="about-credit-row"><span class="about-credit-who">Martin Koutecký</span><span class="about-credit-what">{t("about-direction-design-and-authorship")}</span>
        </div>
        <div class="about-credit-row"><span class="about-credit-who">Claude Code &amp; Codex</span><span class="about-credit-what">{t("about-engineering-and-analysis")}</span>
        </div>
      </div>
    </div>
  );
}
