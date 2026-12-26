import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { QuickSwitcher } from "./QuickSwitcher";
import { closeSwitcher, openSwitcher, setRecentPages } from "../../ui";
import { resetStore } from "../../document";
import { bindTestHost } from "../../document/host/wiring.test.support";
import * as prefs from "../../prefs/state";
import { pageIdentityKey } from "../../pageIdentity";

// The switcher keeps one memory per page, whatever spelling opened it.
afterEach(() => { vi.restoreAllMocks(); closeSwitcher(); setRecentPages([]); resetStore(); document.body.innerHTML = ""; });

async function identityFor(name: string): Promise<string> {
  await bindTestHost();
  const record = vi.spyOn(prefs, "recordLauncherActivation").mockImplementation(() => {});
  setRecentPages([{ name, kind: "page" } as never]);
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <QuickSwitcher />, root);
  try {
    openSwitcher();
    const row = await vi.waitFor(() => {
      const found = document.querySelector<HTMLElement>('.switcher-row[role="option"]');
      expect(found).not.toBeNull();
      return found!;
    });
    row.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    await vi.waitFor(() => expect(record).toHaveBeenCalled());
    return record.mock.calls[0][2] as string;
  } finally { dispose(); }
}

describe("quick switcher memory of a page that has no file path", () => {
  it("control: the names' owner folds the two spellings to one key", () => {
    expect(pageIdentityKey("Caf\u00e9")).toBe(pageIdentityKey("Cafe\u0301"));
  });
  it("one identity for 'Café' written composed and decomposed", async () => {
    const composed = await identityFor("Caf\u00e9");
    closeSwitcher();
    document.body.innerHTML = "";
    const decomposed = await identityFor("Cafe\u0301");
    expect(decomposed).toBe(composed);
  });
});
