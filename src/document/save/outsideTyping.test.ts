// GH #964: what another program wrote under the page while its user typed. The
// host has both; the window shows them with the caret where it was in the
// user's own text, and never takes a word from under a composition.
import { createEffect, createRoot } from "solid-js";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { backend } from "../../interface/backend";
import { startEditing } from "../editorController";
import { flushPage, loadFeed, resetStore, setRaw } from "../index";
import { pageToDto } from "../convert";
import { doc, loadedPage } from "../model";
import { answerOpensFromDocument } from "../host/documentHost.test.support";
import { bindTestHost, mailPage } from "../host/wiring.test.support";

const KEY = "pages/Note.md";
beforeEach(() => resetStore());
afterEach(() => { resetStore(); vi.restoreAllMocks(); });

it("input on a page the command line changed is sent again with the text it was typed on", async () => {
  loadFeed([{ id: KEY, name: "Note", title: "Note", kind: "page", pre_block: null, rev: "disk-0",
    blocks: [{ id: "body", raw: "original", collapsed: false, children: [] },
      { id: "other", raw: "other", collapsed: false, children: [] }] }]);
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
  vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
  startEditing("body");
  setRaw("body", "original, typed on");
  const flushed = flushPage("Note");
  await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(1));
  const now = { ...pageToDto("Note")!, rev: "disk-1" };
  now.blocks = [{ ...now.blocks[0], raw: "original" }, { ...now.blocks[1], raw: "other, by the command line" }];
  host.deliver({ key: KEY, answer: { id: submit.mock.calls[0][1], version: 8, took: false,
    outcome: { kind: "refused", reason: "behind" } }, page: mailPage(8, now) });
  await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(2));
  const [, id, , sent, , , , from] = submit.mock.calls[1];
  expect(sent.blocks.map(({ raw }) => raw)).toEqual(["original, typed on", "other"]);
  expect(from!.blocks.map(({ raw }) => raw)).toEqual(["original", "other"]);
  const both = { ...now, rev: "disk-2", blocks: [{ ...now.blocks[0], raw: "original, typed on" }, now.blocks[1]] };
  host.deliver({ key: KEY, answer: { id, version: 9, took: true, outcome: { kind: "applied" } }, page: mailPage(9, both) });
  await flushed;
  expect(pageToDto("Note")!.blocks.map(({ raw }) => raw)).toEqual(["original, typed on", "other, by the command line"]);
});

it("one outside write on a page of 2,500 blocks being typed in touches the block it changed, and no other", async () => {
  const page = (rev: string, typed: string, changed: string) => ({ id: KEY, name: "Note", title: "Note", kind: "page" as const, pre_block: null, rev,
    blocks: Array.from({ length: 2500 }, (_, i) => ({ id: `b${i}`, raw: i === 1200 ? changed : i ? `block ${i}` : typed, collapsed: false, children: [] })) });
  loadFeed([page("disk-0", "block 0", "block 1200")]);
  const host = await bindTestHost();
  answerOpensFromDocument(host);
  const submit = vi.spyOn(backend(), "pageSubmit").mockResolvedValue(null);
  vi.spyOn(backend(), "pageWait").mockResolvedValue(false);
  startEditing("b0");
  setRaw("b0", "block 0, typed on");
  void flushPage("Note");
  await vi.waitFor(() => expect(submit).toHaveBeenCalledTimes(1));
  host.deliver({ key: KEY, answer: { id: submit.mock.calls[0][1], version: 8, took: true, outcome: { kind: "applied" } },
    page: mailPage(8, null, { risk: true, disk: { kind: "file", rev: "disk-0" }, text: { kind: "unchanged" } }) });
  const ran: string[] = [];
  const dispose = createRoot((dispose) => {
    createEffect(() => { void [...loadedPage("Note")!.roots]; ran.push("the page"); });
    for (const { id } of page("", "", "").blocks) createEffect(() => {
      const { raw, collapsed, parent, children } = doc.byId[id];
      void [raw, collapsed, parent, children.length];
      ran.push(id);
    });
    return dispose;
  });
  expect(ran).toHaveLength(2501);
  ran.length = 0;
  host.deliver({ key: KEY, answer: null, page: mailPage(9, page("disk-1", "block 0, typed on", "changed by a program")) });
  await vi.waitFor(() => expect(doc.byId.b1200.raw).toBe("changed by a program"));
  dispose();
  expect(ran).toEqual(["b1200"]);
});
