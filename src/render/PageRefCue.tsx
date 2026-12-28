import { splitProps, type JSX } from "solid-js";

export interface PageRefCueProps extends JSX.AnchorHTMLAttributes<HTMLAnchorElement> {
  readonly missing: boolean;
}

/** The cue's attribute, for the editor's text of a page reference. */
export const missingPageCue = { "data-missing-page": "" };

/** The single window component permitted to emit `data-missing-page` (W08). */
export function PageRefCue(props: PageRefCueProps): JSX.Element {
  const [local, rest] = splitProps(props, ["missing", "children"]);
  return (
    <a {...rest} data-missing-page={local.missing ? "" : undefined}>
      {local.children}
    </a>
  );
}
