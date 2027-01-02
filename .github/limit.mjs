// node limit.mjs MINUTES COMMAND...: the command, ended with all that it has started when it takes longer; then the code is 124.
import { spawn, spawnSync } from "node:child_process";
const [minutes, command, ...rest] = process.argv.slice(2);
const isWindows = process.platform === "win32";
const it = spawn(command, rest, { stdio: "inherit", detached: !isWindows });
const clock = setTimeout(() => {
  console.log(`===== ended after ${minutes} minutes: ${[command, ...rest].join(" ")}`);
  if (isWindows) spawnSync("taskkill", ["/T", "/F", "/PID", String(it.pid)]);
  else process.kill(-it.pid, "SIGKILL");
  process.exit(124);
}, minutes * 60_000);
it.on("exit", (code) => { clearTimeout(clock); process.exit(code ?? 1); });
it.on("error", (e) => { console.log(String(e)); process.exit(127); });
