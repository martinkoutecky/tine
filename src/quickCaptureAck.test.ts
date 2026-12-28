import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  QUICK_CAPTURE_ACK_MAX_RETRIES, QUICK_CAPTURE_ACK_TIMEOUT_MS, quickCaptureAckMatches, shouldRetryQuickCapture,
} from "./quickCaptureAck";

describe("quick-capture ack helpers", () => {
  it("matches only the pending request id", () => {
    expect(quickCaptureAckMatches("a", { id: "a", ok: true })).toBe(true);
    expect(quickCaptureAckMatches("a", { id: "b", ok: true })).toBe(false);
    expect(quickCaptureAckMatches(null, { id: "a", ok: true })).toBe(false);
  });

  it("allows the initial emit plus two retries", () => {
    expect(shouldRetryQuickCapture(1)).toBe(true);
    expect(shouldRetryQuickCapture(2)).toBe(true);
    expect(shouldRetryQuickCapture(3)).toBe(false);
  });

  it("asks for longer than a save waits for another program that is still writing", () => {
    const bound = /const LONGEST_MS: u64 = ([\d_]+);/
      .exec(readFileSync("crates/tine-pagehost/src/page_host/progress.rs", "utf8"));
    expect((QUICK_CAPTURE_ACK_MAX_RETRIES + 1) * QUICK_CAPTURE_ACK_TIMEOUT_MS).toBeGreaterThan(Number(bound![1].replaceAll("_", "")));
  });
});
