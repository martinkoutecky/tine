import { openPrint } from "../print";
import type { Command } from "./command";

/** Print and PDF (chapter 15, row 88): print the current page or save it as a PDF file. */
export const print: readonly Command[] = [
  {
    name: "page/print",
    keys: ["mod+p"],
    page: (frame, name, _, pageId) => {
      openPrint(frame, name, pageId ?? null);
      return true;
    },
  },
];
