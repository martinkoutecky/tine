// What stands at the right of a code block's first line (chapter 03): a button that copies the code, and where no language is
// named one that asks for it; a language that is named is pressed itself. What they do is commands: `code/copy`, `code/language`.
import { copyText } from "../channel";
import { say } from "../speech";
import type { Aim, Column } from "../surface";
import type { Do } from "./do";
import { languagesFor, wordsOfLanguage } from "./offers";
import { openPicker } from "./parts";
import "./code.css";

export function drawCode({ asks_language }: { readonly asks_language: boolean }, box: HTMLElement): () => void {
  box.classList.add("code-tools");
  const button = (does: "copy" | "language", words: string): void => {
    const made = document.createElement("button");
    made.dataset["does"] = does;
    made.tabIndex = -1;
    made.title = made.ariaLabel = words;
    made.dataset["name"] = say(does === "copy" ? "code.copyShort" : "code.languageShort");
    box.append(made);
  };
  if (asks_language) button("language", say("code.language"));
  button("copy", say("code.copy"));
  return () => {};
}

/** As long as the word stands that says it is done. */
const SEEN = 1500;

/** The name of the language was pressed, or one of the buttons. */
export function pressCode(all: Do, column: Column, aim: Aim, { target }: MouseEvent): void {
  const copy = target instanceof Element ? target.closest<HTMLElement>("[data-does=copy]") : null;
  // once the button is let go, or that would choose what the list then has under it
  if (!copy) return window.addEventListener("mouseup", () => void all.run("code/language", { column, aim }), { once: true });
  void Promise.resolve(all.run("code/copy", { column, aim })).then((isDone) => {
    if (!isDone) return;
    copy.dataset["said"] = say("code.copied");
    setTimeout(() => delete copy.dataset["said"], SEEN);
  });
}

export function copyCode(column: Column, { on }: Aim): false | Promise<boolean> {
  const text = on && column.inRow.codeIn(on);
  if (text === null) return false;
  return copyText(text);
}

/** Any other word can be typed. */
export function openLanguages(column: Column, aim: Aim): false | Promise<boolean> {
  const code = aim.on?.code;
  if (!code?.takes_language) return false;
  const { language: now, first } = code;
  return new Promise((answer) => {
    const sets = (language: string): void => answer(language === now || column.act({ what: () => ({ SetLanguage: { letters: first.letters, language } }) }, aim));
    openPicker<string>({
      hint: say("code.language"),
      entries: (typed) => {
        const [word = ""] = typed.trim().split(/[\s,{`]/);
        const fits = languagesFor(word);
        if (!word) return ["", ...fits];
        return fits.includes(word) ? [word, ...fits.filter((name) => name !== word)] : [...fits, word];
      },
      draw: (name) => document.createTextNode(wordsOfLanguage(name)),
      pick: sets,
      none: () => "",
      closed: () => answer(false),
    });
  });
}
