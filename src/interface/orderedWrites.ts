import { COMMAND_POLICY } from "../ipc.gen";

/** An ordered lane: `lane(cmd, issue)` for one call, `lane.joined` to join a
 *  batch. */
export interface OrderedLane {
  <T>(cmd: string, issue: () => Promise<T>): Promise<T>;
  /** PERF-FIXES D3: join `item` to the lane's last batch of `key` when nothing
   *  else entered the lane after it and it has not started, else start a new
   *  batch there. `issue` gets the batch's items in call order and answers
   *  each, so joining never moves a call past another one. A failure rejects
   *  every call of its batch. */
  joined<I, R>(key: string, item: I, issue: (items: I[]) => Promise<R[]>): Promise<R>;
}

/** A lane issues an ordered command only after the previous one in the
 *  lane settled (either way); the tail is taken synchronously, so the lane
 *  order is the call order. Any other command is issued at once. A failure
 *  rejects only its own call (or batch) and never jams the lane. Cost: O(1)
 *  per call. */
export function orderedLane(): OrderedLane {
  let tail: Promise<unknown> = Promise.resolve();
  let open: { key: string; items: unknown[]; run: Promise<unknown[]> } | null = null;
  const lane = <T>(cmd: string, issue: () => Promise<T>): Promise<T> => {
    if (!COMMAND_POLICY.ordered.has(cmd)) return issue();
    open = null;
    const run = tail.then(issue);
    tail = run.then(() => undefined, () => undefined);
    return run;
  };
  const joined = <I, R>(key: string, item: I, issue: (items: I[]) => Promise<R[]>): Promise<R> => {
    if (open?.key === key) {
      const index = open.items.push(item) - 1;
      return (open.run as Promise<R[]>).then((answers) => answers[index]);
    }
    const items: I[] = [item];
    const batch: { key: string; items: unknown[]; run: Promise<unknown[]> } = { key, items, run: Promise.resolve([]) };
    batch.run = tail.then(() => {
      if (open === batch) open = null;
      return issue(items);
    });
    open = batch;
    tail = batch.run.then(() => undefined, () => undefined);
    return (batch.run as Promise<R[]>).then((answers) => answers[0]);
  };
  return Object.assign(lane, { joined });
}
