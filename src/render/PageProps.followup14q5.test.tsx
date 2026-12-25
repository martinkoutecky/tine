// og 14 Q5 follow-up: the properties panel's write binding.
// - Reader B blocker B2: after a graph switch / store reset the panel refuses
//   visibly and closes; it never drops a typed edit silently. An unknown block
//   id never shows a writable panel.
// - G3 required neighbor: a write is bound to the subject instance captured at
//   open, so a same-graph external reload (page-name or block-id reuse) refuses
//   instead of overwriting the intervening change.
// - G3 blocker: the add-row explains why a key is refused.
import { afterEach, beforeAll, describe, expect, it } from "vitest";
import { type JSX } from "solid-js";
import { render } from "solid-js/web";
import { PageProps } from "./PageProps";
import { closePageProps, openBlockProps, openPageProps, pagePropsPanel } from "../ui";
import { clearTransientLayersForTest } from "../actions/transientLayers";
import { blockProperty, loadedPage, readPageProperty, resetStore } from "../document";
import { loadSingle, reloadPage } from "../document/workingSet";
import { initParser } from "../text/parse";
import { clearSeededFacets } from "../text/facets";
import { invalidateBinding } from "../binding";
import { setToasts, toasts } from "../toasts";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

function mount(node: () => JSX.Element) {
  const host = document.createElement("div");
  document.body.append(host);
  return { host, dispose: render(node, host) };
}

const dto = (preBlock: string | null, raw: string) => ({
  name: "Notes", kind: "page" as const, title: "Notes", pre_block: preBlock,
  blocks: [{ id: "body-1", raw, collapsed: false, children: [] }],
});

function load(preBlock: string | null, raw = "body") {
  loadSingle(dto(preBlock, raw));
  clearSeededFacets();
}

function field(host: HTMLElement, label: string): HTMLInputElement {
  return Array.from(document.querySelectorAll<HTMLElement>(".pp-field"))
    .find((f) => f.querySelector(".pp-label")?.textContent === label)!
    .querySelector<HTMLInputElement>("input.pp-input")!;
}

function typeAndBlur(input: HTMLInputElement, value: string) {
  input.focus();
  input.value = value;
  input.dispatchEvent(new InputEvent("input", { bubbles: true, cancelable: true }));
  input.dispatchEvent(new FocusEvent("blur", { bubbles: true }));
}

const errorToasts = () => toasts().filter((t) => t.kind === "error").map((t) => t.message);

beforeAll(async () => {
  await initParser();
});

afterEach(() => {
  closePageProps();
  clearTransientLayersForTest();
  resetStore();
  setToasts([]);
  document.body.innerHTML = "";
});

describe("properties panel binding (og 14 Q5 follow-up)", () => {
  it("after a store reset, a typed edit is refused visibly and the panel closes", async () => {
    load("status:: draft");
    openPageProps("Notes", 20, 20);
    const { host, dispose } = mount(() => <PageProps />);
    try {
      await tick();
      invalidateBinding();
      typeAndBlur(field(host, "status"), "final");
      await tick();
      expect(readPageProperty("Notes", "status")).toBe("draft");
      expect(errorToasts().length).toBe(1);
      expect(pagePropsPanel()).toBeNull();
    } finally {
      dispose();
    }
  });

  it("an unknown block id opens a panel with nothing writable", async () => {
    load(null, "task");
    openBlockProps("no-such-block", 20, 20);
    const { dispose } = mount(() => <PageProps />);
    try {
      await tick();
      expect(document.querySelector(".page-props-panel")).not.toBeNull();
      expect(document.querySelectorAll("input.pp-input").length).toBe(0);
      expect(document.querySelector("button.pp-add-commit")).toBeNull();
    } finally {
      dispose();
    }
  });

  it("page: an external reload while open refuses the stale write instead of overwriting it", async () => {
    load("status:: draft");
    openPageProps("Notes", 20, 20);
    const { host, dispose } = mount(() => <PageProps />);
    try {
      await tick();
      reloadPage(dto("status:: external", "body"));
      clearSeededFacets();
      typeAndBlur(field(host, "status"), "mine");
      await tick();
      expect(loadedPage("Notes")?.preBlock).toBe("status:: external");
      expect(errorToasts().length).toBe(1);
      expect(pagePropsPanel()).toBeNull();
    } finally {
      dispose();
    }
  });

  it("block: a reload that reuses the block id refuses the stale write", async () => {
    load(null, "task\nowner:: martin");
    openBlockProps("body-1", 20, 20);
    const { host, dispose } = mount(() => <PageProps />);
    try {
      await tick();
      // A real reload DTO carries its block facets (seeded, as the backend ships them).
      const next = dto(null, "other block\nowner:: ann");
      reloadPage({ ...next, blocks: [{ ...next.blocks[0], properties: [["owner", "ann"]] }] });
      typeAndBlur(field(host, "owner"), "martina");
      await tick();
      expect(blockProperty("body-1", "owner")).toBe("ann");
      expect(errorToasts().length).toBe(1);
      expect(pagePropsPanel()).toBeNull();
    } finally {
      dispose();
    }
  });

  it("edits an existing Unicode key and adds another through the page panel", async () => {
    load("klíč:: hodnota");
    openPageProps("Notes", 20, 20);
    const { host, dispose } = mount(() => <PageProps />);
    try {
      await tick();
      const key = document.querySelector<HTMLInputElement>("input.pp-add-key")!;
      key.focus();
      key.value = "nový";
      key.dispatchEvent(new InputEvent("input", { bubbles: true, cancelable: true }));
      await tick();
      expect(document.querySelector<HTMLButtonElement>("button.pp-add-commit")!.disabled).toBe(false);
      expect(field(host, "klíč").disabled).toBe(false);
      const value = document.querySelector<HTMLInputElement>("input.pp-add-value")!;
      value.value = "value";
      value.dispatchEvent(new InputEvent("input", { bubbles: true, cancelable: true }));
      await tick();
      document.querySelector<HTMLButtonElement>("button.pp-add-commit")!.click();
      await tick();
      expect(readPageProperty("Notes", "nový")).toBe("value");
      expect(readPageProperty("Notes", "klíč")).toBe("hodnota");
    } finally {
      dispose();
    }
  });
});
