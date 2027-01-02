// A text that a button puts on the clipboard. The core hears of it: what was cut before is not there any more.
let hears: () => void = () => {};
export const whenCopied = (told: () => void): void => void (hears = told);

let failed: () => void = () => {};
export const whenNotCopied = (tell: () => void): void => void (failed = tell);

/** The clipboard can refuse synchronously too (including when there is no clipboard). */
export async function copyText(text: string, refused: () => void = failed): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    refused();
    return false;
  }
  hears();
  return true;
}
