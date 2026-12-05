// The suite starts this fixture inside the journey's private X and D-Bus session.
import { execFile, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { once } from "node:events";
import fs from "node:fs";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { promisify } from "node:util";

const run = promisify(execFile);
const out = process.env.TINE_IME_OUT;
const env = {
  ...process.env,
  IBUS_ADDRESS: `unix:abstract=tine-e2e-ibus-${randomUUID()}`,
  GTK_IM_MODULE: "ibus",
  XDG_CONFIG_HOME: path.join(out, "ibus-config"),
  XDG_CACHE_HOME: path.join(out, "ibus-cache"),
  GSETTINGS_BACKEND: "memory",
};

function unavailable(reason) {
  fs.writeFileSync(path.join(out, "not-runnable.json"), JSON.stringify({ reason }) + "\n");
  return 77;
}

async function engines(daemon) {
  const deadline = Date.now() + 10_000;
  for (;;) {
    try {
      const { stdout } = await run("ibus", ["list-engine", "--name-only"], { env, timeout: 1_000 });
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

async function launch() {
  const daemon = spawn("ibus-daemon", ["--single", "--emoji-extension=disable", "--address", env.IBUS_ADDRESS],
    { env, stdio: "inherit" });
  try {
    try { await once(daemon, "spawn"); }
    catch (error) {
      if (error.code === "ENOENT") return unavailable("IBus Hangul requires ibus-daemon");
      throw error;
    }
    const installed = await engines(daemon);
    if (!installed) return unavailable("IBus Hangul requires the ibus command");
    if (!installed.includes("hangul")) return unavailable("IBus Hangul (ibus-hangul) is missing");
    const child = spawn(process.execPath, process.argv.slice(2), { env, stdio: "inherit" });
    const [code] = await once(child, "exit");
    return code ?? 1;
  } finally {
    daemon.kill();
  }
}

process.exitCode = await launch();
