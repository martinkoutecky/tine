import { EditorView } from "@codemirror/view"; //~ library
import { core } from "../channel";
import type { Answer } from "../channel/generated/types"; //~ direction
import { Tab } from "../shell"; //~ direction
import { rows } from "./glass";

type Kept = { rows: number };

export function column(name: string): Kept {
  return { rows: rows(name) };
}

core.listen(() => core.wish("again")); //~ reaction
core.listen((accepted) => draw(accepted.revision));
core.listen(function () {
  tidy(); //~ reaction
});

function draw(revision: number): void {
  column(String(revision));
}

function tidy(): void {
  setTimeout(() => void core.wish("tidy"), 100);
}
