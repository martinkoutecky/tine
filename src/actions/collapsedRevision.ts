import { createMemo, untrack, type Accessor } from "solid-js";
import { graphEpoch } from "../graphSession";
import { bindingIdentity } from "../binding";
import { answerCurrent, type Stamp } from "../changeKeys";

/** A collapsed section keeps its last answer, with explicit freshness. Opening
 * exposes the accumulated revision once. */
export function createCollapsedRevision(revision: Accessor<string>, collapsed: Accessor<boolean>, identity: Accessor<string>) {
  const identityScope = () => `${bindingIdentity()}\0${graphEpoch()}\0${identity()}`;
  const live = createMemo(() => `${identityScope()}\0${revision()}`);
  let scope = untrack(identityScope);
  const frozen = createMemo((previous: string | undefined) => {
    const current = live();
    const nextScope = identityScope();
    const same = scope === nextScope;
    scope = nextScope;
    return collapsed() && same && previous !== undefined ? previous : current;
  });
  return { revision: frozen, stale: (shown: Stamp | undefined, floor: bigint) => collapsed() && !!shown && !answerCurrent(shown, floor) };
}
