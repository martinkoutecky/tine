import { msg, t } from "./i18n";
// "A newer Tine is available" check — best-effort, once per launch.
//
// Notifier: ask the Tauri updater plugin what this build's channel offers (never
// the other channel's — see RELEASES_PAGE) and, if it's newer than
// the running build, show a sticky toast. This is the cross-platform half and is
// always the way a user LEARNS an update exists.
//
// Installer (the toast's action): on desktop in the packaged app, download and
// verify, flush saves, then install in place. macOS offers restart after installation;
// Windows/Linux relaunch immediately. Android/iOS update through their distribution channel, so
// both the notifier and installer are disabled there. MSIX package identity also
// disables both; Microsoft Store manages those updates. So does a build made with
// `TINE_PACKAGED_BY` (a distribution package, tine#187): not even the network
// check runs. The updater is inert until a signed release with a `latest.json` exists; any failure (no manifest yet, bad
// signature, offline) is caught and also falls back to the releases page — it can
// never brick the app.
//
// Deliberately quiet: Tauri-only check, silent on ANY failure (offline, rate-
// limited, blocked) — it must never block startup or nag with an error. A failed
// INSTALL the user asked for is different: it records a fixed stage/cause in the
// privacy-safe diagnostic report and says which stage failed (GH #343).

import { browserPlatform, isTauri, backend } from "./interface";
import { APP_PRODUCT_NAME, APP_UPDATE_CHANNEL } from "./appIdentity";
import { releaseVersion } from "../scripts/release-policy.mjs";
import { dbg, recordDiagnostic } from "./debug";
import { ownedWhen, readOwned } from "./owned";
import { platformKind } from "./platform";
import { pushToast, dismissToast } from "./toasts";
import { openSettings } from "./ui";
import { checkForUpdatesAutomatically, initUpdateSettings } from "./prefs/state";
import { reportUiFailure } from "./uiFailure";

function isMacDesktop(): boolean {
  return browserPlatform(typeof navigator !== "undefined" ? navigator.userAgent : "").macDesktop;
}

/** THE update channel. Each build reads only its own channel, named by the identity switch:
 * stable Tine (`page.tine.Tine`) reads `releases/latest`, Tine Beta (`page.tine.TineBeta`)
 * reads the Beta manifest on tine.page. A cross-channel offer would replace one app
 * with the other's build. What the channel offers is answered ONCE, by the Tauri updater
 * plugin: `check()` reads the endpoint in `tauri.conf.json` (Rust-side, so no
 * webview CORS problem: GitHub release-asset downloads send no
 * Access-Control-Allow-Origin) and the installer downloads from that same
 * manifest. This file therefore names no channel URL to fetch and never calls
 * `fetch()`; the only URLs here are the human-facing release pages below (guard:
 * `src/updateChannel.guard.test.ts`). */
const STABLE = APP_UPDATE_CHANNEL === "stable";
const RELEASES_PAGE = STABLE
  ? "https://github.com/martinkoutecky/tine/releases/latest"
  // Each Beta has its own release v<version> (openReleases opens it when the
  // offered version is known); the list is the fallback.
  : "https://github.com/martinkoutecky/tine/releases";

/** Acquire only this build's channel: a Beta build takes only `-beta.N` versions, a stable
 * build only plain ones. A cross-channel payload is a publication mistake: close its
 * handle before any offer, download or install. Both notification and installation use
 * this door (I-4/I-12). */
async function checkedChannelUpdate() {
  const { check } = await import("@tauri-apps/plugin-updater");
  const update = await check();
  if (!update) return null;
  try {
    if (Boolean(releaseVersion(update.version).sequence) !== STABLE) return update;
  } catch {
    // This is local syntax validation, not a failed read: reject the payload
    // and close its resource below, without retaining untrusted version text.
    dbg("updater rejected an invalid version");
  }
  try { await update.close(); }
  catch (error) { dbg(`updater handle close failed: ${String(error)}`); }
  return null;
}

type UpdateMode = "self" | "manual" | "unavailable";

/** Failed package detection leaves notification intact, but cannot authorize installation. */
export function resolvePackagedUpdateMode(packaged: boolean | "unknown", installer: boolean): UpdateMode {
  return packaged === true || (installer && packaged === "unknown") ? "unavailable" : "self";
}

/** How this desktop build is packaged, from ONE `gpu_env()` read (decided in
 * Rust: `packaged`, `flatpak`, `portable`). "in-place" needs an affirmative
 * `false` from every probe; anything else unanswered is "unknown", which may
 * still notify but never installs (GH #719 r1: a second probe could disagree
 * with the first, so each decision reads once). */
export type UpdatePackaging = "package-manager" | "msix" | "flatpak" | "portable" | "in-place" | "unknown";

/** A package-manager build (`TINE_PACKAGED_BY`, tine#187) outranks every other
 * answer: its distribution owns updates, so nothing here may check or offer. */
export function resolveUpdatePackaging(env: { packaged?: unknown; flatpak?: unknown; portable?: unknown; packaged_by?: unknown }): UpdatePackaging {
  if (typeof env.packaged_by === "string" && env.packaged_by.trim() !== "") return "package-manager";
  if (env.packaged === true) return "msix";
  if (env.flatpak === true) return "flatpak";
  if (env.portable === true) return "portable";
  return env.packaged === false && env.flatpak === false && env.portable === false ? "in-place" : "unknown";
}

async function updatePackaging(): Promise<UpdatePackaging> {
  try {
    const env = await readOwned(ownedWhen(), backend().gpuEnv());
    return env.kind === "current" ? resolveUpdatePackaging(env.value) : "unknown";
  } catch (error) {
    dbg(`update packaging probe failed: ${String(error)}`);
    return "unknown";
  }
}

/** Whether a package manager owns this copy's updates (`TINE_PACKAGED_BY`,
 * tine#187), for the About tab: the packager's name, "none", or "unknown" when
 * the probe cannot answer (the controls then stay as they were). Reads
 * `updatePackaging` semantics from the same `gpu_env()` answer. */
export async function packagedBy(): Promise<{ name: string } | "none" | "unknown"> {
  try {
    const env = await readOwned(ownedWhen(), backend().gpuEnv());
    if (env.kind !== "current") return "unknown";
    const name = env.value.packaged_by;
    return resolveUpdatePackaging(env.value) === "package-manager" && typeof name === "string" ? { name } : "none";
  } catch (error) {
    dbg(`update packager probe failed: ${String(error)}`);
    return "unknown";
  }
}

/** Resolve update behavior conservatively, from one packaging read. Mobile
 * builds update through their distribution channel; a platform-detection
 * failure must therefore fail closed instead of exposing the desktop updater.
 * Package-manager builds (tine#187) and MSIX: the package manager / Store
 * updates it, so neither notifies nor installs. Flatpak (read-only /app) and portable Windows
 * (the installer would add a second, installed copy; GH #719) update by
 * download. The installer runs only on an affirmative "in-place". */
async function updateMode(installer = false): Promise<UpdateMode> {
  if (!isTauri()) return "unavailable";
  try {
    if ((await platformKind()) !== "desktop") return "unavailable";
  } catch {
    return "unavailable";
  }
  const packaging = await updatePackaging();
  if (packaging === "package-manager") return "unavailable";
  const packaged = packaging === "msix" ? true : packaging === "unknown" ? "unknown" : false;
  if (resolvePackagedUpdateMode(packaged, installer) === "unavailable") return "unavailable";
  return packaging === "flatpak" || packaging === "portable" ? "manual" : "self";
}

/** Whether this build has MSIX package identity (the About tab). */
export async function isMsixPackaged(): Promise<boolean | "unknown"> {
  try {
    const env = await readOwned(ownedWhen(), backend().gpuEnv());
    return env.kind === "current" && typeof env.value.packaged === "boolean" ? env.value.packaged : "unknown";
  } catch (error) {
    dbg(`update package identity probe failed: ${String(error)}`);
    return "unknown";
  }
}

import type { UpdaterFailureCause, UpdaterFailureStage } from "./interface/ipc.gen";
export type { UpdaterFailureCause, UpdaterFailureStage };
type UpdaterFailurePhase = "check" | "apply" | "install" | "relaunch";
type UpdaterFailure = { stage: UpdaterFailureStage; cause: UpdaterFailureCause };

function errorText(error: unknown): string {
  const parts: string[] = [];
  const seen = new Set<object>();
  let current: unknown = error;
  while (current != null && parts.length < 4) {
    if (typeof current === "string") {
      parts.push(current);
      break;
    }
    if (typeof current !== "object" || seen.has(current)) break;
    seen.add(current);
    const said = (current as { message?: unknown }).message;
    if (typeof said === "string" && said.trim()) parts.push(said);
    current = (current as { cause?: unknown }).cause;
  }
  return parts.join(" caused by ") || "unknown updater failure";
}

/** Reduce an updater plugin failure to fixed stage/cause tokens before it
 * enters the always-on diagnostic report; the raw text never does. `phase` is
 * the call that failed (`check()`, `downloadAndInstall()`, `relaunch()`).
 * Pure; O(length of the error's message chain, at most four links). */
export function classifyUpdaterFailure(phase: UpdaterFailurePhase, error: unknown): UpdaterFailure {
  const text = errorText(error).toLowerCase();
  if (phase === "relaunch") return { stage: "relaunch", cause: "relaunch_failed" };
  if (phase === "install") return { stage: "install", cause: "install_failed" };
  if (phase === "check") {
    if (/request|network|connect|connection|dns|tls|certificate|proxy|timed? ?out/.test(text)) {
      return { stage: "manifest_fetch", cause: "network" };
    }
    if (/none of the fallback platforms (?:was|were) found|platform .+ (?:was|is) not found in (?:the )?(?:release|response)/.test(text)) {
      return { stage: "target_selection", cause: "unsupported_target" };
    }
    if (/invalid json|deserialize|failed to parse|release response|release manifest|missing field|unknown field|invalid type|expected (?:value|identifier|struct|sequence|map)|trailing characters|eof while parsing|key must be a string/.test(text)) {
      return { stage: "manifest_parse", cause: "invalid_manifest" };
    }
    return { stage: "manifest_fetch", cause: "unknown" };
  }
  if (/minisign|signature|base64/.test(text)) return { stage: "signature_verification", cause: "invalid_signature" };
  if (/request|network|download|connect|connection|dns|tls|certificate|proxy|timed? ?out/.test(text)) {
    return { stage: "download", cause: "network" };
  }
  if (/install|package|authentication|permission|access denied|binary|archive|rename/.test(text)) {
    return { stage: "install", cause: "install_failed" };
  }
  // `downloadAndInstall` is one upstream call; with no classifiable cause, do
  // not pretend to know which internal sub-step failed.
  return { stage: "install", cause: "unknown" };
}

/** The error chain with URLs, credentials and paths replaced, bounded to 800
 * characters — for the opt-in debug log only. Pure. */
export function safeUpdaterErrorChain(error: unknown): string {
  return errorText(error)
    .replace(/\b(?:https?|file):\/\/[^\s"'<>]+/gi, "<url>")
    .replace(/\b(proxy[-_ ]?authorization|authorization)\s*[:=]\s*[^\r\n,;]+/gi, "$1=<redacted>")
    .replace(/\b(password|passwd|access[_-]?token|api[_-]?key|token|credential|secret)\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;]+)/gi, "$1=<redacted>")
    .replace(/(?:[A-Za-z]:[\\/]|\\\\|\/\/)[^\r\n,;]+/g, "<path>")
    .replace(/(^|\s|\(|"|')\/(?:home|Users|tmp|var|etc)\/[^\r\n,;)\]"']+/gi, "$1<path>")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 800);
}

/** Record a failed update step (fixed tokens only; the scrubbed chain goes to
 * the opt-in log) and tell the user which stage failed, with a way to the
 * Diagnostics report. */
function reportUpdaterFailure(phase: UpdaterFailurePhase, error: unknown, version?: string): void {
  const failure = classifyUpdaterFailure(phase, error);
  void recordDiagnostic("updater_failure", { updaterStage: failure.stage, updaterCause: failure.cause });
  dbg(`updater failure stage=${failure.stage} cause=${failure.cause}: ${safeUpdaterErrorChain(error)}`);
  if (phase === "install" && isMacDesktop()) {
    // Upstream serializes errors as text; keep recovery guidance localized.
    const text = errorText(error);
    const notRestored = /PreviousAppNotRestored|failed to install the update and to restore the previous app/i.test(text);
    // Recovery needs the actual location: upstream can preserve the bundle in
    // the home folder or retain its temp folder when the install dir is unwritable.
    // This path is shown locally; diagnostics above still use fixed/scrubbed data.
    const prefix = "failed to install the update and to restore the previous app, which was left at ";
    const offset = text.indexOf(prefix);
    const location = offset < 0 ? "" : text.slice(offset + prefix.length).split(" caused by ")[0].trim();
    const guidance = t(notRestored ? "update-mac-not-restored" : "update-mac-install-failed", {
      bundle: `${APP_PRODUCT_NAME} (previous version).app`,
    });
    pushToast(location ? `${guidance} ${t("update-mac-backup-location", { path: location })}` : guidance,
      "error", { sticky: true, action: { label: t("update-download-manually"), run: () => openReleases(version) } });
    return;
  }
  pushToast(msg("update-failure-notice", { phase, stage: failure.stage }), "error", {
    action: { label: msg("update-diagnostics"), run: () => openSettings("diagnostics") },
  });
}

/** Whether this binary is the experimental 32-bit Windows build, which updates
 * manually by policy (GH #594). An unanswerable probe counts as "no". */
async function isManualOnlyBuild(): Promise<boolean> {
  try {
    const architecture = await readOwned(ownedWhen(), backend().appArchitecture());
    return architecture.kind === "current" && architecture.value === "x86";
  } catch (error) {
    // The packaged app always has this command; a browser/mock boundary keeps
    // the established offer.
    dbg(`update architecture probe failed: ${String(error)}`);
    return false;
  }
}

/** Offer a manual download on a manual-only build. Recorded as its own
 * `updater.manual_only` event, never as an `updater.failure` (GH #594). */
function offerManualOnly(version: string): number {
  void recordDiagnostic("updater_manual_only");
  return pushToast(
    msg("update-is-available-but-automatic-updates-are", { product: APP_PRODUCT_NAME, version: version }),
    "warn",
    { sticky: true, action: { label: msg("update-download-manually"), run: () => openReleases(version) } },
  );
}

/** The Flatpak's offer: a policy, not a failure, so no diagnostic. The bundle
 * is installed again from the downloaded file. */
function offerFlatpakManual(version: string): number {
  return pushToast(
    msg("update-is-available-the-flatpak-cannot-update", { product: APP_PRODUCT_NAME, version: version }),
    "info",
    { sticky: true, action: { label: msg("update-download-manually"), run: () => openReleases(version) } },
  );
}

/** The portable build's offer (GH #719): a policy, not a failure, so no
 * diagnostic. The new ZIP is extracted over the old one, keeping `tine-data`. */
function offerPortableManual(version: string): number {
  return pushToast(
    msg("update-is-available-the-portable-build-cannot-update", { product: APP_PRODUCT_NAME, version: version }),
    "info",
    { sticky: true, action: { label: msg("update-download-manually"), run: () => openReleases(version) } },
  );
}

/** Open the releases page in the system browser (the manual fallback). A Beta
 * whose offered version is known opens that Beta's own release, so the page
 * never shows the other channel's installers; otherwise the channel's page. */
function openReleases(version?: string): void {
  const page = !STABLE && version ? `${RELEASES_PAGE}/tag/v${version}` : RELEASES_PAGE;
  void backend().openExternal(page).catch((error) => reportUiFailure("external-link", error));
}

/** The window's one persistence-before-exit transaction (App's `safeClose`),
 * injected because App imports this module. Installing an update ends the
 * process (the Windows installer exits it; Linux relaunches), so it must pass
 * through the same flush-and-confirm gate as closing the window (I-2, I-12). */
export interface UpdateExitGuard {
  prepare(): Promise<"accepted" | "rejected" | "in_flight">;
  reset(): void;
}
let exitGuard: UpdateExitGuard | null = null;
export function setUpdateExitGuard(guard: UpdateExitGuard | null): void {
  exitGuard = guard;
}

/** "Restart Tine" (STEP3 M1, Q-P1-2): drafts a retry could not list are
 * recovered at launch. The window's exit gate runs first, as for an update;
 * a rejected gate keeps the window open. Never throws. */
export async function restartTine(): Promise<void> {
  let gate: "accepted" | "rejected" | "in_flight" = "rejected";
  try { gate = exitGuard ? await exitGuard.prepare() : "rejected"; }
  catch (error) { dbg(`restart exit guard failed: ${String(error)}`); }
  if (gate !== "accepted") return;
  try {
    const { relaunch } = await import("@tauri-apps/plugin-process");
    await relaunch();
  } catch (error) {
    exitGuard?.reset();
    pushToast(msg("update-couldn-t-restart-tine-quit-and-start", { error: String(error) }), "error", { sticky: true });
  }
}

/** The "Reload window" command: a reload ends every editor, so it passes the
 * same exit gate; a rejected gate keeps the window as it is. */
export async function reloadTine(): Promise<void> {
  if (exitGuard && await exitGuard.prepare() !== "accepted") return;
  window.location.reload();
}

/** @internal The toast action's body, exported so a test can prove that a
 * stale "Install update" action cannot install on a manual-only surface. */
export const installUpdateForTest = (offered?: string): Promise<void> => applyUpdateOrOpen(offered);

/** The toast's "Install update" action for the `offered` version. Desktop
 *  packaged app → run the Tauri updater in place and relaunch; any updater
 *  failure → open the offered version's releases page. Never throws. */
async function applyUpdateOrOpen(offered?: string): Promise<void> {
  const mode = await updateMode(true);
  if (mode === "unavailable") return;
  if (mode === "manual") {
    openReleases(offered);
    return;
  }
  let update: Awaited<ReturnType<(typeof import("@tauri-apps/plugin-updater"))["check"]>>;
  try {
    update = await checkedChannelUpdate();
  } catch (error) {
    reportUpdaterFailure("check", error);
    openReleases(offered);
    return;
  }
  if (!update) {
    // No signed `latest.json` yet (or already current) → manual path.
    openReleases(offered);
    return;
  }
  try {
    const progressId = pushToast(msg("update-downloading", { product: APP_PRODUCT_NAME, version: update.version }), "info", { sticky: true });
    try {
      // Download first: the user keeps editing meanwhile, so the flush below sees
      // the latest state and runs immediately before the process can exit.
      await update.download();
    } catch (error) {
      dismissToast(progressId);
      reportUpdaterFailure("apply", error, update.version);
      openReleases(update.version); // signature/verify/network failure → never brick, just offer the page
      return;
    }
    // Every in-flight save and at-risk draft is flushed (bounded), and a failed
    // flush asks the user before anything is discarded: the window-close gate.
    let gate: "accepted" | "rejected" | "in_flight" = "rejected";
    try { gate = exitGuard ? await exitGuard.prepare() : "rejected"; }
    catch (error) { dbg(`update exit guard failed: ${String(error)}`); }
    if (gate !== "accepted") {
      dismissToast(progressId);
      pushToast(
        msg("update-the-update-was-downloaded-but-not-installed"),
        "warn",
      );
      return;
    }
    try {
      await update.install();
    } catch (error) {
      exitGuard?.reset();
      dismissToast(progressId);
      reportUpdaterFailure("install", error, update.version);
      openReleases(update.version);
      return;
    }
    if (isMacDesktop()) {
      // The atomic replacement does not end the running macOS process. Release
      // the gate so editing can continue; Restart takes a fresh save snapshot.
      exitGuard?.reset();
      dismissToast(progressId);
      pushToast(t("update-installed-restart", { name: APP_PRODUCT_NAME }), "info", {
        sticky: true, action: { label: t("update-restart"), run: () => { void restartTine(); } },
      });
      return;
    }
    try {
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch(); // process restarts into the new version (this toast goes with it)
    } catch (error) {
      exitGuard?.reset();
      dismissToast(progressId);
      reportUpdaterFailure("relaunch", error, update.version);
      openReleases(update.version);
    }
  } finally {
    try { await update.close(); }
    catch (error) { dbg(`updater handle close failed: ${String(error)}`); }
  }
}

/** The one visible offer: startup and the About tab's explicit check can find
 * the same release, and a second sticky toast must replace the first. */
let offeredUpdateToastId: number | null = null;
let offerGeneration = 0;

/** Publish the sticky "update available" toast. Checking never installs by
 * itself: the user picks "Install update" (or "Download manually" on the
 * manual-only build). Startup and an explicit check may resolve concurrently;
 * only the newest attempt replaces the singleton toast (master 5cc573f2,
 * b80c54f3, ca1b48f5). The optional owner must still allow publication after
 * the architecture probe. O(1) plus one architecture probe.
 * @internal Exported for deterministic concurrency coverage. */
export async function offerUpdate(version: string, current: string, live: () => boolean = () => true): Promise<{ manual: boolean }> {
  const generation = ++offerGeneration;
  const manualOnly = await isManualOnlyBuild();
  const packaging = manualOnly ? "in-place" : await updatePackaging();
  // Defence in depth: every caller already stopped at updateMode().
  if (packaging === "package-manager") return { manual: false };
  // "unknown" keeps the established Install offer: installing re-reads once
  // and runs only on an affirmative "in-place".
  const manual = manualOnly || packaging === "flatpak" || packaging === "portable";
  if (generation !== offerGeneration || !live()) return { manual };
  if (offeredUpdateToastId !== null) dismissToast(offeredUpdateToastId);
  if (manualOnly) {
    offeredUpdateToastId = offerManualOnly(version);
    return { manual };
  }
  if (packaging === "flatpak") {
    offeredUpdateToastId = offerFlatpakManual(version);
    return { manual };
  }
  if (packaging === "portable") {
    offeredUpdateToastId = offerPortableManual(version);
    return { manual };
  }
  offeredUpdateToastId = pushToast(
    msg("update-is-available-you-re-on", { product: APP_PRODUCT_NAME, version: version, current: current }),
    "info",
    {
      sticky: true,
      action: { label: msg("update-install-update"), run: () => void applyUpdateOrOpen(version) },
    },
  );
  return { manual };
}

/** The version this channel offers when it is newer than this build,
 *  else null. The updater plugin decides "newer" (and reads the manifest); it
 *  throws on a missing, unreachable or invalid manifest, which callers absorb.
 *  Releases the plugin's resource handle (the installer takes its own). */
async function offeredVersion(): Promise<string | null> {
  const offer = await checkedChannelUpdate();
  if (!offer) return null;
  const version = offer.version;
  try { await offer.close(); } catch (error) { dbg(`updater handle close failed: ${String(error)}`); }
  return version;
}

/** Schedule the one launch check after loading the device preference. OFF or an
 * unreadable preference schedules nothing, and neither does a window driven by
 * WebDriver: no person is there to install, and an offer that depends on what
 * is published would cover the controls an end-to-end journey clicks. O(1) plus
 * settings/platform I/O; returned cleanup cancels the timer and retires a
 * pending load. */
export function scheduleAutomaticUpdateCheck(): () => void {
  if (typeof navigator !== "undefined" && navigator.webdriver) return () => {};
  let alive = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  void (async () => {
    if ((await updateMode()) === "unavailable") return;
    if (!(await initUpdateSettings()) || !alive || !checkForUpdatesAutomatically()) return;
    timer = setTimeout(() => void checkForUpdate(), 3000);
  })();
  return () => { alive = false; if (timer !== undefined) clearTimeout(timer); };
}

/** Check this channel automatically only when the device preference is ON;
 * toast if there is one and the preference is still ON after the check.
 *  Resolves silently (never throws) in every failure case. */
export async function checkForUpdate(): Promise<void> {
  if ((await updateMode()) === "unavailable") return;
  if (!(await initUpdateSettings()) || !checkForUpdatesAutomatically()) return;
  try {
    const { getVersion } = await import("@tauri-apps/api/app");
    const cur = await getVersion();
    releaseVersion(cur);
    if (!checkForUpdatesAutomatically()) return;
    const latest = await offeredVersion();
    if (!latest || !checkForUpdatesAutomatically()) return;
    await offerUpdate(latest, cur, checkForUpdatesAutomatically);
  } catch {
    // offline / rate-limited / network blocked — never bother the user.
  }
}

export type UpdateStatus =
  | { kind: "current"; version: string }
  | { kind: "available"; version: string; current: string; manual?: true }
  | { kind: "unavailable" }; // offline, rate-limited, no channel release, or not the packaged app

/** The About tab's explicit "Check for updates" button. Unlike `checkForUpdate`
 *  (silent on the common no-update path), this reports every outcome so the
 *  button can show feedback. Checking never installs by itself: an available
 *  build gets an explicit Install update action in a sticky toast. Never throws. */
export async function checkForUpdateNow(): Promise<UpdateStatus> {
  if ((await updateMode()) === "unavailable") return { kind: "unavailable" };
  try {
    const { getVersion } = await import("@tauri-apps/api/app");
    const cur = await getVersion();
    releaseVersion(cur);
    const offered = await offeredVersion();
    if (!offered) return { kind: "current", version: cur };
    const version = offered;
    const current = cur;
    const { manual } = await offerUpdate(version, current);
    return manual ? { kind: "available", version, current, manual: true } : { kind: "available", version, current };
  } catch {
    return { kind: "unavailable" };
  }
}

/** Open this channel's releases page, or the `version` offered to the About
 *  tab when it knows one (exported for the About tab's manual link). */
export function openReleasesPage(version?: string): void {
  openReleases(version);
}
