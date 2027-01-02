// Links for other programs (chapter 16). The core writes and reads them: `doors/links.rs`.
import { type LinkTo, linkTo } from "../channel";
import { say } from "../speech";
import type { Aim, Column } from "../surface";
import type { Frame } from "./frame";

export async function copyExternalLink(frame: Frame, to: LinkTo): Promise<boolean> {
  try {
    const url = await linkTo(to);
    if ((await frame.window.clipboard.put({ text: url, clip: null })) !== false) {
      if (typeof to === "object" && "Page" in to && !url.includes("?graph=")) frame.tell(say("links.anyGraph"), "withAPress");
      return true;
    }
    frame.tell(say("notice.notCopied"), "withAPress");
  } catch (why) {
    frame.tell(String(why), "withAPress");
  }
  return false;
}

/** Its `id::` comes first, as for a reference. */
export async function copyBlockLink(frame: Frame, column: Column, aim: Aim): Promise<boolean> {
  const ids = aim.whole?.blocks.length === 1 ? await column.transfer.idsOf(aim) : [];
  if (ids.length === 1) return copyExternalLink(frame, { Block: ids[0]! });
  frame.tell(say("links.oneBlock"), "withAPress");
  return true;
}
