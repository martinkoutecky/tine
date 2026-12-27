// Native X11 focus for journeys that open a second window: which window the
// desktop shows and gives the keyboard to is xdotool's answer, not WebDriver's
// (switching WebDriver's browsing context neither shows nor focuses a window).
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import { setTimeout as sleep } from "node:timers/promises";

export const matchesWindowName = (actual, wanted) => actual === wanted || actual.startsWith(`${wanted} —`);

/** Start `E2E_WINDOW_MANAGER`, if one is named, and wait for it to be up. */
export async function startWindowManager(env, logPath) {
  if (!process.env.E2E_WINDOW_MANAGER) return { process: null, close: () => {} };
  const log = fs.openSync(logPath, "w");
  const wm = spawn(process.env.E2E_WINDOW_MANAGER, ["--sm-disable"], { env, stdio: ["ignore", log, log], detached: true });
  await sleep(600);
  if (wm.exitCode != null) {
    fs.closeSync(log);
    throw new Error(`window manager exited before the app launched: ${fs.readFileSync(logPath, "utf8")}`);
  }
  return {
    process: wm,
    close: () => {
      try { process.kill(-wm.pid, "SIGKILL"); } catch {}
      fs.closeSync(log);
    },
  };
}

export function x11Focus(env) {
  const xdo = (...args) => execFileSync(process.env.E2E_XDOTOOL || "xdotool", args, {
    encoding: "utf8",
    env: process.env.E2E_XDOTOOL_LIB
      ? { ...env, LD_LIBRARY_PATH: process.env.E2E_XDOTOOL_LIB }
      : env,
  }).trim();
  const allowFocusWhenEwmhIsUnavailable = process.env.E2E_ALLOW_SYNTHETIC_FOCUS === "1";
  const describeWindow = (selector) => {
    try {
      const id = xdo(selector);
      return { id, name: xdo("getwindowname", id), error: "" };
    } catch (error) {
      return {
        id: "",
        name: "",
        error: error?.stderr?.toString().trim() || error?.message || String(error),
      };
    }
  };
  const namedWindows = (wanted) => {
    try {
      return xdo("search", "--name", wanted).split(/\s+/).filter(Boolean).map((id) => ({
        id,
        name: xdo("getwindowname", id),
      }));
    } catch (error) {
      return [{ error: error?.stderr?.toString().trim() || error?.message || String(error) }];
    }
  };
  const windowState = () => ({
    active: describeWindow("getactivewindow"),
    focus: describeWindow("getwindowfocus"),
  });
  const waitForWindow = async (wanted, timeoutMs) => {
    const deadline = Date.now() + timeoutMs;
    let state;
    // Always look at least once: reading the state spawns xdotool several times,
    // which on a busy host can outlast a short timeout, and a loop guarded by the
    // clock alone then reports "never received focus" without ever checking the
    // state it prints (it printed the focused window).
    do {
      state = windowState();
      if (matchesWindowName(state.active.name, wanted)) return state;
      // Openbox under GitHub's nested Xvfb occasionally leaves
      // _NET_ACTIVE_WINDOW pointing at a just-destroyed frame even though the
      // real X input focus has already moved to Quick Capture. The hosted gate
      // explicitly allows that EWMH-only defect, but still requires the target
      // window to own actual keyboard focus before injecting any input.
      if (allowFocusWhenEwmhIsUnavailable && state.active.error && matchesWindowName(state.focus.name, wanted)) {
        return state;
      }
      await sleep(50);
    } while (Date.now() < deadline);
    throw new Error(`${wanted} never received native focus; state=${JSON.stringify(state)} windows=${JSON.stringify(namedWindows(wanted))}`);
  };
  return { xdo, namedWindows, windowState, waitForWindow };
}
