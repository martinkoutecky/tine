import { existsSync, writeFileSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { initParser } from "./render/parse";
import { backend } from "./interface/backend";
import { deletePage, pageByName, resetStore } from "./document";
import { loadSingle } from "./document/workingSet";
import { resetPaneLayoutToSingle } from "./navigation/panes";
import { bindTestHost } from "./document/host/wiring.test.support";
import { setDoc } from "./document/model";
import { setToasts } from "./toasts";
import { renderEnglish } from "./i18n";
import { mockBackend } from "./interface/mock";

beforeAll(() => initParser());

beforeEach(async () => {
  resetStore();
  resetPaneLayoutToSingle({
    tabs: [{ history: [{ kind: "journals" }, { kind: "page", name: "Doomed", pageKind: "page" }], pos: 1, pinned: false }],
    activeIndex: 0,
  });
  loadSingle({
    name: "Doomed", kind: "page", title: "Doomed", pre_block: null,
    blocks: [{ id: "d1", raw: "about to go", collapsed: false, children: [] }],
  });
  await bindTestHost();
});

afterEach(() => {
  resetStore();
  vi.restoreAllMocks();
});

describe("delete-refusal Phase 0 window + compiled-wasm harness", () => {
  it("records window workingSet/wiring and compiled-wasm mockBackend outcomes across A1-A11 + A6d", async () => {
    const cases: Record<string, { outcome: string; kept: boolean; calls?: number; message?: string }> = {};

    const runMock = async (
      key: string,
      files: Record<string, string | null>,
      op: (api: ReturnType<typeof mockBackend>) => Promise<string>,
      checkPath: string | null,
    ) => {
      const api = mockBackend({ search: "", files });
      const outcome = await op(api);
      const kept = checkPath === null ? true : (await api.getPageByPath(checkPath)) !== null;
      cases[key] = { outcome, kept };
    };

    const findCorporaRoot = (): string | null => {
      if (process.env.TINE_CORPORA_ROOT) return process.env.TINE_CORPORA_ROOT;
      let cur = path.dirname(fileURLToPath(import.meta.url));
      for (;;) {
        const parent = path.dirname(cur);
        if (parent === cur) return null;
        if (existsSync(path.join(parent, "lsdoc/bench/corpus/logseq-docs/pages/about.org"))) {
          return parent;
        }
        cur = parent;
      }
    };
    const corpora = findCorporaRoot();
    if (!corpora && process.env.DELETE_REFUSAL_WINDOW_OUT) {
      throw new Error("set TINE_CORPORA_ROOT to the directory holding lsdoc/ and tine-probe-graphs-owner3b/");
    }
    const aboutOrg = corpora
      ? readFileSync(path.join(corpora, "lsdoc/bench/corpus/logseq-docs/pages/about.org"), "utf8")
      : "* a\n*** skipped\n";
    const orgSink = corpora
      ? readFileSync(path.join(corpora, "tine-probe-graphs-owner3b/kitchen-sink/pages/org-sink.org"), "utf8")
      : "* heading\n";
    const copyRel = "pages/tine-guide%2FTine Guide.md";
    const copyBody = "title:: tine-guide/Tine Guide\n- user copy\n";

    // A1: editable .md
    await runMock("A1_editable_md::mock_page", { "pages/note.md": "- note\n" },
      (api) => api.pageDelete(1, "note", "page", "pages/note.md"), "pages/note.md");
    await runMock("A1_editable_md::mock_file", { "pages/note.md": "- note\n" },
      (api) => api.pageDeleteFile(1, "pages/note.md", "preview-1-1"), "pages/note.md");

    // A2: editable .org
    await runMock("A2_editable_org::mock_page", { "pages/org-sink.org": orgSink },
      (api) => api.pageDelete(1, "org-sink", "page", "pages/org-sink.org"), "pages/org-sink.org");
    await runMock("A2_editable_org::mock_file", { "pages/org-sink.org": orgSink },
      (api) => api.pageDeleteFile(1, "pages/org-sink.org", "preview-1-1"), "pages/org-sink.org");

    // A3a: real logseq-docs read-only .org
    await runMock("A3a_logseq_docs_about_org::mock_page", { "pages/about.org": aboutOrg },
      (api) => api.pageDelete(1, "about", "page", "pages/about.org"), "pages/about.org");
    await runMock("A3a_logseq_docs_about_org::mock_file", { "pages/about.org": aboutOrg },
      (api) => api.pageDeleteFile(1, "pages/about.org", "preview-1-1"), "pages/about.org");

    // A4: unreadable config (.config.edn.icloud)
    await runMock("A4_bad_config_icloud::mock_page",
      { "logseq/config.edn": null, "logseq/.config.edn.icloud": "", "pages/keep.md": "- keep\n" },
      (api) => api.pageDelete(1, "keep", "page", "pages/keep.md"), "pages/keep.md");
    await runMock("A4_bad_config_icloud::mock_file",
      { "logseq/config.edn": null, "logseq/.config.edn.icloud": "", "pages/keep.md": "- keep\n" },
      (api) => api.pageDeleteFile(1, "pages/keep.md", "preview-1-1"), "pages/keep.md");

    // A5: bundled Guide with no user copy
    for (const [tag, name] of [
      ["A5_guide_no_copy_display", "Tine-guide/Tine Guide"],
      ["A5_guide_no_copy_upper", "TINE-GUIDE/Tine Guide"],
    ] as const) {
      await runMock(`${tag}::mock_page_none`, { "pages/note.md": "- note\n" },
        (api) => api.pageDelete(1, name, "page", null), null);
    }

    // A6a & A6c: bundled Guide spellings over user copy
    for (const [tag, name] of [
      ["A6a_guide_over_copy", "Tine-guide/Tine Guide"],
      ["A6c_guide_upper_over_copy", "TINE-GUIDE/Tine Guide"],
      ["A6c_guide_mixed_over_copy", "Tine-Guide/Tine Guide"],
    ] as const) {
      await runMock(`${tag}::mock_page_none`, { [copyRel]: copyBody },
        (api) => api.pageDelete(1, name, "page", null), copyRel);
      await runMock(`${tag}::mock_page_some`, { [copyRel]: copyBody },
        (api) => api.pageDelete(1, name, "page", copyRel), copyRel);
    }

    // A6d (N1): user's own page spelled Tine-Guide/notes
    await runMock("A6d_user_guide_prefix_page::mock_page", { "pages/Tine-Guide%2Fnotes.md": "- notes\n" },
      (api) => api.pageDelete(1, "Tine-Guide/notes", "page", "pages/Tine-Guide%2Fnotes.md"), "pages/Tine-Guide%2Fnotes.md");
    await runMock("A6d_user_guide_prefix_page::mock_file", { "pages/Tine-Guide%2Fnotes.md": "- notes\n" },
      (api) => api.pageDeleteFile(1, "pages/Tine-Guide%2Fnotes.md", "preview-1-1"), "pages/Tine-Guide%2Fnotes.md");

    // A6b: user's own copy deleted as tine-guide/Tine Guide and by exact file
    await runMock("A6b_user_copy_own_name::mock_page", { [copyRel]: copyBody },
      (api) => api.pageDelete(1, "tine-guide/Tine Guide", "page", copyRel), copyRel);
    await runMock("A6b_user_copy_own_name::mock_file", { [copyRel]: copyBody },
      (api) => api.pageDeleteFile(1, copyRel, "preview-1-1"), copyRel);

    // Window workingSet::deletePage delegation when loaded.readOnly is true (OWN-window-readonly)
    setToasts([]);
    const removeRo = vi.spyOn(backend(), "pageDelete").mockResolvedValue("read-only" as never);
    const whyRo = vi.fn();
    setDoc("pages", 0, "readOnly", true);
    const roResult = await deletePage("Doomed", "page", undefined, undefined, whyRo);
    cases["win_ro_delegation::workingSet"] = {
      outcome: roResult ? "applied" : "refused",
      kept: pageByName("Doomed") !== undefined,
      calls: removeRo.mock.calls.length,
      message: whyRo.mock.calls[0]?.[0] ? renderEnglish(whyRo.mock.calls[0][0]) : "",
    };
    removeRo.mockRestore();

    // Window wiring::deletePageOnDisk mapping for no-owner-lock (A8)
    setDoc("pages", 0, "readOnly", false);
    const removeLock = vi.spyOn(backend(), "pageDelete").mockResolvedValue("no-owner-lock" as never);
    const whyLock = vi.fn();
    const lockResult = await deletePage("Doomed", "page", undefined, undefined, whyLock);
    cases["A8_unowned_window::wiring"] = {
      outcome: lockResult ? "applied" : "refused",
      kept: pageByName("Doomed") !== undefined,
      calls: removeLock.mock.calls.length,
      message: whyLock.mock.calls[0]?.[0] ? renderEnglish(whyLock.mock.calls[0][0]) : "",
    };
    removeLock.mockRestore();

    // Universal invariants that hold on both B and H
    expect(cases["A1_editable_md::mock_page"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A1_editable_md::mock_file"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A2_editable_org::mock_page"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A2_editable_org::mock_file"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A6b_user_copy_own_name::mock_page"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A6b_user_copy_own_name::mock_file"]).toEqual({ outcome: "applied", kept: false });
    expect(cases["A6d_user_guide_prefix_page::mock_file"]).toEqual({ outcome: "applied", kept: false });

    const outPath = process.env.DELETE_REFUSAL_WINDOW_OUT;
    if (outPath) {
      writeFileSync(outPath, JSON.stringify({ cases }, null, 2));
    }
  });
});
