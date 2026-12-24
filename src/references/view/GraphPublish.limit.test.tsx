import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../../interface/backend";

// The export size limit set in Settings applies to the graph export too, not
// only to query exports (#1098).
vi.mock("../../owned", async (orig) => ({
  ...(await orig<typeof import("../../owned")>()),
  graphOwner: () => () => true,
}));
vi.mock("../../sheet/exportSheets", () => ({ exportSheets: async () => [] }));

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => { document.body.innerHTML = ""; vi.restoreAllMocks(); });

describe("graph publish size limit", () => {
  it("sends the stored attachment limit with the export", async () => {
    const { GraphPublish } = await import("./GraphPublish");
    vi.spyOn(backend(), "getAppString").mockImplementation(async (key: string, fallback: string) =>
      key === "query_export_asset_budget_mib" ? "2048" : fallback);
    vi.spyOn(backend(), "pickFolder").mockResolvedValue("/mock/out");
    const publish = vi.spyOn(backend(), "publishLive").mockResolvedValue({ path: "/mock/out/x", pages: 1 } as never);
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <GraphPublish />, root);
    [...root.querySelectorAll("button")].find((b) => b.textContent?.includes("Export HTML"))!.click();
    for (let i = 0; i < 8; i++) await tick();
    expect(publish).toHaveBeenCalledWith("/mock/out", "Tine graph", false, [], true, 2048 * 1024 * 1024);
    dispose();
  });
});
