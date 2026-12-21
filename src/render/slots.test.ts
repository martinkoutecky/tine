import { describe, expect, it } from "vitest";
import { installRenderSlots, slots, type RenderSlots } from "./slots";

describe("render slots", () => {
  it("throws with the slot name when read before installRenderSlots()", () => {
    expect(() => slots().Editor).toThrow(/Editor.*installRenderSlots/);
    expect(() => slots().QueryMacro).toThrow(/QueryMacro.*installRenderSlots/);
    expect(() => { const { LiveRefGroup } = slots(); return LiveRefGroup; }).toThrow(/LiveRefGroup.*installRenderSlots/);
  });

  it("returns installed slots after installRenderSlots()", () => {
    const editor = (() => null) as unknown as RenderSlots["Editor"];
    const record = { Editor: editor } as RenderSlots;
    installRenderSlots(record);
    expect(slots().Editor).toBe(editor);
  });
});
