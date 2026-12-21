import { clearOnBindingInvalidated } from "./binding";

// Registered by the same module that owns the outline windows, before it can register any host.
export let revealEditingBlock: ((id: string) => void) | undefined;
export function installEditReveal(reveal: NonNullable<typeof revealEditingBlock>) { revealEditingBlock = reveal; }

// "This block id has rendered its body at least once." A block's body is parsed
// and rendered the first time it comes near the viewport; thereafter it stays
// rendered (render-once-keep — see AstBody and docs/adr). So a remount — edit→blur,
// the same block shown in a second surface, a route revisit — renders eagerly with
// no placeholder frame and no scroll-height churn. Module-level so it is shared
// across surfaces and survives component unmount; keyed by the stable block id.
// Graph-scoped: a store reset drops every visited id (I-21).
export const renderedBlocks = new Set<string>();
clearOnBindingInvalidated(() => renderedBlocks.clear());
