// `HostClient.watchBlocks`: proved only by an own-save version EQUAL to the
// newest version the host took, from a text that held the watched blocks.
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { applied, mail, mailPage, opened, page, setup, tick, took } from "./fakes.test.support";

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

const KEY = "pages/P.md";
type Ctx = Awaited<ReturnType<typeof setup>>;

/** Type `text` (the fake document's one block is `P-1`), send it, and let the host take it at `version`. */
async function sendAndTake(ctx: Ctx, text: string, version: number): Promise<void> {
  ctx.doc.type("P", text);
  ctx.client.noteEdit("P", "save-block");
  ctx.client.sendNow("P");
  await tick();
  ctx.client.receive(mail(7, KEY, mailPage(version, { kind: "unchanged" }), took(ctx.host.last("submit").id, version)));
}

/** The host's wait answers that its own save wrote `version`. */
async function ownSave(ctx: Ctx, version: number): Promise<void> {
  ctx.host.onWait = () => [{ key: KEY, path: KEY, version, rev: `r${version}` }];
  expect(await ctx.client.published([{ key: KEY, version: 1 }])).toBe(true);
}

it("proves when the host's own save wrote the version it took from a text holding the blocks", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  ctx.doc.type("P", "ab");
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(ctx, "ab", 4);
  expect(watch.proved).toBe(false);
  await ownSave(ctx, 4);
  expect(watch.proved).toBe(true);
  // Sticky: a later version without the blocks does not take it back.
  await sendAndTake(ctx, "", 5);
  await ownSave(ctx, 5);
  expect(watch.proved).toBe(true);
});

it("a later or an earlier own-save version proves nothing; the exact one still does", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(ctx, "ab", 4);
  await ownSave(ctx, 3); // the watermark before this text: an older save
  expect(watch.proved).toBe(false);
  await ownSave(ctx, 4);
  expect(watch.proved).toBe(true);

  const other = await setup();
  await opened(other, "P", 3);
  const lost = other.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(other, "ab", 4);
  await ownSave(other, 5); // a later version (the page moved on without a save of 4)
  expect(lost.proved).toBe(false);
  await ownSave(other, 4); // a watermark never goes back; if it did, 4 was pruned
  expect(lost.proved).toBe(false);
});

it("a taken text that omits a watched block is not a holding version", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1", "elsewhere"])!;
  await sendAndTake(ctx, "ab", 4);
  await ownSave(ctx, 4);
  expect(watch.proved).toBe(false);
});

it("a text sent before the watch began, a refused send and a host that did not take prove nothing", async () => {
  const ctx = await setup();
  const { host, doc, client } = ctx;
  await opened(ctx, "P", 3);
  doc.type("P", "ab");
  client.noteEdit("P", "save-block");
  client.sendNow("P");
  await tick();
  const early = client.watchBlocks("P", ["P-1"])!; // registered while the submit is in flight
  client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(host.last("submit").id, 4)));
  await ownSave(ctx, 4);
  expect(early.proved).toBe(false);

  // Not taken (a stale conflict answers `took: false`): its version is not holding.
  doc.type("P", "abc");
  client.noteEdit("P", "save-block");
  client.sendNow("P");
  await tick();
  client.receive(mail(7, KEY, mailPage(6, { kind: "unchanged" }, { conflict: true }),
    { id: host.last("submit").id, version: 6, took: false, outcome: { kind: "applied" } }));
  await ownSave(ctx, 6);
  expect(early.proved).toBe(false);
});

it("a released watch and a retired client prove nothing afterwards", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const released = ctx.client.watchBlocks("P", ["P-1"])!;
  const kept = ctx.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(ctx, "ab", 4);
  released.release();
  await ownSave(ctx, 4);
  expect([released.proved, kept.proved]).toEqual([false, true]);

  const gone = await setup();
  await opened(gone, "P", 3);
  const watch = gone.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(gone, "ab", 4);
  gone.client.retire();
  gone.host.onWait = () => [{ key: KEY, path: KEY, version: 4, rev: "r4" }];
  expect(await gone.client.published([{ key: KEY, version: 4 }])).toBe(false);
  expect(watch.proved).toBe(false);
});

it("there is nothing to watch on a page the client does not know, or for no blocks", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  expect(ctx.client.watchBlocks("Unknown", ["x"])).toBeNull();
  expect(ctx.client.watchBlocks("P", [])).toBeNull();
});

it("only the newest taken text can prove: a watch keeps one version however long the save is blocked", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  // A blocked save: the host takes each edit, and publishes none of them.
  for (let version = 4; version < 1004; version++) await sendAndTake(ctx, `ab${version}`, version);
  const kept = (ctx.client as unknown as { pages: Map<string, { watches: object[] }> }).pages.get("P")!.watches;
  expect(kept).toHaveLength(1);
  expect(JSON.stringify(kept[0]).length).toBeLessThan(200);
  // The host can still write only its current buffer: an older taken version is superseded.
  await ownSave(ctx, 500);
  expect(watch.proved).toBe(false);
  await ownSave(ctx, 1003);
  expect(watch.proved).toBe(true);
});

it("a newer taken text without the blocks takes the proof away from an older one that held them", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(ctx, "ab", 4);
  await sendAndTake(ctx, "", 5); // the block is gone from the text the host holds now
  await ownSave(ctx, 4);
  expect(watch.proved).toBe(false);
});

it("released watches cost a send nothing and are forgotten on the next send", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const walks = async (version: number): Promise<number> => {
    ctx.doc.type("P", `ab${version}`);
    let reads = 0;
    const dto = ctx.doc.dto("P")!;
    const blocks = dto.blocks;
    Object.defineProperty(dto, "blocks", { get() { reads += 1; return blocks; }, configurable: true, enumerable: true });
    ctx.client.noteEdit("P", "save-block");
    ctx.client.sendNow("P");
    await tick();
    ctx.client.receive(mail(7, KEY, mailPage(version, { kind: "unchanged" }), took(ctx.host.last("submit").id, version)));
    return reads;
  };
  const bare = await walks(4);
  const abandoned = Array.from({ length: 100 }, () => ctx.client.watchBlocks("P", ["P-1"])!);
  const live = ctx.client.watchBlocks("P", ["P-1"])!;
  for (const watch of abandoned) watch.release();
  expect(await walks(5)).toBe(bare + 1);
  const pages = (ctx.client as unknown as { pages: Map<string, { watches: object[] }> }).pages;
  expect(pages.get("P")!.watches).toHaveLength(1);
  live.release();
  expect(await walks(6)).toBe(bare);
  expect(pages.get("P")!.watches).toHaveLength(0);
  expect(abandoned.some((watch) => watch.proved) || live.proved).toBe(false);
});

// ---- a root folded into the pre-block: held by the send whose
// producer folded it, never by an equal pre-block from another source.
const X = "project:: Apollo";

/** The page's next projection: pre-block `pre`, no outline, its producer folding root `id` (or none). */
function project(ctx: Ctx, id: string | null, pre: string | null = X): void {
  const page = ctx.doc.pages.get("P")!;
  page.dto = { ...page.dto, pre_block: pre, blocks: [] };
  if (id) ctx.doc.folds.set("P", { id, text: X });
  else ctx.doc.folds.delete("P");
}

async function sendProjectedAndTake(ctx: Ctx, id: string | null, version: number, pre: string | null = X): Promise<void> {
  project(ctx, id, pre);
  ctx.client.noteEdit("P", "save-block");
  ctx.client.sendNow("P");
  await tick();
  ctx.client.receive(mail(7, KEY, mailPage(version, { kind: "unchanged" }), took(ctx.host.last("submit").id, version)));
}

it("a watched root that starts folding at a later send is held by that send", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["a"])!; // a bullet behind another root when registered
  await sendProjectedAndTake(ctx, "a", 4);
  await ownSave(ctx, 4);
  expect(watch.proved).toBe(true);
});

it("a fold credits only the root its own send folded: an abandoned watch is never proved by a later equal text", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const a = ctx.client.watchBlocks("P", ["a"])!;
  await sendProjectedAndTake(ctx, "a", 4); // taken, never published
  await sendProjectedAndTake(ctx, null, 5, null); // a replacement without it
  const b = ctx.client.watchBlocks("P", ["b"])!;
  await sendProjectedAndTake(ctx, "b", 6); // a distinct root folding to the same text
  await ownSave(ctx, 6);
  expect([a.proved, b.proved]).toEqual([false, true]);
  // The same text with no fold (Use disk's file, an external line) holds no root.
  const c = ctx.client.watchBlocks("P", ["c"])!;
  await sendProjectedAndTake(ctx, null, 7);
  await ownSave(ctx, 7);
  expect(c.proved).toBe(false);
});

it("a fold is held through a copied and a rebuilt DTO, and not when the text lost its lines", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  await opened(ctx, "Q", 3);
  // A move hands the host copies of the planned texts, with their projections' folds.
  const moved = ctx.client.watchBlocks("P", ["a"])!;
  const answer = ctx.client.move("P", "Q", { ...page("P"), pre_block: X }, page("Q", "received"), ["move-blocks"],
    [{ id: "a", text: X }, null]);
  await tick();
  const move = ctx.host.last("move");
  ctx.client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(move.id, 4)));
  ctx.client.receive(mail(7, "pages/Q.md", mailPage(4, { kind: "unchanged" }), took(move.id, 4)));
  await answer;
  await ownSave(ctx, 4);
  expect(moved.proved).toBe(true);
  // A reviewed union that rewrote the line holds nothing.
  ctx.client.receive(mail(7, KEY, mailPage(5, { kind: "unchanged" }, { conflict: true, disk: { kind: "no-file" } })));
  const rewritten = ctx.client.watchBlocks("P", ["b"])!;
  const ticket = ctx.client.reviewTicket("P", "absent")!;
  const result = ctx.client.submitReviewed(ticket, async () => ({ ...page("P"), pre_block: "project:: Apollo, Gemini" }),
    { id: "b", text: X });
  await tick(10);
  ctx.client.receive(mail(7, KEY, mailPage(6, { kind: "unchanged" }), took(ctx.host.last("submit").id, 6)));
  await result;
  await ownSave(ctx, 6);
  expect(rewritten.proved).toBe(false);
});

it("a fold is held only where the projection put it: at the head of the pre-block, as whole lines", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  // A union that kept the line first, with the file's properties after it.
  const kept = ctx.client.watchBlocks("P", ["a"])!;
  await sendProjectedAndTake(ctx, "a", 4, `${X}\nstatus:: done`);
  await ownSave(ctx, 4);
  // A union that rewrote the property and appended the file's fenced example holding the old line.
  const fenced = ctx.client.watchBlocks("P", ["b"])!;
  await sendProjectedAndTake(ctx, "b", 5, `tags:: Gemini\n\n\`\`\`text\n${X}\n\`\`\``);
  await ownSave(ctx, 5);
  // A longer property line that merely starts with the text.
  const longer = ctx.client.watchBlocks("P", ["c"])!;
  await sendProjectedAndTake(ctx, "c", 6, `${X}, Gemini`);
  await ownSave(ctx, 6);
  expect([kept.proved, fenced.proved, longer.proved]).toEqual([true, false, false]);
});

it("Use disk ends an unproved watch, even when the installed page keeps the watched block's id", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  await sendAndTake(ctx, "ab", 4); // taken, never published
  const answer = ctx.client.discard("P");
  await tick();
  ctx.client.receive(mail(7, KEY, mailPage(5, { kind: "unchanged" }), applied(ctx.host.last("discard").id, 5)));
  expect(await answer).toMatchObject({ refusal: null });
  // The file's equal page keeps block P-1 (an equal install keeps ids); its next own save is not the capture's.
  await sendAndTake(ctx, "ab", 6);
  await ownSave(ctx, 6);
  expect(watch.proved).toBe(false);
});

it("a send walks its outline once, whatever the number of watches", async () => {
  for (const watches of [1, 64]) {
    const ctx = await setup();
    await opened(ctx, "P", 3);
    for (let i = 0; i < watches; i += 1) ctx.client.watchBlocks("P", [`P-${i}`]);
    let reads = 0;
    const block = { id: "P-1", raw: "a", collapsed: false, get children() { reads += 1; return []; } };
    ctx.doc.pages.get("P")!.dto = { ...page("P"), blocks: [block] };
    ctx.client.noteEdit("P", "save-block");
    ctx.client.sendNow("P");
    await tick();
    expect([watches, reads]).toEqual([watches, 1]);
  }
});

it("a page with an unproved watch stays open after its last reference goes, and closes once the watch is released", async () => {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["P-1"])!;
  release();
  await tick(5);
  expect(ctx.host.count("close")).toBe(0);
  watch.release();
  await tick(5);
  expect(ctx.host.count("close")).toBe(1);
});

it("publication closes a page once both watches are proved", async () => {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3);
  const a = ctx.client.watchBlocks("P", ["a"])!;
  const b = ctx.client.watchBlocks("P", ["b"])!;
  await sendProjectedAndTake(ctx, "a", 4);
  release();
  await ownSave(ctx, 4);
  await tick();
  expect([a.proved, b.proved, ctx.host.count("close")]).toEqual([true, false, 0]);
  await sendProjectedAndTake(ctx, "b", 5);
  await ownSave(ctx, 5);
  await tick();
  expect([b.proved, ctx.host.count("close")]).toEqual([true, 1]);
});

it("reacquiring the page before the watch's release runs keeps it open", async () => {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["a"])!;
  release();
  watch.release();
  const again = ctx.client.acquire("P");
  await tick();
  expect(ctx.host.count("close")).toBe(0);
  again();
  await tick();
  expect(ctx.host.count("close")).toBe(1);
});

it("releasing the last watch waits for outstanding publication debt before close", async () => {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["absent"])!;
  await sendAndTake(ctx, "edited", 4);
  const debt = Promise.withResolvers<boolean>();
  ctx.host.onWait = () => debt.promise;
  release();
  await tick();
  expect(ctx.host.count("wait")).toBe(0);
  watch.release();
  await tick();
  expect([ctx.host.count("wait"), ctx.host.count("close")]).toEqual([1, 0]);
  debt.resolve(true);
  await tick(12);
  expect(ctx.host.count("close")).toBe(1);
});

it("releasing the last watch installs held content before close", async () => {
  const ctx = await setup();
  const release = await opened(ctx, "P", 3);
  const watch = ctx.client.watchBlocks("P", ["absent"])!;
  ctx.doc.held.add("P");
  ctx.client.receive(mail(7, KEY, mailPage(4, { kind: "page", dto: page("P", "external") })));
  release();
  ctx.doc.held.delete("P");
  expect(ctx.doc.dto("P")!.blocks[0]?.raw).not.toBe("external");
  watch.release();
  await tick();
  expect(ctx.doc.dto("P")!.blocks[0].raw).toBe("external");
  expect(ctx.host.count("close")).toBe(1);
});

const part = (text: string, lost: () => void = () => {}) => ({ holds: (raw: string) => raw.includes(text), lost });

it("with a text the block being there proves nothing: its text must hold it, and one taken without it says that it is lost", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const lost = vi.fn(), kept = vi.fn();
  const gone = ctx.client.watchBlocks("P", ["P-1"], part("typed", lost))!, there = ctx.client.watchBlocks("P", ["P-1"], part("other", kept))!;
  await sendAndTake(ctx, "typed and other", 4);
  expect(lost).not.toHaveBeenCalled();
  await sendAndTake(ctx, "other", 5);
  expect(lost).toHaveBeenCalledTimes(1);
  await sendAndTake(ctx, "typed and other", 6);
  await ownSave(ctx, 6);
  expect([gone.proved, there.proved]).toEqual([false, true]);
  expect(kept).not.toHaveBeenCalled();
  expect(lost).toHaveBeenCalledTimes(1);
});

it("a page's own text is watched under no id, and a retired client says that what is not proved is lost", async () => {
  const ctx = await setup();
  await opened(ctx, "P", 3);
  const lost = vi.fn(), saved = vi.fn();
  const own = ctx.client.watchBlocks("P", [""], part("typed", saved))!;
  await sendAndTake(ctx, "typed", 4);
  await ownSave(ctx, 4);
  expect(own.proved).toBe(true);
  ctx.client.watchBlocks("P", ["P-1"], part("typed", lost));
  ctx.client.retire();
  expect([saved.mock.calls.length, lost.mock.calls.length]).toEqual([0, 1]);
});
