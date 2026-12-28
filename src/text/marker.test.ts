import { beforeAll, describe, it, expect } from "vitest";
import { checkboxTarget, labelTarget, nextMarker } from "./marker";
import { leadingMarker } from "../markers";
import { initParser } from "./parse";
import { cycled, titled } from "../tests/title.test.support";

beforeAll(() => initParser());

describe("nextMarker", () => {
  it("todo workflow cycle", () => {
    expect(nextMarker(null, "todo")).toBe("TODO");
    expect(nextMarker("TODO", "todo")).toBe("DOING");
    expect(nextMarker("DOING", "todo")).toBe("DONE");
    expect(nextMarker("DONE", "todo")).toBe(null);
  });
  it("now workflow cycle", () => {
    expect(nextMarker(null, "now")).toBe("LATER");
    expect(nextMarker("LATER", "now")).toBe("NOW");
    expect(nextMarker("NOW", "now")).toBe("DONE");
    expect(nextMarker("DONE", "now")).toBe(null);
  });
});

describe("the state key", () => {
  it("adds a marker to a plain block", () => {
    expect(cycled("buy milk")).toBe("TODO buy milk");
  });
  it("advances an existing marker", () => {
    expect(cycled("TODO buy milk")).toBe("DOING buy milk");
  });
  it("removes the marker after DONE", () => {
    expect(cycled("DONE buy milk")).toBe("buy milk");
  });
  it("preserves continuation lines and props", () => {
    expect(cycled("buy milk\nid:: abc")).toBe("TODO buy milk\nid:: abc");
  });
  it("detects leading marker", () => {
    expect(leadingMarker("DOING x")).toBe("DOING");
    expect(leadingMarker("plain")).toBe(null);
  });
});

describe("setting a state", () => {
  it("replaces an existing marker while preserving priority, body and properties", () => {
    expect(titled("TODO [#A] Ship it\nowner:: Martin", { marker: "DONE" }))
      .toBe("DONE [#A] Ship it\nowner:: Martin");
  });

  it("adds any supported marker to an unmarked block", () => {
    for (const marker of ["TODO", "DOING", "LATER", "NOW", "DONE", "WAITING", "WAIT", "IN-PROGRESS", "CANCELED"]) {
      expect(titled("Ship it", { marker })).toBe(`${marker} Ship it`);
    }
  });
});

describe("what a click sets", () => {
  it("a label swaps a workflow's two open states and nothing else", () => {
    expect(["TODO", "DOING", "LATER", "NOW", "DONE", "CANCELED", null].map(labelTarget))
      .toEqual(["DOING", "TODO", "NOW", "LATER", undefined, undefined, undefined]);
  });
  it("a checkbox completes an open task and reopens a done one in the workflow's first state", () => {
    expect(["TODO", "DOING", "DONE", "CANCELED", null].map((m) => checkboxTarget(m, "todo"))).toEqual(["DONE", "DONE", "TODO", undefined, undefined]);
    expect(checkboxTarget("DONE", "now")).toBe("LATER");
  });
});
