// OG-TOAST T2 (Martin, 2026-09-29): a red toast means something actually went
// wrong and is worth reporting. It stays until dismissed, offers Copy of the
// full message, and is recorded for later recovery. Warn/info/success keep
// their 3.2 s auto-dismiss.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { resetDebugForTests } from "../debug";
import { initDebug } from "../shell/initDebug";
import { pushToast, setToasts, toasts } from "../toasts";
import { Toasts } from "./Toasts";

let dispose: () => void = () => {};
beforeEach(() => {
  setToasts([]);
  const host = document.createElement("div");
  document.body.appendChild(host);
  dispose = render(() => <Toasts />, host);
});
afterEach(() => {
  dispose();
  vi.useRealTimers();
  vi.restoreAllMocks();
  document.body.innerHTML = "";
  setToasts([]);
});

describe("error toasts", () => {
  it("an error toast does not auto-dismiss and its Copy button copies the full message", async () => {
    vi.useFakeTimers();
    const message = "Tine couldn't finish checking for external changes. (Error: disk said no)";
    pushToast(message, "error");
    pushToast("Saved", "info");
    pushToast("Heads up", "warn");
    vi.advanceTimersByTime(60_000);
    expect(toasts().map((t) => t.kind)).toEqual(["error"]);
    const node = document.querySelector(".toast.toast-error")!;
    expect(node.querySelector(".toast-msg")!.textContent).toBe(message);
    // A click on the body of an error toast does not dismiss it either.
    (node as HTMLElement).click();
    expect(toasts()).toHaveLength(1);
    vi.useRealTimers();
    const write = vi.spyOn(backend(), "writeText").mockResolvedValue();
    const copy = [...node.querySelectorAll("button")].find((b) => b.textContent?.trim() === "Copy")!;
    expect(copy).toBeTruthy();
    copy.click();
    await vi.waitFor(() => expect(write).toHaveBeenCalledWith(message));
    await vi.waitFor(() => expect(toasts().some((t) => t.message === "Error message copied")).toBe(true));
    expect(toasts().some((t) => t.kind === "error" && t.message === message)).toBe(true);
    (node.querySelector(".toast-close") as HTMLElement).click();
    expect(toasts().some((t) => t.kind === "error")).toBe(false);
  });

  it("a repeated identical error is one toast with a count, and every occurrence is recorded", async () => {
    resetDebugForTests();
    const api = backend();
    const recorded = vi.spyOn(api, "diagnosticFrontendEvent").mockResolvedValue();
    vi.spyOn(api, "debugLog").mockResolvedValue();
    vi.spyOn(api, "debugInfo").mockResolvedValue({ enabled: false, path: "" } as never);
    await initDebug();
    pushToast("Could not save P: disk full", "error");
    pushToast("Could not save P: disk full", "error");
    pushToast("Could not save P: disk full", "error");
    const shown = document.querySelectorAll(".toast.toast-error");
    expect(shown).toHaveLength(1);
    expect(shown[0].querySelector(".toast-count")!.textContent).toBe("×3");
    expect(toasts()[0].count).toBe(3);
    await vi.waitFor(() => expect(recorded.mock.calls.filter(([kind]) => kind === "error_toast")).toHaveLength(3));
    pushToast("Could not save Q: disk full", "error");
    expect(document.querySelectorAll(".toast.toast-error")).toHaveLength(2);
  });

  it("only error toasts offer Copy", () => {
    pushToast("Heads up", "warn", { sticky: true });
    expect(document.querySelector(".toast-copy")).toBeNull();
  });

  it("every error toast is recorded: its occurrence in the recorder, its text in the debug log", async () => {
    resetDebugForTests();
    const api = backend();
    const recorded = vi.spyOn(api, "diagnosticFrontendEvent").mockResolvedValue();
    const logged = vi.spyOn(api, "debugLog").mockResolvedValue();
    vi.spyOn(api, "debugInfo").mockResolvedValue({ enabled: true, path: "/tmp/tine-debug.log", recorderActive: true, previousExitUnclean: false } as never);
    await initDebug();
    pushToast("Could not save session: disk full", "error");
    pushToast("Saved", "info");
    await vi.waitFor(() => expect(recorded).toHaveBeenCalledWith("error_toast", undefined));
    expect(recorded.mock.calls.filter(([kind]) => kind === "error_toast")).toHaveLength(1);
    expect(logged).toHaveBeenCalledWith("error toast: Could not save session: disk full");
  });
});

// tine#107: a toast holds a message, not a string. It shows in the active
// language and follows a live switch; Copy, dedupe and the session error list
// use the English text, so a report reads the same in every UI language (G5).
describe("localized toasts", () => {
  it("renders a message in the active locale, live, while reports keep the English text", async () => {
    const { msg, setActiveLocale } = await import("../i18n");
    const { errorToastHistory } = await import("../errorToastHistory");
    initDebug();
    pushToast(msg("toast-copy-failed"), "error");
    const node = () => document.querySelector(".toast.toast-error .toast-msg")!;
    expect(node().textContent).toBe("Couldn't copy the message; select its text instead.");
    await setActiveLocale("zh-CN");
    try {
      expect(node().textContent).toBe("无法复制该消息，请手动选择文字。");
      expect(document.querySelector(".toast-copy")!.textContent!.trim()).toBe("复制");
      // The same message again is a repeat (one toast, ×2), keyed by id + English.
      pushToast(msg("toast-copy-failed"), "error");
      expect(toasts()).toHaveLength(1);
      expect(toasts()[0].count).toBe(2);
      expect(errorToastHistory()[0].text).toBe("Couldn't copy the message; select its text instead.");
      const write = vi.spyOn(backend(), "writeText").mockResolvedValue();
      (document.querySelector(".toast-copy") as HTMLElement).click();
      await vi.waitFor(() => expect(write).toHaveBeenCalledWith("Couldn't copy the message; select its text instead."));
    } finally {
      await setActiveLocale("en");
      resetDebugForTests();
    }
  });
});
