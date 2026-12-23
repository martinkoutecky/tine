import { afterEach, beforeAll, expect, it } from "vitest";
import { render } from "solid-js/web";
import { initParser, parseBlock } from "../text/parse";
import { renderBlocks } from "../render/body";
import { renderRawHtml, renderSanitizedHtml } from "../render/rawHtml";
import { QuickShareFailure, QuickShareBanner } from "./viewer";
import { QuickShareError } from "./quickShare";
import { BrowserCoreLoadError } from "../interface/browserCoreError";
import { QUICK_SHARE_SNAPSHOT } from "../interface/publishedFlags";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); document.body.replaceChildren(); document.querySelector('meta[name="tine-published"]')?.remove(); });
beforeAll(() => initParser());
function mount(node: () => import("solid-js").JSX.Element) {
  const root = document.createElement("div"); document.body.append(root);
  dispose = render(node, root); return root;
}
function shareMode() {
  const meta = document.createElement("meta"); meta.name = "tine-published"; meta.content = QUICK_SHARE_SNAPSHOT; document.head.append(meta);
}
it.each(["bad-link", "unsupported-browser", "not-found", "unreachable", "too-large", "not-a-share", "newer-viewer", "unauthentic", "invalid", "blocked"] as const)("explains %s without reflecting exception details", (reason) => {
  const root = mount(() => <QuickShareFailure error={new QuickShareError(reason, "SECRET-FRAGMENT")} />);
  expect(root.querySelector('[role="alert"]')?.textContent).toBeTruthy();
  expect(root.textContent).not.toContain("SECRET-FRAGMENT");
  if (reason === "unsupported-browser") expect(root.textContent).toContain("Firefox");
});
it("marks the reader as user content and offers a secret-free abuse contact", () => {
  const root = mount(() => <QuickShareBanner />);
  expect(root.textContent).toContain("User content");
  expect(root.querySelector("a")?.getAttribute("href")).toBe("mailto:support@tine.page");
});
it("reports core startup failure without reflecting its transport error", () => {
  const root = mount(() => <QuickShareFailure error={new BrowserCoreLoadError("SECRET-FRAGMENT")} />);
  expect(root.querySelector('[role="alert"]')?.textContent).toContain("could not start the graph engine");
  expect(root.textContent).not.toContain("SECRET-FRAGMENT");
});
it("turns Markdown, raw HTML and macro media into placeholders and links before mounting resources", () => {
  shareMode();
  const raw = '![photo](https://remote.example/photo.png) ![local](../assets/local.png) [file](../assets/a.pdf) [attachment](../assets/report.txt)\n\n{{youtube dQw4w9WgXcQ}}\n\n<iframe src="https://remote.example/frame"></iframe>\n\n<img src="https://remote.example/raw.png">';
  const root = mount(() => renderBlocks(parseBlock(raw, false)));
  expect(root.querySelector("img,iframe,video,audio,source")).toBeNull();
  expect(root.textContent).toContain("remote.example");
  expect(root.textContent).toContain("local.png");
  expect(root.textContent).toContain("report.txt — not included");
  expect(root.textContent).toContain("not included");
  expect(root.querySelector('a[href^="https://"]')).toBeTruthy();
});
it.each([renderRawHtml, renderSanitizedHtml])("suppresses raw and macro-expanded HTML resources before live insertion", (renderer) => {
  shareMode();
  const root = mount(() => renderer('<div><img src="https://remote.example/raw.png"><img src="../assets/raw.png"><img src="file:///home/example/local-photo.png"></div>'));
  expect(root.querySelector("img")).toBeNull();
  expect(root.textContent).toContain("remote.example");
  expect(root.textContent).toContain("not included");
  expect(root.textContent).toContain("local-photo.png — not included");
});
it("names a file that is not included as people write it, in Markdown and in HTML", () => {
  shareMode();
  const text = mount(() => <>{renderBlocks(parseBlock("![](../assets/My%20Talk%20%C3%A9.png) ![](../assets/100%.png)", false))}
    {renderRawHtml('<img src="../assets/raw%20photo.png">')}</>).textContent;
  expect(text).toContain("My Talk é.png — not included");
  expect(text).toContain("100%.png — not included");
  expect(text).toContain("raw photo.png — not included");
});
