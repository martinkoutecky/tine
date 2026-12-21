import { beforeAll } from "vitest";

type Backend = import("./interface/backend").Backend;
// Register one stable lazy browser-backend proxy before test imports run,
// without statically importing src/ modules (which would precede vi.mock).
let pending: Promise<Backend> | undefined;
let resolved: Backend | undefined;
const overrides: Record<PropertyKey, unknown> = {};
const loadTestBackend = () => (pending ??= Promise.all([import("./interface/publishedFlags"), import("./backends/browserMock")])
  .then(async ([{ isPublishedExport }, { browserMockBackend }]) =>
    (resolved = isPublishedExport() ? (await import("./backends/publishedBackend")).publishedBackend() : browserMockBackend())));

const testProxy = new Proxy(overrides, {
  get(target, prop) {
    if (prop in target) return target[prop];
    if (resolved) return Reflect.get(resolved, prop);
    if (prop === "graphBindingGeneration") return () => 0;
    return (...args: unknown[]) => loadTestBackend().then(b => (Reflect.get(b, prop) as (...a: unknown[]) => unknown)(...args));
  },
  set(target, prop, value) { return Reflect.defineProperty(target, prop, { value, writable: true, enumerable: true, configurable: true }); },
  has(target, prop) { return prop in target || (resolved ? prop in resolved : true); },
  ownKeys(target) { return [...new Set([...(resolved ? Reflect.ownKeys(resolved) : []), ...Reflect.ownKeys(target)])]; },
  getOwnPropertyDescriptor(target, prop) {
    return Reflect.getOwnPropertyDescriptor(target, prop) ?? (resolved ? Reflect.getOwnPropertyDescriptor(resolved, prop) : undefined);
  },
}) as unknown as Backend;

(globalThis as Record<symbol, unknown>)[Symbol.for("tine.testBrowserBackend")] = () => testProxy;

beforeAll(async () => {
  const wasm = await import("./interface/wasm/lsdoc_wasm.js");
  if (!("page_identity_key" in wasm)) return;
  const backendMod = await import("./interface/backend");
  const install = "installBackend" in backendMod ? backendMod.installBackend : undefined;
  if (!install) return;
  const [{ isPublishedExport }, { browserMockBackend, loadBrowserMock }] = await Promise.all([
    import("./interface/publishedFlags"), import("./backends/browserMock"),
  ]);
  const pub = isPublishedExport() ? (await import("./backends/publishedBackend")).publishedBackend : null;
  resolved = pub && isPublishedExport() ? pub() : browserMockBackend();
  install(() => testProxy, async (call, owner) => (await import("./document")).listShareIntake(call, owner));
  await loadBrowserMock();
});
