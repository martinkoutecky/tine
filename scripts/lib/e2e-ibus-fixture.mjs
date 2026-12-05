import { execFile, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import fs from "node:fs";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";

const run = promisify(execFile);

export function privateIbusEnvironment(out) {
  return {
    TINE_E2E_START_IBUS: "1",
    TINE_IME_OUT: out,
    IBUS_ADDRESS: `unix:abstract=tine-e2e-ibus-${randomUUID()}`,
    GTK_IM_MODULE: "ibus",
    XDG_CONFIG_HOME: path.join(out, "ibus-config"),
    XDG_CACHE_HOME: path.join(out, "ibus-cache"),
    GSETTINGS_BACKEND: "memory",
  };
}

function unavailable(reason) {
  fs.writeFileSync(path.join(process.env.TINE_IME_OUT, "not-runnable.json"), JSON.stringify({ reason }) + "\n");
  return 77;
}

async function engines(daemon) {
  const deadline = Date.now() + 10_000;
  for (;;) {
    try {
      const { stdout } = await run("ibus", ["list-engine", "--name-only"], { timeout: 1_000 });
      return stdout.trim().split("\n");
    } catch (error) {
      if (error.code === "ENOENT") return null;
      if (daemon.exitCode !== null || daemon.signalCode !== null || Date.now() >= deadline) {
        throw new Error("The private IBus daemon did not become ready", { cause: error });
      }
    }
    await delay(100);
  }
}

// The journey calls this inside its private X and D-Bus session.
export async function startPrivateIbus() {
  const daemon = spawn("ibus-daemon", ["--single", "--emoji-extension=disable", "--address", process.env.IBUS_ADDRESS],
    { stdio: "inherit" });
  try { await once(daemon, "spawn"); }
  catch (error) {
    if (error.code === "ENOENT") return unavailable("IBus Hangul requires ibus-daemon");
    throw error;
  }
  daemon.unref();
  process.once("exit", () => daemon.kill());
  const installed = await engines(daemon);
  if (!installed) return unavailable("IBus Hangul requires the ibus command");
  if (!installed.includes("hangul")) return unavailable("IBus Hangul (ibus-hangul) is missing");
  return 0;
}
