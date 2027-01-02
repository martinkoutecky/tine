// What Tine is: which version, by which licence, what it sends. It stands in Help and in the settings alike (chapter 18).
import { Action } from "./parts";
import { copyText } from "../channel";
import { createSignal, type JSX } from "solid-js";
import { say } from "../speech";
import "./about.css";

export function About(props: { readonly version: string }): JSX.Element {
  const [copied, setCopied] = createSignal(false);
  return (
    <article class="prose about-tine">
      <p class="version">
        <strong>{say("help.about.version", { version: props.version })}</strong>{" "}
        <Action type="button" does={() => { setCopied(false); return copyText(props.version); }} accepted={() => setCopied(true)}>{say(copied() ? "help.about.copied" : "help.about.copy")}</Action>
      </p>
      <p>{say("help.about.licence")}</p><p>{say("help.about.privacy")}</p><p class="quiet">{say("help.about.links")}</p>
    </article>
  );
}
