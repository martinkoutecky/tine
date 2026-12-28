import { msg } from "./i18n";
import { createSignal } from "solid-js";
import { backend } from "./interface";
import type { PageFollower } from "./document";
import { bindingOwner, readOwned, serializeDurable, writeOwned, type Owned, type WriteOwner } from "./owned";
import { pushToast } from "./toasts";
import { defaultWorkspaceSession } from "./workspaceDefault";
import { applyParsedSession, buildPersistedSession, followPagesInSession, installWorkspacePersistence, parsePersistedSession, prepareWorkspaceRecovery, setSessionWorkspaceId, type PersistedSession } from "./navigation";

const { flush: flushSession, schedule: scheduleSessionSave } = installWorkspacePersistence();

export interface Workspace {
  id: string;
  name: string;
  blob: PersistedSession;
}

export interface WorkspaceRegistry {
  version: 1;
  activeId: string;
  workspaces: Workspace[];
}

const [workspaceList, setWorkspaceList] = createSignal<Workspace[]>([]);
const [activeId, setActiveId] = createSignal("");
export { workspaceList as workspaces, activeId as activeWorkspaceId };

let operationQueue = {};
/** Registry entries this build could not parse (a newer Tine's session shape, a
 * sync-delivered schema change). They are carried through every registry write
 * verbatim rather than dropped (I-9); never shown or activatable. */
let foreignWorkspaces: unknown[] = [];
/** The registry an operation is writing and has not installed yet. */
let installing: WorkspaceRegistry | null = null;

interface WorkspaceOperation {
  assert: () => void;
  owner: WriteOwner;
  after: <T>(result: Promise<Owned<T>>) => Promise<T>;
}

async function enqueue<T>(operation: (scope: WorkspaceOperation) => Promise<T>): Promise<T> {
  const owner = bindingOwner();
  const assert = () => {
    if (!owner()) throw new Error("The graph changed during the workspace operation");
  };
  const scope: WorkspaceOperation = {
    owner,
    assert,
    after: async (promise) => {
      const result = await promise;
      if (result.kind === "stale") throw new Error("The graph changed during the workspace operation");
      assert();
      return result.value;
    },
  };
  const run = () => { assert(); return operation(scope); };
  const result = await serializeDurable(operationQueue, owner, run);
  if (result.kind === "stale") throw new Error("The graph changed during the workspace operation");
  return result.value;
}

function cloneSession(session: PersistedSession): PersistedSession {
  return JSON.parse(JSON.stringify(session)) as PersistedSession;
}

function normalizeName(name: string): string {
  return name.trim().slice(0, 80);
}

function parseRegistry(raw: string): (WorkspaceRegistry & { foreign: unknown[] }) | null {
  try {
    const input = JSON.parse(raw) as Partial<WorkspaceRegistry>;
    if (input.version !== 1 || !Array.isArray(input.workspaces)) return null;
    const ids = new Set<string>();
    const valid: Workspace[] = [];
    const foreign: unknown[] = [];
    for (const item of input.workspaces) {
      const parsed = item && typeof item.id === "string" && item.id && item.id.length <= 128
        && !ids.has(item.id) && typeof item.name === "string"
        ? parsePersistedSession(JSON.stringify(item.blob))
        : null;
      if (!parsed) { foreign.push(item); continue; }
      ids.add(item.id);
      valid.push({ id: item.id, name: normalizeName(item.name), blob: cloneSession(item.blob) });
    }
    if (!valid.length) return null;
    const requested = typeof input.activeId === "string" ? input.activeId : "";
    return {
      version: 1,
      activeId: ids.has(requested) ? requested : valid[0].id,
      workspaces: valid,
      foreign,
    };
  } catch {
    return null;
  }
}

function registry(): WorkspaceRegistry {
  const list = workspaceList();
  const current = activeId();
  if (!list.length || !list.some((workspace) => workspace.id === current)) {
    throw new Error("No workspace registry is loaded for this graph");
  }
  return { version: 1, activeId: current, workspaces: list };
}

async function persist(next: WorkspaceRegistry, scope: WorkspaceOperation): Promise<void> {
  scope.assert();
  installing = next;
  let outcome: "durable" | "published-unsynced";
  try {
    outcome = await scope.after(writeOwned(scope.owner, backend().saveWorkspaces(
      JSON.stringify({ ...next, workspaces: [...next.workspaces, ...foreignWorkspaces] }),
    )));
  } catch (error) {
    if (!scope.owner()) throw error;
    // A transport failure may arrive after publication. Read the serialized
    // registry before another queued operation can build a replacement.
    scope.assert();
    try {
      const loaded = parseRegistry(await scope.after(readOwned(scope.owner, backend().loadWorkspaces())));
      if (loaded) installLoaded(loaded);
      else clearWorkspaces();
    } catch {
      scope.assert();
      clearWorkspaces();
    }
    throw error;
  }
  if (outcome === "published-unsynced")
    pushToast(msg("workspaces-workspace-changes-are-visible-but-directory-sync-failed"), "error");
}

function installLoaded(loaded: WorkspaceRegistry & { foreign: unknown[] }) {
  foreignWorkspaces = loaded.foreign;
  install(loaded);
}

function install(next: WorkspaceRegistry) {
  installing = null;
  setWorkspaceList(next.workspaces);
  setActiveId(next.activeId);
  setSessionWorkspaceId(next.activeId);
}

function applyWorkspace(workspace: Workspace) {
  const parsed = parsePersistedSession(JSON.stringify(workspace.blob));
  if (!parsed) throw new Error(`Workspace “${workspace.name || "Default"}” is invalid`);
  // Runtime workspace switches intentionally call the audited apply boundary
  // directly. restoreSession()'s pristineDefault() gate is launch-only.
  applyParsedSession(parsed);
  scheduleSessionSave();
}

function workspaceId(): string {
  const uuid = globalThis.crypto?.randomUUID?.();
  return uuid ? `workspace-${uuid}` : `workspace-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
}

/** Clear the in-memory registry and session workspace ID, then load and validate
 * this graph's registry. If loading fails, later session saves omit workspaceId.
 * The backend creates a missing registry from the session file. One session-owned
 * recovery decision compares the original restore and current live intent:
 * a missing or mismatched session selects the parked active workspace and
 * schedules a session save, unless a newer live edit intervened. Such an edit
 * wins and a toast reports the skipped recovery. A matching session stays live.
 * Invalid registry, backend failure, graph change, or malformed parked session
 * rejects and leaves the registry clear. Calls serialize per graph; cost follows
 * registry and session bytes plus one UI apply when recovery succeeds. */
export function initializeWorkspaces(): Promise<void> {
  return enqueue(async (scope) => {
    const recover = prepareWorkspaceRecovery();
    foreignWorkspaces = [];
    setWorkspaceList([]);
    setActiveId("");
    const loaded = parseRegistry(await scope.after(readOwned(scope.owner, backend().loadWorkspaces())));
    if (!loaded) throw new Error("The named-workspace registry is invalid");
    const current = recover(loaded.activeId, loaded.workspaces.find((workspace) => workspace.id === loaded.activeId)!.blob);
    loaded.workspaces = loaded.workspaces.map((workspace) =>
      workspace.id === loaded.activeId ? { ...workspace, blob: current } : workspace
    );
    installLoaded(loaded);
  });
}

/** Flush the current session, save it in the registry, persist the
 * target as active, then apply the target session to the UI. Unknown ID rejects.
 * Registry failure rejects and attempts a disk reread. If applying the target
 * fails after persistence, the persisted active ID may already have changed.
 * Cost follows session and registry bytes. */
export function switchWorkspace(targetId: string): Promise<void> {
  return enqueue(async (scope) => {
    await scope.after(writeOwned(scope.owner, flushSession()));
    const current = registry();
    const target = current.workspaces.find((workspace) => workspace.id === targetId);
    if (!target) throw new Error("Workspace not found");
    const next: WorkspaceRegistry = {
      version: 1,
      activeId: targetId,
      workspaces: current.workspaces.map((workspace) =>
        workspace.id === current.activeId
          ? { ...workspace, blob: buildPersistedSession() }
          : workspace
      ),
    };
    await persist(next, scope);
    install(next);
    if (targetId !== current.activeId) {
      applyWorkspace(next.workspaces.find((workspace) => workspace.id === targetId)!);
    }
  });
}

/** Create and activate a workspace with a default Journals session. The name
 * is trimmed and limited to 80 characters; empty or duplicate names are
 * allowed. Flush the current session and persist the new registry before
 * applying the new workspace UI. Returns its generated ID on success;
 * persistence and graph-change errors reject. Cost follows session and registry
 * bytes. */
export function createWorkspace(name: string): Promise<string> {
  return enqueue(async (scope) => {
    await scope.after(writeOwned(scope.owner, flushSession()));
    const current = registry();
    const id = workspaceId();
    const fresh: Workspace = { id, name: normalizeName(name), blob: defaultWorkspaceSession() };
    const next: WorkspaceRegistry = {
      version: 1,
      activeId: id,
      workspaces: [
        ...current.workspaces.map((workspace) =>
          workspace.id === current.activeId
            ? { ...workspace, blob: buildPersistedSession() }
            : workspace
        ),
        fresh,
      ],
    };
    await persist(next, scope);
    install(next);
    applyWorkspace(fresh);
    return id;
  });
}

export function renameWorkspace(id: string, name: string): Promise<void> {
  return enqueue(async (scope) => {
    const current = registry();
    if (!current.workspaces.some((workspace) => workspace.id === id)) throw new Error("Workspace not found");
    const next = {
      ...current,
      workspaces: current.workspaces.map((workspace) =>
        workspace.id === id ? { ...workspace, name: normalizeName(name) } : workspace
      ),
    };
    await persist(next, scope);
    install(next);
  });
}

/** Delete a workspace from the graph registry. Unknown IDs reject. Deleting
 * the active workspace activates the first survivor; deleting the last
 * creates a new empty-named default workspace instead. Persist the registry
 * before applying replacement UI. Backend errors reject. Cost follows session
 * and registry bytes. */
export function deleteWorkspace(id: string): Promise<void> {
  return enqueue(async (scope) => {
    const current = registry();
    const removed = current.workspaces.find((workspace) => workspace.id === id);
    if (!removed) throw new Error("Workspace not found");
    const deletingActive = id === current.activeId;
    if (deletingActive) await scope.after(writeOwned(scope.owner, flushSession()));
    let remaining = current.workspaces.filter((workspace) => workspace.id !== id);
    if (!remaining.length) {
      remaining = [{ id: workspaceId(), name: "", blob: defaultWorkspaceSession() }];
    }
    const next: WorkspaceRegistry = {
      version: 1,
      activeId: deletingActive ? remaining[0].id : current.activeId,
      workspaces: remaining,
    };
    await persist(next, scope);
    install(next);
    if (deletingActive) applyWorkspace(next.workspaces[0]);
  });
}

/** Every saved workspace follows a rename's map at once, once, also in the registry a switch is writing; the registry
 * is then written after that switch. None names the page: no write. A failed write is told, and the rename stands. */
export function followPagesInWorkspaces(follow: PageFollower): void {
  let followed = false;
  const follows = (list: Workspace[]) => list.map((workspace) => {
    const blob = followPagesInSession(workspace.blob, follow);
    if (blob === workspace.blob) return workspace;
    followed = true;
    return { ...workspace, blob };
  });
  const list = follows(workspaceList());
  if (installing) installing.workspaces = follows(installing.workspaces);
  if (!followed) return;
  setWorkspaceList(list);
  const owner = bindingOwner();
  void enqueue((scope) => persist(registry(), scope).then(() => { installing = null; })).catch((error) => {
    if (owner()) pushToast(msg("workspaces-rename-not-saved", { error: String(error) }), "error");
  });
}

export function workspaceDisplayName(workspace: Pick<Workspace, "name">): string {
  return workspace.name || "Default";
}

/** Clear the reactive workspace list and active ID, the session's workspace ID
 * and pending startup recovery evidence. Later session saves omit workspaceId
 * until another registry is installed. Persisted files remain; registry
 * operations fail until reinitialization. Does not cancel an in-flight load.
 * O(1), synchronous, no disk I/O. */
export function clearWorkspaces() {
  installing = null;
  foreignWorkspaces = [];
  setWorkspaceList([]);
  setActiveId("");
  setSessionWorkspaceId(null);
}

export function resetWorkspacesForTest() {
  clearWorkspaces();
  operationQueue = {};
}
