import { describe, expect, it, vi } from "vitest";
import { backend } from "./backend";
import { resetStore } from "./document";
import { journalConflicts, journalMigrationSkipMessage, refreshJournalConflicts, refreshSyncConflicts, setJournalConflicts, setSyncConflicts, syncConflicts } from "./ui";
import { toasts, setToasts } from "./toasts";
import type { ConflictInventory, JournalConflict } from "./types";

describe("late conflict lists (I-20)", () => {
  it("explains each migration refusal and the skipped count", () => {
    expect(journalMigrationSkipMessage({ migrated: 1, skipped: [] })).toBeNull();
    expect(journalMigrationSkipMessage({ migrated: 1, skipped: [
      { file: "Jun 18th, 2026.org", reason: "same-day .md/.org twin would be created" },
      { file: "Jun 20th, 2026.md", reason: "target 2026_06_20.md already exists" },
    ] })).toContain("2 journal files skipped during migration: Jun 18th, 2026.org (same-day .md/.org twin would be created); Jun 20th, 2026.md (target 2026_06_20.md already exists)");
  });
  it("explains a migration refused because config.edn is unreadable in the catalog's words (card HVgII)", () => {
    expect(journalMigrationSkipMessage({ migrated: 0, skipped: [
      { file: "Jun 20th, 2026.md", reason: "config-unreadable: invalid utf-8 sequence of 1 bytes from index 35" },
    ] })).toBe("1 journal file skipped during migration: Jun 20th, 2026.md (Couldn't read config.edn. The graph is read-only; repair the config to resume editing.)");
  });
  it("discards a duplicate-journal list and notification from the old graph", async () => {
    setJournalConflicts([]);
    setToasts([]);
    let finish!: (items: JournalConflict[]) => void;
    const list = vi.spyOn(backend(), "listJournalConflicts").mockImplementationOnce(() =>
      new Promise((resolve) => { finish = resolve; })
    );
    const refreshing = refreshJournalConflicts();
    resetStore();
    finish([{ title: "Old day", day: 20260626, files: [] }]);
    await refreshing;
    expect(journalConflicts()).toEqual([]);
    expect(toasts()).toEqual([]);
    list.mockRestore();
  });

  it("a duplicate journal day updates the list without a startup toast (master 9dc54e4a7)", async () => {
    setJournalConflicts([]);
    setToasts([]);
    const day: JournalConflict = { title: "Friday, 26-06-2026", day: 20260626, files: [] };
    const list = vi.spyOn(backend(), "listJournalConflicts").mockResolvedValueOnce([day]);
    await refreshJournalConflicts();
    expect(journalConflicts()).toEqual([day]);
    expect(toasts()).toEqual([]);
    list.mockRestore();
  });

  it("discards a sync-conflict list and notification from the old graph", async () => {
    setSyncConflicts([]);
    setToasts([]);
    let finish!: (inventory: ConflictInventory) => void;
    const list = vi.spyOn(backend(), "conflictInventory").mockImplementationOnce(() =>
      new Promise((resolve) => { finish = resolve; })
    );
    const refreshing = refreshSyncConflicts("new");
    resetStore();
    finish({
      sync_conflicts: [{ path: "pages/old.sync-conflict.md", base_name: "Old", base_path: null, kind: "page", tag: "old", preview: "old" }],
      vcs_markers: [],
      queue: [],
    });
    await refreshing;
    expect(syncConflicts()).toEqual([]);
    expect(toasts()).toEqual([]);
    list.mockRestore();
  });
});
