import { afterEach, beforeAll, expect, it } from "vitest";
import { render } from "solid-js/web";
import { initParser } from "../text/parse";
import { audioPlayer, setAudioPlayer } from "../ui";
import { AstBody } from "./body";

// The name of web media is its file name as people write it, on the wide player and on the button that stands for a
// source that does not play. One that does not decode stays as written; a stored file's name is decoded elsewhere.
beforeAll(() => initParser());
afterEach(() => { setAudioPlayer(null); document.body.replaceChildren(); });
it.each([
  ["https://example.org/a/My%20Talk%20%C3%A9.mp3", "My Talk é.mp3"],
  ["https://example.org/a/100%.mp3", "100%.mp3"],
  ["https://example.org/a/plain.mp3", "plain.mp3"],
  ["https://example.org/a%20b/plain.mp3", "plain.mp3"],
])("%s", (address, name) => {
  const root = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <AstBody raw={`![](${address})`} />, root);
  root.querySelector<HTMLButtonElement>(".media-audio-widen")!.click();
  expect(audioPlayer()?.name).toBe(name);
  root.querySelector("audio")!.dispatchEvent(new Event("error"));
  expect(root.querySelector(".media-chip")?.textContent).toBe(`♪${name}`);
  dispose();
});
