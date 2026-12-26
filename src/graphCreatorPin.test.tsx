import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { backend } from "./interface/backend";
import { createNewGraph, ensureJournalTemplateForDay, loadGraphPath } from "./graph";
import { journalTitle } from "./journal";
import { flushPage, loadedPage, resetStore, setRaw } from "./document";
import { loadSingle } from "./document/workingSet";
import { setGraphMeta } from "./graphSession";
import type { GraphMeta, PageRead } from "./types";
import { GRAPH_CONFIG_DEFAULTS } from "./graphConfigDefaults.gen";
import { bindFileHost } from "./components/fileHost.test.support";

// This seam tests journal revisions after creation; the prompt's render/flow
// tests cover interaction. Submit the backend suggestion here.
vi.mock("./graphNamePrompt", () => ({
  askGraphName: async (place: { dir: string; suggestion: string }, create: (dir: string, name: string) => Promise<string | null>) => create(place.dir, place.suggestion),
}));

const ROOT = "/tmp/creator-pin-graph";
const meta = (template: string | null): GraphMeta => ({
  ...GRAPH_CONFIG_DEFAULTS, display_root: ROOT, root: ROOT, key: ROOT as never, session_id: "graph-creator-pin", preferred_workflow: "now", shortcuts: {},
  start_of_week: 6, block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2, default_journal_template: template, favorites: [],
  journal_page_title_format: "MMM do, yyyy", journal_file_name_format: "yyyy_MM_dd", preferred_format: "md",
  macros: {}, enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false, enable_timetracking: true, show_brackets: true, logbook_with_second_support: true,
  logbook_enabled_in_timestamped_blocks: false, logbook_enabled_in_all_blocks: false, guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
});
let path: string;

beforeEach(() => { resetStore(); setGraphMeta(null); path = `journals/${journalTitle(new Date())}.md`; });
afterEach(() => { vi.restoreAllMocks(); resetStore(); setGraphMeta(null); localStorage.clear(); });

describe("graph creators that bypass the save engine", () => {
  for (const [label, template] of [["journal template", "Daily"], ["demo seed", null]] as const) {
    it(`${label} creates today's journal file; a subsequent loaded edit saves on its created version`, async () => {
      const api = backend();
      vi.spyOn(api, "inspectGraphAccess").mockResolvedValue({ graph_root: ROOT, external_assets_path: null, approved: true, same_graph: false });
      vi.spyOn(api, "loadGraph").mockResolvedValue({ kind: "loaded", meta: meta(template), binding_generation: 1 });
      vi.spyOn(api, "getPage").mockResolvedValue(null);
      vi.spyOn(api, "resolvePage").mockResolvedValue({ kind: "absent", id: path });
      vi.spyOn(api, "listTemplates").mockResolvedValue([{ name: "Daily", page: "Templates", kind: "page", blocks: [{ id: "template", raw: "Template body", collapsed: false, children: [] }] }]);
      vi.spyOn(api, "readCustomCss").mockResolvedValue("");
      vi.spyOn(api, "pickFolder").mockResolvedValue("/tmp");
      vi.spyOn(api, "suggestGraphName").mockResolvedValue("creator-pin-graph");
      vi.spyOn(api, "createGraph").mockResolvedValue(ROOT);
      const { files, versions, submit: save } = await bindFileHost((_key, n) => (n === 1 ? "created-rev" : "edited-rev"));
      const result = template ? await loadGraphPath(ROOT) : await createNewGraph();
      expect(result.kind).toBe("loaded");
      if (!template) expect(api.createGraph).toHaveBeenCalledWith("/tmp", "creator-pin-graph");
      // The visible Journals surface materializes the template (master 5bb8ce020).
      if (template) expect(await ensureJournalTemplateForDay(new Date())).toBe("ready");
      expect(files.size).toBe(1);
      const [id, created] = [...files.entries()][0];
      expect(created.dto.kind).toBe("journal");
      expect(created.dto.blocks).toHaveLength(1);
      expect(created.dto.blocks[0].raw).toContain(template ? "Template body" : "today's journal");
      // A create: sent on the Open of a missing file.
      const [, , key, , , resolve, kinds] = save.mock.calls[0];
      expect([key, resolve, kinds]).toEqual([id, null, ["create-page"]]);
      const createdVersion = versions.get(id)!;
      const loaded: PageRead = { ...created.dto, id, rev: created.rev };
      loadSingle(loaded);
      setRaw(loadedPage(loaded.name)!.roots[0], "following edit");
      expect(await flushPage(loaded.name)).toBe(true);
      // Authored on the created file's version: not stale, so never a conflict.
      expect(save.mock.calls.at(-1)?.[4]).toBe(createdVersion);
      expect(files.get(id)!.dto.blocks.map((b) => b.raw)).toEqual(["following edit"]);
    });
  }
});
