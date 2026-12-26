import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../../interface/backend";
import { startEditing } from "../editorController";
import { flushPage, loadFeed, resetStore, setRaw } from "../index";
import { forgetPage } from "../workingSet";
import { baseRevFor } from "../host/wiring";
import { answerOpensFromDocument } from "../host/documentHost.test.support";
import { bindTestHost } from "../host/wiring.test.support";

const KEY = "pages/Note.md";

beforeEach(() => resetStore());
afterEach(() => { resetStore(); vi.restoreAllMocks(); });

async function submitted() {
  loadFeed([{ id: KEY, name: "Note", title: "Note", kind: "page", pre_block: null, rev: "disk-0",
    blocks: [{ id: "body", raw: "original", collapsed: false, children: [] }] }]);
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
  startEditing("body");
  setRaw("body", "typed text");
  const flushed = flushPage("Note");
  await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(1));
  return { host, flushed, submit, id: submit.mock.calls[0][1] };
}

it("a proved publication advances the page's file revision", async () => {
  vi.spyOn(backend(), "pageWait").mockResolvedValue([{ key: KEY, path: KEY, version: 4, rev: "disk-1" }]);
  const { host, flushed, id } = await submitted();
  host.deliver({ key: KEY, answer: { id, version: 4, took: true, outcome: { kind: "applied" } },
    page: { version: 4, conflict: false, risk: false, disk: { kind: "file", rev: "disk-0" },
      text: { kind: "unchanged", rev: "disk-1" } } });
  expect(await flushed).toBe(true);
  expect(baseRevFor("Note")).toBe("disk-1");
});

it("a late publication cannot change the revision of a replacement page instance", async () => {
  let finish!: (published: boolean) => void;
  const wait = vi.spyOn(backend(), "pageWait").mockReturnValue(new Promise(resolve => {
    finish = published => resolve(published ? [{ key: KEY, path: KEY, version: 4, rev: "disk-1" }] : false);
  }));
  const { host, flushed, id } = await submitted();
  host.deliver({ key: KEY, answer: { id, version: 4, took: true, outcome: { kind: "applied" } },
    page: { version: 4, conflict: false, risk: false, disk: { kind: "file", rev: "disk-0" },
      text: { kind: "unchanged", rev: "disk-1" } } });
  await vi.waitFor(() => expect(wait).toHaveBeenCalled());
  forgetPage("Note");
  loadFeed([{ id: KEY, name: "Note", title: "Note", kind: "page", pre_block: null, rev: "replacement",
    blocks: [{ id: "other", raw: "reloaded text", collapsed: false, children: [] }] }]);
  finish(true);
  await flushed;
  expect(baseRevFor("Note")).toBe("replacement");
});
