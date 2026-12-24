import { expect, it } from "vitest";
import { Block } from "../render/BlockView";
import { startEditing } from "../document/editorController";
import { loadSingle } from "../document/workingSet";
import { blk, installBlockEditorLifecycle, mount, page } from "./blockEditorTestkit";
import { editorIn } from "./editorDriver";

installBlockEditorLifecycle();

// The suite watches the editor people get: a test that names none runs on CM6.
it("mounts the product's default editor when the test does not name one", async () => {
  loadSingle(page("Default", [blk("only", "text")]));
  const { root, dispose } = mount(() => <Block id="only" />);
  try {
    startEditing("only", 4);
    await Promise.resolve();
    expect(editorIn(root).kind).toBe("cm6");
  } finally { dispose(); }
});
