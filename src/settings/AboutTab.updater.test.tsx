import { expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { AboutTab } from "./AboutTab";

// The real `update.ts` over one `gpu_env()` answer.
vi.mock("../interface/backend", () => ({
  isTauri: () => true,
  backend: () => ({ gpuEnv: async () => ({ packaged: true, flatpak: false, portable: false, packaged_by: "Nixpkgs" }), getAppBool: async () => true }),
}));
vi.mock("../platform", () => ({ platformKind: async () => "desktop" }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.5.3" }));

it("About names the updater the update check goes by: a package manager outranks the Store", async () => {
  const host = document.createElement("div");
  const dispose = render(() => <AboutTab />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("is packaged by Nixpkgs"));
    expect(host.textContent).not.toContain("Microsoft Store");
  } finally { dispose(); }
});
