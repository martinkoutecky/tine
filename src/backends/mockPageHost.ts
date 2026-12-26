import type { PageMail } from "../interface/ipc.gen";
import type { PageRefusal, PublishedRevision } from "../interface/ipc.gen";
import { RetiredGraph, type MockGraph, type MockGraphSession } from "./mockGraph";
import type { Backend } from "../interface";

/** The graph a mock page host writes: the browser core's memory graph (`mockGraph.ts`). */
export type PageHostGraph = Pick<MockGraph, "current" | "reset">;

/** The browser mock's page host: one window, every request answered at once.
 * A submit writes through the browser core (ADR 0081), so a later read or Open
 * answers the saved text, until a window reload reopens the fixture graph. The
 * host keeps only the mail's listeners. Answers arrive as page mail after the command
 * returns, as from the native host. Tests that need refusals or held answers
 * use the host fakes instead.
 *
 * - A file's revision is the session and the core's version of the file, read
 *   when it is named (the core's page reads carry none). Open, submit mail, the
 *   publication wait and the exact deletion all name it; the core refuses a
 *   deletion typed on a version it has moved past.
 * - A request captures its graph session when it starts and makes every graph
 *   call through it: after a window reload, a pending one refuses and sends no mail.
 * - The preview writes one page per request (ADR 0081 Decision 4): a
 *   cross-page move is refused before either endpoint is written. */
export function mockPageHost(graph: PageHostGraph, refusal: () => string) {
  const listeners = new Set<(mail: PageMail) => void>();
  const notice = { failures: 0, saveError: false, operation: null, osError: null, draftError: false, dropped: false, conflictReported: false, custodyError: false,
    indexError: false, observeError: false, twin: null, taken: [] };
  let nextId = 1;
  const NOT_ADMITTED: PageRefusal = { reason: "not-admitted" };
  const revision = (s: MockGraphSession, version: number) => `preview-${s.session}-${version}`;
  const dayProposals = new Map<string, number>();
  /** Run a request of session `s`; `outcome` once a reload retired `s`. */
  const request = <T>(outcome: T, run: (s: MockGraphSession) => Promise<T>) =>
    run(graph.current()).catch((error: unknown) => { if (error instanceof RetiredGraph) return outcome; throw error; });
  /** Send session `s`'s mail (answering `id`, or unanswered): whether it went, as it does unless a reload retired `s`. */
  const send = (s: MockGraphSession, key: string, page: NonNullable<PageMail["page"]>, id: number | null, took = false) =>
    new Promise<boolean>(resolve => queueMicrotask(() => {
      if (s.retired) return resolve(false);
      const answer = id === null ? null : { id, version: page.version, took, outcome: { kind: "applied" as const } };
      for (const listener of listeners) listener({ session: s.session, key, path: key, page, answer, notice });
      resolve(true);
    }));
  const view = async (s: MockGraphSession, key: string): Promise<NonNullable<PageMail["page"]>> => {
    const { page, version } = await s.page(key);
    const rev = revision(s, version);
    return { version, conflict: false, risk: false,
      disk: page ? { kind: "file", rev } : { kind: "no-file" },
      text: page ? { kind: "page", dto: { ...page, rev } } : { kind: "no-file" } };
  };
  const admit = (id: number) => { nextId = Math.max(nextId, id + 1); };
  return {
    async createWrittenPage(name) {
      const session = graph.current();
      const { applyGraphAnswers } = await import("../graphAnswers");
      const [page, change] = await session.createWrittenPage(name);
      if (session.retired) throw new RetiredGraph();
      if (change) applyGraphAnswers(change);
      return page;
    },
    async pageWindowReloaded() { graph.reset(); dayProposals.clear(); return { session: graph.current().session, nextId }; },
    async pageOpen(_session, id, page) {
      admit(id);
      return request(NOT_ADMITTED, async (s) => {
        let path = page.path, proposed = false;
        if (page.proposalDay !== undefined) {
          const answer = await s.journalDay(page.proposalDay);
          proposed = answer.journal!.proposed;
          // As on the native host: the proposal, or the file that took the day since.
          if (!answer.page || (proposed && answer.page.id !== path)) return NOT_ADMITTED;
          path = answer.page.id;
        }
        if (path === null) {
          const resolved = await s.resolve(page.name, page.kind);
          if (resolved.kind === "alias") return { reason: "alias" as const, owners: resolved.owners };
          path = resolved.id;
        }
        if (!await send(s, path, await view(s, path), id)) return NOT_ADMITTED;
        if (proposed) dayProposals.set(path, page.proposalDay!);
        return { key: path, path, baselineEntry: true };
      });
    },
    async pageSubmit(_session, id, key, dto) {
      admit(id);
      return request(NOT_ADMITTED, async (s) => {
        const took = await s.submit(key, dto, dayProposals.get(key));
        if ("refused" in took) return took.refused;
        if (!s.retired) dayProposals.delete(key);
        const rev = revision(s, took.version);
        const page = took.exact ? { version: took.version, conflict: false, risk: false, text: { kind: "unchanged" as const, rev } } : await view(s, key);
        return await send(s, key, page, id, true)
          ? null : NOT_ADMITTED;
      });
    },
    // Refused before either submit, so no half of a move is ever written.
    async pageMove(_session, id, _source, _receiver) {
      admit(id);
      return { reason: "failed", message: refusal() } satisfies PageRefusal;
    },
    async pageDiscard(_session, id, key) {
      admit(id);
      return request(NOT_ADMITTED, async (s) => await send(s, key, await view(s, key), id) ? null : NOT_ADMITTED);
    },
    // The preview never takes words out of a page.
    async pageAnswerTaken() { return NOT_ADMITTED; },
    // A close is never answered (model upClose), as on the native host.
    async pageClose(_session, id, key) { admit(id); dayProposals.delete(key); return null; },
    // The core resolves and deletes in one call: only the name's one claimant,
    // so another file of the same name (a Markdown and an Org page, a day's
    // two journals) is never taken.
    async pageDelete(_session, name, kind, expectedPath) {
      return request("refused" as const, (s) => s.deleteName(name, kind, expectedPath));
    },
    async pageDeleteFile(_session, path, baseRev) {
      const [, session, version] = /^preview-(\d+)-(\d+)$/.exec(baseRev) ?? [];
      return request("refused" as const, async (s) =>
        Number(session) === s.session ? s.deleteFile(path, Number(version)) : "refused");
    },
    async pageWait(_session, needs) {
      return request<Awaited<ReturnType<Backend["pageWait"]>>>(false, async (s) => {
        const published: PublishedRevision[] = [];
        for (const { key, version: needed } of needs) {
          const { page, version } = await s.page(key);
          if (version >= needed) published.push({ key, path: key, version, rev: page ? revision(s, version) : null });
        }
        return published;
      });
    },
    async pageSaveNow() {},
    async pageOwed() { return []; },
    async pageUnsaved() { return []; },
    async pageDraftsRetry() {},
    /** The preview's stand-in for the desktop's file watcher, which scripts
     * drive (`scripts/repro-carry-blur.mjs`): another program writes `text`
     * to `path`, the core recaptures it, and the window gets the new text as
     * unanswered page mail, as from a native external change. */
    async externalWrite(path: string, text: string) {
      await request(false, async (s) => { await s.write(path, text); return send(s, path, await view(s, path), null); });
    },
    async onPageMail(cb) { listeners.add(cb); return () => { listeners.delete(cb); }; },
    async onGraphOpenWaiting() { return () => {}; },
    async onGraphOpenOwnerWaiting() { return () => {}; },
  } satisfies Partial<Backend> & Record<"externalWrite", unknown>;
}
