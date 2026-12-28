import { blockNow, pageNow } from "../tests/shownNow.test.support";
import { flushChangeKeys } from "../changeKeys";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { backend } from "../interface/backend";
import { setDoc } from "../document/model";
import { requestBlockReferences, setBlockReferencesRequest } from "../ui";
import { initParser } from "../text/parse";
import { Block } from "./BlockView";

vi.mock("../references/view/LiveRefGroup", () => ({
  LiveRefGroup: () => null,
}));

beforeAll(() => initParser());

afterEach(() => {
  vi.restoreAllMocks();
  setBlockReferencesRequest(null);
  setDoc({ byId: {}, pages: [], feed: [], loaded: false });
  document.body.innerHTML = "";
});

describe("block referrer panel durable identity (GH #154)", () => {
  it("queries a fresh target's durable UUID and reports two distinct referrer blocks", async () => {
    const durable = "12345678-1234-4234-8234-123456789abc";
    const transient = "bfresh-panel";
    setDoc({
      byId: {
        [transient]: {
          id: transient,
          raw: `Fresh panel target\nid:: ${durable}`,
          collapsed: false,
          parent: null,
          page: "Target page",
          children: [], ...blockNow(),
        },
      },
      pages: [{
        name: "Target page",
        kind: "page",
        title: "Target page",
        preBlock: null,
        roots: [transient],
        format: "md",
        readOnly: false,
        guide: false, ...pageNow(),
      }],
      feed: ["Target page"],
      loaded: true,
    });
    const getReferrers = vi.spyOn(backend(), "getBlockReferrers").mockResolvedValue({ rev: "0", answer: [{
      page: "Referrers",
      kind: "page",
      blocks: [
        { id: "referrer-one", raw: `((${durable}))`, collapsed: false, children: [] },
        { id: "referrer-two", raw: `((${durable}))`, collapsed: false, children: [] },
      ],
    }] });
    const { BlockReferences } = await import("../references/BlockReferences");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <BlockReferences id={transient} />, root);

    try {
      flushChangeKeys();
      await vi.waitFor(() => {
        expect(getReferrers).toHaveBeenCalledWith(durable);
        expect(root.textContent).toContain("2 Linked References");
      });
    } finally {
      dispose();
    }
  });

  it("opens a live runtime block for the authored highlight reference requested by PDF", async () => {
    const runtimeId = "runtime-highlight-block";
    const authoredId = "authored-highlight-id";
    setDoc({
      byId: {
        [runtimeId]: {
          id: runtimeId,
          raw: `Highlight annotation\nid:: ${authoredId}`,
          collapsed: false,
          parent: null,
          page: "hls__paper",
          children: [], ...blockNow(),
        },
      },
      pages: [{
        name: "hls__paper",
        kind: "page",
        title: "hls__paper",
        preBlock: null,
        roots: [runtimeId],
        format: "md",
        readOnly: false,
        guide: false, ...pageNow(),
      }],
      feed: ["hls__paper"],
      loaded: true,
    });
    const getReferrers = vi.spyOn(backend(), "getBlockReferrers").mockResolvedValue({ rev: "0", answer: [{
      page: "Referrers",
      kind: "page",
      blocks: [{ id: "referrer", raw: `((${authoredId}))`, collapsed: false, children: [] }],
    }] });
    const root = document.createElement("div");
    document.body.append(root);
    const dispose = render(() => <Block id={runtimeId} />, root);

    try {
      expect(root.querySelector(".ls-block")?.getAttribute("data-block-id")).toBe(runtimeId);
      expect(root.querySelector(".ls-block")?.getAttribute("data-block-ref")).toBe(authoredId);
      requestBlockReferences(authoredId);
      await vi.waitFor(() => {
        expect(getReferrers).toHaveBeenCalledWith(authoredId);
        expect(root.textContent).toContain("1 Linked Reference");
      });
    } finally {
      dispose();
    }
  });
});

it("collapses every block-reference location and reopens one source", async () => {
  vi.spyOn(backend(), "getBlockReferrers").mockResolvedValue({ rev: "0", answer: [
    { page: "A", kind: "page", blocks: [{ id: "a", raw: "x", collapsed: false, children: [] }] },
    { page: "B", kind: "page", blocks: [{ id: "b", raw: "y", collapsed: false, children: [] }] },
  ] });
  const { BlockReferences } = await import("../references/BlockReferences");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => <BlockReferences id="target" />, root);
  try {
    await vi.waitFor(() => expect(root.querySelectorAll(".reference-group").length).toBe(2));
    const controls = root.querySelectorAll<HTMLButtonElement>(".reference-bulk-controls button");
    expect(controls.length).toBe(1);
    expect(controls[0].textContent).toBe("Collapse all");
    controls[0].click();
    expect(root.querySelectorAll(".reference-blocks").length).toBe(0);
    root.querySelector<HTMLButtonElement>('.reference-group-disclosure[aria-label*="B"]')!.click();
    expect(root.querySelectorAll(".reference-blocks").length).toBe(1);
    expect(controls[0].textContent).toBe("Expand all");
    controls[0].click();
    expect(root.querySelectorAll(".reference-blocks").length).toBe(2);
    expect(controls[0].textContent).toBe("Collapse all");
  } finally { dispose(); }
});

// master c5279d186 (GH #490/#332): a rejected referrers read used to throw out of
// the panel's render; now the panel says it could not load and Retry recovers.
it("shows a failure row instead of throwing, and Retry loads the references", async () => {
  const referrers = vi.spyOn(backend(), "getBlockReferrers")
    .mockRejectedValueOnce(new Error("referrers unavailable"))
    .mockResolvedValue({ rev: "0", answer: [
      { page: "A", kind: "page", blocks: [{ id: "a", raw: "x", collapsed: false, children: [] }] },
    ] });
  const { BlockReferences } = await import("../references/BlockReferences");
  const root = document.createElement("div");
  document.body.append(root);
  const dispose = render(() => (
    <>
      <BlockReferences id="target" />
      <div class="sibling">still rendered</div>
    </>
  ), root);
  try {
    await vi.waitFor(() => expect(document.querySelector(".resource-failure")).not.toBeNull());
    expect(document.querySelector(".resource-failure")!.textContent).toContain("Couldn’t load references to this block.");
    expect(document.querySelector(".resource-failure")!.textContent).not.toContain("referrers unavailable");
    expect(root.querySelector(".sibling")?.textContent).toBe("still rendered");
    document.querySelector<HTMLButtonElement>(".resource-failure-retry")!.click();
    await vi.waitFor(() => expect(root.querySelectorAll(".reference-group").length).toBe(1));
    expect(document.querySelector(".resource-failure")).toBeNull();
    expect(referrers).toHaveBeenCalledTimes(2);
  } finally { dispose(); }
});
