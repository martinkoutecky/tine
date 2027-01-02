// What is done with a code block (chapter 03): the one that was pressed, or the one in which the cursor stands.
import { copyText } from "../../channel";
import { copyCode, openLanguages } from "../code";
import type { Command } from "./command";

export const code: readonly Command[] = [
  { name: "code/language", keys: [], opens: openLanguages },
  { name: "code/copy", keys: [], opens: copyCode },
  {
    name: "editor/copy-calculator-result",
    keys: [],
    result: (_, text) => copyText(text),
  },
];
