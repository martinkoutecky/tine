import type { PersistedSession } from "./navigation";

/** A new workspace's session: one Journals tab in the main pane. Side-effect free, so the published backend reads it
 * without loading the workspace store (which installs session persistence). */
export function defaultWorkspaceSession(): PersistedSession {
  const pane = {
    tabs: [{ history: [{ kind: "journals" as const }], pos: 0, pinned: false }],
    activeIndex: 0,
    scrolls: [null],
  };
  return {
    ...pane,
    leftSidebar: true,
    rightSidebar: false,
    rightSidebarItems: [],
    favoritesSectionExpanded: true,
    recentSectionExpanded: true,
    layout: { kind: "pane", paneId: "main", ...pane },
    focusedPaneId: "main",
    recentPages: [],
  };
}
