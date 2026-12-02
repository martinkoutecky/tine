// Answer Tine's native yes/no confirmation (`backend().confirm`, the GTK
// message dialog of tauri-plugin-dialog) on the dialog window itself.
// WebDriver cannot see a native dialog,
// so journeys that must pass through a confirmation (rename-merge, journal
// filename renames) use this one helper instead of stubbing `confirm`.
//
// Needs an X display and `xdotool`/`xprop` (run-e2e.mjs puts the portable
// bundle on PATH). The dialog is found by `_NET_WM_WINDOW_TYPE_DIALOG` or a
// `WM_TRANSIENT_FOR` hint among visible windows, so the main window, whose
// title may also be "Tine", is never answered by mistake.
import { execFileSync } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";

const XDOTOOL = process.env.E2E_XDOTOOL || "xdotool";

function run(cmd, args, env) {
  try {
    return execFileSync(cmd, args, { encoding: "utf8", env, stdio: ["ignore", "pipe", "ignore"] }).trim();
  } catch {
    return "";
  }
}

/** Visible native dialog windows, newest last. Never throws. */
export function nativeDialogWindows(env = process.env) {
  return run(XDOTOOL, ["search", "--onlyvisible", "--name", "."], env)
    .split(/\s+/)
    .filter(Boolean)
    .filter((id) => {
      const props = run("xprop", ["-id", id, "_NET_WM_WINDOW_TYPE", "WM_TRANSIENT_FOR"], env);
      return /_NET_WM_WINDOW_TYPE_DIALOG/.test(props) || /WM_TRANSIENT_FOR\(WINDOW\): window id/.test(props);
    });
}

/** Wait for a native confirmation and answer it. `answer`: "yes" clicks
 *  the affirmative action in the native GTK dialog,
 *  "no" dismisses with Escape, which GTK reports as a refusal. Resolves once
 *  the dialog is gone; throws naming what it saw otherwise. */
export async function answerNativeDialog(answer, { env = process.env, timeoutMs = 10_000, expectedTitle } = {}) {
  const deadline = Date.now() + timeoutMs;
  let id;
  while (!id && Date.now() < deadline) {
    id = nativeDialogWindows(env).findLast(window =>
      expectedTitle === undefined || run(XDOTOOL, ["getwindowname", window], env) === expectedTitle);
    if (!id) await sleep(100);
  }
  if (!id) throw new Error("no native confirmation dialog appeared");
  const title = run(XDOTOOL, ["getwindowname", id], env);
  run(XDOTOOL, ["windowfocus", "--sync", id], env);
  if (answer === "yes") {
    // ConfirmOptions requires custom action/cancel labels. plugin-dialog ask
    // uses OkCancelCustom; rfd 0.16 GTK adds OK then Cancel to the bottom row.
    // Return has no guaranteed affirmative/default response for these buttons.
    const geometry = Object.fromEntries(run(XDOTOOL, ["getwindowgeometry", "--shell", id], env)
      .split("\n").map(line => line.split("=")));
    const width = Number(geometry.WIDTH), height = Number(geometry.HEIGHT);
    if (!(width > 0 && height > 32)) throw new Error(`native dialog ${JSON.stringify(title)} has no action area`);
    run(XDOTOOL, ["mousemove", "--window", id, String(Math.round(width / 4)), String(height - 16)], env);
    run(XDOTOOL, ["click", "--clearmodifiers", "1"], env);
  } else {
    run(XDOTOOL, ["key", "--clearmodifiers", "Escape"], env);
  }
  while (Date.now() < deadline && nativeDialogWindows(env).includes(id)) await sleep(100);
  if (nativeDialogWindows(env).includes(id)) {
    throw new Error(`native dialog ${JSON.stringify(title)} did not close after answering ${answer}`);
  }
  return { title };
}
