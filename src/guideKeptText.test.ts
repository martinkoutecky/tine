// The Guide says what becomes of text that waits for a button (docs/adr/0084).
import { readFileSync } from "node:fs";
import { expect, it } from "vitest";

const page = (name: string) => readFileSync(`crates/tine-ops/src/guide/templates/${name}.md`, "utf8");

it("the Guide says which typed texts are kept, where, how they end, and where they are listed", () => {
  expect(page("files-external-edits-backups")).toMatch(/a reply to a comment, a Quick Capture with its title, a formula, a query edited as text, and custom CSS[^\n]*never to your graph[^\n]*at most once a second[^\n]*\*\*Unsaved work\*\*[^\n]*never puts it on a page by itself/);
  expect(page("tips")).toMatch(/\*\*Cancel\*\* throws the draft away\. \*\*Escape\*\*, Back on a phone, or a click elsewhere closes the box and keeps/);
  expect(page("quick-capture")).toMatch(/\*\*Esc\*\* and \*\*Ctrl\+W\*\*[^\n]*hide the box and keep them too[^\n]*Only filing the capture or \*\*Throw away\*\*/);
  expect(page("quick-capture")).not.toContain("clears an unsubmitted draft");
  expect(page("customize-look")).toContain("are not applied until you save");
});
