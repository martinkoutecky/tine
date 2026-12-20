import { afterEach, describe, expect, it } from "vitest";
import { bindingIdentity, invalidateBinding } from "../binding";
import { bumpGraphEpoch, graphEpoch, setGraphMeta } from "../graphSession";
import { setGraphTransitioning } from "../ui";
import type { GraphMeta } from "../types";
import { GRAPH_CONFIG_DEFAULTS } from "../graphConfigDefaults.gen";
import { bindPluginBlockSnapshot, capturePluginGraphOwner, isPluginGraphOwnerCurrent } from "./ownership";

function meta(root: string): GraphMeta {
  return {
    ...GRAPH_CONFIG_DEFAULTS, display_root: root,
    root,
    session_id: root,
    preferred_workflow: "now",
    shortcuts: {},
    start_of_week: 6,
    block_hidden_properties: [], linked_references_collapsed_threshold: 100, ref_default_open_blocks_level: 2,
    default_journal_template: null,
    favorites: [],
    journal_page_title_format: "MMM do, yyyy",
    journal_file_name_format: "yyyy_MM_dd",
    preferred_format: "md",
    macros: {},
    enable_tooltip: true, file_name_format: "legacy", doc_mode_enter_for_new_block: false, logical_outdenting: false, enable_search_remove_accents: true, quick_capture_template_text: null, quick_capture_template_media: null, quick_capture_default_page: null, quick_capture_insert_today: false, quick_capture_redirect_page: false,
    enable_timetracking: true,
    show_brackets: true,
    logbook_with_second_support: true,
    logbook_enabled_in_timestamped_blocks: false,
    logbook_enabled_in_all_blocks: false,
    guide_announced: true, mobile_gestures_disabled_in_block_with_tags: [],
  };
}

afterEach(() => {
  setGraphTransitioning(false);
  setGraphMeta(null);
});

describe("plugin graph ownership", () => {
  it("captures a frozen host-only owner, ignores repaint, and rejects binding/root/transition changes", () => {
    setGraphMeta(meta("/graph-a"));
    const owner = capturePluginGraphOwner();
    expect(owner).toEqual({ graphRoot: "/graph-a", generation: bindingIdentity() });
    expect(Object.isFrozen(owner)).toBe(true);
    expect(isPluginGraphOwnerCurrent(owner!)).toBe(true);

    setGraphTransitioning(true);
    expect(isPluginGraphOwnerCurrent(owner!)).toBe(false);
    setGraphTransitioning(false);
    bumpGraphEpoch();
    expect(graphEpoch()).toBeGreaterThan(0);
    expect(isPluginGraphOwnerCurrent(owner!)).toBe(true);
    invalidateBinding();
    expect(isPluginGraphOwnerCurrent(owner!)).toBe(false);
    setGraphMeta(meta("/graph-b"));
    expect(isPluginGraphOwnerCurrent(owner!)).toBe(false);
  });

  it("binds a copied block snapshot only while a graph is live", () => {
    setGraphMeta(meta("/graph-a"));
    const owned = bindPluginBlockSnapshot({ id: "shared-id", raw: "same raw", parentId: null, depth: 0, format: "md" });
    expect(owned?.block).toMatchObject({ id: "shared-id", raw: "same raw" });
    expect(Object.isFrozen(owned?.block)).toBe(true);
    setGraphTransitioning(true);
    expect(bindPluginBlockSnapshot({ id: "shared-id", raw: "same raw", parentId: null, depth: 0 })).toBeNull();
  });
});
