import { expect, it, vi } from "vitest";

it("opens only the published graph before claims arrive on startup and hash change", async () => {
  vi.resetModules();
  const { render } = await import("solid-js/web");
  await (await import("./render/parse")).initParser();
  const { testPublishedBackend } = await import("./publishedBackend.methods.test.support");
  const { setQuickSharePrefix } = await import("./publishedPermalink");
  const pub = testPublishedBackend({
    "logseq/config.edn": "{:journal/page-title-format \"yyyy-MM-dd Café\"}\n",
    "pages/A.md": "title:: Parent/Child\nalias:: Shared\n\n- Public child",
    "pages/Parent.md": "- Public parent",
    "pages/Collision.md": "title:: 2026-11-09 CAFÉ\n\n- Ordinary public body",
    "journals/2026_11_09.md": "- Journal public body",
  });
  const unrelated = testPublishedBackend({
    "pages/Z.md": "alias:: Shared\n\n- Unshared owner", "pages/Private.md": "- Secret body",
  });
  expect((await unrelated.getPage("Shared"))?.id).toBe("pages/Z.md");
  const read = vi.fn(pub.publishedPage!);
  pub.publishedPage = read;
  const hold = vi.fn(() => new Promise<never>(() => {}));
  pub.nameSnapshot = hold;
  const backend = await import("./interface/backend");
  vi.spyOn(backend, "backend").mockReturnValue(pub);
  const marker = document.createElement("meta");
  marker.name = "tine-published";
  marker.content = "quick-share:2";
  document.head.append(marker);
  const prefix = "#" + "A".repeat(43);
  setQuickSharePrefix(prefix.slice(1));
  const initial = location.href;
  history.replaceState(null, "", prefix + "/page/Shared");
  const { App } = await import("./App");
  const host = document.body.appendChild(document.createElement("div"));
  const dispose = render(() => <App />, host);
  try {
    await vi.waitFor(() => expect(host.textContent).toContain("Public child"), { timeout: 5000 });
    expect(location.hash).toBe(prefix + "/page/Parent%2FChild");
    expect(hold).toHaveBeenCalled();
    await vi.waitFor(() => expect(host.querySelector(".ns-crumb-item")?.textContent).toContain("Parent"));
    host.querySelector<HTMLElement>(".ns-crumb-item")!.click();
    await vi.waitFor(() => expect(host.textContent).toContain("Public parent"));
    expect(location.hash).toBe(prefix + "/page/Parent");
    const visit = async (name: string) => {
      history.replaceState(null, "", prefix + "/page/" + encodeURIComponent(name));
      window.dispatchEvent(new Event("hashchange"));
      await vi.waitFor(() => expect(read).toHaveBeenCalledWith(name));
    };
    for (const [page, body] of [["2026-11-09 Café", "Journal public body"], ["2026-11-09 CAFÉ", "Ordinary public body"]]) {
      await visit(page);
      await vi.waitFor(() => expect(host.textContent).toContain(body));
      expect(location.hash).toBe(prefix + "/page/" + encodeURIComponent(page));
    }
    for (const title of ["Private", "Missing"]) {
      await visit(title);
      expect(await read.mock.results.at(-1)!.value).toBeNull();
      expect(host.textContent).toContain("Ordinary public body");
      expect(host.textContent).not.toMatch(/Unshared owner|Secret body/);
    }
  } finally {
    dispose();
    host.remove();
    history.replaceState(null, "", initial);
    marker.remove();
    setQuickSharePrefix(null);
    vi.restoreAllMocks();
  }
}, 30000);
