import { blockNow } from "../tests/shownNow.test.support";
import { afterEach, expect, it, vi } from "vitest";
import { createComputed, createRoot, createSignal, getOwner, type Owner } from "solid-js";
import { resetStore } from "../document";
import { editPages, setDoc, writeRaw, type Node } from "../document/model";
import { createOutlineWindowGeometry, createOutlineWindowModel } from "../render/outlineWindowModel";
import * as documentDoor from "../document";

const row = (id: string, children: string[] = []): Node => ({
  id, raw: id, children, collapsed: false, parent: null, page: "Window", ...blockNow(),
});
afterEach(resetStore);

it.each([8, 32])("GH #886: one raw edit reads only its owning geometry, K=%i", K => {
  setDoc("byId", Object.fromEntries(Array.from({ length: K }, (_, i) => [`window${i}`, row(`window${i}`)])));
  createRoot(dispose => {
    const geometries = Array.from({ length: K }, (_, i) => createOutlineWindowGeometry(
      createOutlineWindowModel(() => [`window${i}`], () => (_id, _page, stored) => stored),
      () => 900, () => "16px sans-serif",
    ));
    const probe = vi.spyOn(documentDoor, "node");
    try {
      setDoc("byId", "window0", "raw", "one\ntwo");
      expect(probe).toHaveBeenCalledTimes(1);
      expect(geometries[0]().estimate()).toBe(54);
      expect(geometries.slice(1).map(geometry => geometry().estimate())).toEqual(Array(K - 1).fill(28));
      dispose(); probe.mockClear();
      setDoc("byId", "window0", "raw", "after disposal");
      expect(probe).not.toHaveBeenCalled();
    } finally { probe.mockRestore(); dispose(); }
  });
});

it("keeps reveal membership stable on text edits while updating multiline spacer geometry", () => {
  setDoc("byId", { root: row("root", ["child"]), child: row("child") });
  createRoot(dispose => {
    const model = createOutlineWindowModel(() => ["root"], () => (_id, _page, stored) => stored);
    const geometry = createOutlineWindowGeometry(model, () => 900, () => "16px sans-serif");
    let registrations = 0;
    createComputed(() => { model(); registrations++; });
    const before = model(), version = geometry().version();
    expect(geometry().estimate()).toBe(56);
    setDoc("byId", "child", "raw", "one\ntwo\nthree");
    expect(model()).toBe(before);
    expect(registrations).toBe(1);
    expect(geometry().estimate()).toBe(108);
    expect(geometry().version()).toBeGreaterThan(version);
    setDoc("byId", "root", "collapsed", true);
    expect(model().all).toEqual(["root", "child"]);
    expect(geometry().estimate()).toBe(28);
    setDoc("byId", "child", "raw", "one\ntwo\nthree\nfour");
    expect(geometry().estimate()).toBe(28);
    setDoc("byId", "root", "collapsed", false);
    expect(geometry().estimate()).toBe(134);
    dispose();
  });
});

it("rebuilds geometry and reveal membership for structure and occurrence folds, disposing old observers", () => {
  setDoc("byId", { root: row("root", ["child"]), child: row("child"), added: row("added") });
  createRoot(dispose => {
    const [folded, setFolded] = createSignal(false);
    const model = createOutlineWindowModel(() => ["root"], () => () => folded());
    const geometry = createOutlineWindowGeometry(model, () => 900, () => "16px sans-serif");
    const old = geometry();
    setDoc("byId", "root", "children", ["added"]);
    expect(model().members.has("child")).toBe(false);
    expect(model().members.has("added")).toBe(true);
    setDoc("byId", "child", "raw", "removed\nrow");
    expect(old.estimate()).toBe(56);
    expect(geometry().estimate()).toBe(56);
    setDoc("byId", "added", "raw", "new\nrow");
    expect(geometry().estimate()).toBe(82);
    setFolded(true);
    expect(geometry().estimate()).toBe(28);
    setFolded(false);
    expect(geometry().estimate()).toBe(82);
    dispose();
  });
});

it("reuses content versions on remount and detects edits made with no window mounted", () => {
  setDoc("byId", { root: row("root") });
  const readVersion = () => createRoot(dispose => {
    const model = createOutlineWindowModel(() => ["root"], () => (_id, _page, stored) => stored);
    const geometry = createOutlineWindowGeometry(model, () => 900, () => "16px sans-serif");
    const version = geometry().version();
    dispose();
    return version;
  });
  const initial = readVersion();
  expect(readVersion()).toBe(initial);
  setDoc("byId", "root", "raw", "edited while unmounted");
  expect(readVersion()).toBeGreaterThan(initial);
});

it("BIGLOAD-090b: opening a 2,000-row window creates O(1) reactive computations, not one per row", () => {
  const ids = Array.from({ length: 2000 }, (_, i) => `b${i}`);
  setDoc("byId", Object.fromEntries(ids.map(id => [id, row(id)])));
  const computations = (owner: Owner): number =>
    (owner.owned ?? []).reduce((total, child) => total + 1 + computations(child), 0);
  createRoot(dispose => {
    const model = createOutlineWindowModel(() => ids, () => (_id, _page, stored) => stored);
    const geometry = createOutlineWindowGeometry(model, () => 900, () => "16px sans-serif");
    expect(geometry().estimate()).toBe(2000 * 28);
    expect(computations(getOwner()!)).toBeLessThan(10);
    dispose();
  });
});

it("BIGLOAD-090b: a producer raw write reaches the window through the raw funnel", () => {
  setDoc("byId", { root: row("root", ["child"]), child: row("child") });
  createRoot(dispose => {
    const model = createOutlineWindowModel(() => ["root"], () => (_id, _page, stored) => stored);
    const geometry = createOutlineWindowGeometry(model, () => 900, () => "16px sans-serif");
    const before = model(), version = geometry().version();
    editPages(["Window"], state => writeRaw(state, "child", "one\ntwo\nthree"));
    expect(model()).toBe(before);
    expect(geometry().estimate()).toBe(108);
    expect(geometry().version()).toBeGreaterThan(version);
    dispose();
  });
});

it("bigLoad: an unmeasured list makes no geometry pass; its first pass uses the measured width and font", () => {
  const ids = Array.from({ length: 50 }, (_, i) => `u${i}`);
  setDoc("byId", Object.fromEntries(ids.map(id => [id, row(id)])));
  createRoot(dispose => {
    const [width, setWidth] = createSignal<number>();
    const [font, setFont] = createSignal<string>();
    const model = createOutlineWindowModel(() => ids, () => (_id, _page, stored) => stored);
    model();
    const probe = vi.spyOn(documentDoor, "node");
    try {
      const geometry = createOutlineWindowGeometry(model, width, font);
      expect(geometry().estimate()).toBe(0);
      expect(probe).not.toHaveBeenCalled();
      setWidth(900); setFont("16px sans-serif");
      expect(geometry().estimate()).toBe(50 * 28);
      expect(probe).toHaveBeenCalledTimes(50);
    } finally { probe.mockRestore(); dispose(); }
  });
});
