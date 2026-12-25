import { afterEach, describe, expect, it } from "vitest";
import { render } from "solid-js/web";
import { Settings } from "../settings/Settings";
import { closeSettings, openSettings } from "../ui";

// Default (non-F-Droid) build: __TINE_COMMUNITY_REGISTRY__ is true (vitest
// define mirrors the prod default), so the network-backed community catalogue
// and theme packages are present. The F-Droid-disabled counterpart lives in
// Settings.communityRegistry.fdroid.test.tsx (vi.mock forces the flag off).

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));
const sectionHeadings = (root: HTMLElement) =>
  [...document.querySelectorAll(".settings-section")].map((el) => el.textContent);

afterEach(() => {
  closeSettings();
  document.body.innerHTML = "";
  localStorage.clear();
});

describe("community registry — enabled (default build)", () => {
  it("shows the community catalogue on the Plugins tab", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Settings />, root);
    openSettings("plugins");
    await tick();
    expect(sectionHeadings(root)).toContain("Community catalogue");
    expect(document.body.textContent).toContain("Install a local package");
    dispose();
  });

  it("shows theme packages in the Themes category", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Settings />, root);
    openSettings("themes");
    await tick();
    expect(sectionHeadings(root)).toContain("Theme packages");
    dispose();
  });
});
