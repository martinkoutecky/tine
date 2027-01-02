// What a link opens outside Tine. A note may come from anybody: before another program is started or a file opened, one sees
// the whole address, with all that would hide in it (chapter 03).
import type { OpenHow } from "../channel";
import { say } from "../speech";
import type { Frame } from "./frame";
import { ask } from "./parts";

/** Control and format characters, and spaces that look like none or like another, by their numbers. */
export const visible = (text: string): string =>
  text.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Co}\p{Cn}\p{Default_Ignorable_Code_Point}]|(?! )\p{Zs}/gu, (c) => `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}]`);

/** Without one it is the way to a file, seen from the graph. */
export const hasScheme = (address: string): boolean => /^[a-z][a-z0-9+.-]+:/i.test(address);

export async function askToOpen(frame: Frame, address: string): Promise<void> {
  const yes = await ask({ title: say("outside.ask"), text: say("outside.text", { address: visible(address) }), yes: say("outside.yes") });
  if (yes) frame.openAddress(address, true);
}

/** Confirms reading a PDF outside the graph before touching the file on disk (spec/11, spec/12). */
export async function askToOpenPdf(frame: Frame, address: string, shown: string, how: OpenHow): Promise<void> {
  const yes = await ask({ title: say("pdf.outsideAsk"), text: say("pdf.outsideText", { address: visible(shown) }), yes: say("pdf.outsideYes") });
  if (yes) frame.openAddress(address, true, how);
}

/** Re-confirms an outside PDF tab remembered from a previous run (spec/11 Closed). */
export async function askToOpenPdfApproval(frame: Frame, path: string): Promise<void> {
  const yes = await ask({ title: say("pdf.outsideAsk"), text: say("pdf.outsideText", { address: visible(path) }), yes: say("pdf.outsideYes") });
  if (yes) frame.core.tell({ ApproveOutsidePdf: path });
}
