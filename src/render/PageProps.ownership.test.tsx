import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { deletePage, readPageProperty, resetStore } from "../document";
import { loadSingle } from "../document/workingSet";
import { bindTestHost } from "../document/host/wiring.test.support";
import { backend } from "../interface/backend";
import { setDoc } from "../document/model";
import { closePageProps, openPageProps } from "../ui";
import { PageProps } from "./PageProps";

function load() {
  setDoc({
    loaded: true, feed: ["P"], byId: {},
    pages: [{ name: "P", kind: "page", title: "P", preBlock: null, roots: [], format: "md", readOnly: false, guide: false }],
  });
}

afterEach(() => {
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
