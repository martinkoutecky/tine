import { readFileSync, readdirSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { HELP_ITEMS } from "./HelpShortcuts";

const sources = (dir: string): string[] => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
  const path = `${dir}/${entry.name}`;
  if (entry.isDirectory()) return sources(path);
  return /\.(tsx?|md)$/.test(entry.name) && !/\.test\./.test(entry.name) ? [path] : [];
});

describe("links to the repository's files", () => {
  it("names the documentation of Help through HEAD", () => {
    const docs = HELP_ITEMS.flatMap((item) => ("href" in item ? [item.href] : [])).find((href) => href.includes("FEATURES.md"));
    expect(docs).toContain("/blob/HEAD/");
  });

  it("name no branch but HEAD or master, in the app and the Guide", () => {
    const stray = [...sources("src"), ...sources("crates/tine-ops/src/guide/templates")].flatMap((path) =>
      [...readFileSync(path, "utf8").matchAll(/martinkoutecky\/tine\/blob\/([^/\s)]+)\/|\$\{REPO\}\/blob\/([^/\s`]+)\//g)]
        .map((match) => match[1] ?? match[2])
        .filter((branch) => branch !== "HEAD" && branch !== "master")
        .map((branch) => `${path}: ${branch}`));
    expect(stray).toEqual([]);
  });
});
