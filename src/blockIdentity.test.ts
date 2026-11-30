import { beforeAll, describe, expect, it } from "vitest";
import { acceptedBlockIdentityClaims, blockDtoExternalId } from "./blockIdentity";
import { initParser } from "./render/parse";

describe("blockDtoExternalId", () => {
  const cases: Array<[string, [string, string][] | undefined, string]> = [
    ["Markdown id::", [["id", "markdown-authored"]], "markdown-authored"],
    ["Org :id:", [["id", "org-authored"]], "org-authored"],
    ["case-insensitive property key", [["ID", "case-authored"]], "case-authored"],
    ["empty authored value", [["Id", "   "]], "runtime-id"],
    ["id-less block", undefined, "runtime-id"],
  ];

  it.each(cases)("uses %s when available", (_case, properties, expected) => {
    expect(blockDtoExternalId({ id: "runtime-id", properties })).toBe(expected);
  });
});

describe("acceptedBlockIdentityClaims", () => {
  beforeAll(async () => {
    await initParser();
  });

  // Paste, cut and redo check every loaded block's claims; an id holding a long whitespace run is read in time
  // linear in it (a regex trim took about 1 s at 32K spaces).
  it.each(["md", "org"] as const)("reads a %s id with a 64K whitespace run in time linear in it", (format) => {
    const id = `x${" ".repeat(65_536)}y`;
    const raw = format === "org" ? `T\n:PROPERTIES:\n:id: ${id}\n:END:` : `T\nid:: ${id}`;
    const started = performance.now();
    const claims = acceptedBlockIdentityClaims(raw, format);
    const elapsed = performance.now() - started;
    expect(claims).toEqual([id]);
    expect(elapsed).toBeLessThan(250);
  });
});
