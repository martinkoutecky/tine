// The share viewer's page gets its publication mark from the core's constants when the viewer is built.
import { readFileSync } from "node:fs";
import { resolveConfig } from "vite";
import { expect, it } from "vitest";
import { QUICK_SHARE_SNAPSHOT } from "../interface/publishedFlags";

const read = (file: string) => readFileSync(new URL(`../../${file}`, import.meta.url), "utf8");

async function buildPage(html: string): Promise<{ base: string; page: string }> {
  const config = await resolveConfig({ configFile: new URL("../../vite.config.ts", import.meta.url).pathname, mode: "quick-share" }, "build");
  const { handler } = config.plugins.find(plugin => plugin.name === "quick-share-route")!.transformIndexHtml as unknown as { handler(html: string): string };
  // Vite itself fills %BASE_URL% before the route plugin sees the page.
  return { base: config.base, page: handler(html.replaceAll("%BASE_URL%", config.base)) };
}

it("builds a page that says it is the share viewer, at the address of the share generation the core writes", async () => {
  const { base, page } = await buildPage(read("quick-share.html"));
  expect(page).not.toMatch(/%[A-Z_]+%/);
  const [, name, content] = page.match(/<meta name="(tine-published)" content="([^"]*)">/)!;
  expect([name, content]).toEqual(["tine-published", QUICK_SHARE_SNAPSHOT]);
  const written = read("crates/tine-render/src/quick_share.rs").match(/pub const GENERATION: u32 = (\d+);/)![1];
  expect(base).toBe(`/s/${written}/`);
});

it("refuses to build a page with a placeholder nothing fills", async () => {
  await expect(buildPage(read("quick-share.html").replace("<title>", "%SOMETHING_NEW%<title>"))).rejects.toThrow("%SOMETHING_NEW%");
});
