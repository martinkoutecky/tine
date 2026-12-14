import { asset_destination } from "../../render/wasm/lsdoc_wasm";
import { localTarget, mediaSource } from "../../localTarget";
import { type JSX } from "solid-js";
import { AssetImage } from "../../render";
import "./PdfAreaImage.css";

/** OG: pdf/assets.cljs area-display + publishing/db.cljs get-area-block-asset-url.
 * Its bounded cache, backend path checks and sync invalidation apply unchanged.
 * Tine retains its annotation chrome without OG's copy/maximize toolbar;
 * image click follows the annotation, as OG's prefix-link does. */
export function PdfAreaImage(props: {
  page: string;
  highlightId: string;
  hlPage: number;
  stamp: string;
  onClick?: (event: MouseEvent) => void;
}): JSX.Element {
  const rel = () => `${props.page.replace(/^hls__/, "")}/${props.hlPage}_${props.highlightId}_${props.stamp}.png`;
  return <span class="pdf-area-image" onMouseDown={e => e.stopPropagation()}>
    <AssetImage source={mediaSource(localTarget({ text: asset_destination(rel()) }, "md-embed").route)} alt="" onClick={e => props.onClick?.(e)} />
  </span>;
}
