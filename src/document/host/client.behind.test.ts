// Another program, or Tine's own command line, changed the page under what the
// window typed: the window sends its text again with the text it was typed on,
// and the host makes the change in the page as it is now. Nothing typed is
// replaced by the host's answer, and nothing is typed on a text it was not.
import { afterEach, expect, it, vi } from "vitest";
import { applied, mail, mailPage, opened, page, setup, textOf, tick, took, versionOf } from "./fakes.test.support";
import type { MailAnswer } from "../../interface/ipc.gen";

afterEach(() => vi.useRealTimers());

const behind = (id: number, version: number): MailAnswer =>
  ({ id, version, took: false, outcome: { kind: "refused", reason: "behind" } });

async function typed(text: string) {
  vi.useFakeTimers();
  const ctx = await setup();
  await opened(ctx, "P", 3, "a");
  type(ctx, text);
  await tick();
  return ctx;
}
type Ctx = Awaited<ReturnType<typeof setup>>;
function type({ doc, client }: Ctx, text: string): void {
  doc.type("P", text);
  client.noteEdit("P", "save-block");
  client.sendNow("P");
}
const answer = (ctx: Ctx, answer: MailAnswer, version: number, text: string) =>
  ctx.client.receive(mail(ctx.host.session, ctx.host.keyOf("P"),
    mailPage(version, { kind: "page", dto: page("P", text, `r${version}`) }, { disk: { kind: "file", rev: `r${version}` } }), answer));

it("sends its text again, with the text it was typed on, and keeps it on the page", async () => {
  const ctx = await typed("a mine");
  const { host, doc, client } = ctx;
  const first = host.last("submit");
  expect([first.version, first.from]).toEqual([3, null]);
  answer(ctx, behind(first.id, 5), 5, "theirs a");
  await tick();
  const again = host.last("submit");
  expect(host.count("submit")).toBe(2);
  expect([textOf(again.dto), textOf(again.from!), again.version, again.kinds]).toEqual(["a mine", "a", 0, ["save-block"]]);
  expect([doc.text("P"), client.refusal("P"), client.busy("P")]).toEqual(["a mine", null, true]);
  // Both texts, joined by the host, are the page's.
  answer(ctx, took(again.id, 6), 6, "theirs a mine");
  expect([doc.text("P"), versionOf(client, "P"), client.isDirty("P")]).toEqual(["theirs a mine", 6, false]);
  type(ctx, "theirs a mine more");
  await tick();
  expect([host.last("submit").version, host.last("submit").from]).toEqual([6, null]);
  client.retire();
});

it("typing on after its text was joined is typed on what was sent, not on the joined text", async () => {
  const ctx = await typed("a mine");
  const { host, doc, client } = ctx;
  answer(ctx, behind(host.last("submit").id, 5), 5, "theirs a");
  await tick();
  doc.type("P", "a mine more");
  client.noteEdit("P", "save-block");
  answer(ctx, took(host.last("submit").id, 6), 6, "theirs a mine");
  expect([doc.text("P"), versionOf(client, "P")]).toEqual(["a mine more", null]);
  client.sendNow("P");
  await tick();
  const next = host.last("submit");
  expect([textOf(next.dto), textOf(next.from!), next.version]).toEqual(["a mine more", "a mine", 0]);
  client.retire();
});

it("whoever waits for the input waits for the answer that took it", async () => {
  const ctx = await typed("a mine");
  const { host, client } = ctx;
  let idle = false;
  void client.drain(["P"]).then(() => { idle = true; });
  answer(ctx, behind(host.last("submit").id, 5), 5, "theirs a");
  await tick();
  expect(idle).toBe(false);
  answer(ctx, took(host.last("submit").id, 6), 6, "theirs a mine");
  await tick();
  expect(idle).toBe(true);
  client.retire();
});

it("input typed before the page's Open answered another text is sent with the text it was typed on", async () => {
  vi.useFakeTimers();
  const ctx = await setup();
  const { host, doc, client } = ctx;
  doc.load(page("P", "a", "r1"));
  doc.type("P", "a mine");
  client.noteEdit("P", "save-block");
  await tick();
  const open = host.last("open");
  answer(ctx, applied(open.id, 9), 9, "theirs a");
  expect(doc.text("P")).toBe("a mine");
  client.sendNow("P");
  await tick();
  expect([textOf(host.last("submit").dto), textOf(host.last("submit").from!)]).toEqual(["a mine", "a"]);
  client.retire();
});

it("a review answered for a file that changed since decides nothing and puts the page's text back", async () => {
  const ctx = await typed("a mine");
  const { host, doc, client } = ctx;
  client.receive(mail(host.session, host.keyOf("P"), mailPage(4, { kind: "unchanged", rev: "r4" },
    { conflict: true, risk: true, disk: { kind: "file", rev: "d1" } }), took(host.last("submit").id, 4)));
  const ticket = client.reviewTicket("P", "d1")!;
  const decided = client.submitReviewed(ticket, async () => page("P", "resolved"));
  await tick();
  client.receive(mail(host.session, host.keyOf("P"), mailPage(4, { kind: "page", dto: page("P", "a mine", "r4") },
    { conflict: true, risk: true, disk: { kind: "file", rev: "d2" } }), behind(host.last("submit").id, 4)));
  expect(await decided).toBe("review-stale");
  expect([doc.text("P"), client.conflicted("P"), host.count("submit")]).toEqual(["a mine", true, 2]);
  client.retire();
});
