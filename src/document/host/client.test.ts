import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { reviewedDiskToken } from "./client";
import { applied, heldVersion, mail, mailPage, NOTICE, opened, page, setup, textOf, tick, took, versionOf } from "./fakes.test.support";

// Debounced sends stay scheduled and never fire unless a test advances time.
beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

const KEY = "pages/P.md";
const refused = (id: number, version: number, reason: "stale") =>
  ({ id, version, took: false, outcome: { kind: "refused" as const, reason } });

describe("§4.2 send and answer (model wSend/wRecv)", () => {
  it("sends input on the version its text is typed on and adopts the version the host took", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    expect(versionOf(client, "P")).toBe(3);
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    const submit = host.last("submit");
    expect([submit.version, textOf(submit.dto), submit.kinds]).toEqual([3, "ab", ["save-block"]]);
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(submit.id, 4)));
    expect([versionOf(client, "P"), client.isDirty("P"), client.busy("P")]).toEqual([4, false, false]);
  });

  it("applies an answer that beats its command reply at admission, exactly once", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    host.autoAdmit = false;
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    const submit = host.last("submit");
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(submit.id, 4)));
    expect([versionOf(client, "P"), client.busy("P")]).toEqual([3, true]);
    host.reply(submit.id);
    await tick();
    expect([versionOf(client, "P"), client.busy("P")]).toEqual([4, false]);
    // The same answer delivered again is a push of that state, not a second answer.
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(submit.id, 4)));
    expect(versionOf(client, "P")).toBe(4);
  });

  it("keeps the text and the dirty state when the host does not admit a command", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    host.refuse = { reason: "not-admitted" };
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    expect([client.isDirty("P"), client.busy("P"), doc.text("P"), versionOf(client, "P")]).toEqual([true, true, "ab", 3]);
  });

  it("debounces automatic sends", async () => {
    const { vi } = await import("vitest");
    vi.useFakeTimers();
    try {
      const ctx = await setup();
      const { host, client } = ctx;
      await opened(ctx, "P", 3);
      client.noteEdit("P", "save-block");
      client.noteEdit("P", "save-block");
      expect(host.count("submit")).toBe(0);
      await vi.advanceTimersByTimeAsync(400);
      expect(host.count("submit")).toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("S4 installation gate and the took-answer rule", () => {
  async function sending(text = "ab") {
    const ctx = await setup();
    await opened(ctx, "P", 3);
    ctx.doc.type("P", text);
    ctx.client.noteEdit("P", "save-block");
    ctx.client.sendNow("P");
    await tick();
    return { ...ctx, id: ctx.host.last("submit").id };
  }

  it("took + newer input: the input moves to the answer version, not a coalesced newer page version", async () => {
    const { host, doc, client, id } = await sending();
    doc.type("P", "abc");
    client.noteEdit("P", "save-block");
    client.receive(mail(7, KEY, mailPage(6, { kind: "page", dto: page("P", "external") }), took(id, 4)));
    expect([versionOf(client, "P"), doc.text("P"), client.isDirty("P")]).toEqual([4, "abc", true]);
    client.sendNow("P");
    await tick();
    expect(host.last("submit").version).toBe(4);
  });

  it("a text for a page the host let go is taken: the page is opened again and shows its own text", async () => {
    const { host, doc, client, id } = await sending();
    const release = client.acquire("P");
    client.receive(mail(7, KEY, null, applied(id, 5)));
    await tick();
    expect(client.isDirty("P")).toBe(false);
    client.receive(mail(7, KEY, mailPage(6, { kind: "page", dto: page("P", "in the file") }), applied(host.last("open").id, 6)));
    expect([doc.text("P"), versionOf(client, "P"), host.count("submit")]).toEqual(["in the file", 6, 1]);
    release();
  });

  it("a text set aside is no longer the page's in the not-saved sign; what the page still owes is", async () => {
    const { host, client, id } = await sending();
    const names = () => client.unproved.list(0, () => null).map(({ name }) => name);
    expect(names()).toEqual(["P"]);
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "recovered") }, { conflict: true, risk: true }), applied(id, 8)));
    expect(names()).toEqual([]);
    // Nothing is left to send, whoever drains the page (a removed title does).
    await client.drain(["P"]);
    expect(host.count("submit")).toBe(1);
  });

  it("text typed on from one the host set aside goes on that text's version; without any the host's text installs", async () => {
    for (const typing of [true, false]) {
      const { host, doc, client, id } = await sending();
      if (typing) { doc.type("P", "abc"); client.noteEdit("P", "save-block"); }
      client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "recovered") }, { conflict: true, risk: true }), applied(id, 8)));
      expect([doc.text("P"), versionOf(client, "P")]).toEqual(typing ? ["abc", 8] : ["recovered", 5]);
      if (!typing) continue;
      client.sendNow("P");
      await tick();
      expect(host.last("submit").version).toBe(8);
    }
  });

  it("took coalesced with a newer external page, no newer input: adopts the page at its version", async () => {
    const { doc, client, id } = await sending();
    client.receive(mail(7, KEY, mailPage(6, { kind: "page", dto: page("P", "external", "r6") }), took(id, 4)));
    expect([versionOf(client, "P"), doc.text("P")]).toEqual([6, "external"]);
  });

  it("not-took (discard) + newer input keeps the version the input was typed on", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    const answer = client.discard("P");
    await tick();
    const discard = host.last("discard");
    doc.type("P", "typed");
    client.noteEdit("P", "save-block");
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "disk") }), applied(discard.id, 5)));
    expect(await answer).toMatchObject({ took: false });
    expect([versionOf(client, "P"), doc.text("P"), client.isDirty("P")]).toEqual([3, "typed", true]);
  });

  it("Use disk names the version the shown text was typed on; refused, it gives up nothing and the text is sent", async () => {
    const { host, doc, client, id } = await sending();
    doc.type("P", "abc");
    client.noteEdit("P", "save-block");
    const older = mailPage(5, { kind: "page", dto: page("P", "recovered") }, { conflict: true, risk: true });
    client.receive(mail(7, KEY, older, applied(id, 8)));
    const answer = client.discard("P");
    await tick();
    const discard = host.last("discard");
    expect(discard.version).toBe(8);
    client.receive(mail(7, KEY, older, refused(discard.id, 5, "stale")));
    expect(await answer).toEqual({ took: false, refusal: "stale" });
    expect([doc.text("P"), client.isDirty("P")]).toEqual(["abc", true]);
    await vi.advanceTimersByTimeAsync(1000);
    const submit = host.last("submit");
    expect([textOf(submit.dto), submit.version, submit.kinds]).toEqual(["abc", 8, ["save-block"]]);
    client.receive(mail(7, KEY, older, applied(submit.id, 8)));
    expect([doc.text("P"), versionOf(client, "P"), client.conflicted("P")]).toEqual(["recovered", 5, true]);
    // The box asks again, now about the text shown.
    void client.discard("P");
    await tick();
    expect(host.last("discard").version).toBe(5);
  });

  it("Use disk in a plain conflict gives up a letter not sent yet in one click", async () => {
    const { host, doc, client, id } = await sending();
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }, { conflict: true, risk: true }), took(id, 4)));
    doc.type("P", "abc");
    client.noteEdit("P", "save-block");
    const answer = client.discard("P");
    await tick();
    const discard = host.last("discard");
    expect(discard.version).toBe(4);
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "disk") }), applied(discard.id, 5)));
    expect((await answer) as object).toMatchObject({ refusal: null });
    expect([doc.text("P"), client.isDirty("P")]).toEqual(["disk", false]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(host.count("submit")).toBe(1);
    expect(client.unproved.list(0, () => null)).toEqual([]);
  });

  it("a push held under a pin keeps the pin's start version for its commit; unpinned without input, it installs", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    const unpin = client.acquire("P", { pin: true });
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "external", "r5") })));
    expect([versionOf(client, "P"), doc.text("P"), heldVersion(client, "P")]).toEqual([3, "a", 5]);
    unpin();
    expect([versionOf(client, "P"), doc.text("P"), heldVersion(client, "P")]).toEqual([5, "external", null]);

    const unpin2 = client.acquire("P", { pin: true });
    client.receive(mail(7, KEY, mailPage(7, { kind: "page", dto: page("P", "external2", "r7") })));
    doc.type("P", "cell commit");
    client.noteEdit("P", "save-block");
    unpin2();
    client.sendNow("P");
    await tick();
    expect([host.last("submit").version, doc.text("P"), heldVersion(client, "P")]).toEqual([5, "cell commit", null]);
  });

  it("took under a pin: the version advances to the answer, the coalesced page waits for the unpin", async () => {
    const { doc, client, id } = await sending();
    const unpin = client.acquire("P", { pin: true });
    client.receive(mail(7, KEY, mailPage(6, { kind: "page", dto: page("P", "external", "r6") }), took(id, 4)));
    expect([versionOf(client, "P"), doc.text("P"), heldVersion(client, "P")]).toEqual([4, "ab", 6]);
    unpin();
    expect([versionOf(client, "P"), doc.text("P")]).toEqual([6, "external"]);
  });

  it("notice-only mail during an Always-ask hold never releases the held text/version pair", async () => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    doc.pushHeld.add("P");
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "external", "r5") }, { disk: { kind: "file", rev: "r5" } })));
    client.receive(mail(7, KEY, mailPage(5, { kind: "unchanged" })));
    client.release("P");
    expect([versionOf(client, "P"), doc.text("P"), heldVersion(client, "P")]).toEqual([3, "a", 5]);
    client.release("P", true);
    expect([versionOf(client, "P"), doc.text("P")]).toEqual([5, "external"]);
  });

  it("an editor on a different file or a block move holds content like a pin", async () => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    doc.held.add("P");
    client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "external", "r5") })));
    expect(doc.text("P")).toBe("a");
    doc.held.delete("P");
    client.release("P");
    expect([versionOf(client, "P"), doc.text("P")]).toEqual([5, "external"]);
  });

  it("freeze awaits a composition that commits after blur, and fails on a cell that cannot commit", async () => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    let end!: () => void;
    const composition = client.acquire("P", { pin: true, commit: () => new Promise<boolean>((resolve) => {
      end = () => { doc.type("P", "composed"); client.noteEdit("P", "save-block"); resolve(true); };
    }) });
    const freezing = client.freeze(["P"]);
    await tick();
    expect(client.isDirty("P")).toBe(false);
    end();
    const frozen = await freezing;
    expect([frozen.ok, client.isDirty("P"), client.isFrozen("P")]).toEqual([true, true, true]);
    frozen.unfreeze();
    composition();

    await opened(ctx, "Q", 2);
    client.acquire("Q", { pin: true, commit: () => false });
    const failed = await client.freeze(["P", "Q"]);
    expect([failed.ok, failed.failed, client.isFrozen("P"), client.isFrozen("Q")]).toEqual([false, ["Q"], false, false]);
  });
});

describe("S5 edit-intent acquisition and baseline provenance", () => {
  it("focus without mutation opens, sends nothing, and closes on release", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const release = await opened(ctx, "P", 3);
    expect([client.isOpen("P"), host.count("submit"), host.count("close")]).toEqual([true, 0, 0]);
    release();
    await tick();
    expect(host.count("close")).toBe(1);
  });

  it("a pinned cell acquires the page before blur, and a kept clean editor stays open", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    doc.load(page("P", "a", "r3"));
    const unpin = client.acquire("P", { pin: true });
    expect(host.last("open").name).toBe("P");
    await tick();
    client.receive(mail(7, KEY, mailPage(3, { kind: "page", dto: page("P", "a", "r3") }, { disk: { kind: "file", rev: "r3" } }),
      applied(host.last("open").id, 3)));
    const editing = client.acquire("P");
    doc.type("P", "b");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged", rev: "r4" }), took(host.last("submit").id, 4)));
    unpin();
    await tick();
    expect([client.isOpen("P"), host.count("close")]).toEqual([true, 0]);
    editing();
    await tick();
    expect(host.count("close")).toBe(1);
  });

  async function reopenWithInput(ctx: Awaited<ReturnType<typeof setup>>, answer: Parameters<typeof mailPage>) {
    const { host, doc, client } = ctx;
    doc.type("P", "typed early");
    client.noteEdit("P", "save-block");
    await tick();
    const open = host.last("open");
    client.receive(mail(7, KEY, mailPage(...answer), applied(open.id, answer[0])));
    client.sendNow("P");
    await tick();
    return host.last("submit").version;
  }

  async function closed(ctx: Awaited<ReturnType<typeof setup>>, before?: () => void) {
    const release = await opened(ctx, "P", 3, "a", "r3");
    before?.();
    release();
    await tick();
  }

  it("a reopen the host still holds at the text's version grants it", async () => {
    const ctx = await setup();
    await closed(ctx);
    expect(await reopenWithInput(ctx, [3, { kind: "page", dto: page("P", "a", "r3") }, { risk: true, disk: { kind: "file", rev: "r3" } }])).toBe(3);
  });

  it("E101: a version remembered under one session never grants under the next", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await closed(ctx);
    host.session = 8;
    host.nextId = 50;
    await client.rebind();
    doc.type("P", "typed early");
    client.noteEdit("P", "save-block");
    await tick();
    const open = host.last("open");
    expect(open.id).toBe(50);
    // The new host instance happens to answer at the old number (3); only the
    // reopen clause could grant it, and the remembered 3 is the old session's.
    client.receive(mail(8, KEY, mailPage(3, { kind: "page", dto: page("P", "a", "r3") }, { risk: true, disk: { kind: "file", rev: "r3" } }),
      applied(open.id, 3)));
    client.sendNow("P");
    await tick();
    expect(host.last("submit").version).toBe(0);
  });

  it("a clean Open whose disk is the installed bytes grants its version", async () => {
    const ctx = await setup();
    await closed(ctx);
    expect(await reopenWithInput(ctx, [9, { kind: "page", dto: page("P", "a", "r3") }, { disk: { kind: "file", rev: "r3" } }])).toBe(9);
  });

  it("a held push never advances the baseline: the first-dirty Open after it sends stale", async () => {
    const ctx = await setup();
    await closed(ctx, () => {
      ctx.doc.pushHeld.add("P");
      ctx.client.receive(mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", "external", "r5") }, { disk: { kind: "file", rev: "r5" } })));
    });
    expect(await reopenWithInput(ctx, [5, { kind: "page", dto: page("P", "external", "r5") }, { disk: { kind: "file", rev: "r5" } }])).toBe(0);
    expect(ctx.doc.text("P")).toBe("typed early");
  });

  it("the same name and bytes on another entry, a twin format, or a buffer that is not disk keep no version", async () => {
    for (const [entry, dto, extra] of [
      [false, page("P", "a", "r3"), {}],
      [true, { ...page("P", "a", "r3"), format: "org" as const }, {}],
      [true, page("P", "a", "r4"), {}],
      [true, page("P", "a", "r3"), { conflict: true }],
    ] as const) {
      const ctx = await setup();
      ctx.doc.load(page("P", "a", "r3"));
      ctx.host.baselineEntry = entry;
      ctx.client.acquire("P");
      expect(await reopenWithInput(ctx, [9, { kind: "page", dto }, { disk: { kind: "file", rev: "r3" }, ...extra }])).toBe(0);
    }
  });

  it("a spelling-only move of the same entry (the host's identity says so) still grants", async () => {
    const ctx = await setup();
    ctx.doc.load(page("P", "a", "r3"), "pages/p.md");
    ctx.host.baselineEntry = true;
    ctx.client.acquire("P");
    expect(await reopenWithInput(ctx, [9, { kind: "page", dto: page("P", "a", "r3") }, { disk: { kind: "file", rev: "r3" } }])).toBe(9);
  });

  it("an unknown revision is not a proved absence", async () => {
    const unknown = await setup();
    unknown.doc.load(page("P", "a"), null, { kind: "unknown" });
    unknown.client.acquire("P");
    expect(await reopenWithInput(unknown, [9, { kind: "no-file" }, { disk: { kind: "no-file" } }])).toBe(0);
    const absent = await setup();
    absent.doc.load(page("P", "a", null), null, { kind: "no-file" });
    absent.client.acquire("P");
    expect(await reopenWithInput(absent, [9, { kind: "no-file" }, { disk: { kind: "no-file" } }])).toBe(9);
  });
});

describe("S7 Concord review capture", () => {
  async function conflicted() {
    const ctx = await setup();
    await opened(ctx, "P", 3);
    ctx.client.receive(mail(7, KEY, mailPage(5, { kind: "unchanged" }, { conflict: true, disk: { kind: "no-file" } })));
    return ctx;
  }

  it("maps the absent sentinel to NoFile and submits the reviewed merge on the review's version", async () => {
    expect(reviewedDiskToken("absent")).toEqual({ kind: "no-file" });
    expect(reviewedDiskToken("abc")).toEqual({ kind: "file", rev: "abc" });
    const { host, doc, client } = await conflicted();
    const ticket = client.reviewTicket("P", "absent")!;
    const result = client.submitReviewed(ticket, async () => page("P", "merged"));
    await tick(10);
    const submit = host.last("submit");
    expect([submit.resolve, submit.version, submit.kinds, textOf(submit.dto), doc.text("P")])
      .toEqual([{ kind: "no-file" }, 3, ["replace-page"], "merged", "merged"]);
    client.receive(mail(7, KEY, mailPage(6, { kind: "unchanged" }), took(submit.id, 6)));
    expect(await result).toEqual({ took: true, refusal: null });
  });

  it("input typed while the merge is produced makes the review stale; nothing is submitted", async () => {
    const { host, doc, client } = await conflicted();
    const ticket = client.reviewTicket("P", "r9")!;
    let finish!: (dto: ReturnType<typeof page>) => void;
    const result = client.submitReviewed(ticket, () => new Promise((resolve) => { finish = resolve; }));
    doc.type("P", "typed during merge");
    client.noteEdit("P", "save-block");
    finish(page("P", "merged"));
    expect(await result).toBe("review-stale");
    expect([host.count("submit"), doc.text("P")]).toEqual([0, "typed during merge"]);
  });
});

describe("GH #800 a reviewed merge supersedes the disk text held back during the conflict", () => {
  it("a hold released while the merge installs never puts the reviewed disk text back over it", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    // Unsaved input, then the host mails the file another writer changed: the
    // window holds that text back (input is newer), and its own send conflicts.
    doc.type("P", "mine");
    client.noteEdit("P", "save-block");
    client.receive(mail(7, KEY, mailPage(4, { kind: "page", dto: page("P", "disk", "r4") }, { disk: { kind: "file", rev: "r4" } })));
    expect(heldVersion(client, "P")).toBe(4);
    client.sendNow("P");
    await tick();
    const refused = host.last("submit");
    client.receive(mail(7, KEY, mailPage(5, { kind: "unchanged" }, { conflict: true, disk: { kind: "file", rev: "r4" } }), took(refused.id, 5)));
    // Installing the merge re-renders the page; a draft pin ending there
    // releases the page's holds synchronously (pinPageWhileDrafting).
    const install = doc.install.bind(doc);
    let pinned = true;
    doc.install = (name, content) => { install(name, content); if (pinned) { pinned = false; client.release(name); } };
    const ticket = client.reviewTicket("P", "r4")!;
    const result = client.submitReviewed(ticket, async () => page("P", "mine + disk"));
    await tick(10);
    expect(doc.text("P")).toBe("mine + disk");
    const submit = host.last("submit");
    expect([textOf(submit.dto), submit.resolve]).toEqual(["mine + disk", { kind: "file", rev: "r4" }]);
    client.receive(mail(7, KEY, mailPage(6, { kind: "unchanged" }), took(submit.id, 6)));
    expect(await result).toEqual({ took: true, refusal: null });
    expect([doc.text("P"), heldVersion(client, "P")]).toEqual(["mine + disk", null]);
  });
});

describe("R7 cut grants carry the host page and session", () => {
  it("checks instance, file, key, session, tombstone, conflict and outstanding work", async () => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    const facts = doc.facts("P")!;
    const [source] = client.stampCutSources([{ name: "P", kind: "page", path: facts.path!, generation: facts.instance }]);
    expect([client.cutSourcesUsable([source]), client.cutSourcesRetired([source])]).toEqual([true, true]);
    client.noteEdit("P", "delete-blocks");
    expect([client.cutSourcesUsable([source]), client.cutSourcesRetired([source])]).toEqual([true, false]);
    expect(client.cutSourcesUsable([{ ...source, session: 99 }])).toBe(false);
    expect(client.cutSourcesUsable([{ ...source, key: "pages/other.md" }])).toBe(false);
    expect(client.cutSourcesUsable([{ ...source, generation: facts.instance + 1 }])).toBe(false);
    doc.tombs.add("P");
    expect(client.cutSourcesUsable([source])).toBe(false);
  });

  it("a source cut before its first save or Open is pinned by its instance", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    doc.load(page("P", "a", null), null, { kind: "no-file" });
    client.acquire("P");
    const [source] = client.stampCutSources([{ name: "P", kind: "page", generation: doc.facts("P")!.instance }]);
    expect(source.key).toBe(null);
    await tick();
    client.receive(mail(7, KEY, mailPage(1, { kind: "no-file" }, { disk: { kind: "no-file" } }), applied(host.last("open").id, 1)));
    doc.pages.get("P")!.path = KEY;
    expect(client.cutSourcesRetired([source])).toBe(true);
  });

  it("a source whose page closed after its last save is still pinned by its instance", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    const release = await opened(ctx, "P", 3);
    const [source] = client.stampCutSources([{ name: "P", kind: "page", path: doc.facts("P")!.path!, generation: doc.facts("P")!.instance }]);
    expect(source.key).not.toBeNull();
    release();
    await tick();
    client.receive(mail(host.session, KEY, null, applied(host.last("close").id, 3)));
    expect(client.keyOf("P")).toBeNull();
    expect(client.cutSourcesRetired([source])).toBe(true);
    expect(client.cutSourcesUsable([{ ...source, generation: source.generation + 1 }])).toBe(false);
  });
});

describe("R4 createPage", () => {
  it.each([
    { path: "pages/Planning.org", kind: "page", day: undefined },
    { path: "journals/2026_11_09.md", kind: "journal", day: 20261109 },
  ] as const)("creates at the owner's address $path", async ({ path, kind, day }) => {
    const { host, client } = await setup();
    vi.spyOn(host, "keyOf").mockReturnValue(path);
    const creating = client.createPage("New", { ...page("New", "first"), kind }, { at: { path, day } });
    await tick();
    const open = host.last("open");
    expect(open).toEqual({ cmd: "open", id: open.id, name: "New", kind, path,
      ...(day === undefined ? {} : { proposalDay: day }) });
    client.receive(mail(7, path, mailPage(1, { kind: "no-file" }, { disk: { kind: "no-file" } }), applied(open.id, 1)));
    await tick();
    const submit = host.last("submit");
    expect([submit.key, submit.dto.kind]).toEqual([path, kind]);
    client.receive(mail(7, path, mailPage(2, { kind: "unchanged" }), took(submit.id, 2)));
    expect(await creating).toEqual({ kind: "created", key: path, path, version: 2 });
  });

  it.each(["same name holds another key", "another name holds the key"])("refuses an addressed create when %s", async (held) => {
    const ctx = await setup();
    const { host, client } = ctx;
    await opened(ctx, "Held", 3);
    const path = held === "same name holds another key" ? "pages/Proposed.md" : "pages/Held.md";
    const name = held === "same name holds another key" ? "Held" : "New";
    expect(await client.createPage(name, page(name), { at: { path } })).toMatchObject({ kind: "refused" });
    expect(host.count("submit")).toBe(0);
    expect(client.nameOfKey("pages/Held.md")).toBe("Held");
  });

  it("refuses an addressed create if the open answers with a different key", async () => {
    const { host, client } = await setup();
    const creating = client.createPage("New", page("New"), { at: { path: "pages/Proposed.md" } });
    await tick();
    client.receive(mail(7, "pages/New.md", mailPage(1, { kind: "no-file" }, { disk: { kind: "no-file" } }),
      applied(host.last("open").id, 1)));
    expect(await creating).toMatchObject({ kind: "refused" });
    expect(host.count("submit")).toBe(0);
  });

  it("creates only over no file, submits due now, and returns at publication", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const created = client.createPage("New", page("New", "hello"));
    await tick();
    client.receive(mail(7, "pages/New.md", mailPage(1, { kind: "no-file" }, { disk: { kind: "no-file" } }), applied(host.last("open").id, 1)));
    await tick();
    const submit = host.last("submit");
    expect([submit.version, submit.kinds, textOf(submit.dto)]).toEqual([1, ["create-page"], "hello"]);
    client.receive(mail(7, "pages/New.md", mailPage(2, { kind: "unchanged" }), took(submit.id, 2)));
    expect(await created).toEqual({ kind: "created", key: "pages/New.md", path: "pages/New.md", version: 2 });
    expect(host.last("wait").needs).toEqual([{ key: "pages/New.md", version: 2 }]);
  });

  it("a page whose text the host recovered without a file is 'exists', and that text stays", async () => {
    const ctx = await setup();
    const { host, client, doc } = ctx;
    const made = client.createPage("P", page("P", "fresh page"));
    await tick();
    client.receive(mail(7, KEY, mailPage(1, { kind: "page", dto: page("P", "recovered") }, { risk: true, disk: { kind: "no-file" } }),
      applied(host.last("open").id, 1)));
    await tick();
    expect(host.count("submit")).toBe(0);
    expect(await made).toEqual({ kind: "exists" });
    expect(doc.text("P")).toBe("recovered");
  });

  it("an existing file is 'exists' with nothing written; a changed expected file is sent stale", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const exists = client.createPage("Old", page("Old", "x"));
    await tick();
    client.receive(mail(7, "pages/Old.md", mailPage(1, { kind: "page", dto: page("Old", "disk", "r1") }, { disk: { kind: "file", rev: "r1" } }),
      applied(host.last("open").id, 1)));
    expect(await exists).toEqual({ kind: "exists" });
    expect(host.count("submit")).toBe(0);

    const favorites = client.createPage("Fav", page("Fav", "arranged"), { expected: { kind: "file", rev: "r0" } });
    await tick();
    client.receive(mail(7, "pages/Fav.md", mailPage(4, { kind: "page", dto: page("Fav", "disk", "r1") }, { disk: { kind: "file", rev: "r1" } }),
      applied(host.last("open").id, 4)));
    await tick();
    expect(host.last("submit").version).toBe(0);
    client.receive(mail(7, "pages/Fav.md", mailPage(5, { kind: "unchanged" }, { conflict: true }), took(host.last("submit").id, 5)));
    expect(await favorites).toEqual({ kind: "created", key: "pages/Fav.md", path: "pages/Fav.md", version: 5 });
  });

  it("uses host-supplied path for creation slots, format, and case-respell mail under opaque keys", async () => {
    const { host, client } = await setup();
    vi.spyOn(host, "keyOf").mockReturnValue("k-opaque-1");
    vi.spyOn(host, "pathOf").mockReturnValue("pages/Alpha.org");
    const creating = client.createPage("Alpha", page("Alpha", "hello"), { at: { path: "pages/Alpha.org" } });
    await tick();
    const open = host.last("open");
    client.receive(mail(7, "k-opaque-1", mailPage(1, { kind: "no-file" }, { disk: { kind: "no-file" } }),
      applied(open.id, 1), "pages/Alpha.org"));
    await tick();
    const submit = host.last("submit");
    expect(submit.key).toBe("k-opaque-1");
    expect(submit.dto.format).toBe("org");
    client.receive(mail(7, "k-opaque-1", mailPage(2, { kind: "unchanged" }), took(submit.id, 2), "pages/ALPHA.org"));
    expect(client.pathOf("Alpha")).toBe("pages/ALPHA.org");
    expect(client.pathOfKey("k-opaque-1")).toBe("pages/ALPHA.org");
    expect(await creating).toEqual({ kind: "created", key: "k-opaque-1", path: "pages/ALPHA.org", version: 2 });
  });
});

describe("S8 session rebind", () => {
  it.each([1,50])("starts the replacement session's consumed watermark at its supplied request floor (%s)",async nextId => {
    const ctx=await setup();
    await opened(ctx,"P",3);
    ctx.host.session=8;
    ctx.host.nextId=nextId;
    await ctx.client.rebind();
    expect(ctx.client.consumed).toBe(nextId-1);
  });

  it("an admitted unanswerable Close advances the consumed stop watermark",async () => {
    const ctx=await setup();
    const release=await opened(ctx,"P",3);
    release();
    await tick();
    expect(ctx.client.consumed).toBe(ctx.host.last("close").id);
  });

  it("drops the old session's mail, replays early new-session mail, and reopens acquired pages", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "P", 3);
    host.session = 8;
    host.nextId = 50;
    const rebinding = client.rebind();
    client.receive(mail(7, KEY, mailPage(9, { kind: "page", dto: page("P", "old host") })));
    await rebinding;
    const open = host.last("open");
    expect([client.session, open.id]).toEqual([8, 50]);
    client.receive(mail(7, KEY, mailPage(9, { kind: "page", dto: page("P", "late old answer") }), applied(open.id, 9)));
    expect(client.isOpen("P")).toBe(false);
    await tick();
    client.receive(mail(8, KEY, mailPage(2, { kind: "page", dto: page("P", "restored", "r2") }, { disk: { kind: "file", rev: "r2" } }),
      applied(open.id, 2)));
    expect([client.isOpen("P"), versionOf(client, "P"), doc.text("P")]).toEqual([true, 2, "restored"]);
  });

  it("mail for the new session that arrives before the reload reply is kept", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    await opened(ctx, "P", 3);
    host.session = 8;
    host.nextId = 50;
    const rebinding = client.rebind();
    client.receive(mail(8, KEY, mailPage(2, { kind: "page", dto: page("P", "restored", "r2") }, { disk: { kind: "file", rev: "r2" } }),
      applied(50, 2)));
    await rebinding;
    await tick();
    expect([client.isOpen("P"), versionOf(client, "P")]).toEqual([true, 2]);
  });
});

describe("S8 rebind wakes waiting loads", () => {
  it("a load waiting for a page runs again after the host reconnects", async () => {
    const ctx = await setup();
    const { client } = ctx;
    await opened(ctx, "P", 3);
    let runs = 0;
    client.onPageReady("P", "route", () => { runs += 1; });
    client.onPageReady("Q", "sidebar", () => { runs += 1; });
    ctx.host.session = 8;
    await client.rebind();
    await tick();
    client.drainReady(() => true, () => {});
    await tick();
    expect(runs).toBe(2);
  });
});

describe("S8 rebind keeps acquisitions releasable (REG-HOST-REBIND-ACQUISITION-RELEASE)", () => {
  async function rebound(ctx: Awaited<ReturnType<typeof setup>>, session: number, version: number, text = "a"): Promise<void> {
    ctx.host.session = session;
    await ctx.client.rebind();
    await tick();
    ctx.client.receive(mail(session, KEY, mailPage(version, { kind: "page", dto: page("P", text, `r${version}`) },
      { disk: { kind: "file", rev: `r${version}` } }), applied(ctx.host.last("open").id, version)));
  }

  it("a release made before the rebind closes the reopened page", async () => {
    const ctx = await setup();
    const release = await opened(ctx, "P", 3);
    await rebound(ctx, 8, 2);
    expect(ctx.client.isOpen("P")).toBe(true);
    release();
    await tick();
    expect([ctx.client.isOpen("P"), ctx.host.count("close"), ctx.client.names()]).toEqual([false, 1, []]);
  });

  it("across two rebinds too", async () => {
    const ctx = await setup();
    const release = await opened(ctx, "P", 3);
    await rebound(ctx, 8, 2);
    await rebound(ctx, 9, 4);
    release();
    await tick();
    expect([ctx.client.isOpen("P"), ctx.host.count("close")]).toEqual([false, 1]);
  });

  it("a pin released after the rebind stops holding host content back", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    doc.load(page("P", "a", "r3"));
    const unpin = client.acquire("P", { pin: true });
    await tick();
    client.receive(mail(host.session, KEY, mailPage(3, { kind: "page", dto: page("P", "a", "r3") }, { disk: { kind: "file", rev: "r3" } }),
      applied(host.last("open").id, 3)));
    await rebound(ctx, 8, 2);
    client.receive(mail(8, KEY, mailPage(5, { kind: "page", dto: page("P", "external", "r5") }, { disk: { kind: "file", rev: "r5" } })));
    await tick();
    expect(doc.text("P")).not.toBe("external");
    unpin();
    await tick();
    expect(doc.text("P")).toBe("external");
  });

  it("a release during the rebind is not carried onto the reopened page", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const release = await opened(ctx, "P", 3);
    host.session = 8;
    const rebinding = client.rebind();
    release();
    await rebinding;
    await tick();
    expect([host.count("open"), client.isOpen("P"), client.names()]).toEqual([1, false, []]);
  });
});

describe("close and move edges", () => {
  it("mail after a close while the host keeps the page leaves a closed view (no close loop)", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const release = await opened(ctx, "P", 3);
    release();
    await tick();
    client.receive(mail(7, KEY, mailPage(3, { kind: "unchanged" }, { risk: true })));
    await tick();
    expect([client.isOpen("P"), host.count("close"), client.names()]).toEqual([false, 1, []]);
  });

  it("a close is never answered (model wClose): admitted, the view ends, and later input reopens and is sent", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    const release = await opened(ctx, "P", 3, "a", "r3");
    release();
    await tick();
    expect(host.count("close")).toBe(1);
    // No mail follows a close: the real host only unsubscribes (upClose).
    expect([client.isOpen("P"), client.busy("P"), client.names()]).toEqual([false, false, []]);
    const editing = client.acquire("P");
    doc.type("P", "later");
    client.noteEdit("P", "save-block");
    await tick();
    expect(host.count("open")).toBe(2);
    client.receive(mail(7, KEY, mailPage(3, { kind: "page", dto: page("P", "a", "r3") }, { disk: { kind: "file", rev: "r3" } }),
      applied(host.last("open").id, 3)));
    client.sendNow("P");
    await tick();
    expect(textOf(host.last("submit").dto)).toBe("later");
    editing();
  });

  it("keeps a page open while a version the host took from it is unpublished (J6); a true wait lets go", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    let publish: (published: boolean | null) => void = () => {};
    host.onWait = () => new Promise<boolean | null>((resolve) => { publish = resolve; });
    const release = await opened(ctx, "P", 3);
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(host.last("submit").id, 4)));
    release();
    await tick();
    expect([client.isOpen("P"), host.count("close"), host.last("wait").needs]).toEqual([true, 0, [{ key: KEY, version: 4 }]]);
    // A bounded wait passing is not publication: the page stays open.
    publish(null);
    await tick();
    expect([client.isOpen("P"), host.count("close")]).toEqual([true, 0]);
    publish(true);
    await tick();
    expect([host.count("close"), client.names()]).toEqual([1, []]);
  });

  it("a page whose taken version is unpublished lets go when the session ends (J6)", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    host.onWait = () => new Promise<boolean | null>(() => {});
    const release = await opened(ctx, "P", 3);
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(host.last("submit").id, 4)));
    release();
    client.forget("P");
    await tick();
    expect([client.isOpen("P"), host.count("close")]).toEqual([true, 0]);
    host.session = 8;
    await client.rebind();
    expect([client.names(), host.count("close")]).toEqual([[], 0]);
  });

  /** P took version 4 and its last view let go; each wait the host is asked
   * answers through `answers` (REVIEW-3b-P2b B1/R3 plants). */
  async function owing() {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    const answers: ((published: boolean | null) => void)[] = [];
    host.onWait = () => new Promise<boolean | null>((resolve) => { answers.push(resolve); });
    const release = await opened(ctx, "P", 3);
    doc.type("P", "ab");
    client.noteEdit("P", "save-block");
    client.sendNow("P");
    await tick();
    client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" }), took(host.last("submit").id, 4)));
    release();
    await tick();
    return { ...ctx, answers };
  }

  it("a false wait with no terminal notice is no publication: the page stays owed and the wait is asked again (B1)", async () => {
    const { vi } = await import("vitest");
    vi.useFakeTimers();
    try {
      const { host, client, answers } = await owing();
      expect([client.owes("P"), host.count("wait")]).toEqual([true, 1]);
      // The bridge's failed call (or a host that ended) answers false, with no notice.
      answers[0](false);
      await vi.advanceTimersByTimeAsync(0);
      expect([client.isOpen("P"), client.owes("P"), host.count("close")]).toEqual([true, true, 0]);
      await vi.advanceTimersByTimeAsync(5000);
      expect(host.count("wait")).toBe(2);
      answers[1](true);
      await vi.advanceTimersByTimeAsync(0);
      expect([client.owes("P"), host.count("close"), client.names()]).toEqual([false, 1, []]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("a false wait under an index-error notice keeps the page until the notice clears (B1)", async () => {
    const { vi } = await import("vitest");
    vi.useFakeTimers();
    try {
      const { host, client, answers } = await owing();
      client.receive({ ...mail(7, KEY, mailPage(4, { kind: "unchanged" })), notice: { ...NOTICE, indexError: true } });
      answers[0](false);
      await vi.advanceTimersByTimeAsync(5000);
      // The notice explains the false: no close, and no wait loop while it stands.
      expect([client.isOpen("P"), client.owes("P"), host.count("close"), host.count("wait")]).toEqual([true, true, 0, 1]);
      client.receive(mail(7, KEY, mailPage(4, { kind: "unchanged" })));
      await vi.advanceTimersByTimeAsync(0);
      expect(host.count("wait")).toBe(2);
      answers[1](true);
      await vi.advanceTimersByTimeAsync(0);
      expect([client.owes("P"), host.count("close")]).toEqual([false, 1]);
    } finally {
      vi.useRealTimers();
    }
  });

  // tine#1041: the host's departure answer says a need published or was left to
  // its draft, so it must not discharge the page's publication debt.
  it("a departure answer is no publication: the page stays owed until its own wait answers", async () => {
    const { host, client, answers } = await owing();
    let left: true | readonly string[] | undefined;
    void client.departure([{ key: KEY, version: 4 }]).then((answer) => { left = answer; });
    await tick();
    expect(host.last("wait")).toEqual({ cmd: "wait", needs: [{ key: KEY, version: 4 }], departure: true });
    answers[1](true);
    await tick();
    expect([left, client.owes("P"), client.isOpen("P"), host.count("close")]).toEqual([true, true, true, 0]);
    answers[0](true);
    await tick();
    expect([client.owes("P"), host.count("close")]).toEqual([false, 1]);
  });

  it("retirement settles a pending publication wait false and asks no more (R3)", async () => {
    const ctx = await setup();
    const { host, client } = ctx;
    const answers: ((published: boolean | null) => void)[] = [];
    host.onWait = () => new Promise<boolean | null>((resolve) => { answers.push(resolve); });
    let result: boolean | undefined;
    void client.published([{ key: KEY, version: 4 }]).then((published) => { result = published; });
    await tick();
    expect(host.count("wait")).toBe(1);
    client.retire();
    await tick();
    expect(result).toBe(false);
    answers[0](null);
    await tick();
    expect(host.count("wait")).toBe(1);
    // A late true never escapes a retired client, and a new call asks nothing.
    let late: boolean | undefined;
    void client.published([{ key: KEY, version: 4 }]).then((published) => { late = published; });
    await tick();
    expect([late, host.count("wait")]).toEqual([false, 1]);
  });

  it("a move the host does not admit restores both endpoints, clean, so no half is ever sent", async () => {
    const ctx = await setup();
    const { host, doc, client } = ctx;
    await opened(ctx, "A", 3, "x");
    await opened(ctx, "B", 4, "y");
    host.refuse = { reason: "not-admitted" };
    const answer = await client.move("A", "B", page("A", ""), page("B", "y\nx"), ["move-blocks"]);
    expect([answer.took, doc.text("A"), doc.text("B"), client.isDirty("A"), client.isDirty("B")])
      .toEqual([false, "x", "y", false, false]);
  });
});

describe("newer host text that waits while the page is edited", () => {
  const newer = (text: string) => mail(7, KEY, mailPage(5, { kind: "page", dto: page("P", text, "r5") }, { disk: { kind: "file", rev: "r5" } }));
  const note = { name: "P", kind: "page" as const, path: KEY, created: false, removed: false };

  it.each([false, true])("a later file note (removed: %s) does not displace it", async (removed) => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    const unpin = client.acquire("P", { pin: true });
    client.receive(newer("newest"));
    client.deferDelivery("P", { ...note, removed });
    unpin();
    expect(doc.text("P")).toBe("newest");
  });

  it("a removal note is kept when what waits is that the file is gone, so the page closes", async () => {
    const ctx = await setup();
    const { client } = ctx;
    await opened(ctx, "P", 3);
    const unpin = client.acquire("P", { pin: true });
    client.receive(mail(7, KEY, mailPage(5, { kind: "no-file" }, { disk: { kind: "no-file" } })));
    client.deferDelivery("P", { ...note, removed: true });
    const ran: boolean[] = [];
    unpin();
    client.drainReady(() => true, (change) => { ran.push(change.removed); });
    expect(ran).toEqual([true]);
  });

  it("Reload from disk installs it after such a note", async () => {
    const ctx = await setup();
    const { doc, client } = ctx;
    await opened(ctx, "P", 3);
    doc.pushHeld.add("P");
    client.receive(newer("newest"));
    client.deferDelivery("P", note);
    client.release("P", true);
    expect(doc.text("P")).toBe("newest");
  });
});
