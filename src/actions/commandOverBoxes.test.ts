// A command of the window cannot be added without saying whether it works while a menu, panel or dialog is open. The
// type says so and `tsc --noEmit` is the check: the line below must not compile.
import { expect, it } from "vitest";
import type { CommandDef } from "./keybindings";

it("a global command without the answer does not compile", () => {
  // @ts-expect-error overBoxes is missing
  const forgotten: CommandDef = { id: "a/new", binding: "", label: "a" as never, scope: "global", run: () => {} };
  expect(forgotten.scope).toBe("global");
});
