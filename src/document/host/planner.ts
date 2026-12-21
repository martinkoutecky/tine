// Planned multi-page sequences (STEP3-DESIGN §8): K sources into one receiver as
// a sequence of model moves.

import type { EditKinds } from "../../editKind";
import type { PageDto } from "../../types";
import type { Fold } from "../convert";
import type { Answered, HostClient } from "./client";
import type { PublishedNeed } from "../../interface/ipc.gen";

export interface SequenceStep {
  source: string; receiver: string; sourceDto: PageDto; receiverDto: PageDto;
  /** The roots the endpoints' projections folded into the pre-blocks both DTOs carry. */
  folds?: readonly [Fold | null, Fold | null];
}

export type SequenceOutcome =
  | { ok: true; completed: number; receiver: PublishedNeed | null }
  | { ok: false; completed: number; reason: "commit-failed" | "not-drained" | "refused"; pages: string[];
    refusal?: Answered["refusal"] };

/** Freeze the endpoints (awaiting their component commits), open and drain them,
 * plan the steps from the drained texts, and run each step as one move on the
 * versions the previous step's answers left. A refusal stops the sequence: the
 * completed steps stand, each endpoint keeps its latest authoritative state
 * through the ordinary answer rules, and the caller names what did not move.
 * Success carries the last step's receiver and its accepted version before
 * the endpoints are released. */
export async function runSequence(
  client: HostClient,
  endpoints: readonly string[],
  plan: (drained: ReadonlyMap<string, PageDto>) => SequenceStep[],
  kinds: EditKinds,
): Promise<SequenceOutcome> {
  const frozen = await client.freeze(endpoints);
  if (!frozen.ok) return { ok: false, completed: 0, reason: "commit-failed", pages: frozen.failed };
  // Pinned: a push arriving meanwhile is held, never installed under the plan
  // (the planned text would then be sent on its version over that change).
  const releases = endpoints.map((name) => client.acquire(name, { pin: true }));
  try {
    await client.drain(endpoints);
    const stuck = endpoints.filter((name) => !client.isOpen(name) || client.busy(name) || client.conflicted(name));
    if (stuck.length) return { ok: false, completed: 0, reason: "not-drained", pages: stuck };
    const drained = new Map(endpoints.map((name) => [name, client.doc.project(name)!.dto] as const));
    const steps = plan(drained);
    for (const [i, step] of steps.entries()) {
      const answer = await client.move(step.source, step.receiver, step.sourceDto, step.receiverDto, kinds, step.folds);
      if (!answer.took)
        return { ok: false, completed: i, reason: "refused", pages: steps.slice(i).map((rest) => rest.source),
          refusal: answer.refusal };
    }
    const last = steps.at(-1);
    const receiver = last ? client.needs([last.receiver])[0] ?? null : null;
    return { ok: true, completed: steps.length, receiver };
  } finally {
    for (const release of releases) release();
    frozen.unfreeze();
  }
}
