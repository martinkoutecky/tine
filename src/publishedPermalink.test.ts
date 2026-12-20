import { expect, it, vi } from "vitest";
import {
  openPublishedPermalink, publishedPermalinkForWorkspace, publishedPermalinkHash, setQuickSharePrefix,
} from "./publishedPermalink";
import { createPaneRouter } from "./navigation/router";
import { open as openTarget } from "./navigation";

const holder = vi.hoisted(() => ({ api: null as unknown }));
vi.mock("./interface/backend", () => ({ backend: () => holder.api }));

async function fixture(files: Record<string, string>) {
  vi.resetModules();
  await (await import("./render/parse")).initParser();
  const { testPublishedBackend } = await import("./publishedBackend.methods.test.support");
  const api = testPublishedBackend(files);
  holder.api = api;
  const { installPageIndex, allPages } = await import("./pageIndex");
  installPageIndex();
  await vi.waitFor(() => expect(allPages()).toBeDefined());
  const router = createPaneRouter();
  const openHash = (hash: string, paneRouter = router, current = () => true) =>
    openPublishedPermalink(hash, paneRouter, api, openTarget, current);
  const open = (target: Parameters<typeof publishedPermalinkHash>[0], current = () => true) =>
    openHash(publishedPermalinkHash(target), router, current);
  return { router, open, openHash };
}

it.each([" /CAFÉ/ ", "/Résumé/"])("opens a page permalink with the link's canonical owner: %s", async page => {
  const { router, open } = await fixture({ "pages/cafe.md": "title:: Cafe\u0301\nalias:: Re\u0301sume\u0301\n\n- A note\n" });
  expect((await open({kind: "page", page})).status).toBe("opened");
  expect(router.route()).toMatchObject({ kind: "page", name: "Cafe\u0301", path: "pages/cafe.md" });
});

it.each([null, "tine-fixture/0123456789abcdef0123/key"])(
  "opens and reopens alias and date permalinks (share prefix: %s)",
  async prefix => {
    const { openHash } = await fixture({
      "pages/Alpha.md": "alias:: Shared, Empty\n\n- First owner\n",
      "pages/Z.md": "alias:: Shared\n\n- Second owner\n",
      "pages/Empty.md": "",
      "pages/Links.md": "- [[2026-10-26]] [[launch day]]\n",
      "journals/2026_10_26.md": "alias:: launch day\n\n- Journal body\n",
    });
    const hash = (target: Parameters<typeof publishedPermalinkHash>[0]) => {
      const permalink = publishedPermalinkHash(target);
      return prefix ? `#${prefix}${permalink.slice(1)}` : permalink;
    };
    setQuickSharePrefix(prefix);
    try {
      for (const [page, path] of [
        ["Shared", "pages/Alpha.md"],
        ["Empty", "pages/Empty.md"],
        ["2026-10-26", "journals/2026_10_26.md"],
        ["launch day", "journals/2026_10_26.md"],
      ]) {
        const opened = await openHash(hash({ kind: "page", page }));
        expect(opened).toMatchObject({ status: "opened", route: { kind: "page", path } });
        if (opened.status !== "opened") throw new Error(`Could not open ${page}`);
        const written = publishedPermalinkForWorkspace(1, 1, opened.route);
        expect(written).toMatchObject({ kind: "page" });
        if (!written) throw new Error(`No workspace permalink for ${page}`);
        expect(await openHash(hash(written), createPaneRouter())).toMatchObject({
          status: "opened", route: { kind: "page", path },
        });
      }
    } finally {
      setQuickSharePrefix(null);
    }
  },
);

it.each(["md", "org"] as const)("block permalinks use authored %s IDs and skip code examples", async format => {
  const real = "22310000-0000-4000-8000-000000000001";
  const example = "22310000-0000-4000-8000-000000000002";
  const { router, open } = await fixture({
    [`pages/Ids.${format}`]: format === "md"
      ? `- Real\n  id:: ${real}\n- \`\`\`\n  id:: ${example}\n  \`\`\`\n`
      : `* Real\n:PROPERTIES:\n:id: ${real}\n:END:\n* Example\n#+BEGIN_SRC\n:id: ${example}\n#+END_SRC\n`,
  });
  expect((await open({ kind: "block", block: example })).status).toBe("missing");
  expect((await open({ kind: "block", block: real }, () => false)).status).toBe("ignored");
  const reveal = vi.spyOn(router, "openPageAtBlock");
  expect((await open({ kind: "block", block: real })).status).toBe("opened");
  expect(reveal).toHaveBeenCalledWith(expect.objectContaining({ name: "Ids", block: real }));
  expect(router.route()).toMatchObject({ kind: "page", name: "Ids" });
});

it.each(["Café", "CAFÉ"])("reopens the selected published title in a date collision (%j literal)", async suffix => {
  const ordinary = "pages/Collision.md";
  const journal = "journals/2026_11_09.md";
  const isOrdinary = suffix === "CAFÉ";
  const { openHash } = await fixture({
    "logseq/config.edn": "{:journal/page-title-format \"yyyy-MM-dd Café\"}\n",
    [ordinary]: "title:: 2026-11-09 CAFÉ\n\n- Ordinary",
    [journal]: "- Journal",
  });
  const path = isOrdinary ? ordinary : journal;
  const written = publishedPermalinkForWorkspace(1, 1, {
    kind: "page", pageKind: isOrdinary ? "page" : "journal", name: `2026-11-09 ${suffix}`, path,
  });
  if (!written) throw new Error("Missing address");
  const reopened = await openHash(publishedPermalinkHash(written), createPaneRouter());
  expect(reopened).toMatchObject({ status: "opened", route: { path } });
});

it("uses the written owner for duplicate titles and keeps a unique spelling distinct", async () => {
  const { open } = await fixture({
    "pages/B.md": "title:: Same\n\n- Second",
    "pages/A.md": "title:: Same\n\n- First",
    "pages/C.md": "title:: SAME\n\n- Uppercase",
  });
  for (const [page, path] of [["Same", "pages/A.md"], ["SAME", "pages/C.md"], ["same", "pages/A.md"]]) {
    expect(await open({ kind: "page", page })).toMatchObject({ status: "opened", route: { path } });
  }
  expect((await open({ kind: "page", page: "Private" })).status).toBe("missing");
  expect((await open({ kind: "page", page: "Same" }, () => false)).status).toBe("ignored");
});
