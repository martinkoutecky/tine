import { testPageTarget } from "../tests/pageTarget.test.support";
import { afterEach, beforeAll, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../backend";
import { resetStore } from "../document";
import { bindTestHost } from "../document/host/wiring.test.support";
import { installDiskHost } from "../diskHost.test.support";
import { setGraphMeta } from "../graphSession";
import { mainPaneRouter, resetTabsToJournals } from "../navigation";
import { renameHelperRequest } from "../renameHelperDialogs";
import { initParser } from "../render/parse";
import { setToasts, toasts } from "../toasts";
import type { DayMoveOffer, GraphMeta, PageDto, PageRead } from "../types";
import { closeContextMenu, openPageContextMenu } from "../ui";
import { ContextMenu } from "./ContextMenu";
import { PageView } from "./Page";

const DAY = "Nov 18th, 2026";
const DAY_PATH = "journals/2026_11_18.md";
const RECEIVER = "Trip";
const RECEIVER_PATH = "pages/Trip.md";
const RECEIVER_KEY = `${RECEIVER_PATH}\x001`;

beforeAll(() => initParser());
afterEach(() => {
  closeContextMenu();
  resetStore();
  setGraphMeta(null);
  resetTabsToJournals();
  setToasts([]);
  vi.restoreAllMocks();
  document.body.innerHTML = "";
});

it.each([
  ["title", false],
  ["menu", false],
  ["title", true],
  ["menu", true],
] as const)("opens the published journal move receiver from %s (navigated away: %s)", async (entry, navigateAway) => {
  setGraphMeta({ root: "/g", pages_dir: "pages", journals_dir: "journals", preferred_format: "md" } as GraphMeta);
  const day: PageRead = {
    name: DAY, title: DAY, kind: "journal", id: DAY_PATH, rev: "day-rev", pre_block: null,
    blocks: [{ id: "day-note", raw: "A note to move", collapsed: false, children: [] }],
  };
  const files = new Map<string, PageDto>([[DAY_PATH, day]]);
  const pathOf = (key: string) => key === RECEIVER_KEY ? RECEIVER_PATH : key;
  const spies = installDiskHost(await bindTestHost(), {
    read: (key) => files.get(pathOf(key)) ?? null,
    write: (key, dto) => {
      const path = pathOf(key);
      const rev = `saved-${path}`;
      files.set(path, { ...dto, rev });
      return rev;
    },
  });
  const open = spies.open.getMockImplementation()!;
  spies.open.mockImplementation((session, id, page) =>
    open(session, id, page.name === RECEIVER ? { ...page, path: RECEIVER_KEY } : page));
  let publish!: () => void;
  let published = false;
  const pending = new Promise<void>((resolve) => {
    publish = () => { published = true; resolve(); };
  });
  const wait = spies.wait.getMockImplementation()!;
  spies.wait.mockImplementation(async (...args) => {
    if (args[1].some(({ key }) => key === RECEIVER_KEY)) await pending;
    const result = await wait(...args);
    return Array.isArray(result) ? result.map((row) => ({ ...row, path: pathOf(row.key) })) : result;
  });
  const byPath = vi.spyOn(backend(), "getPageByPath").mockImplementation(async (path) => {
    const dto = path === RECEIVER_PATH && !published ? null : files.get(path);
    return dto ? { ...dto, id: path } : null;
  });
  const byName = vi.spyOn(backend(), "getPage").mockImplementation(async (name) => {
    if (name === DAY) return day;
    const dto = name === RECEIVER && published ? files.get(RECEIVER_PATH) : null;
    return dto ? { ...dto, id: RECEIVER_PATH } : null;
  });
  vi.spyOn(backend(), "resolvePage").mockResolvedValue({ kind: "absent", id: RECEIVER_PATH });
  const offer: DayMoveOffer = {
    kind: "dayMove", reason: { kind: "day", name: DAY }, message: "",
    day: { name: DAY, path: DAY_PATH, journal: true, aliases: [] }, name: RECEIVER, journal: false,
    path: RECEIVER_PATH, into: null, references: [], referenceCount: 0, release: null, retargeted: null,
  };
  vi.spyOn(backend(), "renameOffer").mockResolvedValue(offer);

  if (entry === "title") mainPaneRouter.openPageTarget(testPageTarget({ name: DAY, pageKind: "journal", path: DAY_PATH }));
  else mainPaneRouter.openPageTarget(testPageTarget({ name: "Start", pageKind: "page" }));
  const startingRoute = mainPaneRouter.route();
  const dispose = render(() => <><PageView /><ContextMenu /></>, document.body);
  try {
    if (entry === "title") {
      await vi.waitFor(() => expect(document.querySelector("h1.page-title")?.textContent).toBe(DAY));
      document.querySelector("h1.page-title")!.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    } else {
      openPageContextMenu(10, 10, DAY, "page", false);
      document.querySelector<HTMLButtonElement>('[data-page-action-id="rename-page"]')!.click();
    }
    const input = document.querySelector<HTMLInputElement>(".page-title-input, .ctx-rename-name")!;
    input.value = RECEIVER;
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    await vi.waitFor(() => expect(renameHelperRequest()?.kind).toBe("dayMove"));
    const request = renameHelperRequest();
    if (request?.kind === "dayMove") request.finish(true);
    await vi.waitFor(() => expect(toasts().some((toast) => toast.message.startsWith("Moved the notes"))).toBe(true));
    expect(spies.move).toHaveBeenCalledOnce();
    expect(mainPaneRouter.route()).toEqual(startingRoute);
    expect(byPath.mock.calls.filter(([path]) => path === RECEIVER_PATH)).toHaveLength(0);
    expect(byName.mock.calls.filter(([name]) => name === RECEIVER)).toHaveLength(1);

    if (navigateAway) mainPaneRouter.openPageTarget(testPageTarget({ name: "Elsewhere", pageKind: "page" }));
    publish();
    if (navigateAway) {
      await vi.waitFor(() => expect(document.querySelector("h1.page-title")?.textContent).toBe("Elsewhere"));
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: "Elsewhere" });
    } else {
      await vi.waitFor(() => expect(document.querySelector("h1.page-title")?.textContent).toBe(RECEIVER));
      expect(mainPaneRouter.route()).toMatchObject({ kind: "page", name: RECEIVER, path: RECEIVER_PATH });
      expect(byPath).toHaveBeenCalledWith(RECEIVER_PATH, expect.any(Function));
      // The receiver's host close can invalidate the first in-flight route read.
      expect(byPath.mock.calls.filter(([path]) => path === RECEIVER_PATH).length).toBeLessThanOrEqual(2);
      expect(byName.mock.calls.filter(([name]) => name === RECEIVER)).toHaveLength(1);
      expect(document.body.textContent).toContain("A note to move");
    }
  } finally {
    publish();
    dispose();
  }
});
