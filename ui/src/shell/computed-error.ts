import type { Answer, Wrong } from "../channel";
import { say, sayNumber } from "../speech";
import { said } from "../surface";

export function reasonFor(why: Wrong): string {
  if (typeof why === "string") return say(`computed.${why}`);
  if ("Unread" in why) {
    const error = why.Unread;
    if (typeof error === "string") return say(`computed.${error}`);
    return say("NotClosed" in error ? "computed.NotClosed" : "computed.Unexpected");
  }
  if ("NoColumn" in why) return say("computed.NoColumn", { name: said(why.NoColumn) });
  if ("NoFormula" in why) return say("computed.NoFormula", { name: said(why.NoFormula) });
  if ("Circle" in why) return say("computed.Circle", { name: said(why.Circle) });
  if ("NoFunction" in why) return say("computed.NoFunction", { name: why.NoFunction });
  if ("Kind" in why) return say("computed.Kind", { name: why.Kind });
  return say("computed.NoSpan", { name: why.NoSpan });
}

/** Said beside an answer whose filter keeps all, as it is wrong in some row. */
export function filterOff(answer: Answer | null): string | null {
  const why = answer?.arranged?.filter_off;
  return why ? say("computed.off", { reason: reasonFor(why) }) : null;
}
/** Said beside an answer from which a filter takes some: else who has forgotten it misses them. */
export function filterOn(answer: Answer | null): string | null {
  const arranged = answer?.arranged;
  return arranged && arranged.unfiltered !== null ? say("computed.on", { n: sayNumber(arranged.matches), of: sayNumber(arranged.unfiltered) }) : null;
}
