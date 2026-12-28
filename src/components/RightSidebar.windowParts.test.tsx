import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";

afterEach(() => { document.body.innerHTML = ""; localStorage.clear(); vi.resetModules(); });

it("the sidebar's resize line follows a finger and a pen, and the width is saved (GH #1092)", async () => {
  const { applySidebarSession } = await import("../ui");
  const { RightSidebar } = await import("../shell/RightSidebar");
  const { rightSidebarWidth } = await import("../sidebarSizing");
  applySidebarSession({ rightSidebar: true, rightSidebarItems: [] });
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <RightSidebar />, host);
  const line = host.querySelector<HTMLElement>(".rs-resizer")!;
  const send = (type: string, pointerType: string, clientX: number) => line.dispatchEvent(
    Object.assign(new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, clientX }), { pointerId: 7, pointerType }),
  );
  for (const [pointer, x] of [["touch", window.innerWidth - 400], ["pen", window.innerWidth - 300]] as const) {
    send("pointerdown", pointer, window.innerWidth - rightSidebarWidth());
    send("pointermove", pointer, x);
    send("pointerup", pointer, x);
    expect(rightSidebarWidth(), pointer).toBe(window.innerWidth - x);
    expect(localStorage.getItem("logseq-claude.rightSidebarWidth"), pointer).toBe(String(window.innerWidth - x));
  }
  // Released: a later move does nothing.
  send("pointermove", "touch", 0);
  expect(rightSidebarWidth()).toBe(300);
  dispose();
});

it("a sidebar closed with items in it starts closed, and an open one open, before any session is read (GH #1123)", async () => {
  localStorage.setItem("logseq-claude.rightSidebarItems", JSON.stringify([{ kind: "page", name: "A", pageKind: "page" }]));
  // The render setup's per-test preload may already have loaded ui, which reads storage once when it loads.
  vi.resetModules();
  const closed = await import("../ui");
  expect(closed.rightSidebar()).toHaveLength(1);
  expect(closed.rightSidebarOpen()).toBe(false);
  vi.resetModules();
  localStorage.setItem("logseq-claude.rightSidebarOpen", "1");
  expect((await import("../ui")).rightSidebarOpen()).toBe(true);
});

it("what a restored session shows is what the next start shows first (GH #1123)", async () => {
  const first = await import("../ui");
  first.applySidebarSession({ rightSidebar: true, rightSidebarItems: [] });
  vi.resetModules();
  const second = await import("../ui");
  expect(second.rightSidebarOpen()).toBe(true);
  second.applySidebarSession({ rightSidebar: false });
  vi.resetModules();
  expect((await import("../ui")).rightSidebarOpen()).toBe(false);
});
