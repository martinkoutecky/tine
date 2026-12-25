import { pageNow } from "../tests/shownNow.test.support";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { blockProperty, deletePage, readPageProperty, resetStore, setBlockProperty, setPageProperty } from "../document";
import { loadSingle, reloadPage } from "../document/workingSet";
import { bindTestHost } from "../document/host/wiring.test.support";
import { clearSeededFacets } from "../text/facets";
import { backend } from "../interface/backend";
import { setDoc } from "../document/model";
import { tryFreezeGraphRewrite } from "../document/graphRewriteState";
import { closePageProps, openBlockProps, openPageProps } from "../ui";
import { dismissTopTransient } from "../actions/transientLayers";
import { PageProps } from "./PageProps";

function load() {
  setDoc({
    loaded: true, feed: ["P"], byId: {},
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: [], format: "md", readOnly: false, guide: false, ...pageNow() }],
  });
}

let thaw = () => {};
const freeze = () => thaw = tryFreezeGraphRewrite()!;

afterEach(() => {
  thaw();
  closePageProps();
  resetStore();
  document.body.innerHTML = "";
});

it("does not write a page property from an old graph panel into a colliding page", () => {
  load();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <PageProps />, host);
  openPageProps("P", 100, 100);
  const alias = document.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]')!;
  alias.value = "Old alias";
  alias.dispatchEvent(new Event("input", { bubbles: true }));
  resetStore();
  load();
  alias.dispatchEvent(new Event("blur"));
  expect(readPageProperty("P", "alias")).toBeNull();
  dispose();
});

describe.each(["page", "block"] as const)("a %s's value typed during a graph-wide rename or restore", (kind) => {
  function open() {
    loadSingle({ id: "pages/P.md", rev: "r1", name: "P", title: "P", kind: "page", format: "md", pre_block: "owner:: ann\nstage:: one",
      blocks: [{ id: "a", raw: "task\nowner:: ann\nstage:: one", collapsed: false, children: [] }] } as never);
    clearSeededFacets(); // the fixture carries no parsed properties; read them from the text
    const host = document.createElement("div");
    document.body.appendChild(host);
    const dispose = render(() => <PageProps />, host);
    if (kind === "page") openPageProps("P", 100, 100);
    else openBlockProps("a", 100, 100);
    const field = (label: string) => [...document.querySelectorAll(".pp-field")].find((el) => el.querySelector(".pp-label")?.textContent === label)!;
    return {
      dispose, input: (label: string) => field(label).querySelector<HTMLInputElement>("input")!, field,
      add: (part: "key" | "value") => document.querySelector<HTMLInputElement>(`.pp-add-${part}`)!,
      click: (selector: string) => document.querySelector<HTMLElement>(selector)!.click(),
      shown: () => document.querySelector(".page-props-panel") !== null,
      read: (key: string) => kind === "page" ? readPageProperty("P", key) : blockProperty("a", key),
      set: (key: string, value: string | null) => kind === "page" ? setPageProperty("P", key, value) : setBlockProperty("a", key, value),
    };
  }
  const type = (el: HTMLInputElement, value: string) => { el.value = value; el.dispatchEvent(new Event("input", { bubbles: true })); };
  const press = (el: HTMLInputElement, key: string) => el.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  const blur = (el: HTMLInputElement) => el.dispatchEvent(new Event("blur"));

  it("stays a draft: a blur, Enter, Done and a click outside keep it, and each writes it afterwards", () => {
    for (const leave of ["blur", "Enter", ".pp-done", ".pp-overlay"]) {
      const panel = open();
      const go = () => leave === "blur" ? blur(panel.input("owner")) : leave === "Enter" ? press(panel.input("owner"), leave) : panel.click(leave);
      freeze();
      type(panel.input("owner"), "bob");
      go();
      expect(panel.shown(), leave).toBe(true);
      expect(panel.input("owner").value).toBe("bob");
      expect(panel.read("owner")).toBe("ann");
      thaw();
      go();
      expect(panel.read("owner"), leave).toBe("bob");
      expect(panel.shown(), leave).toBe(leave === "blur");
      panel.dispose();
      closePageProps();
      resetStore();
    }
  });

  it("Enter in one field also writes another field's refused value before it closes the panel", () => {
    const panel = open();
    freeze();
    type(panel.input("owner"), "bob");
    blur(panel.input("owner"));
    press(panel.input("stage"), "Enter");
    expect(panel.shown()).toBe(true);
    thaw();
    press(panel.input("stage"), "Enter");
    expect(panel.read("owner")).toBe("bob");
    expect(panel.shown()).toBe(false);
    panel.dispose();
  });

  it("a refused Add keeps its key and value, and Add or Done writes them afterwards", () => {
    for (const leave of [".pp-add-commit", ".pp-done"]) {
      const panel = open();
      freeze();
      type(panel.add("key"), "reviewer");
      type(panel.add("value"), "eva");
      panel.click(".pp-add-commit");
      expect([panel.add("key").value, panel.add("value").value]).toEqual(["reviewer", "eva"]);
      panel.click(".pp-done");
      expect(panel.shown()).toBe(true);
      thaw();
      panel.click(leave);
      expect(panel.read("reviewer"), leave).toBe("eva");
      if (leave === ".pp-add-commit") expect([panel.add("key").value, panel.add("value").value]).toEqual(["", ""]);
      expect(panel.shown()).toBe(leave === ".pp-add-commit");
      panel.dispose();
      closePageProps();
      resetStore();
    }
  });

  /** A panel left with a refused `owner:: bob`, or a refused Add of `reviewer:: eva`, once writes are possible again. */
  function refused(what: "owner" | "add") {
    const panel = open();
    freeze();
    if (what === "owner") {
      type(panel.input("owner"), "bob");
      blur(panel.input("owner"));
    } else {
      type(panel.add("key"), "reviewer");
      type(panel.add("value"), "eva");
      panel.click(".pp-add-commit");
    }
    thaw();
    return panel;
  }
  const remove = (panel: ReturnType<typeof open>, label: string) => panel.field(label).querySelector<HTMLButtonElement>(".pp-remove")!.click();

  it.each(["add", "remove", "clear"])("stays in the panel when another property's %s changes the rows", (change) => {
    const panel = refused("owner");
    if (change === "add") {
      type(panel.add("key"), "reviewer");
      type(panel.add("value"), "eva");
      panel.click(".pp-add-commit");
      expect(panel.read("reviewer")).toBe("eva");
    } else if (change === "remove") remove(panel, "stage");
    else {
      type(panel.input("stage"), "");
      blur(panel.input("stage"));
    }
    if (change !== "add") expect(panel.read("stage")).toBeNull();
    expect(panel.input("owner").value).toBe("bob");
    panel.click(".pp-done");
    expect(panel.read("owner")).toBe("bob");
    expect(panel.shown()).toBe(false);
    panel.dispose();
  });

  it("keeps its row when the property is deleted elsewhere, and Done writes it", () => {
    const panel = refused("owner");
    panel.set("owner", null);
    expect(panel.input("owner").value).toBe("bob");
    type(panel.add("key"), "owner");
    expect(panel.field("Add a property").querySelector(".pp-error")).not.toBeNull();
    panel.click(".pp-done");
    expect(panel.read("owner")).toBe("bob");
    panel.dispose();
  });

  it("goes when its property is removed, or its saved value is typed back", () => {
    for (const drop of ["remove", "type"]) {
      const panel = refused("owner");
      if (drop === "remove") remove(panel, "owner");
      else type(panel.input("owner"), "ann");
      const undone = panel.read("owner");
      panel.click(".pp-done");
      expect(panel.shown(), drop).toBe(false);
      expect(panel.read("owner"), drop).toBe(undone);
      expect(undone, drop).toBe(drop === "remove" ? null : "ann");
      panel.dispose();
      resetStore();
    }
  });

  it.each(["owner", "id", "a b", ""])("a refused Add changed to the key '%s' keeps the panel open and its value", (key) => {
    const panel = refused("add");
    type(panel.add("key"), key);
    for (const go of [() => panel.click(".pp-done"), () => press(panel.add("key"), "Enter"), () => panel.click(".pp-overlay"), () => press(panel.input("stage"), "Enter")]) {
      go();
      expect(panel.shown()).toBe(true);
      expect(panel.add("value").value).toBe("eva");
    }
    expect(panel.field("Add a property").querySelector(".pp-error")).not.toBeNull();
    type(panel.add("key"), "checker");
    panel.click(".pp-done");
    expect(panel.read("checker")).toBe("eva");
    expect(panel.shown()).toBe(false);
    panel.dispose();
  });

  it("an Add emptied after its refusal, or never submitted, is not a draft", () => {
    for (const submitted of [true, false]) {
      const panel = submitted ? refused("add") : open();
      type(panel.add("key"), submitted ? "" : "reviewer");
      type(panel.add("value"), submitted ? "" : "eva");
      panel.click(".pp-done");
      expect(panel.shown()).toBe(false);
      expect(panel.read("reviewer")).toBeNull();
      panel.dispose();
      resetStore();
    }
  });

  it("Back stays while a value is refused, and afterwards writes it and closes", () => {
    for (const what of ["owner", "add"] as const) {
      const panel = refused(what);
      const saved = () => panel.read(what === "owner" ? "owner" : "reviewer");
      const before = saved();
      freeze();
      expect(dismissTopTransient("back")).toBe(true);
      expect(panel.shown(), what).toBe(true);
      expect(saved()).toBe(before);
      thaw();
      dismissTopTransient("back");
      expect(saved(), what).toBe(what === "owner" ? "bob" : "eva");
      expect(panel.shown(), what).toBe(false);
      panel.dispose();
      resetStore();
    }
  });

  it("leaving writes every draft, one whose key is a name objects already have too", () => {
    const panel = open();
    panel.set("constructor", "x");
    freeze();
    type(panel.input("constructor"), "y");
    type(panel.input("owner"), "bob");
    thaw();
    panel.click(".pp-done");
    expect([panel.read("constructor"), panel.read("owner")]).toEqual(["y", "bob"]);
    expect(panel.shown()).toBe(false);
    panel.dispose();
  });

  it("an untouched field follows its saved value and never writes it", () => {
    const panel = refused("owner");
    panel.set("stage", "two");
    panel.set("owner", "cid");
    expect([panel.input("stage").value, panel.input("owner").value]).toEqual(["two", "bob"]);
    blur(panel.input("stage"));
    panel.click(".pp-done");
    expect([panel.read("stage"), panel.read("owner")]).toEqual(["two", "bob"]);
    panel.dispose();
  });

  it("an untouched field never overwrites a value reloaded underneath", () => {
    const panel = open();
    reloadPage({ id: "pages/P.md", rev: "r2", name: "P", title: "P", kind: "page", format: "md", pre_block: "owner:: ann\nstage:: two",
      blocks: [{ id: "a", raw: "task\nowner:: ann\nstage:: two", properties: [["owner", "ann"], ["stage", "two"]], collapsed: false, children: [] }] } as never);
    blur(panel.input("stage"));
    panel.click(".pp-done");
    expect(panel.read("stage")).toBe("two");
    expect(panel.shown()).toBe(false);
    panel.dispose();
  });

  it("Escape drops the value even if the closing field still loses its focus", () => {
    const panel = refused("owner");
    const field = panel.input("owner");
    press(field, "Escape");
    blur(field);
    expect(panel.shown()).toBe(false);
    expect(panel.read("owner")).toBe("ann");
    panel.dispose();
  });

  it("Escape drops the value, and a refused Remove leaves the row", () => {
    const panel = open();
    freeze();
    panel.field("stage").querySelector<HTMLButtonElement>(".pp-remove")!.click();
    expect(panel.input("stage").value).toBe("one");
    type(panel.input("owner"), "bob");
    press(panel.input("owner"), "Escape");
    expect(panel.shown()).toBe(false);
    thaw();
    expect([panel.read("owner"), panel.read("stage")]).toEqual(["ann", "one"]);
    panel.dispose();
  });
});

it("a checkbox refused during a graph-wide rename or restore shows what is saved", () => {
  load();
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <PageProps />, host);
  openPageProps("P", 100, 100);
  freeze();
  const box = document.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
  box.click();
  expect(box.checked).toBe(false);
  thaw();
  box.click();
  expect(box.checked).toBe(true);
  dispose();
});

it("keeps a typed value while the page is held, and writes it once the page is free again", async () => {
  loadSingle({ id: "pages/P.md", rev: "r1", name: "P", title: "P", kind: "page", format: "md", pre_block: null, blocks: [{ id: "a", raw: "one", collapsed: false, children: [] }] } as never);
  await bindTestHost();
  let answer!: (op: never) => void;
  const remove = vi.spyOn(backend(), "pageDelete").mockImplementation(() => new Promise((done) => { answer = done as never; }));
  const host = document.createElement("div");
  document.body.appendChild(host);
  const dispose = render(() => <PageProps />, host);
  openPageProps("P", 100, 100);
  const alias = () => document.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]');
  const field = alias()!;
  field.value = "Typed alias";
  field.dispatchEvent(new Event("input", { bubbles: true }));
  const deleting = deletePage("P", "page", "pages/P.md");
  await vi.waitFor(() => expect(remove).toHaveBeenCalledOnce());
  expect(alias()?.value).toBe("Typed alias");
  expect(alias()!.matches(":disabled")).toBe(true);
  alias()!.dispatchEvent(new Event("blur"));
  answer("refused" as never);
  await deleting;
  await vi.waitFor(() => expect(alias()!.matches(":disabled")).toBe(false));
  expect(alias()!.value).toBe("Typed alias");
  alias()!.dispatchEvent(new Event("blur"));
  expect(readPageProperty("P", "alias")).toBe("Typed alias");
  dispose();
  vi.restoreAllMocks();
});
