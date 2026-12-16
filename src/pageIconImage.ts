import { iconName } from "./localTarget";
import propertyName from "../crates/tine-core/src/page_icon_property.txt?raw";
import { parserReady } from "./render/parse";
import { page_file_format, parse_inline_json } from "./render/wasm/lsdoc_wasm";
import type { Inline } from "./render/ast";
import { mediaKind } from "./media";

/** Shared with the store's icon index. Change this file's source policy once
 * to switch the property used by the title, menu, loaded and unloaded pages. */
export const PAGE_ICON_PROPERTIES = propertyName.trim().split(/\s+/);
export const PAGE_ICON_PROPERTY = PAGE_ICON_PROPERTIES[0];

/** Syntax classification stays separate from transport eligibility: a refused
 * image is still an image, never a short-text icon. Org exports ordinary link
 * nodes for images, so use the same image extension policy as inline media. */
export function iconImage(value: string, page: string) {
  if ((!value.startsWith("!") && !value.startsWith("[[")) || !parserReady()) return null;
  const org = page_file_format(page) === "org";
  const nodes = JSON.parse(parse_inline_json(value, org)) as Inline[] | null;
  if (nodes?.length !== 1 || nodes[0].k !== "link") return null;
  const { url, image } = nodes[0];
  const dest = url.type === "complex" ? url.link : url.v;
  if (!image && !(org && dest && mediaKind(dest) === "image")) return null;
  const rel = page && (url.type === "search" || (org && (url.type === "file" || url.type === "page_ref")))
    ? iconName(url, page) : null;
  return { rel };
}
