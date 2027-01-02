// Why a page can only be read (T14): above its title, and when a wish on it is refused. Why an embed is not shown (W14).
import type { Ends, ReadOnly } from "../channel";
import { say } from "../speech";

export const whyReadOnly = (why: ReadOnly): string => say("refused.ReadOnly", { why: because(why) });

/** null: it will be there soon. */
export const whyNotShown = (why: Ends): string | null => (why === "Waiting" ? null : say(`embed.${why}`));

function because(why: ReadOnly): string {
  if (typeof why === "string") return say(`readOnly.${why}`);
  if ("BreaksTine" in why) return say("readOnly.BreaksTine", { version: why.BreaksTine });
  if ("CannotRead" in why) return say("readOnly.CannotRead", { why: why.CannotRead });
  return say("readOnly.FileOf", { page: why.FileOf });
}
