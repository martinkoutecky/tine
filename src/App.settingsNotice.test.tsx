import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { App } from "./App";
import { backend } from "./interface/backend";
import { setToasts, toasts } from "./toasts";

afterEach(() => { vi.restoreAllMocks(); setToasts([]); document.body.replaceChildren(); });

it("says once, and stickily, that the settings file could not be read and where it is", async () => {
  vi.spyOn(backend(), "takeDataHomeFallbackNotice")
    .mockResolvedValueOnce({ relocated_to: null, volatile: false, settings_unreadable: "/data/tine-settings.json" })
    .mockResolvedValue(null);
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <App />, host);
  try {
    const shown = () => toasts().filter((toast) => toast.message.includes("/data/tine-settings.json"));
    await vi.waitFor(() => expect(shown()).toHaveLength(1));
    expect(shown()[0].message).toContain("could not read its settings file");
    expect(shown()[0].kind).toBe("warn");
    expect(shown()[0].sticky).toBe(true);
  } finally { dispose(); }
});
