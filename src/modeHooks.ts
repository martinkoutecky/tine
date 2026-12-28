import { clearOnBindingInvalidated } from "./binding";

// Registered by the same module that owns the outline windows, before it can register any host.
export let revealEditingBlock: ((id: string) => void) | undefined;
export function installEditReveal(reveal: NonNullable<typeof revealEditingBlock>) { revealEditingBlock = reveal; }

// The shell shows the notice (`shell/bothVersions.ts`); the document only knows the blocks.
export let bothVersions: ((page: string, blocks: readonly (readonly [string | null, string])[]) => void) | undefined;
export function installBothVersions(tell: NonNullable<typeof bothVersions>) { bothVersions = tell; }

// The file fold where no view has its own, for code below actions/fold.ts, which owns it and fills this in:
// `drawn` is `collapsed::` unless Find or Seen shows the row open; a written fold choice (`chosen`) ends that.
export const fileFold = {
  drawn: (_id: string, stored: boolean): boolean => stored,
  chosen: (_ids: readonly string[]): void => {},
};

// "This block id has rendered its body at least once." A block's body is parsed
// and rendered the first time it comes near the viewport; thereafter it stays
// rendered (render-once-keep — see AstBody and docs/adr). So a remount — edit→blur,
// the same block shown in a second surface, a route revisit — renders eagerly with
// no placeholder frame and no scroll-height churn. Module-level so it is shared
// across surfaces and survives component unmount; keyed by the stable block id.
// Graph-scoped: a store reset drops every visited id (I-21).
export const renderedBlocks = new Set<string>();
clearOnBindingInvalidated(() => renderedBlocks.clear());
