// Test-only: a page host over a test's fake disk, for tests whose property is
// what reaches a file (or that nothing does). It answers the `page_*` commands
// as the native host's model does for one window: an Open reads the file (disk =
// buffer), a submit writes it, or after the file changed since the Open is a
// conflict that writes nothing; one that names no version is joined with the file
// as begun in two places, block by block (one on an older version is an error: the
// host joins it, which this stand-in cannot), a move on any but the current
// versions is refused, a discard rereads the file, a barrier on a conflicted
// or failed page (or whose file lacks the barrier's witness) fails, and such a
// page stays owed; a barrier that holds reports, as the host does, the version of
// the page's last own write (none for a page this host never wrote); with `retryFailed`, a failed write is retried first, as the
// host's backoff does. Not a test file itself.

import { vi } from "vitest";
import { backend } from "./interface/backend";
import type { TestHost } from "./document/host/wiring.test.support";
import type { EditKinds } from "./editKind";
import type { PageDto } from "./types";

export interface FakeDisk {
  /** The file at `key` (with its `rev`), or null when there is none. */
  read(key: string, name: string): PageDto | null;
  /** Write `dto` at `key`; returns the new revision. Throwing fails the save. */
  write(key: string, dto: PageDto, kinds: EditKinds): string;
}

interface Held {
  name: string; version: number; rev: string | null; conflict: boolean; failed: boolean;
  /** The text a failed write still owes its file (what the host retries), and
   *  the version it was taken at. */
  owed?: { dto: PageDto; kinds: EditKinds; version: number };
  /** The host's own-save watermark: the version and revision of its last write. */
  saved?: { version: number; rev: string };
}

export interface DiskHostOptions {
  /** Model the host's background retry of a failed write (its save backoff):
   *  a barrier on the page finds that retry already run, against the disk as
   *  it is now. Off, a failed page stays failed. */
  retryFailed?: boolean;
  /** Receives the call for "another program wrote the file at `key`": the host takes the bytes of a page it holds
   *  clean and mails them. A page the window has closed here takes no mail: its test reloads it as the watcher does. */
  outside?: (changed: (key: string) => void) => void;
}

/** Both texts of a page without an older one: the blocks of `mine`, then what only the file has. */
function begunTwice(mine: PageDto, file: PageDto): PageDto {
  const said = (blocks: PageDto["blocks"]): unknown => blocks.map(b => [b.raw, said(b.children)]);
  const mines = mine.blocks.map(b => JSON.stringify(said([b])));
  const more = file.blocks.filter(b => !mines.includes(JSON.stringify(said([b]))));
  return more.length ? { ...file, pre_block: mine.pre_block ?? file.pre_block, blocks: [...mine.blocks, ...more] } : mine;
}

export function installDiskHost(host: TestHost, disk: FakeDisk, options: DiskHostOptions = {}) {
  const b = backend();
  const held = new Map<string, Held>();
  let version = 0;
  const rev = (key: string, name: string) => disk.read(key, name)?.rev ?? null;
  const later = (fn: () => void) => queueMicrotask(fn);
  const view = (key: string, page: Held, dto: PageDto | null, text?: "unchanged") => ({
    version: page.version, conflict: page.conflict, risk: page.conflict,
    // What the host last observed on disk (a changed file shows as the conflict's disk).
    disk: (current => current === null ? { kind: "no-file" as const } : { kind: "file" as const, rev: current })(rev(key, page.name)),
    text: text === "unchanged" ? { kind: "unchanged" as const, rev: page.rev ?? undefined }
      : dto ? { kind: "page" as const, dto } : { kind: "no-file" as const },
  });
  const took = (id: number, key: string, state: Held, sent = state.version, joined: PageDto | null = null) =>
    later(() => host.deliver({ key, page: view(key, state, joined, joined ? undefined : "unchanged"),
    answer: { id, version: sent, took: true, outcome: { kind: "applied" } },
    notice: { conflictReported: state.conflict, saveError: state.failed, failures: state.failed ? 3 : 0 } }));
  // The host's retry of a failed write: as a submit would, a file changed
  // since the page's version conflicts instead of being written over.
  const retry = (key: string) => {
    const state = held.get(key);
    if (!state?.failed || !state.owed) return;
    if (rev(key, state.name) !== state.rev) { state.conflict = true; return; }
    try {
      state.rev = disk.write(key, state.owed.dto, state.owed.kinds);
      state.saved = { version: state.owed.version, rev: state.rev };
      state.failed = false;
      state.owed = undefined;
    } catch { /* still failing: the host keeps retrying */ }
  };
  options.outside?.((key) => {
    const state = held.get(key);
    if (!state) return;
    const dto = disk.read(key, state.name);
    Object.assign(state, { version: ++version, rev: dto?.rev ?? null });
    host.deliver({ key, page: view(key, state, dto), answer: null });
  });
  const spies = {
    open: vi.spyOn(b, "pageOpen").mockImplementation(async (_session, id, page) => {
      let key = page.path;
      if (key === null) {
        const resolved = await b.resolvePage(page.name, page.kind);
        if (resolved.kind === "alias") return { reason: "alias" as const, owners: resolved.owners };
        key = resolved.id;
      }
      const dto = disk.read(key, page.name);
      const state: Held = { name: page.name, version: ++version, rev: dto?.rev ?? null, conflict: false, failed: false };
      held.set(key, state);
      const at = key;
      later(() => host.deliver({ key: at, page: view(at, state, dto),
        answer: { id, version: state.version, took: false, outcome: { kind: "applied" } } }));
      return { key, path: key, baselineEntry: true };
    }),
    submit: vi.spyOn(b, "pageSubmit").mockImplementation(async (_session, id, key, dto, at, resolve, kinds) => {
      const state = held.get(key);
      if (!state) return { reason: "not-admitted" as const };
      const current = rev(key, state.name);
      if (!resolve && at !== null && at !== state.version) throw new Error(`${key}: typed on version ${at}, the page is at ${state.version}`);
      // A resolving submit (keep mine) writes over exactly the disk state the
      // conflict showed; anything else must be on the file as last seen.
      const changed = resolve
        ? (resolve.kind === "no-file" ? current !== null : resolve.rev !== current)
        : current !== state.rev;
      const sent = state.version = ++version;
      const file = !resolve && at === null && !changed ? disk.read(key, state.name) : null;
      const both = file ? begunTwice(dto, file) : dto;
      if (both !== dto) state.version = ++version;
      if (changed) state.conflict = true;
      else {
        // A newer text that reached the file supersedes what a failed write still owed.
        try {
          state.rev = disk.write(key, both, kinds);
          Object.assign(state, { conflict: false, failed: false, owed: undefined, saved: { version: state.version, rev: state.rev } });
        } catch { state.failed = true; state.owed = { dto: both, kinds, version: state.version }; }
      }
      took(id, key, state, sent, both === dto ? null : { ...both, rev: state.rev });
      return null;
    }),
    // A move on any but the current versions is refused whole (`Refusal::Stale`):
    // nothing is taken. Otherwise the host takes both texts, the receiver's
    // drafted first (STEP3 §8; the draft store is not modelled here), and each
    // half then publishes like a submit: receiver first, a file changed since
    // the Open conflicts that half, a failing write leaves it unsaved.
    move: vi.spyOn(b, "pageMove").mockImplementation(async (_session, id, source, receiver, kinds) => {
      const halves = [receiver, source].map(([key, dto, at]) => ({ key, dto, at, state: held.get(key) }));
      if (halves.some((half) => !half.state)) return { reason: "not-admitted" as const };
      if (halves.some((half) => half.at !== half.state!.version)) {
        for (const half of halves) later(() => host.deliver({ key: half.key, page: view(half.key, half.state!, null, "unchanged"),
          answer: { id, version: half.state!.version, took: false, outcome: { kind: "refused", reason: "stale" } } }));
        return null;
      }
      for (const half of halves) {
        const state = half.state!;
        state.version = ++version;
        if (rev(half.key, state.name) !== state.rev) state.conflict = true;
        else try {
          state.rev = disk.write(half.key, half.dto, kinds);
          // As a submit: a newer text that reached the file supersedes a failed write.
          Object.assign(state, { failed: false, owed: undefined, saved: { version: state.version, rev: state.rev } });
        } catch { state.failed = true; state.owed = { dto: half.dto, kinds, version: state.version }; }
      }
      for (const half of halves) took(id, half.key, half.state!);
      return null;
    }),
    // Discard (`RequestKind::Discard`): the buffer becomes the file's bytes at a
    // new version, clean; nothing is written and nothing stays owed.
    discard: vi.spyOn(b, "pageDiscard").mockImplementation(async (_session, id, key) => {
      const state = held.get(key);
      if (!state) return { reason: "not-admitted" as const };
      const dto = disk.read(key, state.name);
      Object.assign(state, { version: ++version, rev: dto?.rev ?? null, conflict: false, failed: false });
      later(() => host.deliver({ key, page: view(key, state, dto),
        answer: { id, version: state.version, took: false, outcome: { kind: "applied" } } }));
      return null;
    }),
    close: vi.spyOn(b, "pageClose").mockImplementation(async (_session, id, key) => {
      later(() => host.deliver({ key, page: null, answer: { id, version: 0, took: false, outcome: { kind: "applied" } } }));
      return null;
    }),
    // A witness (a block-ref target's id) must be in the published file's text.
    wait: vi.spyOn(b, "pageWait").mockImplementation(async (_session, needs) =>
      needs.map((need) => (options.retryFailed ? retry(need.key) : null, need)).every((need) => {
        const state = held.get(need.key);
        if (state && (state.conflict || state.failed)) return false;
        return !need.witness || JSON.stringify(state ? disk.read(need.key, state.name) : null).includes(need.witness);
      }) ? needs.flatMap(({ key }) => {
        const saved = held.get(key)?.saved;
        return saved ? [{ key, path: key, ...saved }] : [];
      }) : false),
    // A delete the host applies: the fake disk models the files a test saves,
    // not every page the test loaded, so a delete answers as for a file that exists.
    remove: vi.spyOn(b, "pageDelete").mockResolvedValue("applied"),
    removeFile: vi.spyOn(b, "pageDeleteFile").mockResolvedValue("applied"),
    // A page whose save failed or conflicted still owes its buffer to its file.
    owed: vi.spyOn(b, "pageOwed").mockImplementation(async (_session, paths) =>
      [...held].filter(([key, state]) => (state.conflict || state.failed) && (!paths || paths.includes(key)))
        .map(([key, state]) => ({ key, version: state.version }))),
    unsaved: vi.spyOn(b, "pageUnsaved").mockImplementation(async () =>
      [...held].filter(([, state]) => state.conflict || state.failed)
        .map(([key, state]) => ({ key, path: key, version: state.version, recovered: false, conflict: state.conflict, failing: state.failed, page: null }))),
  };
  return spies;
}
