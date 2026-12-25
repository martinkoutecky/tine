// Which pages hold typed text that is not proved to be in their file, and since
// when: the one record the "not saved" sign reads. An edit opens a record; a
// publication proof for a version that holds it is the only thing that closes it.
// No list of reasons: a send never answered, a refusal, a conflict, a disk step
// that never returns all leave the record standing. `HostClient` reports the
// events; `wiring.ts` reads the list.

/** The longest step one reading may add to the running time, so that the time
 * a computer slept does not count as time the text waited. */
const AWAKE_STEP_MS = 10_000;
/** Records per page before two neighbours are folded into one; only a page
 * whose sends keep going unanswered for hours gets near it. */
const RECORDS_MAX = 200;

/** A page with text not proved on disk, and the wall-clock time it was typed;
 * null when some of it was typed before this window could see it (a recovered
 * page, a window reload), so no time can be claimed. */
export interface Unwritten { name: string; since: number | null }

interface Record {
  /** The window's edit clock at the record's first edit: rises across page reopens. */
  seq: number;
  /** Running time and wall time of that edit. */
  born: number;
  at: number;
  /** The host version that took it, and the page key; null until taken. */
  version: number | null;
  key: string | null;
  /** A send left after the record: the next edit opens its own. */
  sealed: boolean;
}

export class Unproved {
  private readonly pages = new Map<string, Record[]>();
  /** Text no window edit explains: what the host already held unsaved when
   * this window asked (by key; when it was typed is unknown), and drafts a page
   * refused (by the piece of typing, so a new draft starts its own age). */
  private readonly held = new Map<string, { name: string; born: number; version: number; key: string }>();
  private drafts = new Map<object, { name: string; born: number; at: number }>();
  private awake = 0;
  private seen = Date.now();

  /** Advance the running time to now. O(1). */
  private tick(): number {
    const now = Date.now();
    this.awake += Math.min(Math.max(now - this.seen, 0), AWAKE_STEP_MS);
    this.seen = now;
    return this.awake;
  }

  /** An edit to `name`, at edit clock `seq`. O(1) amortised. */
  edited(name: string, seq: number): void {
    const born = this.tick();
    let records = this.pages.get(name);
    if (!records) this.pages.set(name, records = []);
    const last = records[records.length - 1];
    if (last && !last.sealed) return;
    records.push({ seq, born, at: this.seen, version: null, key: null, sealed: false });
    if (records.length > RECORDS_MAX) records.splice(records.length >> 1, 1);
  }

  /** A send of `name`'s text left. */
  sent(name: string): void {
    const last = this.pages.get(name)?.at(-1);
    if (last) last.sealed = true;
  }

  /** The host took the text of `name` as of edit clock `seq`, as `version` of `key`. */
  took(name: string, seq: number, version: number, key: string): void {
    for (const record of this.pages.get(name) ?? []) {
      if (record.seq <= seq && record.version === null) { record.version = version; record.key = key; }
    }
  }

  /** The host put the text of `name` as of edit clock `seq` among the kept
   * texts: it is not the page's any more. One not on disk yet is reported with
   * the kept texts (`refused`), whatever the page saves meanwhile. */
  setAside(name: string, seq: number): void {
    const rest = this.pages.get(name)?.filter((record) => record.seq > seq || record.version !== null) ?? [];
    if (rest.length) this.pages.set(name, rest); else this.pages.delete(name);
  }

  /** An edit after clock `before` was put back before the host saw it (a refused move). */
  cancel(name: string, before: number): void {
    const records = this.pages.get(name);
    if (!records || records.at(-1)!.seq <= before) return;
    records.pop();
    if (!records.length) this.pages.delete(name);
  }

  /** `version` of the page at `key` is in the file: everything up to it is too. */
  proved(key: string, version: number): void {
    for (const [name, records] of this.pages) {
      const rest = records.filter((record) => !(record.key === key && record.version !== null && record.version <= version));
      if (rest.length === records.length) continue;
      if (rest.length) this.pages.set(name, rest); else this.pages.delete(name);
    }
    const held = this.held.get(key);
    if (held && held.version <= version) this.held.delete(key);
  }

  /** The text of `name` typed by edit clock `seq` was given up (Use disk). */
  gaveUp(name: string, seq: number, key: string | null): void {
    const rest = this.pages.get(name)?.filter((record) => record.seq > seq) ?? [];
    this.forget(name, key);
    if (rest.length) this.pages.set(name, rest);
  }

  /** The text of `name` (at `key`) was given up: nothing is waiting. */
  forget(name: string, key: string | null): void {
    this.pages.delete(name);
    for (const [part, draft] of this.drafts) if (draft.name === name) this.drafts.delete(part);
    if (key !== null) this.held.delete(key);
  }

  rename(oldName: string, newName: string): void {
    const records = this.pages.get(oldName);
    if (!records) return;
    this.pages.delete(oldName);
    this.pages.set(newName, records);
  }

  clear(): void {
    this.pages.clear();
    this.held.clear();
    this.drafts.clear();
  }

  /** The host already holds `version` of `key`, unsaved, shown as `name`. */
  hold(key: string, name: string, version: number): void {
    const born = this.tick();
    if (!this.held.has(key)) this.held.set(key, { name, born, version, key });
  }

  /** The drafts pages hold that they refused, or were not given yet, and the
   * kept texts that only the running Tine has, now. O(drafts). */
  refused(drafts: readonly { page: string; parts: readonly object[] }[]): void {
    const born = this.tick();
    this.drafts = new Map(drafts.flatMap(({ page, parts }) => parts.map((part) => {
      const known = this.drafts.get(part);
      return [part, { name: page, born: known?.born ?? born, at: known?.at ?? this.seen }] as const;
    })));
  }

  /** Versions worth asking the host about: per page, the newest taken record
   * typed at least `age` ago. */
  asks(age: number): { key: string; version: number }[] {
    const limit = this.tick() - age;
    const asks: { key: string; version: number }[] = [];
    for (const records of this.pages.values()) {
      let taken: Record | undefined;
      for (const record of records) if (record.born <= limit && record.version !== null) taken = record;
      if (taken) asks.push({ key: taken.key!, version: taken.version! });
    }
    for (const held of this.held.values()) if (held.born <= limit) asks.push({ key: held.key, version: held.version });
    return asks;
  }

  /** Pages with text typed at least `age` ago and still unproved, one entry a
   * page, oldest first. `nameOfKey` names a host-held page this window loaded. */
  list(age: number, nameOfKey: (key: string) => string | null): Unwritten[] {
    const limit = this.tick() - age;
    const since = new Map<string, number | null>();
    const add = (name: string, born: number, at: number | null) => {
      if (born > limit) return;
      const known = since.get(name);
      since.set(name, known === undefined ? at : known === null || at === null ? null : Math.min(known, at));
    };
    for (const [name, records] of this.pages) add(name, records[0].born, records[0].at);
    for (const draft of this.drafts.values()) add(draft.name, draft.born, draft.at);
    for (const held of this.held.values()) add(nameOfKey(held.key) ?? held.name, held.born, null);
    // Unknown times are the oldest.
    return [...since].map(([name, at]) => ({ name, since: at })).sort((a, b) => (a.since ?? 0) - (b.since ?? 0));
  }
}
