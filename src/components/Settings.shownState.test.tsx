import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { Settings } from "../settings/Settings";
import { closeSettings, openSettings } from "../ui";

// PROBE A14o (P11, P14): Settings shows what the window uses. The window's colour and width are the
// CSS variables of the document (a theme or the graph's custom.css sets them); the test sets them there.
const tick = () => new Promise((resolve) => setTimeout(resolve, 20));
afterEach(() => {
  vi.restoreAllMocks();
  closeSettings();
  document.body.innerHTML = "";
  document.documentElement.removeAttribute("style");
});

async function openAppearance() {
  vi.spyOn(backend(), "setAppString").mockResolvedValue();
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <Settings />, root);
  openSettings("appearance");
  await tick();
  return dispose;
}

describe("Settings Appearance shows what is in use", () => {
  it("P11: the accent swatch is the accent the window uses when none is chosen", async () => {
    document.documentElement.style.setProperty("--accent", "#1f6fd0");
    const dispose = await openAppearance();
    expect(document.querySelector<HTMLInputElement>("input.settings-color")!.value).toBe("#1f6fd0");
    dispose();
  });
  it("P14: the page width field shows the width a custom.css gave when none is chosen", async () => {
    document.documentElement.style.setProperty("--ls-main-content-max-width", "1100px");
    const dispose = await openAppearance();
    const advanced = [...document.querySelectorAll<HTMLElement>("summary, button")].find((el) => /advanced/i.test(el.textContent ?? ""));
    advanced?.click();
    await tick();
    const number = document.querySelector<HTMLInputElement>("input.settings-width-number");
    expect(number, "the width field is on screen").not.toBeNull();
    expect(number!.value).toBe("1100");
    dispose();
  });
  it("control: the width field shows 810 when nothing sets the width", async () => {
    const dispose = await openAppearance();
    const advanced = [...document.querySelectorAll<HTMLElement>("summary, button")].find((el) => /advanced/i.test(el.textContent ?? ""));
    advanced?.click();
    await tick();
    expect(document.querySelector<HTMLInputElement>("input.settings-width-number")?.value).toBe("810");
    dispose();
  });
});
