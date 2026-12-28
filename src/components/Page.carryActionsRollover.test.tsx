import { pageNow } from "../tests/shownNow.test.support";
import { afterEach, expect, it } from "vitest";
import { render } from "solid-js/web";
import { resetStore, type FeedPage } from "../document";
import { journalClock, journalTitle, localDayKey, setCurrentDayKeyForTest } from "../journal";
import { CarryActions } from "../render/Page";

afterEach(() => {
  setCurrentDayKeyForTest(localDayKey());
  resetStore();
  document.body.innerHTML = "";
});

it("swaps a mounted journal's carry buttons when the local day changes", () => {
  const name = journalTitle(new Date());
  const day = journalClock.shown();
  const page: FeedPage = { name, day, kind: "journal", title: name, preBlock: null, roots: [], format: "md", readOnly: false, guide: false, ...pageNow() };
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => <CarryActions page={page} />, host);
  try {
    expect(host.textContent).toContain("Carry from previous day");
    const today = localDayKey();
    setCurrentDayKeyForTest(localDayKey(new Date(new Date().getFullYear(), new Date().getMonth(), new Date().getDate() + 1)));
    expect(localDayKey()).toBe(today);
    expect(host.textContent).toContain("Carry unfinished tasks → today");
  } finally { dispose(); }
});

it("uses the supplied ordinal even when the displayed name says otherwise", () => {
  const name = journalTitle(new Date(2026, 10, 9));
  setCurrentDayKeyForTest(20261109);
  expect(journalClock.isToday({ kind: "journal", name, day: 20261110 })).toBe(false);
  expect(journalClock.isToday({ kind: "page", name: "Other", day: 20261109 })).toBe(true);
  expect(journalClock.isToday({ kind: "journal", name })).toBe(true);
  expect(journalClock.isToday({ kind: "page", name })).toBe(false);
  expect(journalClock.isToday({ kind: "journal", name: name + " " })).toBe(false);
});
