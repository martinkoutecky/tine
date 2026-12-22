import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { blockProperty, deletePage, readPageProperty, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { bindTestHost } from "../document/host/wiring.test.support";
import { clearSeededFacets } from "../text/facets";
import { backend } from "../interface/backend";
import { setDoc } from "../document/model";
import { tryFreezeGraphRewrite } from "../document/graphRewriteState";
import { closePageProps, openBlockProps, openPageProps } from "../ui";
import { PageProps } from "./PageProps";

function load() {
  setDoc({
    loaded: true, feed: ["P"], byId: {},
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: [], format: "md", readOnly: false, guide: false }],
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
  const alias = host.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]')!;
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
    const field = (label: string) => [...host.querySelectorAll(".pp-field")].find((el) => el.querySelector(".pp-label")?.textContent === label)!;
    return {
      dispose, input: (label: string) => field(label).querySelector<HTMLInputElement>("input")!, field,
      add: (part: "key" | "value") => host.querySelector<HTMLInputElement>(`.pp-add-${part}`)!,
      click: (selector: string) => host.querySelector<HTMLElement>(selector)!.click(),
      shown: () => host.querySelector(".page-props-panel") !== null,
      read: (key: string) => kind === "page" ? readPageProperty("P", key) : blockProperty("a", key),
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
  const box = host.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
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
  const alias = () => host.querySelector<HTMLInputElement>('.pp-input[placeholder="comma, separated"]');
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
