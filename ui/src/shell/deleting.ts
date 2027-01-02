// Deleting a page (chapter 04): asked for by its menu or by a command; the core does it, and Undo takes it back.
import { say } from "../speech";
import type { PageName } from "../channel";
import { said } from "../surface";
import type { Frame } from "./frame";
import { ask } from "./parts";

/** What is deleted is the page as it stood when the question came up; what has changed since is told (`HadChanged`), and if the name means another file by then, or two, nothing is done. */
export async function deletePage(frame: Frame, name: PageName): Promise<boolean> {
  const would = await frame.window.wouldDelete(name, frame.signal);
  if (!would) return false;
  const { page, called, print, is_unsaved } = would;
  const text = say("page.deleteText") + (is_unsaved ? ` ${say("page.deleteUnsaved")}` : "");
  return ask({ title: say("page.deleteAsk", { page: said(called) }), text, yes: say("page.deleteYes"), harms: true }, () => frame.window.accept({ DeletePage: { page, print, called } }));
}
