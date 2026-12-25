import { blockNow, pageNow } from "../../tests/shownNow.test.support";
import { afterEach, describe, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { createSignal } from "solid-js";
import { backend } from "../../interface/backend";
import type { WireGroup } from "../../types";
import { resetStore } from "../../document";
import { setDoc } from "../../document/model";
import { editingId, endEdit } from "../../document/editorController";
import { current } from "../../navigation";
import { UnlinkedReferences } from "./UnlinkedReferences";

const tick = () => new Promise((resolve) => setTimeout(resolve, 0));

afterEach(() => {
  document.body.innerHTML = "";
  vi.restoreAllMocks();
  endEdit("blur");
  resetStore();
});

describe("Unlinked References evidence and disclosure (GH #144/#145)", () => {
  it("ignores an old target's failed read after the target changes", async () => {
    let rejectOld!: (error: Error) => void;
    vi.spyOn(backend(), "getUnlinkedRefs")
      .mockImplementationOnce(() => new Promise((_, reject) => { rejectOld = reject; }))
      .mockResolvedValueOnce({ rev: "0", answer: [] });
    const [name, setName] = createSignal("Old");
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name={name()} />, root);
    try {
      await tick();
      (root.querySelector(".references-header") as HTMLElement).click();
      await tick();
      setName("New");
      await tick();
      rejectOld(new Error("old read failed"));
      await tick();
      expect(root.querySelector('[role="alert"]'), "I-20: a retired unlinked read cannot report an error on the new target").toBeNull();
    } finally {
      dispose();
    }
  });

  it("routes authored DTO identities and focuses their loaded runtime owner", async () => {
    const runtimeId = "runtime-unlinked";
    const authoredId = "authored-unlinked";
    const path = "pages/Source.md";
    setDoc({
      byId: {
        [runtimeId]: {
          id: runtimeId,
          raw: `Target mention\nid:: ${authoredId}`,
          collapsed: false,
          parent: null,
          page: "Source",
          children: [], ...blockNow(),
        },
      },
      pages: [{
        name: "Source",
        kind: "page",
        title: "Source",
        preBlock: null,
        roots: [runtimeId],
        id: path,
        format: "md",
        readOnly: false,
        guide: false, ...pageNow(),
      }],
      feed: ["Source"],
      loaded: true,
    });
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [{
      page: "Source",
      kind: "page",
      path,
      blocks: [{
        id: runtimeId,
        raw: `Target mention\nid:: ${authoredId}`,
        collapsed: false,
        children: [],
        properties: [["Id", authoredId]],
      }],
      evidence: [{
        block_id: runtimeId,
        total: 2,
        occurrences: [
          { matched_name: "Target", canonical: "Target", kind: "plain", span: { start: 0, end: 6 }, rule: "plain" },
          { matched_name: "Target", canonical: "Target", kind: "plain", span: { start: 0, end: 6 }, rule: "plain" },
        ],
      }],
    }] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    try {
      root.querySelector<HTMLElement>(".references-header")!.click();
      await tick();
      await tick();
      root.querySelector<HTMLButtonElement>(".reference-occurrence-jump")!.click();
      expect(current().route()).toMatchObject({ kind: "page", name: "Source", pageKind: "page", path });
      await vi.waitFor(() => expect(editingId()).toBe(runtimeId));
    } finally {
      dispose();
    }
  });

  it("asks for nothing while collapsed, then loads asynchronously on expansion (GH #236, cost audit 6a)", async () => {
    // D-10: the unlinked answer is an O(blocks) scan plus up to 32 MiB of rows.
    // Like OG's foldable (reference.cljs:280-292), a collapsed section neither
    // reads it nor registers a live matcher; expansion shows a loading state.
    let resolve!: (groups: WireGroup[]) => void;
    const request = vi.spyOn(backend(), "getUnlinkedRefs").mockImplementation(
      () => new Promise<WireGroup[]>((done) => { resolve = done; }).then(answer => ({ rev: "0", answer }))
    );
    const host = backend();
    const register = host.registerUnlinkedReference
      ? vi.spyOn(host as Required<typeof host>, "registerUnlinkedReference")
      : undefined;
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    await tick();
    await tick();
    expect(request, "a collapsed section reads no unlinked answer").not.toHaveBeenCalled();
    expect(register?.mock.calls.filter(([, name]) => name !== null) ?? [], "a collapsed section registers no matcher").toHaveLength(0);
    expect(root.querySelector(".references-count"), "no count is claimed before anything was computed (OG shows none)").toBeNull();
    expect(root.querySelector(".reference-excerpt-row")).toBeNull();

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(request).toHaveBeenCalledOnce();
    expect(root.querySelector(".unlinked-references")?.textContent).toContain("Loading");

    resolve([{
      page: "Source",
      kind: "page",
      blocks: [{ id: "plain", raw: "Target", collapsed: false, children: [] }],
    }]);
    await tick();
    await tick();
    expect(root.querySelector(".references-count")?.textContent).toBe("1");
    expect(root.querySelector(".reference-excerpt-row")).not.toBeNull();

    // Refolding keeps the answer; reopening without a change reads nothing new.
    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    expect(root.querySelector(".reference-excerpt-row")).toBeNull();
    expect(root.querySelector(".references-count")?.textContent).toBe("1");
    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(request).toHaveBeenCalledOnce();
    expect(root.querySelector(".reference-excerpt-row")).not.toBeNull();
    dispose();
  });

  it("shows bounded highlighted evidence and unmounts collapsed page groups", async () => {
    const text = `${"before ".repeat(50)}Target${" after".repeat(50)}`;
    const start = text.indexOf("Target");
    const groups: WireGroup[] = ["One", "Two"].map((page, index) => ({
      page,
      kind: "page",
      blocks: [{ id: `b${index}`, raw: text, collapsed: false, children: [] }],
      evidence: [{
        block_id: `b${index}`,
        total: 1,
        occurrences: [{
          matched_name: "Target",
          canonical: "Target",
          kind: "plain",
          span: { start, end: start + 6 },
          rule: "plain_unicode_boundary",
        }],
      }],
    }));
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: groups });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(root.querySelectorAll(".reference-excerpt-row")).toHaveLength(2);
    // The highlighted mention IS the way into the source block (master GH #200),
    // so it must be a real control, not decorated text.
    const marks = root.querySelectorAll<HTMLButtonElement>(".reference-excerpt-mark");
    expect(marks[0]?.textContent).toBe("Target");
    expect(marks[0]?.tagName).toBe("BUTTON");
    expect(marks[0]?.getAttribute("aria-label")).toBe("Open mention 1 in One");
    expect(root.querySelector(".reference-excerpt-text")!.textContent!.length).toBeLessThan(text.length);

    const collapseAll = [...root.querySelectorAll<HTMLButtonElement>(".reference-bulk-controls button")]
      .find((button) => button.textContent === "Collapse all")!;
    collapseAll.click();
    expect(root.querySelectorAll(".reference-excerpt-row")).toHaveLength(0);
    expect([...root.querySelectorAll(".reference-group-disclosure")]
      .every((button) => button.getAttribute("aria-expanded") === "false")).toBe(true);

    dispose();
  });

  it("merges duplicate normalized page groups into one header", async () => {
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [
      { page: "Note", kind: "page", blocks: [{ id: "a", raw: "Target", collapsed: false, children: [] }] },
      { page: "NOTE", kind: "page", blocks: [{ id: "b", raw: "Target", collapsed: false, children: [] }] },
    ] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(root.querySelectorAll(".reference-group-header")).toHaveLength(1);
    expect(root.querySelectorAll(".reference-excerpt-row")).toHaveLength(2);
    dispose();
  });

  it("shows occurrence truncation totals", async () => {
    vi.spyOn(backend(), "getUnlinkedRefs").mockResolvedValue({ rev: "0", answer: [{
      page: "Note",
      kind: "page",
      blocks: [{ id: "a", raw: "Target", collapsed: false, children: [] }],
      evidence: [{
        block_id: "a",
        occurrences: [{
          matched_name: "Target",
          canonical: "Target",
          kind: "plain",
          span: { start: 0, end: 6 },
          rule: "plain_og_boundary",
        }],
        total: 70,
        truncated: true,
      }],
    } as unknown as WireGroup] });
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(root.querySelector(".reference-truncation")?.textContent).toContain("Showing 1 of 70");
    expect(root.querySelector(".reference-mention-count")?.textContent).toContain("70 mentions");
    expect(root.querySelector(".reference-occurrence-jump")?.getAttribute("aria-label"))
      .toBe("Jump to mention 1 of 70");
    dispose();
  });

  it("renders a bounded bridge error instead of an empty panel", async () => {
    vi.spyOn(backend(), "getUnlinkedRefs").mockRejectedValue(new Error("result-too-large"));
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    expect(root.querySelector<HTMLElement>('[role="alert"]')?.textContent).toContain(
      "bounded result limit was exceeded"
    );
    dispose();
  });

  // master 25f36f16dabd: the banner carries the backend's own explanation
  // instead of a generic, transient-sounding sentence.
  it("shows the backend's own error text in the references banner", async () => {
    vi.spyOn(backend(), "getUnlinkedRefs").mockRejectedValue(new Error("io:PermissionDenied while reading pages/Target.md"));
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    const message = root.querySelector<HTMLElement>('[role="alert"]')?.textContent ?? "";
    expect(message).toContain("Couldn’t load references");
    expect(message).toContain("io:PermissionDenied while reading pages/Target.md");
    expect(message).not.toContain("backend request failed");
    dispose();
  });

  it("does not mislabel an ordinary backend failure as a bounded bridge error", async () => {
    vi.spyOn(backend(), "getUnlinkedRefs").mockRejectedValue(new Error("result-too-large: prose from another failure"));
    const root = document.createElement("div");
    document.body.appendChild(root);
    const dispose = render(() => <UnlinkedReferences name="Target" />, root);

    root.querySelector<HTMLElement>(".references-header")!.click();
    await tick();
    await tick();
    const message = root.querySelector<HTMLElement>('[role="alert"]')?.textContent ?? "";
    expect(message).toContain("Couldn’t load references");
    expect(message).not.toContain("bounded result limit");
    dispose();
  });
});
