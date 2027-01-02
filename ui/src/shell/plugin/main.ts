// The page of the hidden window in which one plugin runs (design/23-plugins.md, "Where it runs"). It holds the locked frame and
// hands on between it and the app; the next thing from the frame is asked for only when the app has taken the last.
import { type OfPlugin, pluginFrame, pluginReady, pluginSays, type ToPlugin } from "../../channel";

const frame = document.createElement("iframe");
frame.setAttribute("sandbox", "allow-scripts");
const tell = (what: ToPlugin): void => frame.contentWindow?.postMessage(what, "*"); // it has no origin that could be named

const early: string[] = [];
let hears = (line: string): void => void early.push(line);
const program = pluginReady((line) => hears(line));

addEventListener("message", (e: MessageEvent<"stands" | OfPlugin>) => {
  if (e.source !== frame.contentWindow) return;
  if (e.data !== "stands") return void pluginSays(e.data).then(() => tell({ taken: true }), () => undefined);
  void program.then((text) => {
    if (text === null) return; // it was ended before it began
    tell({ program: text });
    hears = (line) => tell({ line });
    early.splice(0).forEach(hears);
  });
});
frame.src = pluginFrame();
document.body.append(frame);
