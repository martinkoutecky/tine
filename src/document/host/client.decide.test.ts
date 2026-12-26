// `HostClient.decide`: the answer for a text listed without a file is a request
// like every other, for a page open here or not: its reply is awaited, counted
// once, and says when it was refused.
import { expect, it } from "vitest";
import type { MailAnswer, MailPage, UnsavedPage } from "../../interface/ipc.gen";
import { applied, heldVersion, mail, mailPage, opened, page, setup, textOf, tick, took, versionOf } from "./fakes.test.support";

const KEY = "pages/P.md";
type Ctx = Awaited<ReturnType<typeof setup>>;
const NO_FILE = { disk: { kind: "no-file" } } as const;
const refused = (id: number, reason: "stale" | "read-failed"): MailAnswer => ({ id, version: 3, took: false, outcome: { kind: "refused", reason } });
const listed = (extra: Partial<UnsavedPage> = {}): UnsavedPage =>
  ({ key: KEY, path: KEY, version: 3, recovered: true, conflict: true, failing: false, page: page("P", "mine") as never, ...extra });
const kept = (version: number): MailPage => mailPage(version, { kind: "unchanged", rev: `r${version}` }, NO_FILE);
const gone = (version: number): MailPage => mailPage(version, { kind: "no-file" }, NO_FILE);

/** The page open here with its text `mine` at version 3, in conflict and without a file. */
async function waiting(): Promise<Ctx & { release: () => void }> {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3, "mine");
  ctx.client.receive(mail(7, KEY, mailPage(3, { kind: "unchanged" }, { conflict: true, risk: true, ...NO_FILE })));
  return { ...ctx, release };
}

it.each([true, false])("of a page not open here is awaited, counted and leaves nothing behind (keep: %s)", async (keep) => {
  const { host, client } = await setup();
  const answer = client.decide(listed(), keep);
  await tick();
  const { id } = host.last("discard");
  expect(client.busy("P")).toBe(true);
  // The reply can come before the command returns, or after it; here after.
  client.receive(mail(7, KEY, keep ? kept(4) : gone(4), keep ? took(id, 4) : applied(id, 4)));
  expect(await answer).toEqual({ took: keep, refusal: null });
  expect(client.consumed).toBe(id);
  expect(client.names()).toEqual([]);
  expect(host.count("open")).toBe(0);
  // Taken in once: the same reply again changes nothing.
  client.receive(mail(7, KEY, gone(4), applied(id, 4)));
  expect([client.consumed, client.names()]).toEqual([id, []]);
});

it.each(["stale", "read-failed"] as const)("says that it was refused when it was applied: %s", async (reason) => {
  for (const open of [true, false]) {
    const ctx = open ? await waiting() : await setup();
    const answer = ctx.client.decide(listed(), false);
    await tick();
    const { id } = ctx.host.last("discard");
    ctx.client.receive(mail(7, KEY, mailPage(3, { kind: "unchanged" }, { conflict: true, risk: true, ...NO_FILE }), refused(id, reason)));
    expect(await answer).toEqual({ took: false, refusal: reason });
    expect(ctx.client.consumed).toBe(id);
    if (open) expect(ctx.doc.text("P")).toBe("mine");
  }
});

it("a refused command, or a binding that ends, is an answer too", async () => {
  const twin = { reason: "twin", existing: "pages/P.org" } as const;
  const one = await setup();
  one.host.refuse = twin;
  expect(await one.client.decide(listed(), true)).toEqual({ took: false, refusal: twin });
  expect(one.client.names()).toEqual([]);
  const other = await setup();
  const answer = other.client.decide(listed(), true);
  await tick();
  other.client.retire();
  expect(await answer).toEqual({ took: false, refusal: "rebound" });
});

it("the page opened or typed on meanwhile opens after the answer", async () => {
  for (const typed of [false, true]) {
    const { host, doc, client } = await setup();
    const answer = client.decide(listed(), true);
    await tick();
    doc.load(page("P", "seen", null));
    if (typed) client.noteEdit("P", "save-block"); else client.acquire("P");
    expect(host.count("open")).toBe(0);
    client.receive(mail(7, KEY, kept(4), took(host.last("discard").id, 4)));
    await answer;
    await tick();
    expect(host.last("open")).toMatchObject({ name: "P" });
    expect(client.isDirty("P")).toBe(typed);
  }
});

it("another file open under the name keeps its own state", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 9, "the other file");
  const answer = ctx.client.decide(listed({ key: "pages/P.org", path: "pages/P.org" }), false);
  await tick();
  ctx.client.receive(mail(7, "pages/P.org", gone(4), applied(ctx.host.last("discard").id, 4)));
  expect(await answer).toEqual({ took: false, refusal: null });
  expect(ctx.client.names()).toEqual(["P"]);
  expect([ctx.client.keyOf("P"), versionOf(ctx.client, "P"), ctx.doc.text("P")]).toEqual([KEY, 9, "the other file"]);
});

it("after Keep as page the next edit stands on the kept version, also while a draft pins the page", async () => {
  for (const pin of [false, true]) {
    const { host, doc, client } = await waiting();
    if (pin) client.acquire("P", { pin: true });
    const answer = client.decide(listed(), true);
    await tick();
    client.receive(mail(7, KEY, mailPage(4, { kind: "page", dto: page("P", "mine", "r4") }, NO_FILE), took(host.last("discard").id, 4)));
    expect(await answer).toEqual({ took: true, refusal: null });
    expect(client.conflicted("P")).toBe(false);
    doc.type("P", "mine and more");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    expect(host.last("submit")).toMatchObject({ version: 4 });
    expect(textOf(host.last("submit").dto)).toBe("mine and more");
  }
});

it("Throw away installs what the host then holds and asks nothing more, whatever Always ask says", async () => {
  const { host, doc, client } = await waiting();
  doc.pushHeld.add("P");
  const answer = client.decide(listed(), false);
  await tick();
  client.receive(mail(7, KEY, gone(4), applied(host.last("discard").id, 4)));
  await answer;
  expect(doc.text("P")).toBe("");
  expect([client.holdsContent("P"), client.conflicted("P")]).toEqual([false, false]);
});

it("a capture on a page that is kept is proved by the save of the kept text", async () => {
  const { host, client } = await waiting();
  const watch = client.watchBlocks("P", ["P-1"])!;
  const answer = client.decide(listed(), true);
  await tick();
  client.receive(mail(7, KEY, kept(4), took(host.last("discard").id, 4)));
  await answer;
  expect(watch.proved).toBe(false);
  host.onWait = () => [{ key: KEY, path: KEY, version: 4, rev: "r4" }];
  await client.published([{ key: KEY, version: 4 }]);
  expect(watch.proved).toBe(true);
});

it("a newer host text that a pin keeps out of this window is not answered for", async () => {
  const { host, doc, client } = await waiting();
  client.acquire("P", { pin: true });
  client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "newer") }, { conflict: true, risk: true, ...NO_FILE })));
  expect(heldVersion(client, "P")).toBe(5);
  expect(await client.decide(listed({ version: 5 }), true)).toEqual({ took: false, refusal: "stale" });
  expect(host.count("discard")).toBe(0);
  expect(doc.text("P")).toBe("mine");
});
