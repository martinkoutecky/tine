import { afterEach, expect, it, vi } from "vitest";

// GH #343: a slow or failed command reaches the flight recorder as its
// registered name, a fixed phase and a duration — never its arguments.
const { invoke } = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke, convertFileSrc: (path: string) => path }));

afterEach(() => { vi.useRealTimers(); vi.unstubAllGlobals(); vi.resetModules(); invoke.mockReset(); });

async function tauriBackend() {
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {} });
  const { backend } = await import("./interface/backend");
  return backend();
}

const phases = () => invoke.mock.calls.filter(([cmd]) => cmd === "diagnostic_ipc_event").map(([, args]) => args);

it.each(["disk", "held-bytes", "held-absent", "held-unindexed", null])(
  "carries %s from the original path answer without a second read", async source => {
    invoke.mockResolvedValue({ page: null, source });
    const backend = await tauriBackend();
    const receive = vi.fn();
    expect(await backend.getPageByPath("journals/private.md", receive)).toBeNull();
    expect(receive).toHaveBeenCalledExactlyOnceWith(source);
    expect(invoke.mock.calls).toEqual([
      ["get_page_by_path", { path: "journals/private.md" }],
      ["diagnostic_timing_event", { name: "get_page_by_path", elapsedMs: expect.any(Number) }],
    ]);
  },
);

it("returns a successful path answer without a refusal event or another page read", async () => {
  const page = { name: "Private", kind: "page", id: "pages/private.md", blocks: [], pre_block: null };
  invoke.mockResolvedValue({ page, source: "disk" });
  const backend = await tauriBackend();
  expect(await backend.getPageByPath(page.id)).toBe(page);
  expect(invoke.mock.calls).toEqual([
    ["get_page_by_path", { path: page.id }],
    ["diagnostic_timing_event", { name: "get_page_by_path", elapsedMs: expect.any(Number) }],
  ]);
});

it("sends the same bounded renderer snapshot through copy and save export paths", async () => {
  invoke.mockResolvedValue(null);
  const backend = await tauriBackend();
  await backend.diagnosticReport("abc", "time");
  await backend.saveDiagnosticReport("abc", "time");
  for (const command of ["diagnostic_report", "save_diagnostic_report"]) {
    expect(invoke).toHaveBeenCalledWith(command, { buildCommit: "abc", buildTime: "time", renderer: { capacity: 32, thresholdMs: 100, supported: [], stalls: [] } });
  }
});

it("records a slow command when it crosses the threshold and again when it completes", async () => {
  let finish!: (value: unknown) => void;
  invoke.mockImplementation((cmd: string) => cmd === "inspect_graph_access"
    ? new Promise((resolve) => { finish = resolve; })
    : Promise.resolve(null));
  const backend = await tauriBackend();
  await backend.startupGraphPath(); // the native bridge has loaded
  vi.useFakeTimers();
  const pending = backend.inspectGraphAccess("/home/someone/secret");
  await vi.advanceTimersByTimeAsync(600);
  expect(phases()).toEqual([{ command: "inspect_graph_access", phase: "slow", elapsedMs: expect.any(Number) }]);
  finish(null);
  await pending;
  expect(phases().map((args) => (args as { phase: string }).phase)).toEqual(["slow", "completed"]);
  expect(JSON.stringify(phases())).not.toContain("secret");
});

// tine#985: an outside-file Ask is an answer. A slow one is reported like any
// slow command that completes; a fast one reports nothing; never `failed`, and
// the path is in no diagnostic argument.
it("reports a slow outside-file Ask as slow then completed, and a fast one not at all", async () => {
  const ask = `file-consent:${JSON.stringify({ display: "/home/someone/secret.txt", lossy: false, show: null })}`;
  let answer!: (error: unknown) => void;
  invoke.mockImplementation((cmd: string) => cmd === "open_external"
    ? new Promise((_, reject) => { answer = reject; })
    : Promise.resolve(null));
  const backend = await tauriBackend();
  await backend.startupGraphPath();
  const { FileConsentAsk } = await import("./navigation/fileConsent");
  vi.useFakeTimers();
  const slow = backend.openExternal("file:///home/someone/secret.txt", undefined, { purpose: "link", bindingGeneration: 3 });
  await vi.advanceTimersByTimeAsync(600);
  answer(ask);
  await expect(slow).rejects.toBeInstanceOf(FileConsentAsk);
  expect(phases().map((args) => (args as { phase: string }).phase)).toEqual(["slow", "completed"]);
  expect(JSON.stringify(phases())).not.toContain("secret");
  invoke.mockClear();
  invoke.mockImplementation((cmd: string) => cmd === "open_external" ? Promise.reject(ask) : Promise.resolve(null));
  const fast = backend.openExternal("file:///home/someone/secret.txt", undefined, { purpose: "link", bindingGeneration: 3 });
  await expect(fast).rejects.toMatchObject({ display: "/home/someone/secret.txt", lossy: false });
  expect(phases()).toEqual([]);
});

it("exposes commands past the slow threshold to the UI until they settle (GH #332)", async () => {
  let finish!: (value: unknown) => void;
  invoke.mockImplementation((cmd: string) => cmd === "inspect_graph_access"
    ? new Promise((resolve) => { finish = resolve; })
    : Promise.resolve(null));
  const backend = await tauriBackend();
  await backend.startupGraphPath();
  const { slowBackendState } = await import("./interface/slowBackend");
  vi.useFakeTimers();
  const pending = backend.inspectGraphAccess("/g");
  expect(slowBackendState().count).toBe(0);
  await vi.advanceTimersByTimeAsync(600);
  expect(slowBackendState().count).toBe(1);
  finish(null);
  await pending;
  expect(slowBackendState().count).toBe(0);
});

it("records a failed command and still rejects to the caller", async () => {
  invoke.mockImplementation((cmd: string) => cmd === "diagnostic_ipc_event"
    ? Promise.resolve()
    : Promise.reject(new Error("io:/home/someone/graph")));
  const backend = await tauriBackend();
  await expect(backend.startupGraphPath()).rejects.toThrow("io:/home/someone/graph");
  expect(phases()).toEqual([{ command: "startup_graph_path", phase: "failed", elapsedMs: expect.any(Number) }]);
});

it("does not time the diagnostics channel itself, and stops reporting once the recorder refuses", async () => {
  invoke.mockImplementation((cmd: string) => cmd === "diagnostic_ipc_event"
    ? Promise.reject(new Error("command not found"))
    : Promise.reject(new Error("boom")));
  const backend = await tauriBackend();
  await expect(backend.diagnosticReport("", "")).rejects.toThrow("boom");
  expect(phases()).toEqual([]);
  await expect(backend.startupGraphPath()).rejects.toThrow("boom");
  await Promise.resolve();
  await expect(backend.startupGraphPath()).rejects.toThrow("boom");
  expect(phases()).toHaveLength(1);
});

it("puts a failed command's text in the opt-in debug log only when debug logging is on (GH #594)", async () => {
  invoke.mockImplementation((cmd: string) => {
    if (cmd === "debug_info") return Promise.resolve({ enabled: true, path: "/tmp/tine-debug.log" });
    if (cmd === "startup_graph_path") return Promise.reject(new Error("missing-graph-binding"));
    return Promise.resolve();
  });
  vi.stubGlobal("window", { __TAURI_INTERNALS__: {}, addEventListener: () => {}, setInterval: () => 0 });
  vi.stubGlobal("navigator", { userAgent: "test" });
  const { backend } = await import("./interface/backend");
  await expect(backend().startupGraphPath()).rejects.toThrow("missing-graph-binding");
  expect(invoke.mock.calls.some(([cmd]) => cmd === "debug_log")).toBe(false);
  const { initDebug } = await import("./shell/initDebug");
  await initDebug();
  await expect(backend().startupGraphPath()).rejects.toThrow("missing-graph-binding");
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("debug_log", { line: "command startup_graph_path failed: Error: missing-graph-binding" }));
});

const timings = () => invoke.mock.calls.filter(([cmd]) => cmd === "diagnostic_timing_event").map(([, args]) => args);

it("counts every page-load call as a number under its registered name, never an argument (GH #623)", async () => {
  invoke.mockImplementation(() => Promise.resolve(null));
  const backend = await tauriBackend();
  await backend.startupGraphPath();
  await backend.getPage("My secret page", "page");
  await backend.getPage("another", "page");
  expect(timings()).toEqual([
    { name: "get_page", elapsedMs: expect.any(Number) },
    { name: "get_page", elapsedMs: expect.any(Number) },
  ]);
  expect(JSON.stringify(timings())).not.toContain("secret");
  // A command outside the closed list, and the timing channel itself, are not timed.
  invoke.mockClear();
  await backend.startupGraphPath();
  await backend.diagnosticTimingEvent!("focus.total", 12);
  expect(timings()).toEqual([{ name: "focus.total", elapsedMs: 12 }]);
});

it("counts a page load made right after a focus return apart as afterFocus", async () => {
  invoke.mockImplementation(() => Promise.resolve(null));
  const backend = await tauriBackend();
  await backend.startupGraphPath();
  const { noteFocusReturn } = await import("./focusTiming");
  noteFocusReturn();
  await backend.getPage("p", "page");
  expect(timings().map((args) => (args as { name: string }).name)).toEqual(["get_page", "get_page.afterFocus"]);
});
