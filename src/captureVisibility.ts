/** A show can arrive as an event or as the registration reply when loading
 * missed it. Process each generation once, ignoring superseded replies. */
export function captureRequests(prepare: (show: number) => Promise<void>) {
  let latest = 0;
  return async (show: number | null) => {
    if (show === null || show <= latest) return;
    latest = show;
    await prepare(show);
  };
}

/**
 * A newly mapped auxiliary window can report an unfocused transition before
 * the window manager has honored its first activation request. Treating that
 * transition as an ordinary user blur hides Quick Capture before the bounded
 * native focus retries can run. Arm blur-to-dismiss only after this show has
 * actually owned focus; explicit hides disarm the next stale transition too.
 */
export function createCaptureBlurGate(
  now: () => number = Date.now,
  stableFocusMs = 200,
): {
  focusChanged(focused: boolean): boolean;
  disarm(): void;
} {
  let focusedAt: number | null = null;
  return {
    focusChanged(focused) {
      if (focused) {
        focusedAt = now();
        return false;
      }
      if (focusedAt === null) return false;
      const heldFocusLongEnough = now() - focusedAt >= stableFocusMs;
      focusedAt = null;
      return heldFocusLongEnough;
    },
    disarm() {
      focusedAt = null;
    },
  };
}
