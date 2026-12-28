import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

// K21 round 2 (H2): the sidebar's element exists only while the sidebar is open, so the hold of the reader's place is
// installed each time it mounts, not once when the component first renders (closed at startup).
const holds = vi.hoisted(() => ({ installed: [] as HTMLElement[], released: 0 }));
vi.mock("../navigation/readingPlace", async (original) => ({
  ...(await original<typeof import("../navigation/readingPlace")>()),
  holdReadingPlace: (scroller: HTMLElement) => { holds.installed.push(scroller); return () => { holds.released++; }; },
}));
import { applySidebarSession } from "../ui";
import { RightSidebar } from "../shell/RightSidebar";

const settle = async () => { for (let i = 0; i < 6; i++) await Promise.resolve(); };

afterEach(() => { applySidebarSession({ rightSidebar: false, rightSidebarItems: [] }); document.body.innerHTML = ""; });

it("holds the reader's place in the sidebar each time it opens, also when it was closed at startup", async () => {
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <RightSidebar />, host);
  await settle();
  expect(holds.installed).toHaveLength(0);
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [] });
  await settle();
  expect(holds.installed).toHaveLength(1);
  expect(holds.installed[0]!.classList.contains("right-sidebar")).toBe(true);
  applySidebarSession({ rightSidebar: false, rightSidebarItems: [] });
  await settle();
  expect(holds.released).toBe(1);
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [] });
  await settle();
  expect(holds.installed).toHaveLength(2);
  expect(holds.installed[1]).not.toBe(holds.installed[0]);
  expect(holds.installed[1]!.isConnected).toBe(true);
  dispose();
  expect(holds.released).toBe(2);
});
