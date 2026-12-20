import { describe, expect, it, vi } from "vitest";
import { AndroidRootClosePhase, createAndroidRootCloseCoordinator } from "./navigation/androidBack";
import { createSafeCloseCoordinator, type SafeCloseDeps } from "./navigation/safeClose";
import type { DiscardReason } from "./interface/backend";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

function harness(overrides: Partial<SafeCloseDeps> = {}) {
  const transitions: boolean[] = [];
  const deps: SafeCloseDeps = {
    blurActive: vi.fn(),
    endEdit: vi.fn(),
    flushPdfWork: vi.fn(async () => true),
    flushAll: vi.fn(async () => true),
    confirmDiscard: vi.fn(async () => false),
    flushSession: vi.fn(async () => {}),
    setTransition: vi.fn((active) => transitions.push(active)),
    notifyPdfFailure: vi.fn(),
    notifyStillSaving: vi.fn(),
    notifyConfirmationFailure: vi.fn(),
    runBounded: async (operation) => operation,
    ...overrides,
  };
  return { deps, transitions, safeClose: createSafeCloseCoordinator(deps) };
}

function androidRootClose(
  safeClose: ReturnType<typeof createSafeCloseCoordinator>,
  finishActivity: () => Promise<void>,
  overrides: Partial<{ finishActivityFailed: () => void }> = {},
) {
  const deps = {
    finishActivity,
    finishActivityFailed: vi.fn(),
    ...overrides,
  };
  return { deps, rootClose: createAndroidRootCloseCoordinator(safeClose, deps) };
}

describe("GH #161 shared safe-close transaction", () => {
  it("records a discard only when the user accepts losing work, and a failing record never blocks the close (GH #540)", async () => {
    const declined = harness({ flushAll: vi.fn(async () => false), confirmDiscard: vi.fn(async () => false), recordDiscard: vi.fn(async () => {}) });
    await expect(declined.safeClose.prepare()).resolves.toBe("rejected");
    expect(declined.deps.recordDiscard).not.toHaveBeenCalled();

    const accepted = harness({
      flushAll: vi.fn(async () => false),
      confirmDiscard: vi.fn(async () => true),
      recordDiscard: vi.fn(async () => { throw new Error("backend gone"); }),
    });
    await expect(accepted.safeClose.prepare()).resolves.toBe("accepted");
    expect(accepted.deps.recordDiscard).toHaveBeenCalledExactlyOnceWith("failed");
    expect(accepted.deps.flushSession).toHaveBeenCalledOnce();

    const saved = harness({ recordDiscard: vi.fn(async () => {}) });
    await expect(saved.safeClose.prepare()).resolves.toBe("accepted");
    expect(saved.deps.recordDiscard).not.toHaveBeenCalled();
  });

  it("records still-saving when the page flush is still running at its bound (GH #540)", async () => {
    const stuck = harness({
      flushAll: vi.fn(() => new Promise<boolean>(() => {})),
      confirmDiscard: vi.fn(async () => true),
      recordDiscard: vi.fn(async () => {}),
      // Both the soft bound and the grace period expire on the stuck flush.
      runBounded: (operation, _timeoutMs, fallback) =>
        typeof fallback === "symbol" ? Promise.resolve(fallback) : operation,
    });
    await expect(stuck.safeClose.prepare()).resolves.toBe("accepted");
    expect(stuck.deps.recordDiscard).toHaveBeenCalledExactlyOnceWith("still-saving");
  });

  it("does not accept a retired close after reset starts a new transaction", async () => {
    const oldDrain = deferred<boolean>();
    const flushPdfWork = vi.fn()
      .mockImplementationOnce(() => oldDrain.promise)
      .mockResolvedValueOnce(true);
    const { safeClose } = harness({ flushPdfWork });
    const oldClose = safeClose.prepare();
    await vi.waitFor(() => expect(flushPdfWork).toHaveBeenCalledOnce());
    safeClose.reset();
    const newClose = safeClose.prepare();
    await vi.waitFor(() => expect(flushPdfWork).toHaveBeenCalledTimes(2));
    oldDrain.resolve(true);
    await expect(oldClose).resolves.toBe("rejected");
    await expect(newClose).resolves.toBe("accepted");
  });

  it("flushes graph and session once before an accepted Android root exit", async () => {
    const { deps, safeClose, transitions } = harness();
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("exit_requested");
    expect(deps.blurActive).toHaveBeenCalledOnce();
    expect(deps.endEdit).toHaveBeenCalledOnce();
    expect(deps.flushPdfWork).toHaveBeenCalledOnce();
    expect(deps.flushAll).toHaveBeenCalledOnce();
    expect(deps.confirmDiscard).not.toHaveBeenCalled();
    expect(deps.flushSession).toHaveBeenCalledOnce();
    expect(exit).toHaveBeenCalledOnce();
    expect(transitions).toEqual([true]);
    expect(safeClose.inFlight()).toBe(true);
  });

  it("consumes repeated root Back while the first flush is in flight", async () => {
    const flush = deferred<boolean>();
    const { deps, safeClose } = harness({ flushAll: vi.fn(() => flush.promise) });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    const first = rootClose.request();
    await Promise.resolve();
    await expect(rootClose.request()).resolves.toBe("in_flight");
    expect(deps.flushAll).toHaveBeenCalledOnce();
    expect(exit).not.toHaveBeenCalled();

    flush.resolve(true);
    await expect(first).resolves.toBe("exit_requested");
    expect(exit).toHaveBeenCalledOnce();
  });

  it("keeps the app open and resets when a failed flush is not explicitly discarded", async () => {
    const { deps, safeClose, transitions } = harness({
      flushAll: vi.fn(async () => false),
      confirmDiscard: vi.fn(async () => false),
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("rejected");
    expect(deps.confirmDiscard).toHaveBeenCalledOnce();
    expect(deps.flushSession).not.toHaveBeenCalled();
    expect(exit).not.toHaveBeenCalled();
    expect(transitions).toEqual([true, false]);
    expect(safeClose.inFlight()).toBe(false);
  });

  it("enrolls pending PDF state before page flush and rejects a failed PDF drain", async () => {
    const order: string[] = [];
    const { deps, safeClose, transitions } = harness({
      flushPdfWork: vi.fn(async () => {
        order.push("pdf");
        return false;
      }),
      flushAll: vi.fn(async () => {
        order.push("pages");
        return true;
      }),
      confirmDiscard: vi.fn(async () => false),
    });

    await expect(safeClose.prepare()).resolves.toBe("rejected");

    expect(order).toEqual(["pdf"]);
    expect(deps.flushAll).not.toHaveBeenCalled();
    expect(deps.confirmDiscard).not.toHaveBeenCalled();
    expect(deps.notifyPdfFailure).toHaveBeenCalledOnce();
    expect(transitions).toEqual([true, false]);
  });

  it("continues only after explicit discard when the graph flush fails", async () => {
    const { deps, safeClose } = harness({
      flushAll: vi.fn(async () => false),
      confirmDiscard: vi.fn(async () => true),
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("exit_requested");
    expect(deps.confirmDiscard).toHaveBeenCalledExactlyOnceWith("failed");
    expect(deps.flushSession).toHaveBeenCalledOnce();
    expect(exit).toHaveBeenCalledOnce();
  });

  // Ported from master fea3c314b (Direct Files data-safety audit, finding 11):
  // a flush that has merely not finished within 4 s is slow, not broken. The
  // close waits out a grace period on the SAME flush before offering discard.
  it("waits out a grace period before treating a slow flush as unsaved", async () => {
    const landsLate = deferred<boolean>();
    const waited: number[] = [];
    const runBounded: SafeCloseDeps["runBounded"] = async (operation, timeoutMs, fallback) => {
      if (operation !== landsLate.promise) return operation;
      waited.push(timeoutMs);
      // Only the soft bound expires; the grace period sees it through.
      if (timeoutMs === 4000) return fallback;
      return operation;
    };
    const { deps, safeClose } = harness({
      flushAll: vi.fn(() => landsLate.promise),
      confirmDiscard: vi.fn(async () => true),
      runBounded,
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    const closing = rootClose.request();
    await Promise.resolve();
    landsLate.resolve(true);

    await expect(closing).resolves.toBe("exit_requested");
    expect(deps.confirmDiscard).not.toHaveBeenCalled();
    expect(deps.notifyStillSaving).toHaveBeenCalledOnce();
    expect(waited.filter((ms) => ms > 4000)).not.toEqual([]);
    expect(deps.flushAll).toHaveBeenCalledOnce();
    expect(exit).toHaveBeenCalledOnce();
  });

  it("asks in different words when even the grace period runs out", async () => {
    const never = new Promise<boolean>(() => {});
    const runBounded: SafeCloseDeps["runBounded"] = async (operation, _timeoutMs, fallback) =>
      (operation === never ? fallback : operation);
    const reasons: DiscardReason[] = [];
    const { deps, safeClose } = harness({
      flushAll: vi.fn(() => never),
      confirmDiscard: vi.fn(async (reason) => { reasons.push(reason); return true; }),
      runBounded,
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("exit_requested");
    expect(deps.notifyStillSaving).toHaveBeenCalledOnce();
    expect(reasons).toEqual(["still-saving"]);
    expect(exit).toHaveBeenCalledOnce();
  });

  it("treats confirmation failure as rejection and leaves edits open", async () => {
    const { deps, safeClose, transitions } = harness({
      flushAll: vi.fn(async () => { throw new Error("save failed"); }),
      confirmDiscard: vi.fn(async () => { throw new Error("dialog failed"); }),
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("rejected");
    expect(deps.notifyConfirmationFailure).toHaveBeenCalledOnce();
    expect(exit).not.toHaveBeenCalled();
    expect(transitions).toEqual([true, false]);
  });

  it("keeps accepted graph-close policy when the best-effort session flush fails", async () => {
    const { safeClose } = harness({
      flushSession: vi.fn(async () => { throw new Error("session failed"); }),
    });
    const exit = vi.fn(async () => {});
    const { rootClose } = androidRootClose(safeClose, exit);

    await expect(rootClose.request()).resolves.toBe("exit_requested");
    expect(exit).toHaveBeenCalledOnce();
  });

  it("keeps the shield after activity exit rejection and retries only the exit", async () => {
    const { deps, safeClose, transitions } = harness();
    const exit = vi.fn()
      .mockRejectedValueOnce(new Error("plugin unavailable"))
      .mockResolvedValueOnce(undefined);
    const finishActivityFailed = vi.fn();
    const { rootClose } = androidRootClose(safeClose, exit, { finishActivityFailed });

    await expect(rootClose.request()).resolves.toBe("exit_failed");
    expect(finishActivityFailed).toHaveBeenCalledOnce();
    expect(rootClose.phase()).toBe(AndroidRootClosePhase.PreparedAwaitingExit);
    expect(safeClose.inFlight()).toBe(true);
    expect(transitions).toEqual([true]);
    expect(deps.flushAll).toHaveBeenCalledOnce();

    await expect(rootClose.request()).resolves.toBe("exit_requested");
    expect(deps.flushAll).toHaveBeenCalledOnce();
    expect(exit).toHaveBeenCalledTimes(2);
    expect(transitions).toEqual([true]);
  });

  it("a second Back while the activity exit is pending never re-runs the flush or the discard prompt", async () => {
    const { deps, safeClose } = harness();
    const exitGate = deferred<void>();
    const exit = vi.fn(() => exitGate.promise);
    const { rootClose } = androidRootClose(safeClose, exit);

    const first = rootClose.request();
    await vi.waitFor(() => expect(exit).toHaveBeenCalledOnce());
    const second = rootClose.request();
    exitGate.resolve();
    await expect(first).resolves.toBe("exit_requested");
    await expect(second).resolves.toBe("exit_requested");
    expect(deps.flushAll).toHaveBeenCalledOnce();
    expect(deps.confirmDiscard).not.toHaveBeenCalled();
    expect(deps.setTransition).toHaveBeenCalledTimes(1);
  });
});
