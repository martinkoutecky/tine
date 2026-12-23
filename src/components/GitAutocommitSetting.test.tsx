import { afterEach, expect, it, vi } from "vitest";
import { render } from "solid-js/web";
import { GitAutocommitSetting } from "../settings/GitAutocommitSetting";
import { backend } from "../interface/backend";
import type { GitStatus, LastAttempt, SyncStatus } from "../interface/ipc.gen";
import { gitStatus, lastGitAttempt } from "../tests/gitStatus";
import { setGraphMeta } from "../graphSession";
import type { GraphMeta } from "../types";

afterEach(() => { vi.restoreAllMocks(); setGraphMeta(null); document.body.innerHTML = ""; });

const repo = ({ last, ...overrides }: Partial<Omit<GitStatus, "last">> & { last?: Partial<LastAttempt> } = {}) =>
  gitStatus({ ...overrides, last: lastGitAttempt(last) });
function mount() {
  setGraphMeta({ root: "/graph" } as GraphMeta);
  const root = document.createElement("div"); document.body.append(root);
  const dispose = render(() => <GitAutocommitSetting />, root);
  return { root, dispose };
}

it("separates three general rules from this device's git status", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({
    last: { commit: "0123456789", committed_at: 1700000000, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: ["logseq/.tine-*"] },
    sync_unusable: ["no-upstream", "configure one tracked upstream before syncing"],
  }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.textContent).toContain("Branch: main"));
  expect(Array.from(root.querySelectorAll("h1,h2,h3,h4,h5,h6,[role=heading]"), el => el.textContent)).toEqual(["When Tine commits", "Sync", "Ignored files"]);
  expect(root.textContent).toContain("even while you keep editing");
  for (const text of ["Branch: main", "Last commit 01234567", "Tine can't sync here", "Tine added logseq/.tine-*"]) {
    expect(Array.from(root.querySelectorAll("[role=status]"), el => el.textContent).some(line => line?.includes(text))).toBe(true);
  }
  dispose();
});

it("makes the bound graph a repository and exposes its controls with automatic commits off", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ repository: false, branch: null }));
  let finish!: (s: GitStatus) => void;
  const init = vi.spyOn(backend(), "gitInitGraph").mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-init]")).not.toBeNull());
  root.querySelector<HTMLButtonElement>("[data-git-init]")!.click();
  expect(root.querySelector<HTMLButtonElement>("[data-git-init]")!.disabled).toBe(true);
  finish(repo());
  await vi.waitFor(() => expect(root.querySelector<HTMLSelectElement>("[data-git-policy]")?.value).toBe("off"));
  expect(init).toHaveBeenCalledOnce(); expect(root.querySelector("[data-git-init]")).toBeNull();
  dispose();
});

it("shows init refusal and permits retry without changing the policy", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ repository: false, branch: null }));
  vi.spyOn(backend(), "gitInitGraph").mockRejectedValue(new Error("folder changed"));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-init]")).not.toBeNull());
  root.querySelector<HTMLButtonElement>("[data-git-init]")!.click();
  await vi.waitFor(() => expect(root.querySelector('[role="alert"]')?.textContent).toContain("folder changed"));
  expect(root.querySelector<HTMLButtonElement>("[data-git-init]")!.disabled).toBe(false);
  expect(root.querySelector("[data-git-policy]")).toBeNull();
  dispose();
});

it("passes the optional remote, offers existing sign-in on auth failure and finishes setup without another init", async () => {
  const remote = { name: "origin", url: "https://example.org/me/graph.git", https_origin: "https://example.org" };
  const pending = repo({ remote, setup_pending: true, last: { sync: sync({ code: "auth-required", at: 1, ok_at: null, failures: 1, persistent: true }) } });
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ repository: false, branch: null }));
  const init = vi.spyOn(backend(), "gitInitGraph").mockResolvedValue(pending);
  vi.spyOn(backend(), "gitSignIn").mockResolvedValue({ ...pending, signed_in: "me" });
  const finish = vi.spyOn(backend(), "gitFinishSetup").mockResolvedValue(repo({ remote }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-initial-remote]")).not.toBeNull());
  const url = root.querySelector<HTMLInputElement>("[data-git-initial-remote]")!;
  url.value = remote.url; url.dispatchEvent(new Event("input", { bubbles: true }));
  root.querySelector<HTMLButtonElement>("[data-git-init]")!.click();
  await vi.waitFor(() => expect(root.textContent).toContain("Finish repository setup"));
  expect(init).toHaveBeenCalledWith(remote.url);
  expect(root.querySelector<HTMLSelectElement>("[data-git-policy]")!.disabled).toBe(true);
  root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
  await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-form]")).not.toBeNull());
  root.querySelector<HTMLInputElement>("[data-git-username]")!.value = "me";
  root.querySelector<HTMLInputElement>("[data-git-token]")!.value = "private-token";
  root.querySelector("[data-git-sign-in-form]")!.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
  await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-form]")).toBeNull());
  root.querySelector<HTMLButtonElement>("[data-git-init]")!.click();
  await vi.waitFor(() => expect(root.querySelector("[data-git-init]")).toBeNull());
  expect(finish).toHaveBeenCalledWith(remote.url); expect(init).toHaveBeenCalledOnce();
  expect(root.querySelector<HTMLSelectElement>("[data-git-policy]")!.value).toBe("off");
  dispose();
});

it("offers the conversion repair before sync can be enabled", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ sync_unusable: ["refused", "core.autocrlf"], line_endings: { safe: true, differing: 0, sample: null, reason: null } }));
  const repair = vi.spyOn(backend(), "gitDisableLineEndings").mockResolvedValue(repo());
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-sync-fix=line-endings]")).not.toBeNull());
  expect(root.querySelector<HTMLOptionElement>('[value="sync-on-demand"]')!.disabled).toBe(true);
  root.querySelector<HTMLButtonElement>("[data-git-sync-fix=line-endings]")!.click();
  await vi.waitFor(() => expect(repair).toHaveBeenCalledOnce());
  await vi.waitFor(() => expect(root.querySelector<HTMLOptionElement>('[value="sync-on-demand"]')!.disabled).toBe(false));
  dispose();
});

it("shows deferred cleanup separately from a successful commit and clears it on recovery", async () => {
  vi.useFakeTimers();
  try {
    const last = { committed_at: 1_700_000_000, commit: "0123456789abcdef", refused: null, stale_lock: null };
    const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({
      policy: "commit", last: { ...last, repack_deferred: true },
    }));
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.textContent).toContain("Git cleanup is waiting"));
    expect(root.textContent).toContain("Last commit 01234567");
    expect(root.textContent).toContain("commits continue");
    expect(root.textContent).toContain("retry automatically");
    expect(root.textContent).not.toContain("Last attempt failed");
    expect(root.querySelector("[role=alert]")).toBeNull();
    status.mockResolvedValue(repo({ policy: "commit", last }));
    await vi.advanceTimersByTimeAsync(15_000);
    expect(root.textContent).not.toContain("Git cleanup is waiting");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("turns autocommit on for the bound graph and changes its interval", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo());
  const set = vi.spyOn(backend(), "setGitAutocommit").mockImplementation(async (policy, minutes) => repo({ policy, interval_minutes: minutes }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-policy]")).not.toBeNull());
  expect(root.textContent).toContain("Branch: main");
  expect(root.querySelector("[data-git-interval]")).toBeNull();
  const select = root.querySelector<HTMLSelectElement>("[data-git-policy]")!;
  select.value = "commit"; select.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(root.querySelector("[data-git-interval]")).not.toBeNull());
  expect(set).toHaveBeenCalledWith("commit", 10);
  const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
  interval.value = "30"; interval.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(set).toHaveBeenLastCalledWith("commit", 30));
  dispose();
});

it("offers no control outside a repository or off desktop, and names why Tine can't commit", async () => {
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ repository: false, branch: null, unusable: ["not-a-repository", "The graph is not in a git repository."] }));
  let view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("isn't in a git repository"));
  expect(view.root.querySelector("[data-git-policy]")).toBeNull();
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue({ available: false });
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("not available on this device yet"));
  expect(view.root.querySelector("[data-git-policy]")).toBeNull();
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({ policy: "commit", unusable: ["sparse", "The repository uses sparse checkout."], last: { committed_at: 1_700_000_000, commit: "0123456789abcdef", refused: null, stale_lock: "/graph/.git/index.lock" } }));
  view = mount();
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-unusable=sparse]")).not.toBeNull());
  expect(view.root.textContent).toContain("Last commit 01234567");
  expect(view.root.textContent).toContain("/graph/.git/index.lock has been held");
  view.dispose();
});

it("keeps a failed change on screen and shows the device's actual choice", async () => {
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo());
  vi.spyOn(backend(), "setGitAutocommit").mockRejectedValue(new Error("disk full"));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-policy]")).not.toBeNull());
  const select = root.querySelector<HTMLSelectElement>("[data-git-policy]")!;
  select.value = "commit"; select.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(root.querySelector("[role=alert]")?.textContent).toContain("Couldn't change git settings: disk full"));
  expect(status).toHaveBeenCalledTimes(2);
  expect(root.querySelector<HTMLSelectElement>("[data-git-policy]")!.value).toBe("off");
  expect(root.querySelector("[data-git-interval]")).toBeNull();
  dispose();
});

it("names the ignore file and rule, explains removal, and discloses a failed setup", async () => {
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: [".syncthing.*"],
    },
  }));
  let view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine added .syncthing.* to /graph/.gitignore"));
  expect(view.root.textContent).toContain("If you delete a line, Tine won't add it back on this device");
  expect(view.root.textContent).toContain("Syncthing conflict copies are still committed unless your own rules ignore them");
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_failed: true, gitignore_lines: [".syncthing.*"],
    },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("couldn't confirm adding .syncthing.*"));
  expect(view.root.textContent).toContain("Temporary files are still excluded from Tine's commits");
  view.dispose();
});

it("names the Tine line, alone or with the Syncthing line, in the same status line (D-20261029-GT)", async () => {
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({
    policy: "sync-automatically", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: ["logseq/.tine-*"],
    },
  }));
  let view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine added logseq/.tine-* to /graph/.gitignore"));
  expect(view.root.textContent).toContain("takes copies of logseq/.tine-* files out of git (not off the disk)");
  expect(Array.from(view.root.querySelectorAll("[role=status]"), el => el.textContent).join("")).not.toContain(".syncthing.*");
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: [".syncthing.*", "logseq/.tine-*"],
    },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine added .syncthing.* and logseq/.tine-* to /graph/.gitignore"));
  expect(Array.from(view.root.querySelectorAll("[role=status]"), el => el.textContent).filter(line => line?.includes("Tine added"))).toHaveLength(1);
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_failed: true, gitignore_lines: ["logseq/.tine-*"],
    },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("couldn't confirm adding logseq/.tine-*"));
  expect(view.root.textContent).toContain("Tine's own files are still excluded from its commits");
  view.dispose(); document.body.innerHTML = "";

  // F4: upgraded autocommit graph receiving only logseq/.recycle, plus all-3 hint text.
  status.mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: ["logseq/.recycle"],
    },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine added logseq/.recycle to /graph/.gitignore."));
  expect(view.root.textContent).toContain("Tine adds .syncthing.*, logseq/.tine-* and logseq/.recycle to the graph's .gitignore");
  const recycleStatus = Array.from(view.root.querySelectorAll("[role=status]"), el => el.textContent).join("");
  expect(recycleStatus).not.toContain(".syncthing.*");
  expect(recycleStatus).not.toContain("logseq/.tine-*");
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({
    policy: "commit", last: {
      committed_at: null, commit: null, refused: null, stale_lock: null,
      gitignore_added: "/graph/.gitignore", gitignore_lines: [".syncthing.*", "logseq/.tine-*", "logseq/.recycle"],
    },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine added .syncthing.*, logseq/.tine-*, and logseq/.recycle to /graph/.gitignore."));
  view.dispose();
});

const sync = (over: Partial<SyncStatus> = {}): SyncStatus => ({
  running: false, at: 1_700_000_000, code: "pushed", message: null, path: null, ok_at: 1_700_000_000,
  failures: 0, persistent: false, line_endings: null, ...over,
});
const remote = { name: "origin", url: "https://example.org/me/notes.git", https_origin: "https://example.org" };

it("offers the sync options with the remote, runs Sync now, and refuses them with the repository's reason", async () => {
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ remote }));
  const set = vi.spyOn(backend(), "setGitAutocommit").mockImplementation(async (policy, minutes) => repo({ policy, interval_minutes: minutes, remote }));
  const now = vi.spyOn(backend(), "gitSyncNow").mockResolvedValue(repo({ policy: "sync-on-demand", remote, last: { committed_at: null, commit: null, refused: null, stale_lock: null, sync: sync({ running: true }) } }));
  let view = mount();
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-remote=origin]")).not.toBeNull());
  expect(view.root.textContent).toContain("Remote: origin (https://example.org/me/notes.git)");
  expect(view.root.querySelector("[data-git-sync-now]")).toBeNull();
  const select = view.root.querySelector<HTMLSelectElement>("[data-git-policy]")!;
  expect([...select.options].map((o) => o.value)).toEqual(["off", "commit", "sync-on-demand", "sync-automatically"]);
  select.value = "sync-on-demand"; select.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-sync-now]")).not.toBeNull());
  expect(set).toHaveBeenCalledWith("sync-on-demand", 10);
  expect(view.root.querySelector("[data-git-interval]")).not.toBeNull();
  view.root.querySelector<HTMLButtonElement>("[data-git-sync-now]")!.click();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Syncing…"));
  expect(now).toHaveBeenCalledOnce();
  expect(view.root.querySelector<HTMLButtonElement>("[data-git-sync-now]")!.disabled).toBe(true);
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({ sync_unusable: ["refused", "The graph folder is inside a bigger repository."] }));
  view = mount();
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-sync-unusable=refused]")).not.toBeNull());
  expect(view.root.textContent).toContain("Tine can't sync here: The graph folder is inside a bigger repository.");
  const options = [...view.root.querySelector<HTMLSelectElement>("[data-git-policy]")!.options];
  expect(options.filter((o) => o.disabled).map((o) => o.value)).toEqual(["sync-on-demand", "sync-automatically"]);
  view.dispose();
});

it("names each sync problem in plain language with a way to fix it", async () => {
  const last = { committed_at: null, commit: null, refused: null, stale_lock: null };
  const status = vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({
    policy: "sync-on-demand", remote, last: { ...last, sync: sync({ code: "diverged", ok_at: null, persistent: true, failures: 1 }) },
  }));
  let view = mount();
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-sync-problem=diverged]")).not.toBeNull());
  expect(view.root.textContent).toContain("both have new commits");
  expect(view.root.textContent).toContain("didn't finish");
  expect(view.root.querySelector("[data-git-sync-command]")!.textContent).toBe('git -C "/graph" pull');
  expect(view.root.querySelector("[data-git-sync-fix=copy-command]")).not.toBeNull();
  view.dispose(); document.body.innerHTML = "";

  status.mockResolvedValue(repo({
    policy: "sync-automatically", remote,
    last: { ...last, sync: sync({ code: "pull-refused", path: "pages/link.md", message: "it is a symbolic link", persistent: true }) },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine can't update pages/link.md: it is a symbolic link."));
  view.dispose(); document.body.innerHTML = "";

  // A refusal after some files were updated names the path and says so.
  status.mockResolvedValue(repo({
    policy: "sync-automatically", remote,
    last: { ...last, sync: sync({ code: "pull-stopped", path: "pages/a.md", message: "a staged change", persistent: true }) },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Tine stopped updating the graph at pages/a.md: a staged change. Some files were already updated. Fix it in git"));
  view.dispose(); document.body.innerHTML = "";

  // A stored SSH address says what to do, before a sync and after one.
  status.mockResolvedValue(repo({
    policy: "sync-automatically", sync_unusable: ["ssh-address", ""],
    last: { ...last, sync: sync({ code: "ssh-address", persistent: true }) },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.querySelector("[data-git-sync-unusable=ssh-address]")?.textContent).toContain("the remote's address is an SSH one"));
  expect(view.root.querySelector("[data-git-sync-problem=ssh-address]")?.textContent).toContain("change it to the repository's https:// address");
  view.dispose(); document.body.innerHTML = "";

  // A row this build has no wording for still names the path and how to go on.
  status.mockResolvedValue(repo({
    policy: "sync-automatically", remote,
    last: { ...last, sync: sync({ code: "pull-later-row", path: "pages/a.md", message: "a symlink appeared", persistent: true }) },
  }));
  view = mount();
  await vi.waitFor(() => expect(view.root.textContent).toContain("Syncing stopped at pages/a.md: a symlink appeared. Some files may already be updated."));
  view.dispose();
});

it("signs in to the remote's host without keeping the token on the page, and signs out", async () => {
  const last = { committed_at: null, commit: null, refused: null, stale_lock: null, sync: sync({ code: "auth-required", persistent: true }) };
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ policy: "sync-on-demand", remote, last }));
  const signIn = vi.spyOn(backend(), "gitSignIn").mockResolvedValue(repo({ policy: "sync-on-demand", remote, last, signed_in: "me" }));
  const signOut = vi.spyOn(backend(), "gitSignOut").mockResolvedValue(repo({ policy: "sync-on-demand", remote, last }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.textContent).toContain("Not signed in to https://example.org."));
  expect(root.textContent).toContain("Sign in again with a new token");
  root.querySelector<HTMLButtonElement>("[data-git-sync-fix=sign-in]")!.click();
  await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-form]")).not.toBeNull());
  expect(root.textContent).toContain("GitHub");
  expect(root.textContent).toContain("Codeberg");
  const token = root.querySelector<HTMLInputElement>("[data-git-token]")!;
  expect(token.type).toBe("password");
  root.querySelector<HTMLInputElement>("[data-git-username]")!.value = "me";
  token.value = "secret-token";
  root.querySelector<HTMLFormElement>("[data-git-sign-in-form]")!.dispatchEvent(new Event("submit", { cancelable: true }));
  await vi.waitFor(() => expect(root.textContent).toContain("Signed in to https://example.org as me."));
  expect(signIn).toHaveBeenCalledWith("me", "secret-token");
  expect(root.querySelector("[data-git-sign-in-form]")).toBeNull();
  expect(root.innerHTML).not.toContain("secret-token");
  root.querySelector<HTMLButtonElement>("[data-git-sign-out]")!.click();
  await vi.waitFor(() => expect(root.textContent).toContain("Not signed in"));
  expect(signOut).toHaveBeenCalledOnce();
  dispose();
});

it("GS-LOCK: Settings offers to remove a stale index.lock under the commit-only policy", async () => {
  const offer = { path: "/graph/.git/index.lock", modified: 1_700_000_000, token: "0:1:2" };
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ policy: "commit", last: { committed_at: null, commit: null, refused: ["busy", "Another git command is using the repository (its index.lock is held)."], stale_lock: null, stale_lock_offer: offer } }));
  const remove = vi.spyOn(backend(), "gitRemoveStaleLock").mockResolvedValue(repo({ policy: "commit" }));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-stale-lock] [data-git-sync-fix=remove-stale-lock]")).not.toBeNull());
  expect(root.querySelector("[data-git-stale-lock]")!.textContent).toContain("/graph/.git/index.lock");
  root.querySelector<HTMLButtonElement>("[data-git-sync-fix=remove-stale-lock]")!.click();
  await vi.waitFor(() => expect(remove).toHaveBeenCalledWith("0:1:2"));
  await vi.waitFor(() => expect(root.querySelector("[data-git-stale-lock]")).toBeNull());
  dispose();
});

/** Types into a field the way a person does: the value changes and an input event fires, nothing is committed yet. */
function type(field: HTMLInputElement, text: string) {
  field.focus(); field.value = text; field.dispatchEvent(new Event("input", { bubbles: true }));
}
/** Lets the 15-second status poll run and waits until its answer (a new last commit) is on screen. */
async function poll(root: HTMLElement, commit: string) {
  await vi.advanceTimersByTimeAsync(15_000);
  await vi.waitFor(() => expect(root.querySelector(`[data-git-last-commit="${commit}"]`)).not.toBeNull());
}
const committed = (commit: string) => lastGitAttempt({ committed_at: 1_700_000_000, commit });

it("#1035: a status refresh never overwrites what the person is typing in a git field", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "commit", remote, signed_in: "old", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const set = vi.spyOn(backend(), "setGitAutocommit").mockImplementation(async (policy, minutes) => (device = { ...device, policy, interval_minutes: minutes }));
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-open]")).not.toBeNull());
    root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
    const username = root.querySelector<HTMLInputElement>("[data-git-username]")!;
    expect(username.value).toBe("old");
    type(username, "oneshinyboi");
    const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
    type(interval, "30");
    device = { ...device, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(username.value).toBe("oneshinyboi");
    expect(interval.value).toBe("30");
    interval.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(set).toHaveBeenLastCalledWith("commit", 30));
    device = { ...device, last: committed("cccccccc") };
    await poll(root, "cccccccc");
    expect(interval.value).toBe("30");
    expect(username.value).toBe("oneshinyboi");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: a refused sign-in keeps the typed username and clears only the token", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ policy: "sync-on-demand", remote }));
  vi.spyOn(backend(), "gitSignIn").mockRejectedValue(new Error("bad token"));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-open]")).not.toBeNull());
  root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
  const username = root.querySelector<HTMLInputElement>("[data-git-username]")!;
  const token = root.querySelector<HTMLInputElement>("[data-git-token]")!;
  type(username, "oneshinyboi"); type(token, "secret-token");
  root.querySelector<HTMLFormElement>("[data-git-sign-in-form]")!.dispatchEvent(new Event("submit", { cancelable: true }));
  await vi.waitFor(() => expect(root.querySelector("[role=alert]")?.textContent).toContain("bad token"));
  expect(root.querySelector("[data-git-sign-in-form]")).not.toBeNull();
  expect(username.value).toBe("oneshinyboi");
  expect(token.value).toBe("");
  dispose();
});

it("#1035: a refused interval shows the device's interval again", async () => {
  vi.spyOn(backend(), "gitAutocommitStatus").mockResolvedValue(repo({ policy: "commit" }));
  vi.spyOn(backend(), "setGitAutocommit").mockRejectedValue(new Error("disk full"));
  const { root, dispose } = mount();
  await vi.waitFor(() => expect(root.querySelector("[data-git-interval]")).not.toBeNull());
  const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
  type(interval, "30"); interval.dispatchEvent(new Event("change"));
  await vi.waitFor(() => expect(root.querySelector("[role=alert]")?.textContent).toContain("disk full"));
  expect(interval.value).toBe("10");
  type(interval, "0"); interval.dispatchEvent(new Event("change"));
  expect(interval.value).toBe("10");
  dispose();
});

it("#1035: the remote typed while setting up a repository survives a status refresh", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ repository: false, branch: null, last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-initial-remote]")).not.toBeNull());
    const url = root.querySelector<HTMLInputElement>("[data-git-initial-remote]")!;
    type(url, "https://example.org/me/notes.git");
    device = { ...device, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(url.value).toBe("https://example.org/me/notes.git");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

const nativeValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!;
/** Counts every assignment the component makes to the field's value; `typeAsPerson` bypasses the count. */
function watchWrites(field: HTMLInputElement) {
  const writes: string[] = [];
  Object.defineProperty(field, "value", { configurable: true, get() { return nativeValue.get!.call(this); }, set(text: string) { writes.push(text); nativeValue.set!.call(this, text); } });
  return writes;
}
function typeAsPerson(field: HTMLInputElement, text: string) {
  field.focus(); nativeValue.set!.call(field, text); field.dispatchEvent(new Event("input", { bubbles: true }));
}

it("#1035: while a git field is edited, nothing assigns its value, through typing and status refreshes", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "commit", remote, setup_pending: true, signed_in: "old", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-open]")).not.toBeNull());
    root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
    // The interval last: leaving it would end its edit.
    const fields = ["[data-git-username]", "[data-git-initial-remote]", "[data-git-interval]"].map(sel => root.querySelector<HTMLInputElement>(sel)!);
    const writes = fields.map(watchWrites);
    fields.forEach((field, i) => typeAsPerson(field, ["oneshinyboi", "https://example.org/me/other.git", "30"][i]));
    device = { ...device, signed_in: "someone", interval_minutes: 45, remote: { ...remote, url: "https://example.org/x.git" }, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(writes).toEqual([[], [], []]);
    expect(fields.map(field => field.value)).toEqual(["oneshinyboi", "https://example.org/me/other.git", "30"]);
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: an interval left without a change follows the device's value again", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "commit", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const set = vi.spyOn(backend(), "setGitAutocommit");
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-interval]")).not.toBeNull());
    const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
    // Replaced by the same text: the browser fires no change event.
    typeAsPerson(interval, "10");
    interval.dispatchEvent(new Event("blur"));
    device = { ...device, interval_minutes: 45, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(interval.value).toBe("45");
    expect(set).not.toHaveBeenCalled();
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: an untouched sign-in username follows the status (sign out clears it); an edited one is kept", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "sync-on-demand", remote, signed_in: "old", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    vi.spyOn(backend(), "gitSignOut").mockImplementation(async () => (device = { ...device, signed_in: null }));
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-open]")).not.toBeNull());
    root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
    const username = root.querySelector<HTMLInputElement>("[data-git-username]")!;
    expect(username.value).toBe("old");
    root.querySelector<HTMLButtonElement>("[data-git-sign-out]")!.click();
    await vi.waitFor(() => expect(root.textContent).toContain("Not signed in"));
    expect(root.querySelector("[data-git-username]")).toBe(username);
    expect(username.value).toBe("");
    typeAsPerson(username, "oneshinyboi");
    device = { ...device, signed_in: "someone", last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(username.value).toBe("oneshinyboi");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: an interval change answered after the person typed again keeps the newer text", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "commit", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    let answer!: () => void;
    vi.spyOn(backend(), "setGitAutocommit").mockImplementation((policy, minutes) => new Promise(resolve => {
      answer = () => resolve(device = { ...device, policy, interval_minutes: minutes });
    }));
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-interval]")).not.toBeNull());
    const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
    typeAsPerson(interval, "30"); interval.dispatchEvent(new Event("change"));
    typeAsPerson(interval, "45");
    answer();
    device = { ...device, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(interval.value).toBe("45");
    // Leaving the field with nothing in flight ends the edit: the device's value shows again.
    interval.dispatchEvent(new Event("blur"));
    await vi.waitFor(() => expect(interval.value).toBe("30"));
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: a sign-in form belongs to the origin it was opened for; another origin gets a fresh form", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "sync-on-demand", remote, signed_in: null, last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-sign-in-open]")).not.toBeNull());
    root.querySelector<HTMLButtonElement>("[data-git-sign-in-open]")!.click();
    typeAsPerson(root.querySelector<HTMLInputElement>("[data-git-username]")!, "name-for-a");
    typeAsPerson(root.querySelector<HTMLInputElement>("[data-git-token]")!, "token-for-a");
    // Same origin, another path: the same credential scope, the draft stays.
    device = { ...device, remote: { ...remote, url: "https://example.org/me/other.git" }, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(root.querySelector<HTMLInputElement>("[data-git-username]")!.value).toBe("name-for-a");
    expect(root.querySelector<HTMLInputElement>("[data-git-token]")!.value).toBe("token-for-a");
    // The tracked remote now points at another origin (changed in another git client).
    device = { ...device, remote: { name: "origin", url: "https://other.example/me/notes.git", https_origin: "https://other.example" }, last: committed("cccccccc") };
    await poll(root, "cccccccc");
    expect(root.textContent).toContain("https://other.example");
    expect(root.querySelector<HTMLInputElement>("[data-git-username]")!.value).toBe("");
    expect(root.querySelector<HTMLInputElement>("[data-git-token]")!.value).toBe("");
    // An origin this device is signed in to: its own saved username, and never the other origin's token.
    typeAsPerson(root.querySelector<HTMLInputElement>("[data-git-username]")!, "name-for-other");
    typeAsPerson(root.querySelector<HTMLInputElement>("[data-git-token]")!, "token-for-other");
    device = { ...device, remote: { name: "origin", url: "https://example.org:8443/me/notes.git", https_origin: "https://example.org:8443" }, signed_in: "saved-here", last: committed("dddddddd") };
    await poll(root, "dddddddd");
    expect(root.querySelector<HTMLInputElement>("[data-git-username]")!.value).toBe("saved-here");
    expect(root.querySelector<HTMLInputElement>("[data-git-token]")!.value).toBe("");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});

it("#1035: interval answers arriving out of order still end the edit, and the field follows the device again", async () => {
  vi.useFakeTimers();
  try {
    let device = repo({ policy: "commit", last: committed("aaaaaaaa") });
    vi.spyOn(backend(), "gitAutocommitStatus").mockImplementation(async () => device);
    const answers: (() => void)[] = [];
    vi.spyOn(backend(), "setGitAutocommit").mockImplementation((policy, minutes) => new Promise(resolve => {
      answers.push(() => resolve(device = { ...device, policy, interval_minutes: minutes }));
    }));
    const { root, dispose } = mount();
    await vi.waitFor(() => expect(root.querySelector("[data-git-interval]")).not.toBeNull());
    const interval = root.querySelector<HTMLInputElement>("[data-git-interval]")!;
    typeAsPerson(interval, "30"); interval.dispatchEvent(new Event("change"));
    typeAsPerson(interval, "45"); interval.dispatchEvent(new Event("change"));
    expect(answers.length).toBe(2);
    answers[1](); await vi.advanceTimersByTimeAsync(0);
    answers[0](); await vi.advanceTimersByTimeAsync(0);
    device = { ...device, interval_minutes: 60, last: committed("bbbbbbbb") };
    await poll(root, "bbbbbbbb");
    expect(interval.value).toBe("60");
    dispose();
  } finally {
    vi.useRealTimers();
  }
});
