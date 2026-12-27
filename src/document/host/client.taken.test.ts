// Another program wrote an older page back just after a save: the window hears
// which words went, also on a page it was done with, and answers.
import { afterEach, expect, it, vi } from "vitest";
import { mail, mailPage, NOTICE, opened, page, setup, textOf, tick, took, versionOf } from "./fakes.test.support";

afterEach(() => vi.useRealTimers());

async function savedAndLeft() {
  vi.useFakeTimers();
  const ctx = await setup(60_000);
  const release = await opened(ctx, "P", 3, "a");
  ctx.doc.type("P", "a mine");
  ctx.client.noteEdit("P", "save-block");
  ctx.client.sendNow("P");
  await tick();
  release();
  ctx.client.receive(mail(ctx.host.session, ctx.host.keyOf("P"), mailPage(4, { kind: "unchanged", rev: "r4" }), took(ctx.host.last("submit").id, 4)));
  await vi.advanceTimersByTimeAsync(0);
  return ctx;
}
type Ctx = Awaited<ReturnType<typeof savedAndLeft>>;
const says = ({ client, host }: Ctx, taken: string[], version = 5, text = "a") =>
  client.receive({ ...mail(host.session, host.keyOf("P"), mailPage(version, { kind: "page", dto: page("P", text, `r${version}`) })),
    notice: { ...NOTICE, taken } });

it("a saved page stays open a minute, then closes", async () => {
  const { client, host } = await savedAndLeft();
  await vi.advanceTimersByTimeAsync(59_000);
  expect(host.count("close")).toBe(0);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(host.count("close")).toBe(1);
  client.retire();
});

it("another file that wants its name has it at once, but never over text not yet saved", async () => {
  const { client, host, doc } = await savedAndLeft();
  doc.type("P", "a mine too");
  client.noteEdit("P", "save-block");
  client.letGo("P");
  expect(host.count("close")).toBe(0);
  client.sendNow("P");
  await tick();
  client.receive(mail(host.session, host.keyOf("P"), mailPage(5, { kind: "unchanged", rev: "r5" }), took(host.last("submit").id, 5)));
  await vi.advanceTimersByTimeAsync(0);
  expect(host.count("close")).toBe(1);
  client.retire();
});

it("the page shows what the other program wrote and stays until the words are answered for", async () => {
  const ctx = await savedAndLeft();
  const { client, host, doc } = ctx;
  says(ctx, ["mine"]);
  expect([doc.text("P"), client.notice("P")?.taken]).toEqual(["a", ["mine"]]);
  await vi.advanceTimersByTimeAsync(600_000);
  expect(host.count("close")).toBe(0);
  expect(await client.answerTaken("P", false)).toEqual({ took: false, refusal: null });
  expect(host.last("answerTaken").putBack).toBe(false);
  says(ctx, []);
  await tick();
  expect([doc.text("P"), host.count("close"), host.count("submit")]).toEqual(["a", 1, 1]);
  client.retire();
});

it("put back: letters typed while it waited for the save are sent, never counted as sent", async () => {
  const ctx = await savedAndLeft();
  const { client, host, doc } = ctx;
  says(ctx, ["mine"]);
  let saved = () => {};
  host.onWait = () => new Promise((resolve) => { saved = () => resolve([]); });
  const answered = client.answerTaken("P", true);
  await tick();
  doc.type("P", "a more");
  client.noteEdit("P", "save-block");
  saved();
  await tick();
  expect(host.count("answerTaken")).toBe(1);
  client.receive(mail(host.session, host.keyOf("P"),
    mailPage(6, { kind: "page", dto: page("P", "a mine", "r6") }), took(host.last("answerTaken").id, 6)));
  expect((await answered).took).toBe(true);
  expect([doc.text("P"), client.isDirty("P")]).toEqual(["a more", true]);
  await vi.advanceTimersByTimeAsync(5_000);
  const sent = host.last("submit");
  expect([textOf(sent.dto), textOf(sent.from!)]).toEqual(["a more", "a"]);
  client.retire();
});

it("put back: the page is the host's joined text, and what was typed meanwhile stays", async () => {
  for (const typed of [false, true]) {
    const ctx = await savedAndLeft();
    const { client, host, doc } = ctx;
    says(ctx, ["mine"]);
    const answered = client.answerTaken("P", true);
    await tick(30);
    // What the host still holds goes to the file first.
    expect(host.last("wait").needs).toEqual([{ key: host.keyOf("P"), version: 5 }]);
    if (typed) { doc.type("P", "a more"); client.noteEdit("P", "save-block"); }
    client.receive(mail(host.session, host.keyOf("P"),
      mailPage(6, { kind: "page", dto: page("P", "a mine", "r6") }), took(host.last("answerTaken").id, 6)));
    expect((await answered).took).toBe(true);
    if (typed) {
      expect([doc.text("P"), versionOf(client, "P")]).toEqual(["a more", null]);
      client.sendNow("P");
      await tick();
      expect(host.last("submit").from?.blocks[0].raw).toBe("a");
    } else expect([doc.text("P"), versionOf(client, "P")]).toEqual(["a mine", 6]);
    client.retire();
    vi.useRealTimers();
  }
});
