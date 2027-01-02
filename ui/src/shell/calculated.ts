// The result beside a line of a calculator (chapter 03), or the mark of a line that has none. A press on a result copies it.
import { createEffect, createRoot } from "solid-js";
import { copyText, type Beside, type NoResult } from "../channel";
import { say } from "../speech";
import { submission } from "./parts";
import "./calculated.css";

/** Why a line has no result, in the user's words. */
const why = (no: NoResult): string => {
  if (no === "Fixed") return say("calculated.fixed");
  if (no === "NoNumber") return say("calculated.noNumber");
  if (no === "TooLarge") return say("calculated.tooLarge");
  if ("Comma" in no) return no.Comma === null ? say("calculated.comma") : say("calculated.commaFor", { number: no.Comma });
  if ("NamedInVain" in no) return say("calculated.inVain", { name: no.NamedInVain[0], line: String(no.NamedInVain[1]) });
  return say("NoSuchName" in no ? "calculated.noName" : "calculated.notRead");
};

/** As long as the word stands that says it is done. */
const SEEN = 1500;
/** As long as a line is read. */
const READ = 6000;

export function drawCalculated({ beside }: { readonly beside: Beside }, box: HTMLElement, isHigh: (pixels: number) => void): () => void {
  if (beside === "Nothing") return () => {}; // none is told for such a line
  box.classList.add("calculated");
  const words = document.createElement("span");
  let done: ReturnType<typeof setTimeout> | undefined;
  let stop = (): void => {};
  const says = (said: string, long: number): void => {
    words.dataset["said"] = said;
    clearTimeout(done);
    done = setTimeout(() => delete words.dataset["said"], long);
  };
  if ("Result" in beside) {
    const result = beside.Result;
    words.className = "result";
    words.textContent = result;
    stop = createRoot((end) => {
      createEffect(() => void (words.title = say("calculated.copy")));
      const submit = submission();
      words.addEventListener("click", () => submit(() => copyText(result), () => says(say("calculated.copied"), SEEN)));
      return end;
    });
  } else {
    words.className = "unmet";
    words.textContent = "?";
    words.addEventListener("click", () => says(words.title, READ)); // where one can't point at it
    words.setAttribute("role", "img");
    stop = createRoot((end) => {
      createEffect(() => {
        words.title = why(beside.Marked);
        words.setAttribute("aria-label", words.title);
      });
      return end;
    });
  }
  // the editor hears nothing of a press on it: the cursor stays where it is
  words.addEventListener("mousedown", (e) => {
    e.preventDefault();
    e.stopPropagation();
  });
  box.append(words);
  const seen = new ResizeObserver(() => words.offsetHeight && isHigh(words.offsetHeight));
  seen.observe(words);
  return () => (stop(), clearTimeout(done), seen.disconnect());
}
