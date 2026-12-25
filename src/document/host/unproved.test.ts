// What closes and what keeps a record of typed text not proved in its file.

import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { Unproved } from "./unproved";

beforeEach(() => { vi.useFakeTimers(); });
afterEach(() => { vi.useRealTimers(); });

/** Names listed once everything has waited more than a minute. */
function listed(unproved: Unproved): string[] {
  for (let i = 0; i < 12; i += 1) { vi.advanceTimersByTime(6_000); unproved.list(60_000, () => null); }
  return unproved.list(60_000, () => null).map((page) => page.name);
}

it("closes a record only for a proof of a version that took it", () => {
  const u = new Unproved();
  u.edited("A", 1);
  u.sent("A");
  u.edited("A", 2);
  u.took("A", 1, 10, "a");
  u.proved("a", 9);
  u.proved("other", 99);
  expect(listed(u)).toEqual(["A"]);
  u.proved("a", 10);
  // Text typed after the send stays.
  expect(listed(u)).toEqual(["A"]);
  u.sent("A");
  u.took("A", 2, 11, "a");
  u.proved("a", 11);
  expect(listed(u)).toEqual([]);
});

it("covers older unanswered text with a later take", () => {
  const u = new Unproved();
  u.edited("A", 1);
  u.sent("A"); // refused: never taken
  u.edited("A", 2);
  u.sent("A");
  u.took("A", 2, 4, "a");
  u.proved("a", 4);
  expect(listed(u)).toEqual([]);
});

it("drops a refused move's edit and keeps what was waiting before it", () => {
  const u = new Unproved();
  u.edited("A", 1);
  u.sent("A");
  u.edited("A", 2);
  u.cancel("A", 1);
  expect(listed(u)).toEqual(["A"]);
  u.took("A", 1, 4, "a");
  u.proved("a", 4);
  expect(listed(u)).toEqual([]);
});

it("keeps text typed after the text given up with Use disk", () => {
  const u = new Unproved();
  u.edited("A", 1);
  u.sent("A");
  u.edited("A", 2);
  u.gaveUp("A", 1, "a");
  expect(listed(u)).toEqual(["A"]);
  u.gaveUp("A", 2, "a");
  expect(listed(u)).toEqual([]);
});
